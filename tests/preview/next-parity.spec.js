// Ticket 78, gaps 16–24: scripts/next-parity.cjs stays in use after the
// cutover — playwright.config.js builds the app project family from it and
// scripts/next-test.mjs drives the `next` stage — but its node unit tests
// died with ui/tests/. These cases pin the manifest selection: entry kinds
// ("all" next to title lists), the anchored grep-title match, and the
// metacharacter escaping that keeps registered titles literal. A broken
// selector would either drop registered tests from the gate or run
// unregistered ones.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { describe, it } from "node:test";

import { escapeRegExp, projectName, selectNextRuns, titleRegExp } from "../../scripts/next-parity.cjs";

// The grep title Playwright matches against is "<project name> <file path
// relative to the test dir> <describe chain> <test title>" joined with
// spaces (verified against Playwright 1.62). The project name and the file
// path are fixed per project — the project's testMatch pins the file — so
// the pattern anchors both ends against them and stays exact.
function grepTitle(file, tail) {
  return `${projectName(file)} ${file} ${tail}`;
}

describe("selectNextRuns", () => {
  it("maps every manifest entry to its file and keeps the entry kinds distinct", () => {
    const runs = selectNextRuns({
      "next/shell.spec.js": "all",
      "versions.spec.js": ["tests hit the local preview server on the configured test port (not a remote/GitHub URL)"],
    });
    assert.deepEqual(runs, [
      { file: "next/shell.spec.js", titles: null },
      {
        file: "versions.spec.js",
        titles: ["tests hit the local preview server on the configured test port (not a remote/GitHub URL)"],
      },
    ]);
  });

  it("selects exactly the registered tests from a mixed manifest", () => {
    // The unregistered sibling of a registered title (prefix and suffix forms)
    // must stay out; the "all" file keeps every test.
    const grepTitles = {
      all: [
        grepTitle("next/shell.spec.js", "arrow keys move the active tab and the roving focus together"),
        grepTitle("next/shell.spec.js", "arrow keys move the active tab and the roving focus together when zoomed"),
      ],
      listed: [
        grepTitle("versions.spec.js", "tests hit the local preview server on the configured test port (not a remote/GitHub URL)"),
        grepTitle("versions.spec.js", "preview runtime advertises the same version to the app and to the badge"),
        grepTitle("versions.spec.js", "Settings shows the version the running preview runtime serves (not a stale literal)"),
        grepTitle(
          "versions.spec.js",
          "additional tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
        ),
      ],
    };
    const runs = selectNextRuns({
      "next/shell.spec.js": "all",
      "versions.spec.js": [
        "tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
        "preview runtime advertises the same version to the app and to the badge",
      ],
    });

    const selected = Object.entries(grepTitles)
      .flatMap(([kind, titles]) => titles.map((title) => ({ kind, title })))
      .map(({ kind, title }) => {
        const run = runs.find(({ file }) => title.startsWith(`${projectName(file)} `));
        if (!run) return { kind, title, selected: false };
        // "all" keeps every test of the file; a title list keeps only the
        // tests whose grep title matches the exact per-entry pattern.
        const selected = run.titles === null || titleRegExp(run.file, run.titles).test(title);
        return { kind, title, selected };
      });

    assert.deepEqual(
      selected.filter(({ selected }) => selected).map(({ kind, title }) => `${kind}: ${title}`),
      [
        "all: " + grepTitle("next/shell.spec.js", "arrow keys move the active tab and the roving focus together"),
        "all: " + grepTitle("next/shell.spec.js", "arrow keys move the active tab and the roving focus together when zoomed"),
        "listed: " + grepTitle("versions.spec.js", "tests hit the local preview server on the configured test port (not a remote/GitHub URL)"),
        "listed: " + grepTitle("versions.spec.js", "preview runtime advertises the same version to the app and to the badge"),
      ],
    );
  });
});

