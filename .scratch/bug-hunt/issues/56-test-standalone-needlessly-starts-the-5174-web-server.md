# 56 — `test:standalone` needlessly starts the 5174 web server
Status: resolved
Severity: low
Kind: resource
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: playwright.config.js:96-103; package.json `test:standalone`
- What: The `standalone` project opens `file://`, but the global `webServer` (`npm run next:serve`, `reuseExistingServer: false`, `strictPort`) is started for every project unless `NATIVE_CDP_URL` is set.
- Trigger: Run `npm run test:standalone` while another worker holds 5174, or without `dist-next/`. A 404 on index is not "ready", so it waits the full 60 s and fails, even though the standalone file is fine.
- Fix sketch: Skip `webServer` when only the standalone project is selected (an env flag set by the npm script), or run it under a separate config.

## Comments

- 2026-12-03 — fixed: playwright.standalone.config.js without web server.
