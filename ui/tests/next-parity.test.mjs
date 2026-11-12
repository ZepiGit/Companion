import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { escapeRegExp, selectNextRuns, titleRegExp } from "../../scripts/next-parity.cjs";

// Regression tests for the manifest selection of the Dioxus web suite: the
// manifest may mix "all" entries (run every test of the file) with title lists
// (run exactly the named tests), and the filter must stay exact for both — a
// global title union would drop the "all" file's tests, no filter would leak
// unregistered ones.
//
// The grep title model below is verified against Playwright 1.62: it matches
// against "<project name> <file path relative to the test dir> <describe
// chain> <test title>" joined with spaces. The project name and the file path
// are fixed per project (the project's testMatch pins the file), so the
// pattern anchors both ends against them and stays exact.

function grepTitle(file, tail) {
  return `next:${file} ${file} ${tail}`;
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
          "additional tests hit the local preview server on the configured test port (not a remote/GitHub URL)"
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
      .flatMap(([kind, titles]) => titles.map((grepTitle) => ({ kind, grepTitle })))
      .map(({ kind, grepTitle }) => {
        const run = runs.find(({ file }) => grepTitle.startsWith(`next:${file} `));
        if (!run) return { kind, grepTitle, selected: false };
        // "all" keeps every test of the file; a title list keeps only the
        // tests whose grep title matches the exact per-entry pattern.
        const selected = run.titles === null || titleRegExp(run.file, run.titles).test(grepTitle);
        return { kind, grepTitle, selected };
      });

    assert.deepEqual(
      selected.filter(({ selected }) => selected).map(({ kind, grepTitle }) => `${kind}: ${grepTitle}`),
      [
        "all: " + grepTitle("next/shell.spec.js", "arrow keys move the active tab and the roving focus together"),
        "all: " + grepTitle("next/shell.spec.js", "arrow keys move the active tab and the roving focus together when zoomed"),
        "listed: " + grepTitle("versions.spec.js", "tests hit the local preview server on the configured test port (not a remote/GitHub URL)"),
        "listed: " + grepTitle("versions.spec.js", "preview runtime advertises the same version to the app and to the badge"),
      ]
    );
  });
});

describe("titleRegExp", () => {
  it("matches the full anchored grep title of a registered test", () => {
    const pattern = titleRegExp("versions.spec.js", [
      "tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
    ]);
    assert.equal(
      pattern.test(
        grepTitle("versions.spec.js", "tests hit the local preview server on the configured test port (not a remote/GitHub URL)")
      ),
      true
    );
    // The describe chain sits between the file and the title; a nested test
    // registers as "<describe> <title>" and still matches exactly.
    assert.equal(pattern.test(grepTitle("versions.spec.js", "group tests hit the local preview server on the configured test port (not a remote/GitHub URL)")), false);
    const nested = titleRegExp("versions.spec.js", [
      "group tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
    ]);
    assert.equal(nested.test(grepTitle("versions.spec.js", "group tests hit the local preview server on the configured test port (not a remote/GitHub URL)")), true);
    assert.equal(nested.test(grepTitle("versions.spec.js", "tests hit the local preview server on the configured test port (not a remote/GitHub URL)")), false);
  });

  it("escapes every regex metacharacter of the registered titles", () => {
    const pattern = titleRegExp("versions.spec.js", [
      "tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
    ]);
    // Parentheses survive as literals. (The RegExp source getter normalizes
    // unescaped slashes to \/, so the assertion avoids the slash region.)
    assert.equal(pattern.source.includes("\\(not a remote"), true);
    assert.equal(pattern.source.includes("GitHub URL\\)"), true);
    assert.equal(pattern.source.startsWith("^next:versions\\.spec\\.js versions\\.spec\\.js (?:tests hit"), true);
  });

  it("does not select a longer title that extends a registered one", () => {
    // An unanchored or only end-anchored pattern would also match every
    // longer title sharing the registered one as a prefix.
    const pattern = titleRegExp("preview.spec.js", ["main navigation fits the minimum Tauri viewport"]);
    assert.equal(pattern.test(grepTitle("preview.spec.js", "main navigation fits the minimum Tauri viewport")), true);
    assert.equal(pattern.test(grepTitle("preview.spec.js", "main navigation fits the minimum Tauri viewport when zoomed")), false);
    assert.equal(pattern.test(grepTitle("preview.spec.js", "main navigation fits the minimum Tauri viewport and the topbar")), false);
  });

  it("does not select a longer title that a registered one is a suffix of", () => {
    // The review's case: the registered title as the tail of a longer title
    // in the same file — an end-anchored pattern would let it through, the
    // front anchor at the fixed project/file prefix keeps it out.
    const pattern = titleRegExp("preview.spec.js", ["unknown preview scenarios use the disconnected fixture"]);
    assert.equal(pattern.test(grepTitle("preview.spec.js", "unknown preview scenarios use the disconnected fixture")), true);
    assert.equal(
      pattern.test(grepTitle("preview.spec.js", "additional unknown preview scenarios use the disconnected fixture")),
      false
    );
    assert.equal(
      pattern.test(grepTitle("preview.spec.js", "group additional unknown preview scenarios use the disconnected fixture")),
      false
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
    assert.equal(pattern.source, "^next:preview\\.spec\\.js preview\\.spec\\.js (?:c\\|d|a \\[b\\])$");
  });
});

describe("escapeRegExp", () => {
  it("leaves plain titles untouched", () => {
    assert.equal(escapeRegExp("main preview boots without Tauri and exposes navigation"), "main preview boots without Tauri and exposes navigation");
  });
});
