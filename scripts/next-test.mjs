// Runs the Playwright project "next" (Dioxus web build, Ticket 09).
//
// The project registration in playwright.config.js is gated on the
// PLAYWRIGHT_NEXT environment variable, not on the CLI argv: Playwright
// re-evaluates the config in every worker process, where the CLI argv is not
// visible, and a project that only exists in the master process fails with
// 'Project "next" not found in the worker process'.
import { spawnSync } from "node:child_process";

process.env.PLAYWRIGHT_NEXT = "1";
// versions.spec.js asserts that the page URL port matches VITE_PORT; the next
// project serves the Dioxus build on 5174 (NEXT_BASE_URL), so the runner must
// export the same value the specs compare against (Parallelbetrieb: VITE_PORT
// per Auftrag).
const nextPort = process.env.NEXT_BASE_URL ? new URL(process.env.NEXT_BASE_URL).port : "";
process.env.VITE_PORT = process.env.VITE_PORT || nextPort || "5174";

const result = spawnSync("npx", ["playwright", "test", "--project=next"], {
  stdio: "inherit",
  // npm scripts run under cmd.exe on Windows, where npx is npx.cmd.
  shell: process.platform === "win32",
});
process.exit(result.status ?? 1);
