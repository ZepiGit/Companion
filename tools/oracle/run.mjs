// Golden oracle runner: records the behaviour of the running JS into the
// golden files that the Rust tests of companion-core read.
//
//   node tools/oracle/run.mjs          write crates/companion-core/tests/golden/<module>.json
//   node tools/oracle/run.mjs --check  compare in memory, exit 1 with the
//                                      first diverging case id
//
// Determinism matters: the golden files are committed, and the "Fertig, wenn"
// gate is `run.mjs && git diff --exit-code …/tests/golden`.

import { mkdirSync, readdirSync, readFileSync, writeFileSync, existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { loadUi } from "./load-ui.mjs";

const ORACLE_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(ORACLE_DIR, "..", "..");
const GOLDEN_DIR = join(ROOT, "crates", "companion-core", "tests", "golden");
const CHECK = process.argv.includes("--check");

// Every *.mjs directly under cases/ is a case module (files starting with "_"
// are helpers and stay unloaded). Sorted for a deterministic file order.
const caseModules = readdirSync(join(ORACLE_DIR, "cases"), { withFileTypes: true })
  .filter((e) => e.isFile() && e.name.endsWith(".mjs") && !e.name.startsWith("_"))
  .map((e) => e.name)
  .sort();

// Evaluates one case in the oracle context. The dotted path is evaluated in
// the context (it may name a const-declared global); the receiver keeps the
// method's `this`, since LolData methods call siblings via this.*. A case may
// return a Promise — the prefs scenarios await their write queue so failed
// writes become visible — and the awaited resolution is what gets recorded.
// Sync cases never return a thenable, so their results are unchanged.
async function evaluateCase(sandbox, caseDef) {
  const receiver = caseDef.fn.includes(".")
    ? caseDef.fn.slice(0, caseDef.fn.lastIndexOf("."))
    : "globalThis";
  sandbox.__oracleArgs = caseDef.args;
  let raw = vm.runInContext(
    `(${caseDef.fn}).apply(${receiver}, globalThis.__oracleArgs)`,
    sandbox,
    { filename: `oracle:${caseDef.id}` },
  );
  if (raw != null && typeof raw.then === "function") raw = await raw;
  const value = caseDef.project ? caseDef.project(raw) : raw;
  if (value === undefined) {
    throw new Error(`case ${caseDef.id}: result is undefined; provide a project mapping`);
  }
  return value;
}

// Builds the golden document for one case module. Key order is part of the
// format: module, then id, fn, args, result per case; two-space indent and a
// trailing newline make the files stable for `git diff --exit-code`.
async function buildGolden(caseFile) {
  const sandbox = loadUi(caseFile.scripts);
  const cases = [];
  for (const caseDef of caseFile.cases) {
    cases.push({
      id: caseDef.id,
      fn: caseDef.fn,
      args: caseDef.args,
      result: await evaluateCase(sandbox, caseDef),
    });
  }
  const doc = { module: caseFile.module, cases };
  return { doc, text: JSON.stringify(doc, null, 2) + "\n" };
}

// Names the first case that differs, so a red --check points at the offender.
function firstDivergingId(path, moduleName, builtCases) {
  if (!existsSync(path)) return "<file missing>";
  let parsed;
  try {
    parsed = JSON.parse(readFileSync(path, "utf8"));
  } catch {
    return "<unparsable golden file>";
  }
  if (parsed.module !== moduleName) return `<module field: ${JSON.stringify(parsed.module)}>`;
  const diskCases = Array.isArray(parsed.cases) ? parsed.cases : [];
  const count = Math.max(builtCases.length, diskCases.length);
  for (let i = 0; i < count; i++) {
    const built = JSON.stringify(builtCases[i]);
    const disk = JSON.stringify(diskCases[i]);
    if (built !== disk) return builtCases[i]?.id ?? diskCases[i]?.id ?? "<none>";
  }
  // Per-case JSON is equal but the bytes are not (indent, key order, trailer).
  return "<byte-level difference>";
}

let failures = 0;
for (const name of caseModules) {
  const caseFile = (await import(join(ORACLE_DIR, "cases", name))).default;
  const path = join(GOLDEN_DIR, `${caseFile.module}.json`);
  const { doc, text } = await buildGolden(caseFile);
  if (!CHECK) {
    mkdirSync(GOLDEN_DIR, { recursive: true });
    writeFileSync(path, text);
    console.log(`wrote golden/${caseFile.module}.json (${doc.cases.length} cases)`);
  } else if (existsSync(path) && readFileSync(path, "utf8") === text) {
    console.log(`golden/${caseFile.module}.json ok (${doc.cases.length} cases)`);
  } else {
    console.error(
      `golden/${caseFile.module}.json diverges; first diverging case: ` +
        firstDivergingId(path, caseFile.module, doc.cases),
    );
    failures += 1;
  }
}
if (failures > 0) {
  console.error(`oracle:check failed for ${failures}/${caseModules.length} golden file(s).`);
  process.exit(1);
}
