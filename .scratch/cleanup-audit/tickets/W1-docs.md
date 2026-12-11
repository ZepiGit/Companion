# Ticket W1-docs

## Owned paths
- `docs/** (not docs/archive)`
- `README.md`
- `.design-sync/*.md`
- `.gitignore`
- `kittest.toml`
- `crates/companion-overlay/kittest.toml`
- `package.json (only the script wiring named below)`
- `scripts/gates.sh (only the wiring named below)`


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
Write `.scratch/cleanup-audit/reports/W1-docs.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-03** — orchestrator decision: fix the 12 references reported by `node scripts/mapping-check.mjs` (run it: it only reads). The 8 `panel_item_diff` tests were removed in commit 5d12682 when the item diff moved into the Tab scoreboard; map each reference to the test that covers the behavior now (look in `crates/companion-overlay/tests` and `crates/companion-backend/src/scoreboard_probe.rs`, `crates/companion-core/src/scoreboard.rs`) or mark the row as removed with that commit, following the format the documents already use for removed cases. Then wire the check into the gates: add `node scripts/mapping-check.mjs` to the `test` script chain in `package.json` (`npm test` must run it after the node tests) so it cannot go red unnoticed. You may run `node scripts/mapping-check.mjs` to confirm 0 problems.
  - Kategorie: Tests/Doku/Gate
  - Datei:Zeile: docs/OVERLAY_TESTS.md, docs/APP_TESTS.md, docs/mapping/overlay-w2-integration.md; scripts/mapping-check.mjs
  - Beschreibung: `mapping-check` rot: 12 Verweise auf 8 mit 5d12682 gelöschte panel_item_diff-Tests; Skript läuft in keinem Gate
  - Nachweis: `node scripts/mapping-check.mjs` Exit 1 (zwei unabhängige Läufe)
  - Empfehlung: Zuordnung auf neue Tests bzw. „entfällt“ umstellen; danach mapping-check in `npm test` oder `gates.sh js` aufnehmen
  - notwendige Tests: mapping-check Exit 0, `npm test`
  - Quell-IDs: T-07, DC-25 (Teil), DC-26, DEP-16 (Teil), L-07
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-12** — orchestrator decision: correct the stale Tauri/`ui/` statements against the current code and `CLAUDE.md`; `docs/DECISIONS.md` D-55, D-71 and `docs/adr/0001*` are the reference. Do not delete the architecture HTML files; add a one-line "historical, pre-rewrite" note at the top of documents that describe the Tauri state instead of rewriting them.
  - Kategorie: Doku
  - Datei:Zeile: `.design-sync/conventions.md`, `NOTES.md`; README.md:709-717; docs/architecture/*; CRATES.md; GLOSSARY; DECISIONS D-20/22/28/33; vite.next.config.mjs:7-17; core tests/common/mod.rs:38; Tauri-Docs im Backend
  - Beschreibung: Aktive Doku beschreibt Tauri/`ui/`-Stand; conventions.md geht als README ins externe Design-Bundle; Golden-Hinweise auf nie existentes `tools/oracle/`
  - Nachweis: Pfad-Existenzprüfung, `grep -ci tauri`, `git log --all -- tools/oracle` leer
  - Empfehlung: conventions.md zuerst; Diagramme archivieren; ADR nur Nachtrag; DECISIONS markieren statt löschen
  - notwendige Tests: `npm run design`, `cargo test -p companion-ipc --test names`, `npm test`
  - Quell-IDs: DC-25 (Rest), FE-11, A-15, DEP-20, T-13, BE-18, A-11(b), A-13
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-13** — orchestrator decision: make the two kittest configs consistent; read how the overlay tests resolve the config before changing anything, and remove the root file only if nothing reads it.
  - Kategorie: Konfiguration
  - Datei:Zeile: kittest.toml (Wurzel) ↔ crates/companion-overlay/kittest.toml
  - Beschreibung: Zwei kittest-Konfigurationen widersprechen sich (Wurzel ohne `[linux] threshold`, `output_path` zeigt ins Leere)
  - Nachweis: egui_kittest 0.37 config.rs; CI nicht betroffen (cwd = Crate)
  - Empfehlung: angleichen oder Wurzeldatei streichen, Kommentar anpassen
  - notwendige Tests: `cargo test -p companion-overlay` aus Crate- und Wurzel-cwd
  - Quell-IDs: T-08, DEP-07
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-14** — orchestrator decision: remove the three dead ignore patterns.
  - Kategorie: Konfiguration
  - Datei:Zeile: .gitignore:22-24
  - Beschreibung: Einträge für nicht mehr erzeugte Standalone-Overlay-HTMLs
  - Nachweis: build-standalone.mjs:25 erzeugt nur lolcompanion_app.html
  - Empfehlung: 3 Zeilen entfernen
  - notwendige Tests: —
  - Quell-IDs: DEP-17, FE-14
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

## Findings by file (10 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### GLOSSARY.md
- [OK] DC-docs-muse:F8 (bestätigt) GLOSSARY.md:30-37, :39-42 | GLOSSARY.md beschreibt Overlay-Host/Tauri-Ankerfenster und Phasen-Branches im Präsens, obwohl beides abgeschlo… || GLOSSARY.md:39-42 'Bis Phase 4 spiegelt er die unsichtbaren Tauri-Ankerfenster' veraltet

### README.md
- [OK] DC-docs-muse:F5 (abgeschwächt) README.md:707-717 | README-Abnahmetabelle verlinkt gelöschte overlay.html/loadscreen.html und zitiert gelöschte Testdateien als „A… || README-Abnahmetabelle ist im Kopf bereits als 'historisch, Pfade der gelöschten JS-UI' markiert; Links/Testnamen trotzdem tot -> Nachweis-Spalte auf heutige Specs umstellen statt löschen

### docs/DEVELOPMENT.md
- [OK] DC-docs-luna:F4 (bestätigt) `docs/DEVELOPMENT.md:24,35,52` | Development-Guide nennt einen entfernten Tight-Override und sechs Tabs || DEVELOPMENT.md:24,35 sechs Tabs inkl. Tiers/Recs; ?tight wird in tools/preview nicht ausgewertet. themeTight_v1 Key bleibt

### docs/OVERLAY_TESTS.md
- [OK] DC-docs-muse:F6 (bestätigt) docs/OVERLAY_TESTS.md:22-23 | OVERLAY_TESTS.md verweist auf gelöschtes tools/oracle-Skript als Prüfweg || OVERLAY_TESTS.md:22-23 ruft tools/oracle/overlay-test-inventory.mjs (Ordner gelöscht)

### docs/architecture/CRATES.md
- [OK] DC-docs-luna:F3 (bestätigt) `docs/architecture/CRATES.md:92-97`; `docs/adr/0001-rust-rewrite-dioxus-egui.md:22-24` | Build-Doku vermischt Dev-Binary und ausgelieferte Exe || CRATES.md:94 und ADR 0001:23 nennen companion-overlay.exe; ausgeliefert wird eine Exe mit overlay-Subkommando

### docs/architecture/lolcompanion-runtime.architecture.json
- [OK] DC-docs-luna:F2 (bestätigt) `docs/architecture/lolcompanion-runtime.architecture.json:9,25,29-30,43,49`; `docs/archite… | Architekturdiagramme zeigen noch die gelöschte Tauri-/JS-Architektur || Tauri/src-tauri/main.js in runtime.architecture.json (5 Treffer) und UI-Annotationen

