// Selection of the Dioxus app suite from tests/preview/next-parity.json: the
// manifest lists the spec files of the app family, each with "all" (run every
// test of the file). Plain CJS because Playwright transpiles its config to
// CJS, where importing ESM .mjs files is not available on every Node line the
// repo runs on.
"use strict";

// The registered spec files, in manifest order.
function selectNextRuns(specs) {
  return Object.entries(specs ?? {}).map(([file, value]) => {
    // "all" is the only kind. A typo ("All", true, "al") or a leftover title
    // list would otherwise be read as something it is not; refuse it instead.
    if (value === "all") {
      return file;
    }
    throw new Error(`next-parity.json: ${file} must be "all", got ${JSON.stringify(value)}`);
  });
}

// The name of the per-manifest-file project; the runner passes it to
// --project, and Playwright puts it into the snapshot file names. The family
// is named after the product ("app"); the manifest file keeps its name.
function projectName(file) {
  return `app:${file}`;
}

module.exports = { projectName, selectNextRuns };
