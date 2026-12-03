# 53 — Exported `VITE_PORT` or `NEXT_PORT` puts the test server and Playwright on different ports
Status: resolved
Severity: low
Kind: bug
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: scripts/next-test.mjs:17-18; vite.next.config.mjs:12; playwright.config.js:8
- What: Each file derives the port differently:
  - vite: `NEXT_PORT || VITE_PORT || 5174`
  - Playwright `baseURL` and the `webServer.url` it waits on: `NEXT_BASE_URL || 5174`
  - next-test: keeps an existing `VITE_PORT` ahead of the `NEXT_BASE_URL` port.
- Trigger: `VITE_PORT=6255` exported for `npm run dev` (docs/DEVELOPMENT.md:110 documents it as the server port), or `NEXT_PORT` set alone (documented at :109 as "the port the server listens on"), then `npm run test:next`. vite listens on 6255 while Playwright polls 5174, and the run dies after the 60 s webServer timeout. With `NEXT_BASE_URL` and a different exported `VITE_PORT`, `versions.spec.js` fails its port assertion.
- Fix sketch: Derive one port in `playwright.config.js` (`NEXT_BASE_URL` port, else `NEXT_PORT`, else 5174). Pass it to the webServer `env` as `NEXT_PORT` and `VITE_PORT`, and let next-test.mjs prefer the `NEXT_BASE_URL` port.

## Comments

- 2026-12-03 — fixed: One port derived in playwright.config.js and passed to the server.
