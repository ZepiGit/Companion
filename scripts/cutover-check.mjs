// Ticket 63's `## Orakel` in runnable form: the cutover is done when the Tauri
// shell is gone, the app carries its own assets, and the case mapping is
// complete. Runs read-only against the working tree.
//
// Usage: node scripts/cutover-check.mjs
// Exit 0 when the cutover holds, 1 otherwise (each miss is named).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

const ROOT = resolve(import.meta.dirname, "..");
const misses = [];

// 1. No Tauri shell, and nothing in a manifest still names it.
if (existsSync(resolve(ROOT, "src-tauri"))) misses.push("src-tauri/ ist noch da");
const manifests = ["Cargo.toml", ...readdirSync(resolve(ROOT, "crates")).map((name) => `crates/${name}/Cargo.toml`)];
for (const manifest of manifests) {
  const path = resolve(ROOT, manifest);
  if (!existsSync(path)) continue;
  if (/^\s*.*\btauri\b/m.test(readFileSync(path, "utf8"))) {
    misses.push(`${manifest} nennt tauri`);
  }
}

// 2. The app carries the styles and the pictures it serves.
const assets = resolve(ROOT, "crates/companion-app/assets");
for (const required of ["tokens.css", "style.css", "themes.css", "brand-mark.svg"]) {
  if (!existsSync(resolve(assets, required))) misses.push(`assets/${required} fehlt`);
}

// 3. The product binary has the shipping name.
const appManifest = readFileSync(resolve(ROOT, "crates/companion-app/Cargo.toml"), "utf8");
const binName = /\[\[bin\]\][\s\S]*?name\s*=\s*"([^"]+)"/.exec(appManifest)?.[1] ?? null;
if (binName !== "lol-companion") misses.push(`Binärname ist ${binName ?? "(keiner)"}, nicht lol-companion`);

// 4. The old UI is gone, the goldens are not.
for (const gone of ["ui/tests", "tools/oracle"]) {
  if (existsSync(resolve(ROOT, gone))) misses.push(`${gone}/ ist noch da`);
}
if (!existsSync(resolve(ROOT, "crates/companion-core/tests/golden/pet.json"))) {
  misses.push("crates/companion-core/tests/golden/ ist unvollständig");
}

if (misses.length === 0) {
  console.log("Cutover steht: kein Tauri, Assets beim App-Crate, Binärname lol-companion, alte UI weg, Goldens da.");
  process.exit(0);
}
for (const miss of misses) console.log(`- ${miss}`);
process.exit(1);
