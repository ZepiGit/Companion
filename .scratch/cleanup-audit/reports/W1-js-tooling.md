# W1-js-tooling — Report

## Done

- **C-07** [EXPLICIT]: `tests/preview/preview.spec.js` — deleted the four dead Augment-badge helpers `augmentRound2`, `augmentClamp`, `augmentMetrics`, `augmentExpected` (incl. the stale comment naming the deleted `ui/tests/augment-badge-layout.test.mjs`), 46 lines removed. Proof: repo-wide grep found `augmentExpected` only at its definition in this file (live tree; stale copies exist only in separate `.claude/worktrees/*` checkouts, untouched). No test function changed by this item.
- **C-30** [EXPLICIT]: deleted exactly the 23 `omitted` tests (see "Deleted tests") from `tests/preview/preview.spec.js` (−320 lines incl. C-07), `tests/preview/interaction-contract.spec.js` (217→147), `tests/preview/profile-repair.spec.js` (233→66 before the helper merge below), `tests/preview/overlay-control.spec.js` (101→33); removed the whole `omitted` object from `tests/preview/next-parity.json` (197→95). Helpers only the deleted tests used, also removed: `MAIN_TABS` const + comment (preview.spec.js), `viewports` const (profile-repair.spec.js, only the deleted loop used it). No spec file ended empty: remaining titles match the manifest lists exactly (preview.spec.js 19, interaction-contract.spec.js 3, profile-repair.spec.js 6, overlay-control.spec.js 3). `scripts/next-parity.cjs` and `playwright.config.js` never read `omitted`; `next-parity.spec.js` already tolerates its absence (`manifest.omitted ?? {}`).
- **DEP-js-ci-muse:F2** [OK]: `scripts/build-standalone.mjs:18` — removed the unused `statSync` import (grep: only the import line). Note: this script hashes itself into the standalone page, so the standalone artifact is stale until rebuilt.
- **DC-ipc-tooling-muse:F3 / TEST-preview-muse:F5 / DEP-js-ci-muse:F4** [OK] (script trio, reconciled with W1-docs C-03 which wires `mapping-check` into `package.json` — already present at join time):
  - `scripts/merge-mapping.mjs` deleted (63 lines, one-time tool, referenced only from `.scratch/`).
  - `scripts/cutover-check.mjs` deleted (48 lines, one-time Ticket-63 cutover oracle; no caller in package.json/gates.sh/CI).
  - `scripts/mapping-check.mjs` kept (its header demands it stays, and W1-docs C-03 gates it): removed the dead legacy tail (original lines 108–198: the `ui/tests/` case matching plus the `--fragments`/`--json` branches, unreachable since `ui/tests/` is gone) and the helpers only it used (`normalise`, `casesOf`, `tableText`, `section`, whole-file `specFiles` gate + `TESTS` const); unwrapped the `specFiles().length === 0` guard and kept the live reference check body verbatim (dedented); header rewritten to describe the live check. 198→47 lines, ~151 removed.
