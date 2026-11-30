// Ticket 64, step 3: the desktop build carries no preview or mock file, and
// the shell's navigation rules stay the ones ticket 62 shipped. CLAUDE.md,
// Verifikationsregel 4: the mock client exists for preview and tests only.
//
// The checks are static (sources and include paths); the behaviour behind the
// navigation rule is asserted by the Rust tests of the desktop shell
// (`crates/companion-app/src/desktop`), and the wire contract of the two mocks
// by runtime-contract.spec.js.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";

const repo = resolve(import.meta.dirname, "../..");
const read = (path) => readFileSync(resolve(repo, path), "utf8");

function walk(dir) {
  const out = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walk(path));
    else out.push(path);
  }
  return out;
}

test("the web mock is compiled for wasm and the native build gets the stub", () => {
  const source = read("crates/companion-app/src/backend_web.rs");
  assert.match(source, /#\[cfg\(not\(target_arch = "wasm32"\)\)\]\s*pub use imp_native::StubBackend;/);
  assert.match(source, /#\[cfg\(target_arch = "wasm32"\)\]\s*pub use imp_wasm::WebMockBackend;/);
  const main = read("crates/companion-app/src/main.rs");
  // The native entry boots the desktop host and never reaches the mock bridge
  // (boot also hands the WebView data directory to window_config).
  assert.match(main, /let \(backend, webview_data\) = companion_app::desktop::host::boot\(\)/);
  assert.doesNotMatch(main, /WebMockBackend|__TAURI__/);
});

test("no desktop source file mentions the preview or the mocks", () => {
  const forbidden = /__TAURI__|mock-bootstrap|tools\/preview|tools\/standalone|dev-preview/;
  const offenders = walk(resolve(repo, "crates/companion-app/src/desktop"))
    .filter((path) => forbidden.test(readFileSync(path, "utf8")))
    .map((path) => relative(repo, path));
  assert.deepEqual(offenders, []);
});

test("no compiled file embeds a preview or mock file", () => {
  // `include_str!`/`include_bytes!` bake a file into the binary. Fixtures and
  // assets of the other crates are legitimate; the preview tooling under
  // tools/ is not — that is where a mock would sneak into the product.
  const tools = resolve(repo, "tools") + "/";
  const offenders = [];
  for (const path of walk(resolve(repo, "crates")).filter((file) => file.endsWith(".rs"))) {
    const source = readFileSync(path, "utf8");
    for (const match of source.matchAll(/include_(?:str|bytes)!\(\s*"([^"]+)"\s*\)/g)) {
      const included = resolve(dirname(path), match[1]);
      if (included.startsWith(tools) || /(?:^|\/)tools\/(?:preview|standalone)\//.test(match[1])) {
        offenders.push(`${relative(repo, path)}: ${match[1]}`);
      }
    }
  }
  assert.deepEqual(offenders, []);
});

test("the desktop shell keeps its one navigation origin", () => {
  const source = read("crates/companion-app/src/desktop/navigation.rs");
  assert.match(source, /pub const APP_ORIGIN: &str = "dioxus:\/\/";/);
  const hosts = source.match(/const SHELL_HOSTS: \[&str; 3\] = \[([^\]]*)\];/);
  assert.ok(hosts, "SHELL_HOSTS is declared");
  const names = [...hosts[1].matchAll(/"([^"]*)"/g)].map((match) => match[1]);
  assert.deepEqual(names, ["", "index.html", "assets"]);
});
