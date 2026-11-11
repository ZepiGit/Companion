// Exports the preview fixtures for the Rust tests of companion-core:
// every scenario of tools/preview/fixtures.js becomes
// crates/companion-core/tests/fixtures/scenarios/<name>.json, and the item DB
// fixture ui/tests/fixtures/items-16.18.1.json is copied byte-exact (the Rust
// side consumes the same snapshot, not a re-serialization).
//
//   node tools/oracle/export-fixtures.mjs          write
//   node tools/oracle/export-fixtures.mjs --check  compare, exit 1 on drift

import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { FixedDate } from "./load-ui.mjs";

const ORACLE_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(ORACLE_DIR, "..", "..");
const FIXTURES_DIR = join(ROOT, "crates", "companion-core", "tests", "fixtures");
const SCENARIOS_DIR = join(FIXTURES_DIR, "scenarios");
const ITEMS_SOURCE = join(ROOT, "ui", "tests", "fixtures", "items-16.18.1.json");
const ITEMS_TARGET = join(FIXTURES_DIR, "items-16.18.1.json");
const CHECK = process.argv.includes("--check");

// fixtures.js is a browser IIFE that only assigns window.__LOLCOMPANION_PREVIEW_FIXTURES__.
// It stamps Date.now() into some fixture fields; the pinned clock keeps the
// exported snapshots byte-stable across runs (see load-ui.mjs).
const sandbox = { window: {}, console, Date: FixedDate };
vm.createContext(sandbox);
vm.runInContext(readFileSync(join(ROOT, "tools", "preview", "fixtures.js"), "utf8"), sandbox, {
  filename: "tools/preview/fixtures.js",
});
const scenarios = sandbox.window.__LOLCOMPANION_PREVIEW_FIXTURES__.scenarios;
if (!scenarios) {
  console.error("export-fixtures: no scenarios found in tools/preview/fixtures.js");
  process.exit(1);
}

const failures = [];
for (const [name, entries] of Object.entries(scenarios)) {
  if (!/^[A-Za-z0-9._-]+$/.test(name)) {
    failures.push(`${name}: scenario name is not filename-safe`);
    continue;
  }
  const path = join(SCENARIOS_DIR, `${name}.json`);
  const text = JSON.stringify(entries, null, 2) + "\n";
  if (!CHECK) {
    mkdirSync(SCENARIOS_DIR, { recursive: true });
    writeFileSync(path, text);
  } else if (!existsSync(path) || readFileSync(path, "utf8") !== text) {
    failures.push(`scenarios/${name}.json diverges`);
  }
}

if (!CHECK) {
  mkdirSync(FIXTURES_DIR, { recursive: true });
  copyFileSync(ITEMS_SOURCE, ITEMS_TARGET);
} else if (
  !existsSync(ITEMS_TARGET) ||
  Buffer.compare(readFileSync(ITEMS_SOURCE), readFileSync(ITEMS_TARGET)) !== 0
) {
  failures.push("items-16.18.1.json diverges from ui/tests/fixtures/");
}

if (CHECK) {
  if (failures.length > 0) {
    console.error(`export-fixtures --check failed:\n  ${failures.join("\n  ")}`);
    process.exit(1);
  }
  console.log(`export-fixtures ok (${Object.keys(scenarios).length} scenarios + item fixture)`);
} else {
  console.log(`wrote ${Object.keys(scenarios).length} scenario fixtures + items-16.18.1.json`);
}
