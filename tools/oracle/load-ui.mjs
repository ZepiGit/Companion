// Loads the browser-global scripts of ui/ into a fresh node:vm context, the
// same way ui/tests/shared.test.mjs does it: ui/*.js are plain browser scripts
// (no module, no export) that declare their globals with `const` and run
// nothing at load time. `const` globals live in the context's global lexical
// scope, so they stay visible to later runInContext calls on the same context
// but are NOT properties of the sandbox — resolve them with vm.runInContext,
// never with sandbox.LolData.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";

const ORACLE_DIR = dirname(fileURLToPath(import.meta.url));
const UI_DIR = join(ORACLE_DIR, "..", "..", "ui");

// The oracle output must be byte-reproducible, but the fixture code reads
// Date.now() for synthetic timestamps (e.g. tools/preview/fixtures.js augment
// freshness). The context therefore gets a pinned clock at the W2 anchor
// W2_STALE_OBSERVED_AT_UNIX_MS, so clock-derived fixture fields stay coherent
// with the constants they are compared against.
const ORACLE_NOW_MS = 1700000000000;
class FixedDate extends Date {
  constructor(...args) {
    super(args.length > 0 ? args : [ORACLE_NOW_MS]);
  }
  static now() {
    return ORACLE_NOW_MS;
  }
}

// Minimal browser stubs, mirroring makeLolData in ui/tests/shared.test.mjs.
// The scripts touch these only inside methods, but keeping the shape identical
// means the oracle context behaves like the test context.
function sandboxWith(store) {
  const AppStorage = {
    getItem: (k) => (Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null),
    setItem: (k, v) => {
      store[k] = String(v);
    },
    removeItem: (k) => {
      delete store[k];
    },
  };
  return {
    AppStorage,
    navigator: { language: "en_US" },
    fetch: () => Promise.reject(new Error("kein Netzwerk im Orakel")),
    setTimeout: () => 0,
    clearTimeout: () => {},
    console,
    Date: FixedDate,
  };
}

// The pinned clock, exported for the other oracle sandbox (export-fixtures.mjs
// loads tools/preview/fixtures.js, not ui/*.js, but needs the same clock).
export { FixedDate, ORACLE_NOW_MS };

// loadUi(["shared.js", ...]) -> vm context with the scripts loaded in order.
export function loadUi(scripts) {
  const sandbox = sandboxWith({});
  vm.createContext(sandbox);
  for (const name of scripts) {
    const source = readFileSync(join(UI_DIR, name), "utf8");
    vm.runInContext(source, sandbox, { filename: join("ui", name) });
  }
  return sandbox;
}
