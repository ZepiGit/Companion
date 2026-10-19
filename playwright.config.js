import { defineConfig, devices } from "@playwright/test";

const port = Number(process.env.VITE_PORT || process.env.PORT || 5173);
const baseURL = process.env.PLAYWRIGHT_BASE_URL || `http://127.0.0.1:${port}`;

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
      use: {
        ...devices["Desktop Chrome"],
        launchOptions: executablePath ? { executablePath } : {},
      },
    },
  ],
  webServer: {
    command: "npm run dev",
    env: { ...process.env, VITE_PORT: String(port), LOLCOMPANION_E2E: "1" },
    url: `${baseURL}/dev-preview.html`,
    // Ein bestehender Dev-Server könnte HMR aktiviert haben und Tests neu laden.
    // Deshalb lokal wie in CI nur den eigenen, nicht beobachtenden Server nutzen.
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
