import config from "./playwright.config.js";

// `npm run test:standalone`: the single-file oracle opens lolcompanion_app.html
// over file://. It needs neither dist-next/ nor the preview server, which the
// main config starts for any project it runs, so this config keeps only the
// standalone project and leaves the server out.
export default {
  ...config,
  projects: config.projects.filter(({ name }) => name === "standalone"),
  webServer: undefined,
};