- **DUP-tests-js-terra:F4** [OK] (invoke-recording part): `invokeCalls` bodies in `next/collection.spec.js`, `next/history.spec.js`, `next/profile.spec.js` and `callsOf` in `next/champs-detail.spec.js`, `next/champs-left.spec.js`, `next/data.spec.js`, `next/overlay.spec.js`, `next/settings.spec.js` are byte-identical lambdas; moved once to `tests/preview/live-suite.fixture.js` as `invokeCalls`, the `callsOf` files import it as `invokeCalls as callsOf` (their `test` import from `@playwright/test` unchanged — switching those files to the fixture `test` would have added the runtime-failure fixture, a behavior change). Net −2…−5 lines per spec.
- **DUP-tests-js-terra:F6** [OK]: `inside`/`separateChildren` in `profile-repair.spec.js` and `next/history.spec.js` are byte-identical (verified by diff); moved to the fixture, both specs import them, locals deleted (history.spec.js −27 incl. invokeCalls; profile-repair.spec.js −23). The similar `profile(page, scale)` helper was NOT merged: history's version waits for `.match-row` additionally.
- **DUP-tests-js-muse:F7** [CHECK] (identical parts only): `DICTIONARY` (same `readFileSync` line in `next/champs-detail.spec.js`, `next/draft.spec.js`, `next/trends.spec.js`) moved to the fixture; the three specs import it (draft keeps its local `tr`; trends keeps its `node:fs` import for the chart script tag at its line 683). The `stored`/`bootedApp` parts were skipped — see Skipped.
- **TEST-preview-terra:F1** [E3-TEST]: resolved via the C-30 deletions in `profile-repair.spec.js` (the 10 omitted titles are exactly that finding's file).

## Deleted tests

All 23 were registered as `omitted` in `next-parity.json` and never ran: `playwright.config.js` builds each `app:` project from the manifest `specs` titles only (`scripts/next-parity.cjs`), and the omitted titles appear in no `specs` list (grep-verified). Their replacements run under `next/*.spec.js` titles already registered (reasons quoted in the removed `omitted` entries).

`tests/preview/preview.spec.js` (7):
1. `every main tab activates and renders without runtime errors`
2. `Settings exposes only supported controls and an authoritative version`
3. `Overlay opacity slider updates the colocated inline preview`
4. `Overlay hotkey diagram previews real build targets and cycles them`
5. `Terminal is the fixed design and autoscale toggles from Settings`
6. `companion crawler mounts, exposes its settings card, and switches off persistently`
7. `degraded backend keeps the UI usable and surfaces the failure`

`tests/preview/interaction-contract.spec.js` (3):
8. `main navigation and settings subtabs implement roving keyboard focus`
9. `customize drawer traps focus, closes with Escape, and restores focus`
10. `main, loadscreen, and overlay previews have no WCAG A or AA axe violations`

`tests/preview/profile-repair.spec.js` (10, loop-generated):
11. `profile values and focus stay inside cards at 1080x720 scale=0`
12. `profile values and focus stay inside cards at 1080x720 scale=1`
13. `profile values and focus stay inside cards at 1280x800 scale=0`
14. `profile values and focus stay inside cards at 1280x800 scale=1`
15. `profile values and focus stay inside cards at 1568x1029 scale=0`
16. `profile values and focus stay inside cards at 1568x1029 scale=1`
17. `profile values and focus stay inside cards at 1080x1920 scale=0`
18. `profile values and focus stay inside cards at 1080x1920 scale=1`
19. `profile history contains wheel and keyboard scrolling at 1080x720`
20. `profile history contains wheel and keyboard scrolling at 1568x1029`

`tests/preview/overlay-control.spec.js` (3):
21. `master synchronizes native surfaces, preserves choices and stays off after reload`
22. `delayed initial snapshot cannot reveal overlays after a newer off event`
23. `master off leaves the loading view in the Live tab usable`

Helpers deleted with them (used only by these tests, grep-verified): `MAIN_TABS` (preview.spec.js), `viewports` (profile-repair.spec.js). Kept because live tests use them: `expectStableScreenshot`, `emitAugmentStage`, `completeMayhemGame`, `emitMayhemPicks`, `localPickedAugment` (preview.spec.js); `waitForBoot`, `axeViolations` (interaction-contract.spec.js); `profile`, `inside`, `separateChildren` (profile-repair.spec.js, the latter two now imported from the fixture); `settings` (overlay-control.spec.js).

## Skipped

- **C-54** [EXPLICIT, optional]: sharing the `__TAURI__` shim between `tools/preview/mock-bootstrap.js` and `tools/standalone/backend.js` skipped — `tests/preview/runtime-contract.spec.js` loads each file standalone (`vm.runInContext(read(...))`, its lines 42–49 and 77) and reads their sources for command coverage, so a shared third file would change its expectations; `scripts/build-standalone.mjs` hashes `backend.js` and inlines it as one script tag, so a new shim input changes the standalone source hash/determinism inputs; the mocks also differ beyond the shim (preview mock: `window.previewRuntime`, `setCommandFailure`/`setCommandDelay`, `invokeCalls`, localStorage overlay persistence; standalone: `?mode=` scenarios, gold/gameTime ticker, no `previewRuntime`). The EXPLICIT condition ("cannot change") is not provably met without running the gates.
- **TEST-preview-muse:F3** [E3-TEST] hold/settle bundling: skipped. Rule 9 (E3) allows only DEAD-WITH-OWN-TESTS or TEST-ONLY; bundling is neither. The copies also differ: `holdCommands(page, commands = [])` (draft, init arg `{initial}`) vs `holdCommands(page, commands)` (trends, raw array arg) vs `holdCommands(page, commands = [], storage = {})` (champs-detail, `{initial, storage}` + storage-snapshot patch); `settle` (draft `{fail, index}`) vs `settle(page, command, match, {fail, patch})` (champs-detail) vs `answer`/`answerWhere` (trends, no settle); `heldCount` plain (draft) vs match-filtered (champs-detail) vs via `held()` (trends).
- **DUP-tests-js-terra:F5** [OK] and **DUP-tests-js-muse:F6** [CHECK] (draft/trends/champs-detail hold harnesses): skipped for the same proven differences as F3 above — the DUPLICATE rule requires identical behavior for every input.
- **TEST-preview-muse:F4** [E3-TEST] (`overrideCommands`, `expectStableScreenshot` into the fixture): skipped under rule 9. (`overrideCommands` bodies are identical except a comment; `expectStableScreenshot` bodies differ — preview.spec.js also hides `.trk`.) The finding's invoke-recording part was done under DUP-tests-js-terra:F4.
- **DUP-tests-js-muse:F7** [CHECK] `bootedApp`/`stored` parts: skipped, copies differ. `bootedApp`: builds version polls `__companionData.itemCount > 0` after boot, settings version takes a `scenario` param without that poll, data/shell versions are fixed to `dashboard`. `stored`: builds/champs-detail read the backend store (`storage_initialize` invoke, `?? null`); settings/overlay/live read the page mirror `AppStorage.getItem`.
- **DEP-js-ci-luna:F3** [CHECK] `tools/augment-probe/fixtures.json`: skipped. No code reads it (only `boundaries.spec.js` uses the path as a string example), but `README.md:680-690` documents both probe JSONs as kept reference ("bleiben als Referenz"); the lead note itself says user decision. Deleting would contradict the documented intent.
- **DEP-js-ci-muse:F3 / DEP-js-ci-luna:F1** [OK] `.design-sync/NOTES.md` (+ `conventions.md`): skipped here — outside owned paths; see "Needs another area".
- **DC-ipc-tooling-muse:F4 / DEP-js-ci-muse:F7** [CHECK] `.design-sync/verify-grid.mjs` gate wiring: skipped — outside owned paths, and wiring needs generated `ds-bundle/` output; see "Needs another area".

## Needs another area

- **DEP-js-ci-muse:F3, DEP-js-ci-luna:F1** → `.design-sync/NOTES.md` and `.design-sync/conventions.md` (owned by W1-docs; its C-12 already covers them): correct the stale `ui/` references (NOTES.md lines 8, 29–31, 37–38, 45, 57, 63, 84–93, 110–135 — e.g. "`_ds_bundle.css` (= `ui/style.css`)", "sieben Stylesheets, die auch `ui/index.html` lädt", "`ui/tokens.css`", Grid-Overlay "Bewusst nicht in `ui/`") against the current `crates/companion-app/assets/` layout.
- **DC-ipc-tooling-muse:F4, DEP-js-ci-muse:F7** → `package.json` (or `scripts/gates.sh`): wire `.design-sync/verify-grid.mjs` (e.g. `"design:grid": "node .design-sync/verify-grid.mjs"` run after `npm run design`, since it reads `ds-bundle/styles.css`). It must not join `npm test` unconditionally — without a fresh `ds-bundle/` it cannot pass.
- **DC-ipc-tooling-muse:F3** → `docs/LIVE_SUITE.md:165-166` (docs-owned): delete the `cutover-check` half of the sentence ("`, and `scripts/cutover-check.mjs` proves the Tauri shell and the JS UI stay gone`") — the script is deleted. The `mapping-check` half is now true via the `package.json` wiring from W1-docs C-03. `CHANGELOG.md:298` mentions cutover-check historically; left as history.

## Needs test-support feature

none

## Checks for the orchestrator

- `npm test` — `next-parity.spec.js` manifest registration (titles now match the trimmed specs; `omitted` absent is handled), `live-suite-fixture.spec.js` (the fixture now eagerly reads `crates/companion-core/assets/i18n.json` at import — cwd-relative like the specs did), and `node scripts/mapping-check.mjs` in the test chain (exit 0 once W1-docs C-03 lands its 12 reference fixes; the live check body is unchanged).
- `npm run test:next` — Playwright `--list` count drops by the 23 deleted titles; all fixture-import changes in `next/*.spec.js`, `preview.spec.js`, `interaction-contract.spec.js`, `profile-repair.spec.js`, `overlay-control.spec.js` are exercised here.
- `scripts/gates.sh js` — `node --check` over the edited specs/scripts (fixture, mapping-check, build-standalone).
- `npm run standalone` then `npm run standalone -- --check` — the `statSync` removal changes build-standalone.mjs's own bytes, which feed `data-source-hash`; the shipped `lolcompanion_app.html` is stale until rebuilt (determinism itself is unaffected).
- `npm run verify` as the full gate before commit.
