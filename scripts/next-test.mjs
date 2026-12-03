// Runs the Playwright project family "app" (Dioxus web build).
//
// One explicit --project flag per manifest entry: the entry decides its file
// and — for title lists — the title filter, so a mixed manifest ("all" next to
// title lists) selects exactly the registered tests in a single browser
// session.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { spawnSync } from "node:child_process";

import { selectNextRuns } from "./next-parity.cjs";

const manifest = JSON.parse(readFileSync(resolve("tests/preview/next-parity.json"), "utf8"));
const runs = selectNextRuns(manifest.specs);
if (runs.length === 0) {
  console.error("next-parity.json registers no spec files");
  process.exit(1);
}

const result = spawnSync(
  "npx",
  ["playwright", "test", ...runs.map(({ file }) => `--project=app:${file}`)],
  {
    stdio: "inherit",
    // npm scripts run under cmd.exe on Windows, where npx is npx.cmd.
    shell: process.platform === "win32",
  }
);
process.exit(result.status ?? 1);
