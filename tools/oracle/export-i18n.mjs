// Exports the translation dictionary of ui/i18n.js into the Rust crate:
//
//   node tools/oracle/export-i18n.mjs          write crates/companion-core/assets/i18n.json
//   node tools/oracle/export-i18n.mjs --check  compare in memory, exit 1 on divergence
//
// assets/i18n.json is a derived file: as long as ui/i18n.js exists, a rerun
// reproduces it byte for byte, so --check (wired into npm run oracle:check)
// holds it in sync. companion-core embeds the file with include_str!, so a
// missed regeneration surfaces as a failing Rust test (the golden keyCount
// case) instead of a stale catalog at runtime.
//
// The same loader as the golden oracle runs the script (pinned clock, same
// browser stubs); ui/i18n.js only declares the I18N const at load time.

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { loadUi } from "./load-ui.mjs";

const ORACLE_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(ORACLE_DIR, "..", "..");
const ASSET_PATH = join(ROOT, "crates", "companion-core", "assets", "i18n.json");
const CHECK = process.argv.includes("--check");
// Field order of every entry; the JS side reads `e[lang]` dynamically, the
// Rust side expects exactly these four fields (null = missing translation).
const LANGS = ["en", "de", "es", "ko"];

const sandbox = loadUi(["i18n.js"]);
const raw = vm.runInContext("I18N.DICT", sandbox, { filename: "oracle:export-i18n" });

// Uniform entry shape: every language field is a string or null, mirroring the
// `e[lang] != null` checks of I18N.t — a missing translation exports as null so
// the Rust fallback (lang -> en -> key) sees the same gaps. A non-string,
// non-null value cannot be represented and fails loudly instead of drifting.
const keys = Object.keys(raw).sort();
const catalog = {};
for (const key of keys) {
  const entry = raw[key];
  if (entry == null || typeof entry !== "object") {
    throw new Error(`DICT[${JSON.stringify(key)}] is not an entry object`);
  }
  const exported = {};
  for (const lang of LANGS) {
    const value = entry[lang];
    if (value != null && typeof value !== "string") {
      throw new Error(`DICT[${JSON.stringify(key)}].${lang} is neither a string nor null`);
    }
    exported[lang] = value ?? null;
  }
  catalog[key] = exported;
}
const text = JSON.stringify(catalog, null, 2) + "\n";

if (!CHECK) {
  mkdirSync(dirname(ASSET_PATH), { recursive: true });
  writeFileSync(ASSET_PATH, text);
  console.log(`wrote ${ASSET_PATH} (${keys.length} keys)`);
} else if (existsSync(ASSET_PATH) && readFileSync(ASSET_PATH, "utf8") === text) {
  console.log(`${ASSET_PATH} ok (${keys.length} keys)`);
} else {
  console.error(
    `${ASSET_PATH} diverges from ui/i18n.js; run: node tools/oracle/export-i18n.mjs`,
  );
  process.exit(1);
}
