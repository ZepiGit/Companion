// Ticket 63 step 1: every case of the old Node suite must have a row in a
// mapping table before `ui/tests/` may be deleted. The tables live in
// `docs/APP_TESTS.md` and `docs/OVERLAY_TESTS.md`; a row counts when it names
// the case's title (normalised, the title is what the tables quote).
//
// Ticket 63 step 3 deleted `ui/tests/` after this check reported 680/680. The
// script stays: it is the record of the 680 and must not be deleted. With the
// folder gone it reports 0 cases and exits 0; against a restored folder it
// still checks the tables.
//
// Usage: node scripts/mapping-check.mjs [--json]
// Exit 0 when nothing is missing, 1 otherwise (the ticket says: stop and name
// the case).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

const ROOT = resolve(import.meta.dirname, "..");
const TESTS = resolve(ROOT, "ui/tests");
const TABLES = [resolve(ROOT, "docs/APP_TESTS.md"), resolve(ROOT, "docs/OVERLAY_TESTS.md")];
const EXTRA = resolve(ROOT, "docs/mapping");

/// The spec files of the old suite; empty once the cutover deleted the folder.
function specFiles() {
  try {
    return readdirSync(TESTS).filter((entry) => entry.endsWith(".test.mjs"));
  } catch {
    return [];
  }
}

const normalise = (text) =>
  text
    .toLowerCase()
    .normalize("NFKC")
    .replace(/[`*_]/g, "")
    .replace(/[^a-z0-9]+/g, " ")
    .trim();

/// Every `test(`/`it(` title of one spec file, with its line.
function casesOf(file) {
  const source = readFileSync(file, "utf8");
  const cases = [];
  const pattern = /^\s*(?:test|it)\(\s*(['"`])(.+?)\1/gm;
  for (const match of source.matchAll(pattern)) {
    cases.push({
      title: match[2],
      line: source.slice(0, match.index).split("\n").length,
    });
  }
  return cases;
}

/// All table cells of the mapping documents, plus the fragment files the
/// mapping pass writes before they are merged.
function tableText() {
  const files = [...TABLES, ...fragmentFiles()];
  return files.map((file) => readFileSync(file, "utf8")).join("\n");
}

function fragmentFiles() {
  try {
    return readdirSync(EXTRA)
      .filter((name) => name.endsWith(".md"))
      .map((name) => resolve(EXTRA, name));
  } catch {
    return [];
  }
}

/// The body of `## <source file>` in a mapping document, or null.
function section(text, file) {
  const start = text.indexOf(`## ${file}`);
  if (start < 0) return null;
  const rest = text.slice(start + 3);
  const end = rest.indexOf("\n## ");
  return end < 0 ? rest : rest.slice(0, end);
}

// The cutover deleted `ui/tests/`; from then on this script checks the other
// half of the promise: every code reference of the mapping docs names a file,
// and a `::name` reference names a test that exists in it. A row pointing at a
// vanished test is a mapping that only looks mapped.
if (specFiles().length === 0) {
  const docs = [...TABLES, ...fragmentFiles()];
  const reference = /(crates\/[A-Za-z0-9_.\/-]+\.rs)(?:::([A-Za-z0-9_]+))?/g;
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
      if (match[2] && !readFileSync(target, "utf8").includes(match[2])) {
        problems.push(`${file}: ${match[1]}::${match[2]} nicht gefunden`);
      }
    }
  }
  if (references === 0) problems.push("keine Code-Referenz in den Zuordnungstabellen");
  for (const problem of problems) console.log(problem);
  console.log(`\n${references} Code-Referenzen, ${problems.length} Probleme.`);
  process.exit(problems.length === 0 ? 0 : 1);
}

const haystack = normalise(tableText());
const rawTables = tableText();
// Per source file, so a row in one fragment cannot vouch for a case of another.
const perFile = new Map();
for (const name of specFiles()) {
  const base = name.replace(/\.test\.mjs$/, "");
  let own = "";
  try {
    own = readFileSync(resolve(EXTRA, `${base}.md`), "utf8");
  } catch {
    own = "";
  }
  for (const text of TABLES.map((file) => readFileSync(file, "utf8"))) {
    const body = section(text, name);
    if (body !== null) own += `\n${body}`;
  }
  perFile.set(name, normalise(own));
}
const missing = [];
let total = 0;
for (const name of specFiles().sort()) {
  const base = name.replace(/\.test\.mjs$/, "");
  const own = perFile.get(name) ?? "";
  for (const testCase of casesOf(resolve(TESTS, name))) {
    total += 1;
    // A templated title (`Scuttler ${name} …`) is written out per case in the
    // tables, so its static part is what must appear; a plain title matches on
    // its first words. A row may also key the case as `<file>:<line>`.
    const staticPart = testCase.title.split(/\$\{[^}]*\}/).sort((a, b) => b.length - a.length)[0];
    const probes = [
      normalise(staticPart).split(" ").slice(0, 6).join(" "),
      normalise(testCase.title).split(" ").slice(0, 5).join(" "),
      normalise(testCase.title).split(" ").slice(0, 4).join(" "),
      normalise(testCase.title).split(" ").slice(0, 3).join(" "),
    ].filter((probe) => probe.length >= 10);
    if (probes.some((probe) => own.includes(probe))) continue;
    const keyed = new RegExp(`${base}:(${testCase.line}|${testCase.line - 1}|${testCase.line + 1})\\b`);
    if (keyed.test(rawTables)) continue;
    missing.push({ file: name, line: testCase.line, title: testCase.title });
  }
}

if (process.argv.includes("--fragments")) {
  // One row per case, wherever the row lives: a fragment under docs/mapping/,
  // or the section of `docs/APP_TESTS.md` / `docs/OVERLAY_TESTS.md` for files
  // that were mapped before this pass. A missing row is a case nobody judged,
  // and that is what the ticket forbids. Loop cases are expanded in the
  // fragments, so a file with more rows than registration sites is complete.
  const rowCount = (text) =>
    text.split("\n").filter((line) => /^\|\s*[^|-]/.test(line) && !/^\|\s*(Alter Fall|---)/.test(line)).length;
  const mainDocs = TABLES.map((file) => readFileSync(file, "utf8"));
  const report = [];
  for (const name of specFiles().sort()) {
    const base = name.replace(/\.test\.mjs$/, "");
    let have = null;
    try {
      have = rowCount(readFileSync(resolve(EXTRA, `${base}.md`), "utf8"));
    } catch {
      have = null;
    }
    if (have === null) {
      for (const text of mainDocs) {
        const body = section(text, name);
        if (body !== null) {
          have = rowCount(body);
          break;
        }
      }
    }
    const want = casesOf(resolve(TESTS, name)).length;
    report.push({ file: name, want, have });
  }
  for (const entry of report) {
    const status = entry.have === null ? "keine Zeilen" : entry.have >= entry.want ? "ok" : `Zeilen ${entry.have}`;
    if (status !== "ok") console.log(`${entry.file}: ${entry.want} Fälle, ${status}`);
  }
  const done = report.filter((entry) => entry.have === entry.want).length;
  console.log(`\n${done}/${report.length} Dateien vollständig.`);
  process.exit(0);
}

if (process.argv.includes("--json")) {
  console.log(JSON.stringify({ total, missing }, null, 2));
} else {
  for (const entry of missing) {
    console.log(`${entry.file}:${entry.line}  ${entry.title}`);
  }
  const mapped = total - missing.length;
  console.log(`\n${mapped}/${total} Fälle zugeordnet, ${missing.length} fehlen.`);
}
process.exit(missing.length === 0 ? 0 : 1);
