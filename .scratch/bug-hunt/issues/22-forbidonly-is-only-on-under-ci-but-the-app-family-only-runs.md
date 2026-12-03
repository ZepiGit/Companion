# 22 — `forbidOnly` is only on under `CI`, but the app family only runs locally
Status: resolved
Severity: medium
Kind: bug (a gate that passes without checking)
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: playwright.config.js:38; CLAUDE.md:62, 100
- What: `forbidOnly: Boolean(process.env.CI)`. CLAUDE.md says the `app` family and `standalone` never run in CI. They run only through `npm run verify` / `gates.sh next`, which run locally where `CI` is unset.
- Trigger: A `test.only(` left in any registered spec. The mandatory pre-commit gate `npm run verify` runs only that one test and exits 0. The gate has no other `.only` check (`node --check` does not catch it).
- Fix sketch: Set `forbidOnly: true` (or `!process.env.PW_ALLOW_ONLY`).

## Comments

- 2026-12-03 — fixed: forbidOnly: true everywhere; the drift check lists with --forbid-only.
