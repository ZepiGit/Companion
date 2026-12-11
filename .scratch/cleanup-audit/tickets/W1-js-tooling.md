# Ticket W1-js-tooling

## Owned paths
- `tests/preview/**`
- `tools/**`
- `scripts/*.mjs`
- `scripts/*.cjs`


## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root is the current working
directory. Crates: `companion-core` (pure logic), `companion-backend` (LCU, live client, providers, SQLite), `companion-app`
(Dioxus app, OWN cargo workspace, depends on core, ipc, backend, overlay, win), `companion-overlay` (egui overlay, depends on core, ipc),
`companion-ipc` (wire contract), `companion-win` (Win32 layer, depends on backend, ipc). The same app crate also builds for wasm
(`#[cfg(target_arch = "wasm32")]`) for the preview/Playwright suite. `#[cfg(windows)]` code is live product code.

You implement findings of a read-only cleanup audit that the audit lead verified against the code at commit `5d12682`.
Three commits landed since, so line numbers may have shifted and locations are often truncated ("…"): locate every item by its
symbol names. The items below are grouped by file. The same issue is often reported by several auditors; treat those as one item.

## Rules (binding)
1. **Owned paths only.** Edit only files under "Owned paths". Other agents edit the rest of the repo at the same time. If an item
   needs an edit outside your paths, do not make it; report it under "Needs another area". Never revert or reformat other code.
2. **Verify before you change.** For every item, search the whole repo for the symbol: all six crates (`src` and `tests`),
   `tests/preview`, `tools`, `scripts`, strings inside `document::eval`/`rsx!`/JS string constants, macros, `#[cfg(windows)]`,
   `#[cfg(test)]`, `#[cfg(target_arch = "wasm32")]` code, `pub use` re-exports. If the code contradicts the item, skip it and say why.
3. **Allowed changes, by class:**
   - DEAD: zero references anywhere, tests included → delete completely (item, imports, doc comments, re-exports, now-unused helpers).
     A struct field that is written but never read → delete the field and its writes, unless the struct derives `Serialize`/`Deserialize`
     and is sent over IPC or persisted (then skip).
   - DEAD WITH OWN TESTS: the only callers are unit tests inside the same file that exercise nothing but this item → delete the item
     and those tests, and list every deleted test by name with your search proof. If such a test also asserts behavior of live code, skip.
     Tests in a `tests/` directory are outside your paths → skip and report.
   - TEST-ONLY: production item used only by `#[cfg(test)]` code of the same crate → put it behind `#[cfg(test)]` (or move it into
     the test module). If integration tests (`tests/` directories) or another crate use it → skip and report under
     "Needs test-support feature".
   - DUPLICATE: copies that behave identically for every input → keep the existing, most central one and point the callers at it.
     If the copies differ in any edge case (NaN, empty, negative, unknown value, error handling, limits, locale, trimming) → skip and
     report the difference. Do not create new shared modules outside your paths.
   - VISIBILITY: narrow `pub` to `pub(crate)` or private only when nothing outside the crate/module uses it.
   - COMMENT: fix or remove a stale comment that an item names.
