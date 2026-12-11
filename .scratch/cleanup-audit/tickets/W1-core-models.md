# Ticket W1-core-models

## Owned paths
- `crates/companion-core/src/build.rs`
- `crates/companion-core/src/builds_model/**`
- `crates/companion-core/src/builds_model.rs`
- `crates/companion-core/src/catalog_loads.rs`
- `crates/companion-core/src/champs_model.rs`
- `crates/companion-core/src/draft/**`
- `crates/companion-core/src/draft.rs`
- `crates/companion-core/src/draft_board/**`
- `crates/companion-core/src/draft_board.rs`
- `crates/companion-core/src/item_status.rs`
- `crates/companion-core/src/items/**`
- `crates/companion-core/src/items.rs`
- `crates/companion-core/src/live_board/**`
- `crates/companion-core/src/live_board.rs`
- `crates/companion-core/src/meta_chain.rs`
- `crates/companion-core/src/profile.rs`
- `crates/companion-core/src/profile_collection/**`
- `crates/companion-core/src/profile_history/**`
- `crates/companion-core/src/profile_overview/**`
- `crates/companion-core/src/profile_pool.rs`
- `crates/companion-core/src/rec_model/**`
- `crates/companion-core/src/rec_model.rs`
- `crates/companion-core/src/trends/**`
- `crates/companion-core/src/trends.rs`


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
Write `.scratch/cleanup-audit/reports/W1-core-models.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-06** — orchestrator decision: delete only the items of this list that live in your paths and are fully unreferenced; verify each one.
  - Kategorie: Dead Code
  - Datei:Zeile: core build.rs:74; item_status.rs:418; live_board/dashboard.rs:606; overlay/next_buy.rs:316; overlay_control.rs:190; app data/static_data.rs:694; overlay app.rs:409, 1953; backend_pipe.rs:22; catalog.rs:552
  - Beschreibung: 10 vollständig unreferenzierte Items (Aliase, Accessoren, Konstanten), u. a. `default_plate` mit falschem Kommentar, `STARTUP_COMMANDS` mit Driftgefahr
  - Nachweis: `rg -w`: nur die Definition (auch JS/JSON/TOML/Fixtures)
  - Empfehlung: entfernen; `STARTUP_COMMANDS` alternativ von `startup_snapshots()` verwenden lassen
  - notwendige Tests: Crate-Tests, Clippy Linux + Windows
  - Quell-IDs: DC-01…06, DC-08…11
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

## Findings by file (92 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### crates/companion-core/src/build.rs
- [CHECK] DUP-cross-crate-sol-p3:F8 (bestätigt) - `crates/companion-core/src/build.rs:75` — `BuildData::default_container` - `crates/compa… | Sieben interne Exporte haben weder Produkt- noch Testaufrufer || v.py: alle 7 prod=0 test=0 (default_container, has_table, dragging_now, VERSION_TTL, is_disposed, OverlayPanelPositions, MinimapCalibrations); bestätigt Einzelbefunde aus DC-Workern
- [CHECK] DC-core-models-kimi-p1:F2 (bestätigt) `crates/companion-core/src/build.rs:226-229`; `crates/companion-core/src/champs_model.rs:1… | Nur testseitig benutzte Produktions-API in die Tests verlagern || builds_raw und MAYHEM_VISIBLE_CARDS nur Tests
- [CHECK] DC-core-models-terra:F1 (bestätigt) `crates/companion-core/src/build.rs:47-65`, `:86-150`, `:213-250` | Build-Store und Formvalidierung existieren nur für Tests || BuildData::parse/BuildStore/check_* nur von core/tests/build.rs; App nutzt eigenen Pfad
- [CHECK] DC-core-models-terra:F4 (bestätigt) `crates/companion-core/src/build.rs:74-77`, `crates/companion-core/src/item_status.rs:418-… | Zwei vollständig unbenutzte Getter || default_container/has_table: 0 Referenzen
- [OK] DC-core-models-kimi-p1:F1 (bestätigt) `crates/companion-core/src/build.rs:74-77`; `crates/companion-core/src/item_status.rs:418-… | Zwei Methoden ohne jeden Aufrufer entfernen || default_container und has_table 0 Refs (neu, von GPT nicht gemeldet)
- [OK] DC-core-models-muse:F10 (abgeschwächt) crates/companion-core/src/build.rs:296, crates/companion-core/src/builds_model/view.rs:318… | `pub`-Sichtbarkeit ist an ~25 Stellen weiter als nötig (crate-intern oder nur Tests) || Sichtbarkeit ~25 Stellen: Stichproben plausibel, nicht einzeln geprüft; core-Items können von app/overlay-Tests genutzt sein -> nur mit Compiler über beide Workspaces
- [OK] DC-core-models-muse:F4 (bestätigt) crates/companion-core/src/build.rs:75-82, crates/companion-core/src/item_status.rs:419-422 | Drei Methoden ohne irgendeinen Aufrufer (`default_container`, `champion`, `has_table`) || default_container und has_table: nur Definition im Repo; BuildData::champion: alle .champion(-Aufrufe gehören zu anderen Typen (hub, env, action)

### crates/companion-core/src/builds_model.rs
- [WAVE2-JS] DUP-cross-crate-sol-p3:F1 (bestätigt) - `crates/companion-core/src/builds_model.rs:637` - `crates/companion-core/src/items.rs:29… | Identische JSON-Primitivoperationen werden in zahlreichen Fachmodulen erneut implementiert || = truthy/number/js_string-Duplikate (T4)
- [WAVE2-JS] DUP-core-b-terra:F1 (bestätigt) `crates/companion-core/src/builds_model.rs:637-646`, `crates/companion-core/src/items.rs:2… | Wiederholte JSON-Truthiness zentralisieren || truthy in core 8x definiert (builds_model.rs:637, preview.rs:403 inhaltsgleich; board.rs, session.rs, augments.rs, trends/view.rs eigene Kopien; js.rs/panel.rs delegieren bereits)
- [WAVE2-JS] DUP-core-a-muse:F1 (bestätigt) crates/companion-core/src/builds_model.rs:637 (kanonisch vorhandene Kopie), crates/compani… | JS-Coercion-Helfer (`truthy`/`Number(value)`) ~30× kopiert, mit divergierender Semantik || deckt sich mit T4 (truthy/Number vielfach, Semantik je Kopie verschieden)

### crates/companion-core/src/builds_model/catalog.rs
- [OK] DC-core-models-muse:F8 (abgeschwächt) crates/companion-core/src/builds_model/catalog.rs:100-113, crates/companion-core/src/items… | Item-Zeilen-Aufbau in `narrow` und `from_data_dragon` dupliziert (tags/maps/from-Parsing) || nur Teil-Überlappung (tags/maps/from), übrige Felder verschieden; kleiner gemeinsamer Parser möglich

### crates/companion-core/src/builds_model/champions.rs
- [CHECK] DUP-cross-crate-sol-p3:F5 (bestätigt) - `crates/companion-core/src/builds_model/champions.rs:52-77` - `crates/companion-core/src… | Die exakte Champion-Namensauflösung wiederholt denselben Suchalgorithmus || champion_by_name (builds_model/champions.rs:52) und champ_by_name (champs_model.rs:223) gleicher Algorithmus (exakt, sonst kürzester enthaltener Name, UTF-16-Länge); beide prod (builds/mod.rs:604, picker.rs:64). Klein (~…

### crates/companion-core/src/builds_model/view.rs
- [OK] DUP-cross-crate-muse-p3:F6 (bestätigt) crates/companion-core/src/builds_model/view.rs:348, crates/companion-core/src/overlay/next… | Locale-Integer-Gruppierung dreifach implementiert (`grouped_number`, `locale_int`, `group_integer`) || Locale-Gruppierung 3×: grouped_number, locale_int (T4) plus profile.rs:1041 group_integer (neu)

### crates/companion-core/src/champs_model.rs
- [OK] Q-core-terra:F6 (abgeschwächt) `crates/companion-core/src/champs_model.rs:250`; `crates/companion-core/src/draft_board/co… | Mehrere nur dateiintern verwendete Helfer unnötig exportiert || Sichtbarkeitshygiene
- [CHECK] DUP-core-b-muse:F4 (bestätigt) crates/companion-core/src/champs_model.rs:1005-1011, crates/companion-core/src/profile_ove… | `replace_tokens` zweimal implementiert (champs_model vs. profile_overview) plus drei Ein-Token-Wrapper || replace_tokens 2× (champs_model.rs:1005 &str-Werte, profile_overview/mod.rs:110 String-Werte) – gleiche Logik, verschiedene Signatur

### crates/companion-core/src/draft.rs
- [WAVE2-JS] DUP-core-a-terra:F1 (bestätigt) `crates/companion-core/src/draft.rs:84-93`, `crates/companion-core/src/draft_board/session… | Wiederholte JS-Truthiness zentralisieren || deckt sich mit truthy-Befund
- [WAVE2-JS] DC-core-cards-kimi-p1:F4 (bestätigt) `crates/companion-core/src/draft.rs:95-113`; Vergleichsstelle: `crates/companion-core/src/… | Zwei Implementierungen der JS-String-Konvertierung können eine gemeinsame Hilfsfunktion nutzen || js_string draft.rs:95 und settings_model.rs:244 nahezu gleich (nur Zahl-Fallback unterscheidet sich)
- [CHECK] DC-core-cards-muse:F7 (abgeschwächt) crates/companion-core/src/draft.rs:164-765 (BotDuo, ScopedMatchups, WinRate, LaneOpponent,… | Sammel-Finding – zahlreiche `pub`-Items nur crate-intern oder nur in der Eigen-Datei genutzt || Sichtbarkeit-Sammelliste nicht einzeln geprüft; draft-Typen werden von session.rs/banner.rs/rec_model genutzt -> höchstens pub(crate), Compiler beider Workspaces
- [WAVE2-JS] DUP-cross-crate-muse-p3:F9 (bestätigt) crates/companion-core/src/draft.rs:95, crates/companion-core/src/settings_model.rs:243, cr… | JS-`String(value)` zweimal implementiert plus `Option`-Variante || deckt sich mit T4 (js_string draft.rs/settings_model.rs)

### crates/companion-core/src/draft/live_matchup.rs
- [CHECK] DC-core-cards-kimi-p1:F2 (bestätigt) `crates/companion-core/src/draft/live_matchup.rs:188-210` | `live_matchup::key` wird ausschließlich vom Golden-Dispatcher aufgerufen || live_matchup::key nur tests/draft.rs
- [CHECK] DC-core-cards-muse:F4 (bestätigt) crates/companion-core/src/draft/live_matchup.rs:210-228 | `live_matchup::key()` hat keinen Produktaufrufer || deckt sich mit T1 (live_matchup::key nur Golden tests/draft.rs)

### crates/companion-core/src/draft_board.rs
- [CHECK] DUP-cross-crate-sol-p3:F9 (abgeschwächt) - `crates/companion-core/src/draft_board.rs:17` - `crates/companion-core/src/live_board.rs… | Testexklusive Oracle-Replays liegen im normalen Core-Modulbaum und duplizieren Replay-Plumbing || = Oracle-Replay-Module (T1), crate-übergreifend über Test-Features genutzt: verschieben, nicht löschen
- [CHECK] DC-core-cards-terra:F1 (abgeschwächt) `crates/companion-core/src/draft_board.rs:17`, `crates/companion-core/src/draft_board/scri… | Golden-Replay-Module werden auch für Produktbuilds exportiert || script-Module nur von Tests/Goldens genutzt (inkl. app/tests/live_*_ssr.rs crate-übergreifend) -> Verschieben braucht gemeinsamen Test-Support; Einsparung im Binary, nicht im Repo
- [CHECK] DUP-core-a-terra:F7 (abgeschwächt) `crates/companion-core/src/draft_board.rs:17`, `crates/companion-core/src/draft_board/scri… | Oracle-Replay-Module werden auch als Produktcode kompiliert || script-Module werden cross-crate von Tests genutzt; nur via Feature/test-support lösbar
- [CHECK] FE-core-views-terra:F2 (abgeschwächt) `crates/companion-core/src/draft_board.rs:17`; `crates/companion-core/src/draft_board/scri… | Oracle-Replay-Module als gemeinsame Test-Infrastruktur auslagern || Einsparung 1176 überzeichnet: Code wird verschoben, nicht gelöscht; nur Produkt-Build-Größe sinkt; cross-crate Testnutzung
- [CHECK] DC-core-cards-kimi-p1:F1 (abgeschwächt) `crates/companion-core/src/draft_board.rs:18`; `crates/companion-core/src/draft_board/scri… | Draft-Replay-Treiber und zwei zugehörige Methoden sind reine Testinfrastruktur || = script-Module (cross-crate Testnutzung, nur per Feature lösbar)
- [CHECK] DC-core-cards-kimi-p1:F5 (bestätigt) `crates/companion-core/src/draft_board.rs:24-30`; `crates/companion-core/src/live_board.rs… | 18 Root-Re-exports haben keine Konsumenten || Stichprobe: banner_matchup/second_line/MatchContext ohne Nutzung über Re-Export; Hygiene, 0 Logik

### crates/companion-core/src/draft_board/script.rs
- [CHECK] DC-core-cards-muse:F6 (bestätigt) crates/companion-core/src/draft_board/script.rs:1-420, crates/companion-core/src/live_boar… | Oracle-Script-Module (~1.176 Zeilen) sind Test-Harness, aber als `pub` im Produkt-Lib || deckt sich mit T1 (draft_board/live_board script.rs Test-Harness, auch von App-SSR-Tests genutzt -> Test-Feature, kein Löschen)
- [CHECK] DC-core-cards-muse:F9 (bestätigt) crates/companion-core/src/draft_board/script.rs:157-211, crates/companion-core/src/live_bo… | `result_of`/`wait_result` und `take()` in beiden Script-Harnesses doppelt || result_of/wait_result in beiden Script-Harnesses gleich; Testinfrastruktur
- [OK] Q-core-muse:F4 (bestätigt) crates/companion-core/src/draft_board/script.rs:157-211, crates/companion-core/src/live_bo… | Oracle-Script-Harness in draft_board und live_board ist weitgehend kopiert || Oracle-Script-Harness in draft_board/script.rs und live_board/script.rs (jscpd, 4 Paare).
- [CHECK] DUP-cross-crate-muse-p3:F11 (bestätigt) crates/companion-core/src/draft_board/script.rs:157-219, crates/companion-core/src/live_bo… | Script-Replay-Harnesses `draft_board::script` und `live_board::script` duplizieren Request-Drain und `result_o… || wie DC-core-cards-muse F9
- [CHECK] DUP-core-a-muse:F5 (bestätigt) crates/companion-core/src/draft_board/script.rs:21-219, crates/companion-core/src/live_boa… | Zwei Script-Runner (`draft_board/script.rs` ↔ `live_board/script.rs`) teilen Konstanten, Ergebnis-Helfer und R… || deckt sich mit DC-core-cards-muse F9 (Script-Runner-Teile, Test-Harness)
- [CHECK] FE-core-views-muse:F3 (bestätigt) crates/companion-core/src/draft_board/script.rs:21-24, crates/companion-core/src/draft_boa… | Oracle-Script-Runner (draft_board vs. live_board) duplizieren Request-/Effekt-Übernahme und Konstanten || Deckt sich mit Q-core F4.

### crates/companion-core/src/draft_board/session.rs
- [CHECK] DC-core-cards-kimi-p1:F3 (abgeschwächt) `crates/companion-core/src/draft_board/session.rs:194`; `crates/companion-core/src/draft_b… | `LiveRec::unavailable` ist ein ungelesener Spiegel des bereits ausgegebenen Signals || live_unavailable nur von Tests gelesen (Produkt-Treffer sind gleichnamige Strings); test-only Getter, Feld spiegelt Signal

### crates/companion-core/src/item_status.rs
- [CHECK] DUP-cross-crate-muse-p3:F12 (bestätigt) crates/companion-core/src/item_status.rs:21,24, crates/companion-core/src/overlay/next_buy… | TTL-/Backoff-Konstanten (60s/6h) in drei Einheiten und drei Modulen deklariert; `VERSION_TTL` tot || TTL-Konstanten verteilt, VERSION_TTL tot (DC-core-ov-muse F2)

### crates/companion-core/src/items.rs
- [WAVE2-JS] DC-core-models-kimi-p1:F3 (bestätigt) `crates/companion-core/src/items.rs:29-39`; `crates/companion-core/src/builds_model.rs:637… | Acht identische JS-Truthiness-Implementierungen zentralisieren || = truthy-Duplikate (8 Kopien)
- [WAVE2-JS] DUP-core-b-muse:F1 (bestätigt) crates/companion-core/src/items.rs:29-56, crates/companion-core/src/trends/view.rs:24-55, … | JS-Wertprimitive (truthy, Number, String, Whitespace, JS-Datumsgrenze) vielfach neu implementiert || deckt sich mit T4 (JS-Primitive)
- [WAVE2-JS] DUP-cross-crate-muse-p3:F2 (bestätigt) crates/companion-core/src/items.rs:43, crates/companion-core/src/draft.rs:71 (mit `string_… | JS-`Number(value)`-Koersion siebenmal nachgebaut, String-Parser und Bool/Array-Behandlung divergieren || deckt sich mit T4 (Number-Koersion)

### crates/companion-core/src/live_board/dashboard.rs
- [OK] DC-core-cards-kimi-p2:F6 (abgeschwächt) `crates/companion-core/src/live_board/dashboard.rs:233`, `crates/companion-core/src/live_b… | Zehn ausschließlich intern verwendete Rust-Items sind unnötig `pub` || Sichtbarkeitshygiene
- [CHECK] DC-core-cards-kimi-p2:F4 (bestätigt) `crates/companion-core/src/live_board/dashboard.rs:603-610`, `crates/companion-core/src/ov… | Zwei Zustands-Getter ohne jeden Aufrufer || dragging_now 0 Refs; ControlState::preview_on() ohne Aufrufer (Feld wird intern genutzt)
- [OK] ARCH-core-terra:F1 (bestätigt) `crates/companion-core/src/live_board/dashboard.rs:606-609`, `crates/companion-core/src/ov… | Drei ungenutzte Produktions-Exporte entfernen || = DUP-core-a F5 (0 Refs)
- [OK] DC-core-cards-terra:F2 (bestätigt) `crates/companion-core/src/live_board/dashboard.rs:606-609`, `crates/companion-core/src/ov… | Zwei unreferenzierte Zustands-Getter || dragging_now/is_disposed: 0 Referenzen überhaupt
- [OK] FE-core-views-terra:F1 (bestätigt) `crates/companion-core/src/live_board/dashboard.rs:606-609`; `crates/companion-core/src/ov… | Zwei unbenutzte Zustandsabfragen entfernen || 0 Refs
- [CHECK] DUP-core-a-terra:F5 (bestätigt) `crates/companion-core/src/live_board/dashboard.rs:607-609`, `crates/companion-core/src/ov… | Drei unreferenzierte interne Exporte || dragging_now/is_disposed/VERSION_TTL 0 Refs
- [CHECK] Q-core-terra:F1 (abgeschwächt) `crates/companion-core/src/live_board/dashboard.rs:607-609`, `crates/companion-core/src/re… | Zwei tatsächlich ungenutzte Zustands-Accessor entfernen || dragging_now 0 Refs (bestätigt); DetailPage::requested wird aber von companion-app remount_tests.rs:323 genutzt -> test-only, nicht ungenutzt
- [CHECK] DC-core-cards-muse:F1 (bestätigt) crates/companion-core/src/live_board/dashboard.rs:607, crates/companion-core/src/overlay_c… | Drei nie aufgerufene Getter || dragging_now, is_disposed, preview_on()-Getter: jeweils nur Definition, kein Aufrufer (Feld preview_on wird intern gelesen)
- [CHECK] DUP-core-a-muse:F9 (bestätigt) crates/companion-core/src/live_board/dashboard.rs:607, crates/companion-core/src/overlay_c… | Drei tote `pub`-Items ohne einen einzigen Aufrufer (repo-weit) || deckt sich mit DC-core-cards-muse F1 / DC-core-ov-muse F2 (dragging_now, is_disposed, VERSION_TTL)
- [CHECK] FE-core-views-muse:F1 (bestätigt) crates/companion-core/src/live_board/dashboard.rs:607-609, crates/companion-core/src/overl… | Tote Getter und nur von Tests genutzte Helfer in core || Deckt sich mit den bestätigten Befunden dragging_now, is_disposed, preview_on und has_details.

### crates/companion-core/src/live_board/mayhem.rs
- [OK] DC-core-cards-terra:F4 (bestätigt) `crates/companion-core/src/live_board/mayhem.rs:289-308`, `crates/companion-core/src/rec_m… | Identische JSON-Zahlkonvertierung an zwei Produktstellen || jscpd 19-Z.-Klon mayhem.rs:290-308 <-> matchups.rs:56-74
- [WAVE2-JS] FE-core-views-terra:F4 (bestätigt) `crates/companion-core/src/live_board/mayhem.rs:289-308`; `crates/companion-core/src/overl… | Identische JSON-Konvertierungshelfer zusammenführen || = truthy/number-Duplikate
- [WAVE2-JS] DC-core-cards-kimi-p2:F3 (bestätigt) `crates/companion-core/src/live_board/mayhem.rs:290-308` | JS-`Number`-Konvertierung identisch in Mayhem und Matchups implementiert || = number()-Duplikat
- [OK] DUP-core-a-terra:F2 (bestätigt) `crates/companion-core/src/live_board/mayhem.rs:290-308`, `crates/companion-core/src/rec_m… | Zwei identische Number-Konvertierungen zusammenführen || number() mayhem.rs/matchups.rs identisch

### crates/companion-core/src/live_board/script.rs
- [CHECK] DC-core-cards-kimi-p2:F1 (abgeschwächt) `crates/companion-core/src/live_board/script.rs:260-278`, `crates/companion-core/src/live_… | Request-Buchhaltung und Antwortdekodierung der Replay-Skripte doppelt gepflegt || Duplikat innerhalb Test-Replay-Skript (script.rs), betrifft nur Testinfrastruktur

### crates/companion-core/src/profile.rs
- [CHECK] DC-core-rest-kimi-p1:F6 (bestätigt) `crates/companion-core/src/profile.rs:757-771` | `profile::pool_matches` dupliziert den produktiven Pool-Filter || pool_matches nur 1 Test-Ref (= terra F1)
- [CHECK] DC-core-rest-terra:F1 (bestätigt) `crates/companion-core/src/profile.rs:760-771` | Champion-Pool-Test prüft einen ungenutzten Parallelpfad || pool_matches nur 1 Test-Ref
- [CHECK] DC-core-rest-muse:F5 (bestätigt) crates/companion-core/src/profile.rs:760-771 | `pool_matches` – tote Duplikat-Filterlogik || pool_matches nur tests/profile.rs, Produkt filtert in profile_pool.rs selbst

### crates/companion-core/src/profile_collection/collator.rs
- [CHECK] DC-core-rest-kimi-p1:F7 (abgeschwächt) `crates/companion-core/src/profile_collection/collator.rs:38-43` | Überschüssige öffentliche Collection-API || Collator::root() ist ein argumentloser 3-Zeilen-Konstruktor (Kimi-Signatur falsch); Ersatz durch for_names(None, empty) spart kaum und liest schlechter. Nur Reexport champion_name (mod.rs:20) ohne Nutzer außerhalb des Mo…

### crates/companion-core/src/profile_collection/view.rs
- [CHECK] DUP-core-b-muse:F10 (bestätigt) crates/companion-core/src/profile_collection/view.rs:855-945 (Kategorien Icons/Wards/Emote… | hits_text-Template dreimal und Gruppenbau zweimal in profile_collection/view.rs || hits_text-Template 3× in profile_collection/view.rs (Icons/Wards/Emotes), Gruppenbau 2×

### crates/companion-core/src/profile_history/cache.rs
- [OK] DC-core-rest-kimi-p2:F1 (bestätigt) `crates/companion-core/src/profile_history/cache.rs:77-84` | `InsertionCache::len` und `is_empty` sind vollständig ungenutzt || InsertionCache::len/is_empty (cache.rs:77-84) ohne Aufrufer in App (state.rs:139/177 nutzt Cache ohne len) und Tests; is_empty existiert evtl. nur für clippy len_without_is_empty -> beide gemeinsam entfernen

### crates/companion-core/src/profile_history/runes.rs
- [CHECK] DUP-core-b-muse:F11 (abgeschwächt) crates/companion-core/src/profile_history/runes.rs:131-155 | Primär-/Sekundär-Runen-Mini-Schleifen in runes_preview dupliziert || Primär-/Sekundär-Runen-Schleifen ähnlich; ~10 Zeilen

### crates/companion-core/src/profile_history/time.rs
- [OK] DUP-cross-crate-muse-p3:F14 (bestätigt) crates/companion-core/src/profile_history/time.rs:11, crates/companion-core/src/profile_ov… | `MAX_DATE_MS` (8.64e15) dreimal als Literal deklariert || MAX_DATE_MS 3× (clock.rs:7, time.rs:11, jungle_route.rs:33) -> eine Konstante

### crates/companion-core/src/profile_overview/accounts.rs
- [CHECK] DC-core-rest-kimi-p2:F4 (abgeschwächt) `crates/companion-core/src/profile_overview/accounts.rs:117-132` und `crates/companion-cor… | Favoriten und zuletzt verwendete Konten duplizieren denselben PUUID-Filter || = Account-Listen Validierungs-/Dedup-Pipeline (DUP-core-b-terra F4, abgeschwächt)
- [OK] DUP-core-b-terra:F4 (abgeschwächt) `crates/companion-core/src/profile_overview/accounts.rs:119-133`, `crates/companion-core/s… | Account-Listen teilen dieselbe Validierungs- und Deduplizierungspipeline || kleine dateiinterne Doppelung, ~8 Zeilen
- [CHECK] DUP-cross-crate-muse-p3:F16 (bestätigt) crates/companion-core/src/profile_overview/accounts.rs:119-132 und :186-199 | Puuid-Dedup-Filter in `favorite_accounts` und `recent_accounts` wortgleich || wie DC-core-rest-muse F11
- [OK] DC-core-rest-muse:F11 (bestätigt) crates/companion-core/src/profile_overview/accounts.rs:119-132, crates/companion-core/src/… | Doppelte Dedup-Filter in `favorite_accounts`/`recent_accounts` || Dedup-Filter favorite_accounts/recent_accounts identisch (jscpd, ~13 Zeilen)
- [CHECK] DUP-core-b-muse:F7 (bestätigt) crates/companion-core/src/profile_overview/accounts.rs:119-132, crates/companion-core/src/… | Dedup-nach-gültiger-Puuid-Filter in favorite_accounts und recent_accounts kopiert || deckt sich mit DC-core-rest-muse F11

### crates/companion-core/src/profile_overview/mod.rs
- [WAVE2-JS] DC-core-rest-kimi-p2:F3 (bestätigt) `crates/companion-core/src/profile_overview/mod.rs:48-67`; gemeinsame vorhandene Implement… | Die ECMAScript-Whitespace-Tabelle ist doppelt implementiert || = ECMAScript-Whitespace (T4)
- [WAVE2-JS] DC-core-rest-terra:F7 (bestätigt) `crates/companion-core/src/profile_overview/mod.rs:49-67`; Referenz: `crates/companion-cor… | Derselbe ECMAScript-Whitespace-Satz ist zweimal ausgeschrieben || Sogar drei Kopien: profile_overview/mod.rs:51, draft.rs:29 (je is_js_space) und context.rs:26 is_js_whitespace
- [WAVE2-JS] DC-core-rest-muse:F9 (bestätigt) crates/companion-core/src/profile_overview/mod.rs:51-65 | Duplizierte JS-Whitespace-Tabelle in `profile_overview` || deckt sich mit T4 (ECMAScript-Whitespace 2×)

### crates/companion-core/src/profile_overview/ranks.rs
- [CHECK] DC-core-rest-muse:F10 (abgeschwächt) crates/companion-core/src/profile_overview/ranks.rs:17-51, crates/companion-core/src/profi… | Duplizierte Serde-Feldblöcke in `RankedEntry`/`SeasonRank` || RankedEntry/SeasonRank teilen serde-Feldblöcke; Zusammenlegung über flatten ändert ggf. JSON-Form -> nur mit Roundtrip-Test, Naht

### crates/companion-core/src/profile_overview/sidebar.rs
- [CHECK] DC-core-rest-kimi-p2:F2 (bestätigt) `crates/companion-core/src/profile_overview/sidebar.rs:247-253`; `crates/companion-core/sr… | Drei interne `pub`-Helfer haben ausschließlich Testkonsumenten || recap_model (sidebar.rs:247), RowView::expandable (row.rs:183), Field::is_some (field.rs:35) nur Testkonsumenten; recap_model = DC-core-rest-terra F2
- [CHECK] DC-core-rest-muse:F6 (bestätigt) crates/companion-core/src/profile_overview/sidebar.rs:247-252 | `recap_model` (Roh-JSON-Zwilling) ohne Produktaufrufer || recap_model nur tests/profile_overview.rs; Produkt nutzt recap_model_of_rows

### crates/companion-core/src/rec_model.rs
- [OK] DC-core-models-kimi-p2:F3 (bestätigt) `crates/companion-core/src/rec_model.rs:43-65`, `crates/companion-core/src/rec_model/rende… | Tote `HOSTS`-Konstante und unnötig öffentliche `rec_model`-Hilfen || HOSTS: nur Definition + Re-Export (rec_model.rs:56), kein Leser. Re-Export-Kürzungen = Sichtbarkeitshygiene (T12)

### crates/companion-core/src/rec_model/head.rs
- [OK] DUP-core-b-terra:F5 (bestätigt) `crates/companion-core/src/rec_model/head.rs:25-34`, `crates/companion-core/src/rec_model/… | Rollen-Übersetzung im Recommendation-Modul nur einmal definieren || role_key in rec_model/head.rs:25 und matchups.rs:44
- [OK] Q-core-terra:F5 (bestätigt) `crates/companion-core/src/rec_model/head.rs:25-35`, `crates/companion-core/src/rec_model/… | Identische Rollen- und JSON-Zahlkonvertierung an zwei Stellen pflegen || = role_key/number-Duplikate
- [OK] DUP-core-a-muse:F10 (bestätigt) crates/companion-core/src/rec_model/head.rs:25-34, crates/companion-core/src/rec_model/mat… | `role_key`-Tabellen dreimal kopiert (rec_model/head, rec_model/matchups, trends/view) + `role_label` in banner || deckt sich mit T4 (role_key); trends/view nutzt englische Labels statt i18n-Keys -> nicht identisch
- [CHECK] DUP-core-b-muse:F2 (bestätigt) crates/companion-core/src/rec_model/head.rs:25-36, crates/companion-core/src/rec_model/mat… | `role_key` in rec_model/head.rs und rec_model/matchups.rs wortgleich dupliziert || deckt sich mit T4 (role_key 2×)
- [CHECK] Q-core-muse:F3 (bestätigt) crates/companion-core/src/rec_model/head.rs:25-36, crates/companion-core/src/rec_model/mat… | Kleine Duplikate: `role_key`-Match, `asset_version()`-Fallback, Test-`store()`-Helfer || role_key, asset_version-Fallback und Test-store sind kleine Duplikate (laut Muse gelesen und gegrept).
- [WAVE2-JS] DC-core-models-muse:F6 (bestätigt) crates/companion-core/src/rec_model/head.rs:25-37, crates/companion-core/src/rec_model/mat… | Identische Kleinst-Helfer doppelt: `role_key` ×2 und JS-Wahrheitstest ×2 || deckt sich mit T4 (role_key 2×, truthy 8×)

### crates/companion-core/src/rec_model/matchups.rs
- [CHECK] DC-core-models-kimi-p2:F2 (bestätigt) `crates/companion-core/src/rec_model/matchups.rs:44-74`, `crates/companion-core/src/rec_mo… | Exakte Duplikate der Rollen- und JS-Number-Konvertierung || = role_key/number-Duplikate (T4)
- [OK] DUP-core-b-terra:F2 (bestätigt) `crates/companion-core/src/rec_model/matchups.rs:56-74`, `crates/companion-core/src/trends… | Identische eingeschränkte `Number`-Konvertierung teilen || number() in mayhem.rs:290 und matchups.rs:56 (jscpd); trends/view.rs:40 dritte Kopie laut Worker

### crates/companion-core/src/rec_model/render.rs
- [E3-TEST] DC-core-models-muse:F9 (abgeschwächt) crates/companion-core/src/rec_model/render.rs:273-274, crates/companion-core/src/champs_mo… | Zwei Konstanten ohne Produktnutzen (`HOSTS`, `MAYHEM_VISIBLE_CARDS`) || HOSTS: nur Definition + Re-Export, tot bestätigt; MAYHEM_VISIBLE_CARDS wird in tests/champs_model_rules.rs gegen CSS geprüft (Kopplungstest) -> bleibt, E3

### crates/companion-core/src/trends.rs
- [CHECK] DC-core-models-terra:F2 (bestätigt) `crates/companion-core/src/trends.rs:258-348` | Separater Trends-Controller wird nur vom Golden-Test ausgeführt || TrendsController nur core/tests/profile.rs:234; default_context nur vom Controller
- [OK] DC-core-models-kimi-p2:F1 (bestätigt) `crates/companion-core/src/trends.rs:261-349`, `crates/companion-core/src/trends.rs:479-49… | Alt-Trends-Controller und Label-Helfer leben nur für den Golden-Harness || = DC-core-models-terra F2/F3 (TrendsController/default_context/game_length_label nur Golden-Harness core/tests/profile.rs)
- [CHECK] DC-core-models-terra:F3 (bestätigt) `crates/companion-core/src/trends.rs:478-492` | Test-Golden formatiert Spieldauer über einen separaten Export || game_length_label 0 Prod-Refs, 6 Test-Refs
- [CHECK] DC-core-models-muse:F1 (bestätigt) crates/companion-core/src/trends.rs:261-339 | `TrendsController` (+ `default_context`) wird nur vom Golden-Test benutzt, Produkt nutzt `TrendsPage` || deckt sich mit T1 (TrendsController nur tests/profile.rs); Golden-Harness -> Test-Feature statt Löschung
- [CHECK] DUP-cross-crate-muse-p3:F7 (bestätigt) crates/companion-core/src/trends.rs:41, crates/companion-core/src/rec_model/head.rs:25, cr… | Rollen-Normalisierung und `role_key` dupliziert, kleine semantische Divergenz im Banner || deckt sich mit T4 (role_key, normalize_role)
- [CHECK] DUP-core-b-muse:F3 (bestätigt) crates/companion-core/src/trends.rs:41-49, crates/companion-core/src/context.rs:46-57 | `trends::normalize_role` ist eine wortgleiche Kopie von `context::normalize_role` || deckt sich mit T4 (normalize_role 2× trends/context)

### crates/companion-core/src/trends/chart.rs
- [CHECK] DC-core-models-terra:F5 (bestätigt) `crates/companion-core/src/trends/chart.rs:27-28` | Hover-Radius-Konstante beschreibt nur die alte Chart-Testkonfiguration || POINT_HOVER_RADIUS nur Tests
- [CHECK] DC-core-models-kimi-p3:F2 (bestätigt) `crates/companion-core/src/trends/chart.rs`:184-187,287-314; `crates/companion-core/src/tr… | Entbehrliche Chart-Wrapper und nur von Unit-Tests genutzte `geometry` || ChartSpec::layout()/geometry() ohne Produktaufrufer (App nutzt geometry_at/layout_at); y_bounds ist produktiv (view.rs:302), dort nur Inline-Kosmetik. Klein (~13 Z.)

### crates/companion-core/src/trends/page.rs
- [CHECK] DC-core-models-kimi-p3:F3 (bestätigt) `crates/companion-core/src/trends/page.rs`:161-173,307-311 | `TrendsPage`-Inspektions- und Restore-API nur für Tests || TrendsPage::restore nur tests/trends_view.rs:420; App nutzt restore_in_page (champs/trends/mod.rs:393). context()/seq() nur remount_tests.rs

### crates/companion-core/src/trends/view.rs
- [WAVE2-JS] DC-core-models-kimi-p3:F4 (bestätigt) `crates/companion-core/src/trends/view.rs`:24-33; `crates/companion-core/src/trends/page.r… | Dreifache JS-Truthiness-Implementierung statt vorhandenem Core-Helfer || = truthy-Duplikat (T4)
