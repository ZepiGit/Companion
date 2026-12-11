# Ticket W1-css

## Owned paths
- `crates/companion-app/assets/**/*.css`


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
Write `.scratch/cleanup-audit/reports/W1-css.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-10** — orchestrator decision: delete the dead rules after checking every class/id against all `rsx!` markup, JS strings in Rust, `tests/preview/**` selectors and `tests/preview/interaction-manifest.js`. List every removed selector in the report so snapshots can be checked.
  - Kategorie: Frontend/CSS
  - Datei:Zeile: loading-view.css (14 Klassen); jungle-tracker.css:1-66; style.css:3027, 3785-3794; terminal.css:709; profile.css:401; variants.css:26
  - Beschreibung: Totes CSS entfernter UI-Features (alte Ladeliste, Web-Overlay-Reste, Onboarding-Theme …)
  - Nachweis: Klassen-Scan über 1 029 Klassen + Handprüfung
  - Empfehlung: entfernen; theme.rs/gate.rs-Kommentare auf das Golden umstellen; Abwesenheits-Tests bleiben
  - notwendige Tests: App `cargo test` (theme_tokens), `npm run verify`, Overlay-Golden unverändert
  - Quell-IDs: FE-01, FE-03, FE-04
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-11** — orchestrator decision: phase 1 only: remove a declaration only when a later declaration in the same cascade position sets the identical value for the identical selector and media context, so the computed style cannot change.
  - Kategorie: Frontend/CSS
  - Datei:Zeile: style.css, terminal.css, profile.css
  - Beschreibung: 56 wertgleich überschattete Deklarationen (Phase 1)
  - Nachweis: shadowed.json: gleicher Selektor, Kontext und Wert
  - Empfehlung: nur wertgleiche Duplikate entfernen, Screenshot-Diff
  - notwendige Tests: Playwright `app` + standalone, zweiter Lauf
  - Quell-IDs: FE-06 (Phase 1)
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

## Findings by file (8 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### crates/companion-app/assets/loading-view.css
- [OK] FE-styles-terra:F1 (bestätigt) `crates/companion-app/assets/loading-view.css:4-6`, `:9-10`, `:15`, `:19-21`, `:24-26`, `:… | Verwaiste Selektoren der früheren Loading-Ansicht || lv-head/lv-team-head/lv-stat--bad/lv-stats--empty nur in CSS; .lv-icon ist leeres div ohne img (loading.rs:48), kein Eval fügt img ein
- [OK] FE-styles-muse:F3 (bestätigt) crates/companion-app/assets/loading-view.css:4-6,9-10,17,19-21,24-26,31 | Tote `lv-*`-Klassen der Loading-Ansicht || lv-head, lv-title und lv-rank kommen in rs/js-Dateien nicht vor (grep). Tote Klassen in loading-view.css.

### crates/companion-app/assets/settings.css
- [OK] FE-styles-muse:F2 (bestätigt) crates/companion-app/assets/settings.css:75-102 | Schatten-`.btn`-Block in settings.css mit undefinierten Token-Namen || Muse belegt in settings.css einen .btn-Block mit Tokens, die nirgends definiert sind; style.css:33 sagt selbst, dass --primary nie existierte. Totes bzw. wirkungsloses CSS (Snapshot-Beleg nötig).

### crates/companion-app/assets/style.css
- [OK] FE-styles-muse:F5 (bestätigt) crates/companion-app/assets/style.css:3027-3032 | Tote `.onboarding-theme`-Regeln (Theme-Wahl existiert nicht mehr) || onboarding-theme steht nur in style.css:3027/3032. Der SSR-Test settings_ssr.rs:489 prüft sogar, dass die Klasse NICHT gerendert wird. Totes CSS.
- [CHECK] FE-styles-muse:F4 (bestätigt) crates/companion-app/assets/style.css:3067-3076,3865-3873,3453-3456,3589-3624 | Doppelte, sich gegenseitig schattierende Regeln in style.css || Laut Muse sind doppelte, sich überschreibende Regeln Eigenschaft für Eigenschaft verglichen. Kaskaden-Reihenfolge beachten (Snapshot-Beleg).
- [OK] FE-styles-muse:F1 (bestätigt) crates/companion-app/assets/style.css:3390-3441, crates/companion-app/assets/terminal.css:… | Tote Modal-Innenklassen in style.css und terminal.css || modal-content, modal-header, modal-body und modal-footer kommen in keiner .rs-Datei vor (grep), nur im CSS. Totes CSS; Entfernen braucht einen Playwright-Snapshot-Lauf.

### crates/companion-app/assets/terminal.css
- [OK] FE-styles-terra:F2 (bestätigt) `crates/companion-app/assets/terminal.css:709-712` | Unerreichbarer Body-Zustand in der Terminal-Kaskade || Klasse loading-stats-active wird nirgends gesetzt (rs/js/html)
- [CHECK] FE-styles-terra:F3 (bestätigt) `crates/companion-app/assets/terminal.css:735` | Wirkungslose Grid-Deklaration auf Flex-Container || champion-loadout ist im festen Terminal-Theme display:flex (terminal.css:715); grid-template-columns wirkungslos