4. **Never touch:** IPC command/event names (`CommandName`, `EventName`), payload JSON shapes and serde attributes, storage keys
   (`PrefKeys`, `*_v1` strings), SQLite `MIGRATIONS`, CLI flags, golden and snapshot files (`tests/golden`, `*-snapshots`), i18n keys,
   the bundle id, the `__TAURI__` runtime strings, `native_overlay_bridge.rs`, `bridge_frame.rs`, the shell-window layer
   (`OverlaySwitch`, `LoadscreenSwitch`, `NoWindow`, `NO_WINDOW`, `shell_state`, `activate_with`), the OP.GG trends HTML fallback,
   the boots id lists, any `js_round` variant, the LCU write path (`lcu_post`, `lcu_delete`, `lcu_patch`, `import_runes`,
   `import_spells`), and `lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `game_config.rs`, `win_overlay.rs` unless an item
   below names the exact change.
5. **No behavior change.** UI output, events, persisted data, network requests, timing and log semantics stay as they are, unless an
   item marked EXPLICIT says otherwise. No performance work, no renames, no reformatting, no new dependencies beyond the items.
6. Never delete, skip or weaken a test except under rule 3 "DEAD WITH OWN TESTS" or when an item marked EXPLICIT names the test.
7. Comments are English and explain why; no ticket or finding ids in code.
8. Do not run builds, tests, linters or formatters, and no git command that writes (no commit, stash, checkout, reset).
   The orchestrator runs the gates. Because you cannot compile: after every deletion or move, search the symbol again across the
   repo and check `use` lists, `mod` declarations, re-exports, match arms, struct literals and tests. Use `lsp` references and
   diagnostics if available. Do your own searches; do not spawn other agents.
9. Item tags: `[OK]` lead-verified and classified as safe; `[CHECK]` lead-verified, but decide from the code whether a concrete,
   behavior-preserving change remains (the lead's note limits what is allowed); `[E3-TEST]` the lead says tests are involved:
   only rule 3 "DEAD WITH OWN TESTS" or "TEST-ONLY" may apply, otherwise skip; `[WAVE2-JS]` JS-semantics helpers
   (`truthy`, `number`, `js_string`, whitespace): do NOT change in this ticket, they are merged centrally later; `[EXPLICIT]` a
   change written out in full in this ticket.

## Report
Write `.scratch/cleanup-audit/reports/W1-js-tooling.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-07** — orchestrator decision: delete the four dead helper functions; no test function may change.
  - Kategorie: Tests (Hilfscode)
  - Datei:Zeile: tests/preview/preview.spec.js:447-490
  - Beschreibung: 4 tote Hilfsfunktionen (Augment-Badge-Formel) mit Verweis auf gelöschtes `ui/`; keine Testfunktion betroffen
  - Nachweis: Symbol-Scan: `augmentExpected` repo-weit 1×
  - Empfehlung: entfernen
  - notwendige Tests: `gates.sh js`, `npm test`, `npm run test:next`
  - Quell-IDs: DC-22
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-30** — orchestrator decision: APPROVED test removal: delete exactly the 23 tests that `tests/preview/next-parity.json` lists as `omitted` (they never run: see the grep in `playwright.config.js`), plus helpers that only they use, and remove their entries from `next-parity.json` so `tests/preview/next-parity.spec.js` still passes (read that spec first: it checks the json against the spec files). If a spec file ends up without tests, delete the file and its references. List all 23 test titles under "Deleted tests". Tests that run must not change.
  - Kategorie: Tests
  - Datei:Zeile: tests/preview/{preview, interaction-contract, profile-repair, overlay-control}.spec.js; next-parity.json:95-195
  - Beschreibung: 23 Playwright-Tests als „omitted“ registriert, laufen nie; mehrere öffnen entfernte Seiten oder Alt-UI-Globals
  - Nachweis: `playwright --list`: 422 vs. 446 (23 omitted + 1 bedingt)
  - Empfehlung: KEINE Löschung ohne ausdrückliche Freigabe; je Fall Unique-Assertions in next/-Ersatz übernehmen (Viewport-Liste profile-repair!), dann Test + omitted-Eintrag im selben Schritt entfernen oder `test.skip`/Archiv
  - notwendige Tests: `npm test` (Manifest-Drift), `npm run test:next`
  - Quell-IDs: T-01…T-04, FE-13, DC-23
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-54** — orchestrator decision: optional: share the copied `__TAURI__` shim between the two mocks only if `npm run standalone -- --check` determinism and `tests/preview/runtime-contract.spec.js` expectations cannot change; when in doubt skip and report.
  - Kategorie: Duplikation (Tooling)
  - Datei:Zeile: tools/preview/mock-bootstrap.js ↔ tools/standalone/backend.js
  - Beschreibung: Zwei Mock-Backends mit kopierten `__TAURI__`-Shims
  - Nachweis: jscpd: 55 identische Zeilen
  - Empfehlung: gemeinsamer Shim (beim Standalone-Build inline); Name `window.__TAURI__` bleibt
  - notwendige Tests: `npm test` (runtime-contract), `npm run verify`, `build-standalone --check`
  - Quell-IDs: DU-21 (Mocks), FE-18
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

