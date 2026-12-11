// Every code reference of the mapping documents must name a file that
// exists, and a `::name` reference must name a test that exists in it. A row
// pointing at a vanished test is a mapping that only looks mapped. The old
// Node suite the tables record is deleted, so the tables themselves are what
// is checked here.
//
// Usage: node scripts/mapping-check.mjs
// Exit 0 when nothing is missing, 1 otherwise (each problem is named).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

const ROOT = resolve(import.meta.dirname, "..");
const TABLES = [resolve(ROOT, "docs/APP_TESTS.md"), resolve(ROOT, "docs/OVERLAY_TESTS.md")];
const EXTRA = resolve(ROOT, "docs/mapping");

function fragmentFiles() {
  try {
    return readdirSync(EXTRA)
      .filter((name) => name.endsWith(".md"))
      .map((name) => resolve(EXTRA, name));
  } catch {
    return [];
  }
}

const docs = [...TABLES, ...fragmentFiles()];
// A reference may carry a line anchor, as `file.rs:123::name` or
// `file.rs:123 name`; the name is resolved either way, the line number
// itself is not checked. The space form requires an underscore in the
// name so following prose words are not mistaken for test names.
const reference = /(crates\/[A-Za-z0-9_.\/-]+\.rs)(?:(?::\d+)?::([A-Za-z0-9_]+)|:\d+\s+([A-Za-z][A-Za-z0-9_]*_[A-Za-z0-9_]+))?/g;
const problems = [];
let references = 0;
for (const file of docs) {
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(reference)) {
    references += 1;
    const target = resolve(ROOT, match[1]);
    if (!existsSync(target)) {
      problems.push(`${file}: ${match[1]} fehlt`);
      continue;
    }
    const name = match[2] ?? match[3];
    if (name && !readFileSync(target, "utf8").includes(name)) {
      problems.push(`${file}: ${match[0]} nicht gefunden`);
    }
  }
}
if (references === 0) problems.push("keine Code-Referenz in den Zuordnungstabellen");
for (const problem of problems) console.log(problem);
console.log(`\n${references} Code-Referenzen, ${problems.length} Probleme.`);
process.exit(problems.length === 0 ? 0 : 1);