describe("titleRegExp", () => {
  it("matches the full anchored grep title of a registered test", () => {
    const pattern = titleRegExp("versions.spec.js", [
      "tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
    ]);
    assert.equal(
      pattern.test(grepTitle("versions.spec.js", "tests hit the local preview server on the configured test port (not a remote/GitHub URL)")),
      true,
    );
    // The describe chain sits between the file and the title; a nested test
    // registers as "<describe> <title>" and still matches exactly.
    assert.equal(pattern.test(grepTitle("versions.spec.js", "group tests hit the local preview server on the configured test port (not a remote/GitHub URL)")), false);
    const nested = titleRegExp("versions.spec.js", [
      "group tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
    ]);
    assert.equal(nested.test(grepTitle("versions.spec.js", "group tests hit the local preview server on the configured test port (not a remote/GitHub URL)")), true);
    assert.equal(nested.test(grepTitle("versions.spec.js", "tests hit the local preview server on the configured test port (not a remote/GitHub URL)")), false);
    // The pattern pins the project/file prefix of Playwright's grep title.
    assert.equal(
      pattern.source.startsWith(`^${escapeRegExp(projectName("versions.spec.js"))} versions\\.spec\\.js (?:tests hit`),
      true,
    );
  });

  it("escapes every regex metacharacter of the registered titles", () => {
    const pattern = titleRegExp("versions.spec.js", [
      "tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
    ]);
    // Parentheses survive as literals. (The RegExp source getter normalizes
    // unescaped slashes to \/, so the assertion avoids the slash region.)
    assert.equal(pattern.source.includes("\\(not a remote"), true);
    assert.equal(pattern.source.includes("GitHub URL\\)"), true);
    // escapeRegExp covers the whole metacharacter class, so no title character
    // can turn into regex syntax.
    for (const ch of ["*", ".", "+", "?", "^", "$", "{", "}", "(", ")", "|", "[", "]", "\\"]) {
      assert.equal(escapeRegExp(`x${ch}y`), `x\\${ch}y`);
    }
  });

  it("does not select a longer title that extends a registered one", () => {
    // An unanchored or only front-anchored pattern would also match every
    // longer title sharing the registered one as a prefix.
    const pattern = titleRegExp("preview.spec.js", ["main navigation fits the minimum Tauri viewport"]);
    assert.equal(pattern.test(grepTitle("preview.spec.js", "main navigation fits the minimum Tauri viewport")), true);
    assert.equal(pattern.test(grepTitle("preview.spec.js", "main navigation fits the minimum Tauri viewport when zoomed")), false);
    assert.equal(pattern.test(grepTitle("preview.spec.js", "main navigation fits the minimum Tauri viewport and the topbar")), false);
  });

  it("does not select a longer title that a registered one is a suffix of", () => {
    // The registered title as the tail of a longer title in the same file —
    // an end-anchored pattern would let it through, the front anchor at the
    // fixed project/file prefix keeps it out.
    const pattern = titleRegExp("preview.spec.js", ["unknown preview scenarios use the disconnected fixture"]);
    assert.equal(pattern.test(grepTitle("preview.spec.js", "unknown preview scenarios use the disconnected fixture")), true);
    assert.equal(
      pattern.test(grepTitle("preview.spec.js", "additional unknown preview scenarios use the disconnected fixture")),
      false,
    );
    assert.equal(
      pattern.test(grepTitle("preview.spec.js", "group additional unknown preview scenarios use the disconnected fixture")),
      false,
    );
  });

  it("selects nothing for an empty title list", () => {
    // The empty pattern would match every test of the file; an explicitly
    // empty registration must keep the file's tests out of the run.
    const pattern = titleRegExp("versions.spec.js", []);
    assert.equal(pattern.test(grepTitle("versions.spec.js", "tests hit the local preview server on the configured test port (not a remote/GitHub URL)")), false);
    assert.equal(pattern.test(grepTitle("next/shell.spec.js", "arrow keys move the active tab and the roving focus together")), false);
    assert.equal(pattern.test(""), false);
    assert.equal(pattern.source, "(?!)");
  });

  it("escapes pipes and brackets that titles may carry", () => {
    const pattern = titleRegExp("preview.spec.js", ["c|d", "a [b]"]);
    assert.equal(
      pattern.source,
      `^${escapeRegExp(projectName("preview.spec.js"))} preview\\.spec\\.js (?:c\\|d|a \\[b\\])$`,
    );
  });
});

describe("escapeRegExp", () => {
  it("leaves plain titles untouched", () => {
    assert.equal(escapeRegExp("main preview boots without Tauri and exposes navigation"), "main preview boots without Tauri and exposes navigation");
  });
});

