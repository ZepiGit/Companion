// Selection of the Dioxus web suite from tests/preview/next-parity.json: the
// manifest maps spec files to either "all" (run every test of the file) or a
// list of test titles (run exactly those). Plain CJS because Playwright
// transpiles its config to CJS, where importing ESM .mjs files is not
// available on every Node line the repo runs on.
"use strict";

function escapeRegExp(title) {
  return title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

// One run entry per manifest file: titles === null means "all" tests of the
// file, otherwise exactly the listed titles. Order follows the manifest.
function selectNextRuns(specs) {
  return Object.entries(specs ?? {}).map(([file, value]) => ({
    file,
    titles: Array.isArray(value) ? value : null,
  }));
}

// The title filter for one file's registered tests. Playwright's grep matches
// the "<file path> <describe> <title>" string, so a plain ^-anchor never
// matches; the pattern anchors each escaped title at its end instead — a
// longer title that only extends a registered one stays out. An empty list
// selects nothing: the empty pattern would match every test of the file.
function titleRegExp(titles) {
  if (!titles.length) {
    return new RegExp("(?!)");
  }
  return new RegExp(titles.map((title) => `${escapeRegExp(title)}$`).join("|"));
}

module.exports = { escapeRegExp, selectNextRuns, titleRegExp };
