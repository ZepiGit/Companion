import { devices } from "@playwright/test";
import config from "./playwright.config.js";

// `npm run test:standalone`: the single-file oracle opens lolcompanion_app.html
// over file://. It needs neither dist-next/ nor the preview server, which the
// main config starts for any project it runs, so this config defines the one
// standalone project itself and leaves the server out. The artifact is
// gitignored, so the main config (the app gate) does not know this project.
const executablePath = process.env.PLAYWRIGHT_EXECUTABLE || undefined;

export default {
  ...config,
  projects: [
    {
      name: "standalone",
      testMatch: /standalone\.spec\.js$/,
      use: { ...devices["Desktop Chrome"], launchOptions: executablePath ? { executablePath } : {} },
    },
  ],
  webServer: undefined,
};
