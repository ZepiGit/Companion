import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig, devices } from "@playwright/test";
import { selectNextRuns, titleRegExp } from "./scripts/next-parity.cjs";

// Dioxus web build (Ticket 09): eigener Port, damit parallele Worker auf 5173
// unberührt bleiben.
// One port for both ends: the server below listens where Playwright waits and
// the specs navigate. NEXT_BASE_URL wins, else NEXT_PORT, else 5174. The server
// receives it as NEXT_PORT, which vite.next.config.mjs reads before VITE_PORT,
// so a VITE_PORT exported for `npm run dev` cannot move the test server off the
// URL Playwright polls.
const appBaseURL = process.env.NEXT_BASE_URL || `http://127.0.0.1:${process.env.NEXT_PORT || 5174}`;
// The preview server speaks plain http, whose default port URL drops.
const appPort = new URL(appBaseURL).port || "80";

// Die Projekt-Familie "app" führt genau die Specs aus, die in
// tests/preview/next-parity.json gegen den Dioxus-Build registriert sind. Je
// Manifest-Eintrag entsteht ein Projekt "app:<datei>", das seine Datei als
// testMatch und — bei Titellisten — die voll exakt verankerte Titel-Regex
// (vorn am fixen Projekt-/Dateipräfix, hinten am Titel) als grep selektiert;
// ein "all"-Eintrag ohne Titel-Regex läuft vollständig, eine leere Liste
// selektiert nichts. Datei und Titel müssen gemeinsam selektiert werden: ein
// globaler Union-Grep über alle Einträge würde die "all"-Datei abschneiden, ein
// global weggelassener Filter liefe unregistrierte Tests mit.
// Die Runner-Aufrufe (scripts/next-test.mjs) listen die Projekte der Familie
// explizit auf.
// Playwright transpiles this config to CJS, where import.meta is invalid —
// der Manifestpfad läuft daher über den Aufrufort (npm-Skripte laufen an der
// Repo-Wurzel).
const manifest = JSON.parse(readFileSync(resolve("tests/preview/next-parity.json"), "utf8"));

// Default: Playwrights gebündeltes Chromium (identisch mit CI).
// Optionaler Browser-Wechsel über PLAYWRIGHT_EXECUTABLE (falls benötigt).
const executablePath = process.env.PLAYWRIGHT_EXECUTABLE || undefined;
const launchOptions = executablePath ? { executablePath } : {};

export default defineConfig({
  testDir: "./tests/preview",
  // Helium ist lokal der Lauf-Browser: als eigenständige, installierte
  // Chromium-Distribution verkraftet es keine mehreren parallelen Instanzen
  // (Worker-Crashs "browser has been closed"). Daher seriell + 1 Worker.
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
    // Ticket 62: der native Smoke gegen den laufenden Desktop-Prozess über
    // CDP. Nur wenn der Aufrufer den Port gesetzt hat; er startet den Prozess
    // selbst und braucht keinen Webserver.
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
      name: `app:${file}`,
      testMatch: [new RegExp(`tests/preview/${file.replace(/\./g, "\\.")}$`)],
      grep: titles ? titleRegExp(file, titles) : undefined,
      use: {
        ...devices["Desktop Chrome"],
        launchOptions,
        baseURL: appBaseURL,
      },
    })),
    // Ticket 64: the single-file artifact of `npm run standalone`, opened over
    // file://. It is not part of the manifest — the artifact is gitignored, so
    // the gate of the app suite must not depend on it — and runs as its own
    // project after the build step: `npm run test:standalone` selects it
    // through playwright.standalone.config.js, which starts no web server.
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
