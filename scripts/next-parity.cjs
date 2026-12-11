// Selection of the Dioxus app suite from tests/preview/next-parity.json: the
// manifest maps spec files to either "all" (run every test of the file) or a
// list of test titles (run exactly those). Plain CJS because Playwright
// transpiles its config to CJS, where importing ESM .mjs files is not
// available on every Node line the repo runs on.
"use strict";

function escapeRegExp(title) {
  return title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

// One spec file path as a regex fragment: escaped, with either separator
// accepted, so the same pattern matches on Windows and POSIX.
function escapeFilePath(file) {
  return escapeRegExp(file).replace(/\//g, "[\\\\/]");
}

// One run entry per manifest file: titles === null means "all" tests of the
// file, otherwise exactly the listed titles. Order follows the manifest.
function selectNextRuns(specs) {
  return Object.entries(specs ?? {}).map(([file, value]) => {
    // Only the two documented kinds exist. A typo ("All", true, "al") used to
    // fall through to "all" and quietly widened the run; refuse it instead.
    if (value === "all" || Array.isArray(value)) {
      return { file, titles: Array.isArray(value) ? value : null };
    }
    throw new Error(
      `next-parity.json: ${file} must be "all" or a title list, got ${JSON.stringify(value)}`,
    );
  });
}

// The name of the per-manifest-file project; the runner passes it to
// --project and it prefixes the grep title. The family is named after the
// product ("app"); the manifest file keeps its name.
function projectName(file) {
  return `app:${file}`;
}

// The title filter for one file's registered tests. Playwright's grep matches
// against "<project name> <file path relative to the test dir> <describe
// chain> <test title>" joined with spaces (verified empirically: the project
// suite filters its file suite before the root suite adopts it, so no root
// segment precedes the project name). The project name and the file path are
// fixed per project — testMatch pins the file — so the pattern anchors both
// ends against them and no longer title sharing a prefix or a suffix of a
// registered one slips in. The middle carries no wildcard: a test nested in
// describes registers as "<describe> <title>". An empty list selects nothing;
// the empty pattern would match every test of the file.
function titleRegExp(file, titles) {
  if (!titles.length) {
    return new RegExp("(?!)");
  }
  // The file path uses the platform separator (relative() output); the
  // pattern accepts both spellings so the same manifest gates on Windows too.
  const prefix = `${escapeRegExp(projectName(file))} ${escapeFilePath(file)}`;
  const alternatives = titles.map((title) => escapeRegExp(title)).join("|");
  return new RegExp(`^${prefix} (?:${alternatives})$`);
}

module.exports = { escapeFilePath, escapeRegExp, projectName, selectNextRuns, titleRegExp };
