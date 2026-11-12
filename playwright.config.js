import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig, devices } from "@playwright/test";

const port = Number(process.env.VITE_PORT || process.env.PORT || 5173);
const baseURL = process.env.PLAYWRIGHT_BASE_URL || `http://127.0.0.1:${port}`;
// Dioxus web preview (Ticket 09): eigener Port, damit der Vite-Server und
// parallele Worker auf 5173 unberührt bleiben.
const nextBaseURL = process.env.NEXT_BASE_URL || "http://127.0.0.1:5174";
// Das Projekt "next" ist opt-in (npm run test:next, setzt PLAYWRIGHT_NEXT=1):
// es bedient den statischen dx-Build statt des Vite-Dev-Servers, damit ein
// normaler `playwright test` unverändert läuft. Die Env-Variable (nicht das
// CLI-Argv) entscheidet, weil Playwright die Config in jedem Worker neu
// auswertet und dort das Argv nicht sichtbar ist.
const runsNextProject = process.env.PLAYWRIGHT_NEXT === "1";

// Ticket 46: das Projekt "next" führt genau die Specs aus, die in
// tests/preview/next-parity.json gegen die Dioxus-UI registriert sind — die
// Datei listet Originale der Live Suite, der Titel-Filter läuft über
// exakt escapede Titel-Regexes (grep verodert die Muster). Ein "all"-Eintrag
// würde vom Union-Grep gefiltert werden; solange die Manifesteinträge gemischt
// sind, fällt der Titel-Filter deshalb komplett weg (über-, nie unter-selektiert).
// Playwright transpiles this config to CJS, where import.meta is invalid —
// der Manifestpfad läuft daher über den Aufrufort (npm-Skripte laufen an der
// Repo-Wurzel).
const nextManifest = runsNextProject
  ? JSON.parse(readFileSync(resolve("tests/preview/next-parity.json"), "utf8"))
  : { specs: {} };
const nextSpecFiles = Object.keys(nextManifest.specs ?? {});
const escapeRegExp = (title) => title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const nextTitles = nextSpecFiles.flatMap((file) =>
  Array.isArray(nextManifest.specs[file]) ? nextManifest.specs[file] : []
);
// Der grep-Titel ist "<Dateipfad> <Describe> <Testtitel>" — die Muster
// matchen deshalb unanchored als exakt escapte Teilzeichenkette.
const nextHasAllEntry = Object.values(nextManifest.specs).some((v) => !Array.isArray(v));
const nextTitleFilter =
  nextTitles.length > 0 && !nextHasAllEntry
    ? nextTitles.map((title) => new RegExp(escapeRegExp(title)))
    : undefined;
const nextTestMatch = nextSpecFiles.map(
  (file) => new RegExp(`tests/preview/${file.replace(/\./g, "\\.")}$`)
);

// Default: Playwrights gebündeltes Chromium (identisch mit CI).
// Optionaler Browser-Wechsel über PLAYWRIGHT_EXECUTABLE (falls benötigt).
const executablePath = process.env.PLAYWRIGHT_EXECUTABLE || undefined;

export default defineConfig({
  testDir: "./tests/preview",
  // Helium ist lokal der Lauf-Browser: als eigenständige, installierte
  // Chromium-Distribution verkraftet es keine mehreren parallelen Instanzen
  // (Worker-Crashs "browser has been closed"). Daher seriell + 1 Worker.
  fullyParallel: false,
  workers: 1,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["line"], ["html", { open: "never" }]] : "line",
  use: {
    baseURL,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "retain-on-failure",
  },
  projects: [
    {
      name: "chromium",
      // tests/preview/next/ gehört ausschließlich zum Projekt "next"
      // (statischer Dioxus-Build); das Verzeichnis ist neu, das Verhalten der
      // bestehenden Specs ändert sich nicht.
      testIgnore: /tests\/preview\/next\//,
      use: {
        ...devices["Desktop Chrome"],
        launchOptions: executablePath ? { executablePath } : {},
      },
    },
    ...(runsNextProject
      ? [
    {
      name: "next",
      // Ticket 46: die Dateien und Titel kommen aus next-parity.json (oben).
      // hello.spec.js aus Ticket 09 ist damit abgelöst; die Titlebar-Assertions
      // liegen im SSR-Orakel von companion-app (tests/ssr.rs).
      testMatch: nextTestMatch,
      grep: nextTitleFilter,
      use: {
        ...devices["Desktop Chrome"],
        launchOptions: executablePath ? { executablePath } : {},
        baseURL: nextBaseURL,
      },
    },
        ]
      : []),
  ],
  webServer: runsNextProject
    ? {
        command: "npm run next:serve",
        url: `${nextBaseURL}/`,
        reuseExistingServer: false,
        timeout: 60_000,
      }
    : {
        command: "npm run dev",
        env: { ...process.env, VITE_PORT: String(port), LOLCOMPANION_E2E: "1" },
        url: `${baseURL}/dev-preview.html`,
        // Ein bestehender Dev-Server könnte HMR aktiviert haben und Tests neu laden.
        // Deshalb lokal wie in CI nur den eigenen, nicht beobachtenden Server nutzen.
        reuseExistingServer: false,
        timeout: 120_000,
      },
});