## Findings by file (17 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### .design-sync/NOTES.md
- [OK] DEP-js-ci-muse:F3 (bestätigt) .design-sync/NOTES.md:37-38, .design-sync/NOTES.md:45, .design-sync/NOTES.md:57, .design-s… | Design-Sync-Doku und Vite-Kommentare verweisen noch auf gelöschtes `ui/` und die alte 7-Sheet-Welt || Deckt sich mit den Doku-Befunden zu ui/ und src-tauri in .design-sync und der Vite-Konfiguration. Reine Doku- und Kommentarhygiene.
- [OK] DEP-js-ci-luna:F1 (bestätigt) `.design-sync/NOTES.md:8-9,37-46,84-93,110-135`; `.design-sync/conventions.md:10,61,82-95`… | Veraltete Design-Sync-Anweisungen widersprechen dem aktuellen App-Aufbau || .design-sync/NOTES.md:38-87 verweist auf ui/style.css (ui/ existiert nicht mehr); Doku-Pflege

### .design-sync/verify-grid.mjs
- [CHECK] DC-ipc-tooling-muse:F4 (bestätigt) .design-sync/verify-grid.mjs:1 | .design-sync/verify-grid.mjs ohne Gate-Verdrahtung || verify-grid.mjs ohne Gate-Verdrahtung, nur NOTES.md
- [CHECK] DEP-js-ci-muse:F7 (bestätigt) .design-sync/verify-grid.mjs:1-82, package.json:11 | Grid-Overlay-Render-Check ist nicht in irgendein Gate verdrahtet || verify-grid.mjs ist in keinem Gate und keinem npm-Skript verdrahtet (Muse-grep).

### scripts/build-standalone.mjs
- [OK] DEP-js-ci-muse:F2 (bestätigt) scripts/build-standalone.mjs:18 | Ungenutzter Import `statSync` in build-standalone.mjs || statSync wird in scripts/build-standalone.mjs:18 nur importiert, nie benutzt (grep: ein Treffer).

