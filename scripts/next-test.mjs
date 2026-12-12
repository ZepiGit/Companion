// Runs the Playwright project family "app" (Dioxus web build).
//
// One explicit --project flag per manifest entry, so exactly the registered
// spec files run in a single Playwright invocation.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { spawnSync } from "node:child_process";

import { projectName, selectNextRuns } from "./next-parity.cjs";

const manifest = JSON.parse(readFileSync(resolve("tests/preview/next-parity.json"), "utf8"));
const files = selectNextRuns(manifest.specs);
if (files.length === 0) {
  console.error("next-parity.json registers no spec files");
  process.exit(1);
}

const result = spawnSync(
  "npx",
  ["playwright", "test", ...files.map((file) => `--project=${projectName(file)}`)],
  {
    stdio: "inherit",
    // npm scripts run under cmd.exe on Windows, where npx is npx.cmd.
    shell: process.platform === "win32",
  }
);
process.exit(result.status ?? 1);
