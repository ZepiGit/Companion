#!/usr/bin/env node
// `npm run dev`: builds the Dioxus web shell, rebuilds it whenever a Rust source
// changes, and serves dist-next/ with the preview mock, so `/?preview=<name>`
// and /dev-preview.html behave like the pre-cutover dev server.
//
// vite.next.config.mjs is the server: it injects tools/preview/{fixtures,
// mock-bootstrap}.js before the app and answers the fixture and asset paths.
// A WASM app has no hot reload, so a rebuild is followed by a page reload; the
// watcher only replaces the files vite serves.

import { spawn } from "node:child_process";
import { statSync, watch } from "node:fs";
import { resolve } from "node:path";

const repo = resolve(import.meta.dirname, "..");
// 5173 is the documented dev port; the app suite runs its own server on 5174.
const port = process.env.NEXT_PORT || process.env.VITE_PORT || "5173";
const host = process.env.VITE_HOST || "127.0.0.1";

// The crates the web build compiles: a change in any of them restages it.
const WATCHED = [
  "crates/companion-app/src",
  "crates/companion-app/assets",
  "crates/companion-app/index.html",
  "crates/companion-app/Dioxus.toml",
  "crates/companion-core/src",
  // i18n.json is embedded with include_str! (i18n.rs), so a catalog change
  // must restage the web build like a source change.
  "crates/companion-core/assets",
  "crates/companion-ipc/src",
];

function build(reason) {
  console.log(`dev: ${reason} — rebuilding the web build (dist-next/) …`);
  const child = spawn(process.execPath, [resolve(repo, "scripts/next-build.mjs")], {
    cwd: repo,
    stdio: "inherit",
  });
  return new Promise((done) => child.on("exit", (code) => {
    console.log(code === 0
      ? "dev: build done — reload the page."
      : `dev: build failed (exit ${code}); the previous build stays served.`);
    done(code === 0);
  }));
}

// One build at a time: a burst of writes becomes one rebuild, and changes that
// land during a build queue exactly one more.
let building = false;
let pendingReason = null;

async function rebuild(reason) {
  if (building) {
    pendingReason = reason;
    return;
  }
  building = true;
  await build(reason);
  building = false;
  if (pendingReason) {
    const next = pendingReason;
    pendingReason = null;
    await rebuild(next);
  }
}

function debounced(reason) {
  let timer = null;
  return () => {
    clearTimeout(timer);
    timer = setTimeout(() => void rebuild(reason), 300);
  };
}

function startServer() {
  // The CLI file directly: vite's package exports do not list ./bin/vite.js,
  // and `npm run next:serve` would cost a second process to signal later.
  const vite = resolve(repo, "node_modules/vite/bin/vite.js");
  const server = spawn(process.execPath, [vite, "--config", "vite.next.config.mjs"], {
    cwd: repo,
    stdio: "inherit",
    env: { ...process.env, NEXT_PORT: port, VITE_PORT: port },
  });
  server.on("exit", (code) => process.exit(code ?? 0));
  return server;
}

const ok = await build("first build");
if (!ok) {
  console.error("dev: the first web build failed; no server started.");
  process.exit(1);
}

for (const path of WATCHED) {
  try {
    const target = resolve(repo, path);
    // Only directories watch recursively; a single file watches itself.
    const recursive = statSync(target).isDirectory();
    watch(target, { recursive }, debounced(path));
  } catch (error) {
    console.warn(`dev: not watching ${path} (${error.message})`);
  }
}

const server = startServer();
console.log(`dev: mock and preview scenarios on http://${host}:${port}/`);
console.log(`dev: scenario panel on http://${host}:${port}/dev-preview.html`);
console.log("dev: watching the Rust sources — Ctrl+C stops server and watcher.");

const stop = () => {
  server.kill();
  process.exit(0);
};
process.on("SIGINT", stop);
process.on("SIGTERM", stop);
