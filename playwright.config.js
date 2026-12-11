import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig, devices } from "@playwright/test";
import { projectName, selectNextRuns, titleRegExp } from "./scripts/next-parity.cjs";

// Dioxus web build on its own port, so parallel workers on 5173 stay untouched.
// One port for both ends: the server below listens where Playwright waits and
// the specs navigate. NEXT_BASE_URL wins, else NEXT_PORT, else 5174. The server
// receives it as NEXT_PORT, which vite.next.config.mjs reads before VITE_PORT,
// so a VITE_PORT exported for `npm run dev` cannot move the test server off the
// URL Playwright polls.
const appBaseURL = process.env.NEXT_BASE_URL || `http://127.0.0.1:${process.env.NEXT_PORT || 5174}`;
// The preview server speaks plain http, whose default port URL drops.
const appPort = new URL(appBaseURL).port || "80";

// The "app" project family runs exactly the specs registered against the
// Dioxus build in tests/preview/next-parity.json. Each manifest entry becomes
// one "app:<file>" project that selects its file via testMatch and — for
// title lists — the fully anchored title regex (fixed project/file prefix at
// the front, the title at the back) via grep; an "all" entry without a title
// regex runs in full, an empty list selects nothing. File and titles must be
// selected together: a global union grep over all entries would truncate the
// "all" file, and dropping the filter globally would run unregistered tests.
// The runner calls (scripts/next-test.mjs) list the family projects explicitly.
// Playwright transpiles this config to CJS, where import.meta is invalid, so
// the manifest path runs through the call site (npm scripts run at the repo root).
const manifest = JSON.parse(readFileSync(resolve("tests/preview/next-parity.json"), "utf8"));

// Default: Playwright's bundled Chromium (identical to CI).
// Optional browser switch via PLAYWRIGHT_EXECUTABLE (when needed).
const executablePath = process.env.PLAYWRIGHT_EXECUTABLE || undefined;
const launchOptions = executablePath ? { executablePath } : {};

export default defineConfig({
  testDir: "./tests/preview",
  // Helium is the local run browser: as a standalone installed Chromium
  // distribution it cannot handle several parallel instances (worker crashes
  // "browser has been closed"), so run serially with 1 worker.
  fullyParallel: false,
  workers: 1,
  // Always on: the app family and the standalone oracle never run in CI, so
  // their gate is the local `npm run verify`, where a forgotten test.only would
  // run one test and pass. Focus a test with `--grep` or `<file>:<line>`.
  forbidOnly: true,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["line"], ["html", { open: "never" }]] : "line",
  use: {
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "retain-on-failure",
  },
  projects: [
    // Native smoke against the running desktop process over CDP. Only when
    // the caller set the port; it starts the process itself and needs no web server.
    ...(process.env.NATIVE_CDP_URL
      ? [
          {
            name: "native-smoke",
            testMatch: /native-smoke\.spec\.js$/,
            use: { ...devices["Desktop Chrome"] },
          },
        ]
      : []),
    ...selectNextRuns(manifest.specs).map(({ file, titles }) => ({
      name: projectName(file),
      testMatch: [new RegExp(`tests/preview/${file.replace(/\./g, "\\.")}$`)],
      grep: titles ? titleRegExp(file, titles) : undefined,
      use: {
        ...devices["Desktop Chrome"],
        launchOptions,
        baseURL: appBaseURL,
      },
    })),
    // The single-file artifact of `npm run standalone`, opened over file://.
    // It is not part of the manifest — the artifact is gitignored, so the gate
    // of the app suite must not depend on it — and runs as its own project
    // after the build step: `npm run test:standalone` selects it through
    // playwright.standalone.config.js, which starts no web server.
    {
      name: "standalone",
      testMatch: /standalone\.spec\.js$/,
      use: { ...devices["Desktop Chrome"], launchOptions },
    },
  ],
  webServer: process.env.NATIVE_CDP_URL
    ? undefined
    : {
        command: "npm run next:serve",
        url: `${appBaseURL}/`,
        env: { NEXT_PORT: appPort },
        reuseExistingServer: false,
        timeout: 60_000,
      },
});
