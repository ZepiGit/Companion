import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { escapeRegExp, selectNextRuns, titleRegExp } from "../../scripts/next-parity.cjs";

// Regression tests for the manifest selection of the Dioxus web suite: the
// manifest may mix "all" entries (run every test of the file) with title lists
// (run exactly the named tests), and the filter must stay exact for both — a
// global title union would drop the "all" file's tests, no filter would leak
// unregistered ones.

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
    // A grep title is "<file path> <describe> <title>" joined with spaces.
    const grepTitles = {
      all: ["tests/preview/next/shell.spec.js arrow keys move the active tab"],
      listed: [
        "tests/preview/versions.spec.js tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
        "tests/preview/versions.spec.js preview runtime advertises the same version to the app and to the badge",
        "tests/preview/versions.spec.js Settings shows the version the running preview runtime serves (not a stale literal)",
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
        const run = runs.find(({ file }) => grepTitle.startsWith(`tests/preview/${file}`));
        if (!run) return { kind, grepTitle, selected: false };
        // "all" keeps every test of the file; a title list keeps only the
        // tests whose grep title matches one of its escaped regexes.
        const selected = run.titles === null || titleRegExp(run.titles).test(grepTitle);
        return { kind, grepTitle, selected };
      });

    assert.deepEqual(
      selected.filter(({ selected }) => selected).map(({ kind, grepTitle }) => `${kind}: ${grepTitle}`),
      [
        "all: tests/preview/next/shell.spec.js arrow keys move the active tab",
        "listed: tests/preview/versions.spec.js tests hit the local preview server on the configured test port (not a remote/GitHub URL)",
        "listed: tests/preview/versions.spec.js preview runtime advertises the same version to the app and to the badge",
      ]
    );
  });
});

describe("titleRegExp", () => {
  it("escapes every regex metacharacter of the registered titles", () => {
    const pattern = titleRegExp(["tests hit the local preview server on the configured test port (not a remote/GitHub URL)"]);
    // Behavioral: the literal title matches exactly, and a grep title that
    // only shares the prefix does not.
    assert.equal(
      pattern.test(
        "tests/preview/versions.spec.js tests hit the local preview server on the configured test port (not a remote/GitHub URL)"
      ),
      true
    );
    assert.equal(pattern.test("tests/preview/versions.spec.js tests hit the local preview server"), false);
    // Parentheses survive as literals. (The RegExp source getter normalizes
    // unescaped slashes to \/, so the assertion avoids the slash region.)
    assert.equal(pattern.source.includes("\\(not a remote"), true);
    assert.equal(pattern.source.includes("GitHub URL\\)"), true);
  });

  it("escapes pipes and brackets that titles may carry", () => {
    const pattern = titleRegExp(["c|d", "a [b]"]);
    assert.equal(pattern.source, "c\\|d|a \\[b\\]");
  });

  it("matches the unanchored grep title form", () => {
    const pattern = titleRegExp(["unknown preview scenarios use the disconnected fixture"]);
    assert.equal(pattern.test("tests/preview/preview.spec.js unknown preview scenarios use the disconnected fixture"), true);
    assert.equal(pattern.test("tests/preview/preview.spec.js every main tab activates"), false);
  });
});

describe("escapeRegExp", () => {
  it("leaves plain titles untouched", () => {
    assert.equal(escapeRegExp("main preview boots without Tauri and exposes navigation"), "main preview boots without Tauri and exposes navigation");
  });
});