describe("interaction manifest hygiene", () => {
  it("names only live coverage and never a deleted suite", async () => {
    const { interactionManifest, profileInteractionManifest } = await import("./interaction-manifest.js");
    const entries = [
      ...interactionManifest,
      ...Object.values(profileInteractionManifest).flat(),
    ];
    const keys = new Set();
    for (const entry of entries) {
      assert.match(entry.key, /^[a-z0-9]+(-[a-z0-9]+)*$/, `key ${entry.key}`);
      assert.ok(!keys.has(entry.key), `duplicate manifest key ${entry.key}`);
      keys.add(entry.key);
      // Only two values mean anything after the cutover: a browser test in the
      // app family, or a static/native fact. "node" named suites that no
      // longer exist (ui/tests/ died with the UI).
      assert.ok(
        entry.coverage === "automated" || entry.coverage === "static",
        `${entry.key}: coverage "${entry.coverage}" names a suite that does not exist`,
      );
      const reason = entry.reason ?? "";
      assert.ok(
        !/(ui\/tests|released-interactions|feature-regressions)/.test(reason),
        `${entry.key}: reason names a deleted suite`,
      );
    }
    assert.ok(entries.length >= 60, `the manifest covers the main window (${entries.length} entries)`);
  });
});

// Every test Playwright collects from the given spec files, as the
// "<describe chain> <test title>" string a manifest title list registers
// (anonymous describes add nothing, as in the grep title). A scan of the
// sources saw only double-quoted literals and silently missed titles in single
// quotes or built in loops; the runner's own inventory has every one of them.
// The test directory serves as the config, so no app project and no title
// filter narrows the inventory. --list runs nothing and opens no browser;
// --forbid-only keeps a stray test.only from shrinking the inventory.
function collectTitles(files) {
  const cli = createRequire(import.meta.url).resolve("@playwright/test/cli");
  // Playwright matches each filter against the absolute path of a spec file.
  const filters = files.map((file) => `[\\\\/]${escapeRegExp(file).replace(/\//g, "[\\\\/]")}$`);
  const { stdout, stderr } = spawnSync(
    process.execPath,
    [cli, "test", "--list", "--reporter=json", "--forbid-only", "--config", import.meta.dirname, ...filters],
    { encoding: "utf8" },
  );
  assert.ok(stdout, `playwright test --list printed no report: ${stderr}`);
  const report = JSON.parse(stdout);
  assert.deepEqual(report.errors.map(({ message }) => message), [], "playwright test --list failed");
  const titles = new Map(files.map((file) => [file, []]));
  const visit = (suite, chain, list) => {
    for (const spec of suite.specs ?? []) list.push([...chain, spec.title].join(" "));
    for (const child of suite.suites ?? []) visit(child, child.title ? [...chain, child.title] : chain, list);
  };
  for (const fileSuite of report.suites) visit(fileSuite, [], titles.get(fileSuite.file));
  return titles;
}

describe("manifest registration", () => {
  it("every test of a title-list file is registered or explicitly omitted", () => {
    const manifest = JSON.parse(readFileSync(join(import.meta.dirname, "next-parity.json"), "utf8"));
    const titleLists = Object.entries(manifest.specs).filter(([, entry]) => Array.isArray(entry));
    const collected = collectTitles(titleLists.map(([file]) => file));
    const problems = [];
    for (const [file, entries] of Object.entries(manifest.omitted ?? {})) {
      // An "all" file runs every test, so an omission there would be a lie.
      if (!Array.isArray(manifest.specs[file])) problems.push(`${file}: omissions for a file that is no title list`);
      for (const { title, reason } of entries) {
        if (!reason?.trim()) problems.push(`${file}: omission without a reason "${title}"`);
      }
    }
    for (const [file, registered] of titleLists) {
      const titles = collected.get(file);
      const omitted = (manifest.omitted?.[file] ?? []).map(({ title }) => title);
      for (const title of titles) {
        if (!registered.includes(title) && !omitted.includes(title)) problems.push(`${file}: unregistered "${title}"`);
        if (registered.includes(title) && omitted.includes(title)) problems.push(`${file}: registered and omitted "${title}"`);
      }
      // A registration or omission must name a live title; a stale one is drift too.
      for (const title of registered) {
        if (!titles.includes(title)) problems.push(`${file}: stale registration "${title}"`);
      }
      for (const title of omitted) {
        if (!titles.includes(title)) problems.push(`${file}: stale omission "${title}"`);
      }
    }
    assert.deepEqual(problems, [], `unregistered or stale test titles: ${problems.join("; ")}`);
  });
});