### scripts/cutover-check.mjs
- [OK] DC-ipc-tooling-muse:F3 (bestätigt) scripts/cutover-check.mjs:1, scripts/merge-mapping.mjs:1, scripts/mapping-check.mjs:1 | Unverdrahtete Einmal-Werkzeuge scripts/cutover-check.mjs und scripts/merge-mapping.mjs (+ mapping-check-Nachla… || cutover-check/merge-mapping/mapping-check nicht in package.json/.github/gates.sh; LIVE_SUITE.md:165-166 nennt sie noch als Gate -> Doku veraltet; Skripte als Archiv oder entfernen

### scripts/mapping-check.mjs
- [OK] TEST-preview-muse:F5 (bestätigt) scripts/mapping-check.mjs:83, scripts/merge-mapping.mjs:1, scripts/cutover-check.mjs:1 | Mapping-/Cutover-Skripte: toten Hauptpfad und Einmal-Tool entfernen, übrige ins Gate hängen || cutover-check, mapping-check und merge-mapping werden nur in Doku und .scratch referenziert, nicht in package.json oder gates.sh (grep). Deckt sich mit LIVE_SUITE.md:165-166.

### scripts/merge-mapping.mjs
- [OK] DEP-js-ci-muse:F4 (bestätigt) scripts/merge-mapping.mjs:1-63, scripts/mapping-check.mjs:110-198 | `merge-mapping.mjs` ist ein verwaistes Einmal-Skript; Legacy-Zweige in `mapping-check.mjs` sind in der aktuell… || Deckt sich mit TEST-preview F5 (merge-mapping und mapping-check nicht verdrahtet).

### tests/preview/next/champs-detail.spec.js
- [E3-TEST] TEST-preview-muse:F3 (bestätigt) tests/preview/next/champs-detail.spec.js:22, tests/preview/next/draft.spec.js:19, tests/pr… | hold/settle-Infrastruktur viermal implementiert — in der Fixture bündeln || hold/settle-Helfer mehrfach in den next-Specs (jscpd-Paare). Die Semantik weicht laut Muse leicht ab; in die Fixture bündeln nur mit Beleg (E3).

### tests/preview/next/collection.spec.js
- [OK] DUP-tests-js-terra:F4 (bestätigt) `tests/preview/next/collection.spec.js:12-34`; `tests/preview/next/history.spec.js:16-38`;… | Playwright-Command-Overrides und Invoke-Aufzeichnung doppelt || jscpd 20-Z.-Klon collection.spec.js:17-36 <-> history.spec.js:21-40
- [E3-TEST] TEST-preview-muse:F4 (bestätigt) tests/preview/next/collection.spec.js:17, tests/preview/next/history.spec.js:21, tests/pre… | Kleine identische Helfer (overrideCommands, expectStableScreenshot) in die Fixture ziehen || overrideCommands und expectStableScreenshot sind identisch kopiert (jscpd). E3.

### tests/preview/next/draft.spec.js
- [OK] DUP-tests-js-terra:F5 (bestätigt) `tests/preview/next/draft.spec.js:19-39`; `tests/preview/next/trends.spec.js:24-44`; `test… | Wiederholte Playwright-Harnesses zum Zurückhalten von Commands || jscpd 19-Z.-Klon draft.spec.js:20-38 <-> trends.spec.js:25-43
- [CHECK] DUP-tests-js-muse:F6 (bestätigt) tests/preview/next/draft.spec.js:19-64, tests/preview/next/champs-detail.spec.js:22-89, te… | Playwright-holdCommands/settle/answer dreifach implementiert || deckt sich mit T6 (Playwright-Command-Harnesses)

### tests/preview/next/settings.spec.js
- [CHECK] DUP-tests-js-muse:F7 (bestätigt) tests/preview/next/settings.spec.js:5-28, tests/preview/next/overlay.spec.js:12-30, tests/… | Playwright-Kleinsthelfer stored/callsOf/bootedApp/DICTIONARY in acht Specs wiederholt || Kleinsthelfer in Playwright-Specs wiederholt; gemeinsames Helper-Modul möglich (Tests bleiben)

### tests/preview/profile-repair.spec.js
- [OK] DUP-tests-js-terra:F6 (bestätigt) `tests/preview/profile-repair.spec.js:20-42`; `tests/preview/next/history.spec.js:359-381` | Gleiche Geometrie-Assertions in zwei Profil-Specs || jscpd 34-Z.-Klon profile-repair.spec.js:11-44 <-> history.spec.js:350-383
- [E3-TEST] TEST-preview-terra:F1 (bestätigt) `tests/preview/profile-repair.spec.js:44-123`, `tests/preview/profile-repair.spec.js:172-2… | Ausgeschlossene Profil-Historientests duplizieren ihre aktiven Nachfolger || next-parity.json 'omitted' listet 23 Testtitel (preview 7, profile-repair 10, interaction-contract 3, overlay-control 3) mit Begründung 'Duplikat'; laufen nie (playwright.config.js:71-72 grep auf specs-Liste)

### tools/augment-probe/fixtures.json
- [CHECK] DEP-js-ci-luna:F3 (abgeschwächt) `tools/augment-probe/fixtures.json:1-47` | Nicht mehr konsumierter Mayhem-Probe-Datensatz || fixtures.json wird nicht gelesen (boundaries.spec.js nennt den Pfad nur als String-Beispiel); verweist auf nicht vorhandene scratch/-PNGs. Historischer Beleg -> Entscheidung des Nutzers