### docs/reference/INGAME_OVERLAYS.md
- [OK] DC-docs-luna:F1 (bestätigt) `docs/reference/INGAME_OVERLAYS.md`:21-27, 38-41, 84-87 | Aktuelle Overlay-Referenz beschreibt überholte Features und Datenwege || INGAME_OVERLAYS.md:41/66/86 beschreibt Augment-Auswahl als nicht baubar und overlay.js; widerspricht D-55 (Fensteraufnahme)
- [OK] DC-docs-muse:F3 (bestätigt) docs/reference/INGAME_OVERLAYS.md:1-91 (insb. :11, :63-66) | INGAME_OVERLAYS.md als „current" geführt, beschreibt aber gelöschte overlay.js-Architektur und nicht mehr offe… || INGAME_OVERLAYS.md nennt overlay.js (gelöscht); deckt sich mit DC-docs-luna

### docs/reference/TESTING_STRATEGY.md
- [OK] DC-docs-muse:F4 (bestätigt) docs/reference/TESTING_STRATEGY.md:39, :61, :127, :166, :211-213, :338-339 | TESTING_STRATEGY.md liegt im aktuellen docs/reference/, enthält aber ausführbare Befehle gegen gelöschtes src-… || TESTING_STRATEGY.md: 8× src-tauri (gelöscht); deckt sich mit DC-docs-luna

### docs/research/overlays/2026-10-16/README.md
- [CHECK] DC-docs-muse:F2 (bestätigt) docs/research/overlays/2026-10-16/README.md:1-83, docs/research/overlays/2026-10-16/VERIFY… | Overlay-Welle 2026-10-16 (Specs/Tickets/VERIFY-LOG) und PREVIEW-DESIGN als „aktiv" geführt, tatsächlich abgesc… || Overlay-Welle 2026-10-16 abgeschlossen; ult-memory-read-plan.md wird von README/DECISIONS/Code-Kommentaren referenziert -> bleibt
