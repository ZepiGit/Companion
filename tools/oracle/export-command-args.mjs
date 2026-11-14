// Exports which argument names the preview mock reads per command:
//
//   node tools/oracle/export-command-args.mjs          write crates/companion-backend/tests/fixtures/mock-command-args.json
//   node tools/oracle/export-command-args.mjs --check  compare in memory, exit 1 on divergence
//
// The mock in tools/preview/mock-bootstrap.js stands in for the Tauri backend
// in the browser, so every `args.<name>` it reads is a name the real commands
// must accept (camelCase, as Tauri renames Rust parameters). The Rust contract
// test (crates/companion-backend/tests/contract.rs) checks those names against
// the argument structs of the in-process backend.
//
// The mock is a browser script that cannot be imported, and `invoke` is a
// closure inside it, so the export reads its source: one handler per run of
// `case "<command>":` labels. Labels without a body fall through to the next
// body (`case "a": case "b": return null;`), so a handler lists every command
// it serves; names read by such a shared handler belong to the handler, not
// to a single command.
//
// A derived file, like the other oracle exports: as long as the mock exists, a
// rerun reproduces it byte for byte, and `npm run oracle:check` holds it in
// sync.

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const ORACLE_DIR = dirname(fileURLToPath(import.meta.url));
const ROOT = join(ORACLE_DIR, "..", "..");
const MOCK_PATH = join(ROOT, "tools", "preview", "mock-bootstrap.js");
const ASSET_PATH = join(
  ROOT,
  "crates",
  "companion-backend",
  "tests",
  "fixtures",
  "mock-command-args.json",
);
const CHECK = process.argv.includes("--check");

const source = readFileSync(MOCK_PATH, "utf8");
const invokeAt = source.indexOf("async function invoke(command, args)");
const switchAt = invokeAt < 0 ? -1 : source.indexOf("switch (command) {", invokeAt);
if (switchAt < 0) {
  throw new Error("mock-bootstrap.js: `invoke` with `switch (command)` not found");
}

const LABEL = /^\s*case "([a-z0-9_]+)":(.*)$/;
const DEFAULT_LABEL = /^\s*default:/;
const ARG_READ = /\bargs\??\.([A-Za-z_]\w*)/g;

const handlers = [];
let current = null;
for (const line of source.slice(switchAt).split("\n").slice(1)) {
  if (DEFAULT_LABEL.test(line)) break;
  const label = LABEL.exec(line);
  if (label) {
    // A label directly after another label shares its body.
    if (current && current.body.trim() === "") {
      current.commands.push(label[1]);
    } else {
      current = { commands: [label[1]], body: "" };
      handlers.push(current);
    }
    current.body += `${label[2]}\n`;
    continue;
  }
  if (!current) continue;
  // Whole-line comments may mention `args.` in prose; trailing `//` is left
  // alone because string literals (URLs) contain it.
  if (line.trim().startsWith("//")) continue;
  current.body += `${line}\n`;
}
if (handlers.length === 0) {
  throw new Error("mock-bootstrap.js: no command handlers found");
}

const exported = handlers.map(({ commands, body }) => ({
  commands,
  args: [...new Set([...body.matchAll(ARG_READ)].map((match) => match[1]))].sort(),
}));
const text =
  JSON.stringify({ source: "tools/preview/mock-bootstrap.js", handlers: exported }, null, 2) + "\n";
const commandCount = exported.reduce((sum, handler) => sum + handler.commands.length, 0);

if (!CHECK) {
  mkdirSync(dirname(ASSET_PATH), { recursive: true });
  writeFileSync(ASSET_PATH, text);
  console.log(`wrote ${ASSET_PATH} (${commandCount} commands in ${exported.length} handlers)`);
} else if (existsSync(ASSET_PATH) && readFileSync(ASSET_PATH, "utf8") === text) {
  console.log(`${ASSET_PATH} ok (${commandCount} commands in ${exported.length} handlers)`);
} else {
  console.error(
    `${ASSET_PATH} diverges from tools/preview/mock-bootstrap.js; run: node tools/oracle/export-command-args.mjs`,
  );
  process.exit(1);
}
