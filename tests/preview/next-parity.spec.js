// Ticket 78, gaps 16–24: scripts/next-parity.cjs stays in use after the
// cutover — playwright.config.js builds the app project family from it and
// scripts/next-test.mjs drives the `next` stage — but its node unit tests
// died with ui/tests/. These cases pin the manifest selection: entry kinds
// ("all" next to title lists), the anchored grep-title match, and the
// metacharacter escaping that keeps registered titles literal. A broken
// selector would either drop registered tests from the gate or run
// unregistered ones.

import assert from "node:assert/strict";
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

describe("manifest registration", () => {
  it("every static test title is registered or explicitly omitted", async () => {
    const fs = await import("node:fs");
    const path = await import("node:path");
    const manifest = JSON.parse(
      fs.readFileSync(path.join(import.meta.dirname, "next-parity.json"), "utf8"),
    );
    const omitted = new Map(
      Object.entries(manifest.omitted ?? {}).flatMap(([file, entries]) =>
        entries.map((entry) => [`${file}\u0000${entry.title}`, entry.reason]),
      ),
    );
    const problems = [];
    for (const [file, entry] of Object.entries(manifest.specs)) {
      const source = fs.readFileSync(path.join(import.meta.dirname, file), "utf8");
      // Static titles only: a title built by concatenation cannot be checked
      // here and is covered by the scenario-set comparison instead.
      const titles = [...source.matchAll(/(?:^|\n)\s*test\(\s*"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);
      const registered = entry === "all" ? null : entry;
      for (const title of titles) {
        if (registered?.includes(title)) continue;
        if (registered === null) continue;
        if (omitted.has(`${file}\u0000${title}`)) continue;
        problems.push(`${file}: "${title}"`);
      }
      // An omitted entry must name a live title; a stale omission is drift too.
      for (const key of omitted.keys()) {
        const [omittedFile, title] = key.split("\u0000");
        if (omittedFile !== file) continue;
        if (!titles.includes(title)) problems.push(`${file}: stale omission "${title}"`);
      }
    }
    assert.deepEqual(problems, [], `unregistered or stale test titles: ${problems.join("; ")}`);
  });
});
