// Merges the per-file fragments under `docs/mapping/` into
// `docs/APP_TESTS.md`, so the mapping has one home: the document the cutover
// ticket names. The fragments are evidence written case by case; this script
// only orders them by source file and replaces an existing section of the same
// name, so a re-run is idempotent.
//
// Usage: node scripts/merge-mapping.mjs [--check]
//   --check  print what would change, write nothing
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const ROOT = resolve(import.meta.dirname, "..");
const FRAGMENTS = resolve(ROOT, "docs/mapping");
const TARGET = resolve(ROOT, "docs/APP_TESTS.md");
const HEADER_END = "\n## ";

const fragments = readdirSync(FRAGMENTS)
  .filter((name) => name.endsWith(".md"))
  .sort();

/// The body of `## <source file>` in the target, or null.
function sectionOf(text, name) {
  const start = text.indexOf(`## ${name}`);
  if (start < 0) return null;
  const rest = text.slice(start);
  const end = rest.indexOf(HEADER_END, 1);
  return end < 0 ? rest : rest.slice(0, end);
}

let target = readFileSync(TARGET, "utf8");
const replaced = [];
const added = [];
for (const fragment of fragments) {
  const source = `${fragment.replace(/\.md$/, "")}.test.mjs`;
  const text = readFileSync(resolve(FRAGMENTS, fragment), "utf8").trimEnd();
  // The fragment's own heading becomes the section heading; the rest of the
  // fragment follows once (the earlier construction pasted the body twice).
  const body = text.startsWith("# ") ? text.replace(/^# /, "## ") : `## ${source}\n\n${text}`;
  const existing = sectionOf(target, source);
  if (existing !== null) {
    // A function replacer: the fragments carry literal `$&` (an old JS test
    // title), which String.replace would expand to the matched section.
    target = target.replace(existing, () => `${body}\n`);
    replaced.push(source);
  } else {
    target = `${target.trimEnd()}\n\n${body}\n`;
    added.push(source);
  }
}

if (process.argv.includes("--check")) {
  // Compare the result with the file: "replaced" counts found sections, not
  // changed ones, so it cannot decide drift on its own.
  const current = readFileSync(TARGET, "utf8");
  const changed = added.length > 0 || target.trimEnd() !== current.trimEnd();
  console.log(
    `${added.length} Abschnitte neu, ${replaced.length} Sections gefunden, Drift: ${changed ? "ja" : "nein"}.`,
  );
  process.exit(changed ? 1 : 0);
}

writeFileSync(TARGET, target);
console.log(`${added.length} Abschnitte neu, ${replaced.length} ersetzt in docs/APP_TESTS.md.`);
