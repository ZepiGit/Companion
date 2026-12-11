# Ticket E-js

## Owned paths
- `tests/preview/**` (not the `*-snapshots` folders), `tools/**`, `scripts/**`, `playwright.config.js`, `playwright.standalone.config.js`, `vite.next.config.mjs`, `.design-sync/*.mjs`

## Context
LoL Companion (Rust app with a Playwright preview suite). A swarm verified audit candidates; what is left for the JavaScript side
is in `.scratch/cleanup-audit/r2/cross/js.md`: verified findings that need edits in several files (CROSS). The exact change per
row is in `.scratch/cleanup-audit/r2/reports/<ticket>.md` under `## Cross`. Read the list and those sections.

## What you may run
- `npm test` (node contract tests, seconds), `node --check <file>`, `node scripts/mapping-check.mjs`, `bash -n scripts/gates.sh`.
Nothing else: no Playwright, no builds, no git command that writes. Do not spawn other agents.

## Rules
1. Edit only owned paths. Re-verify every row against the current code first.
2. CROSS rows: merge helpers that are identical into `tests/preview/live-suite.fixture.js` (or the existing shared file the row
   names) and point the specs at them; remove dead code. No spec may be deleted, skipped or weakened; a test keeps its title,
   its inputs and every assertion. You cannot run Playwright: change a spec only when the edit is mechanical (same calls, same
   order, same waits). If a merge would change timing or selectors → SKIP.
3. The BUG rows of the list are NOT implemented here (they need a browser run) → SKIP.
4. `tests/preview/next-parity.json` and `interaction-manifest.js` are contracts: touch them only when a row says so exactly.
5. Explicit extra item: `scripts/mapping-check.mjs` validates references of the form `crates/…rs::test_name` but not the form
   `crates/…rs:LINE::test_name` / `:LINE test_name` (see report A-docs-02, Cross). Extend the check so that a reference with a line
   anchor is also resolved by test name (the line number itself is not checked). Run it: it must still report 0 problems; if it
   now reports real dead names in `docs/`, list them in your report (docs are not yours).
6. Comments English, no ticket ids. When in doubt, SKIP.

## Output
- `.scratch/cleanup-audit/r2/verdicts/E-js.tsv`: `<ticket>#<number>\t<DONE|ALREADY|SKIP>\t<note>` per row.
- `.scratch/cleanup-audit/r2/reports/E-js.md`: `## Done`, `## Skipped`, `## Final checks` (commands + exit codes).
