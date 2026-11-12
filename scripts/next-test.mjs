// Runs the Playwright project family "next" (Dioxus web build).
//
// The project registration in playwright.config.js is gated on the
// PLAYWRIGHT_NEXT environment variable, not on the CLI argv: Playwright
// re-evaluates the config in every worker process, where the CLI argv is not
// visible, and a project that only exists in the master process fails with
// 'Project "next" not found in the worker process'.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { spawnSync } from "node:child_process";

import { selectNextRuns } from "./next-parity.cjs";

process.env.PLAYWRIGHT_NEXT = "1";
// versions.spec.js asserts that the page URL port matches VITE_PORT; the next
// project serves the Dioxus build on 5174 (NEXT_BASE_URL), so the runner must
// export the same value the specs compare against (Parallelbetrieb: VITE_PORT
// per Auftrag).
const nextPort = process.env.NEXT_BASE_URL ? new URL(process.env.NEXT_BASE_URL).port : "";
process.env.VITE_PORT = process.env.VITE_PORT || nextPort || "5174";

// One explicit --project flag per manifest entry: the entry decides its file
// and — for title lists — the title filter, so a mixed manifest ("all" next to
// title lists) selects exactly the registered tests in a single browser
// session.
const manifest = JSON.parse(readFileSync(resolve("tests/preview/next-parity.json"), "utf8"));
const runs = selectNextRuns(manifest.specs);
if (runs.length === 0) {
  console.error("next-parity.json registers no spec files");
  process.exit(1);
}

const result = spawnSync(
  "npx",
  ["playwright", "test", ...runs.map(({ file }) => `--project=next:${file}`)],
  {
    stdio: "inherit",
    // npm scripts run under cmd.exe on Windows, where npx is npx.cmd.
    shell: process.platform === "win32",
  }
);
process.exit(result.status ?? 1);
