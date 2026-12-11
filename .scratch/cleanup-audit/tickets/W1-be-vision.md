# Ticket W1-be-vision

## Owned paths
- `crates/companion-backend/src/augment_capture.rs`
- `crates/companion-backend/src/augment_overlay.rs`
- `crates/companion-backend/src/augment_picks.rs`
- `crates/companion-backend/src/augment_selection.rs`
- `crates/companion-backend/src/augment_vision.rs`
- `crates/companion-backend/src/jungle_capture.rs`
- `crates/companion-backend/src/jungle_estimator.rs`
- `crates/companion-backend/src/jungle_map.rs`
- `crates/companion-backend/src/jungle_objectives.rs`
- `crates/companion-backend/src/jungle_route.rs`
- `crates/companion-backend/src/jungle_tracker.rs`
- `crates/companion-backend/src/jungle_vision.rs`
- `crates/companion-backend/src/loadscreen_manager.rs`
- `crates/companion-backend/src/relic_tracker.rs`
- `crates/companion-backend/src/relic_vision.rs`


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
Write `.scratch/cleanup-audit/reports/W1-be-vision.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-18** — orchestrator decision: only the parts that live in your paths (`is_lane` never read).
  - Kategorie: Backend
  - Datei:Zeile: resolver.rs:220 ↔ season_archive.rs:232 (+augment_catalog.rs:181); jungle_map.rs:654; augment_provider.rs:25-44
  - Beschreibung: Kleine Interna: Keyed-Lock doppelt, Feld `is_lane` nie gelesen, toter Parameter `_variant`
  - Nachweis: Körpervergleich, rg
  - Empfehlung: `KeyedLocks`-Utility; Feld entfernen; getrennte Konstruktoren (Slug-Guard bleibt)
  - notwendige Tests: resolver-, season_archive-, jungle_map-, augment_provider-Tests
  - Quell-IDs: BE-11, BE-19, BE-20
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- NOTE: `scoreboard_probe.rs` is owned by another ticket; do not edit it.

## Findings by file (70 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### (location not given: find by symbol)
- [OK] DC-be-jungle-kimi-p2:F1 (bestätigt)  | Vier ungenutzte Accessor-Methoden in `jungle_vision` || = DC-be-jungle-terra F1/F2 und DUP-cross-crate-sol-p2s3 F5 (Template::name/icon_size/variant_count, Detector::icon_size ohne Prod-Aufrufer)
- [OK] DC-be-jungle-kimi-p1:F1 (bestätigt)  | Konstante wird ausschließlich durch eine No-op-Anweisung referenziert || NO_PRIOR_SIZE_FRAC (jungle_capture.rs:25) nur durch 'let _ = NO_PRIOR_SIZE_FRAC;' (:167) referenziert -> unterdrückte dead-code-Warnung (neu)
- [CHECK] DC-be-jungle-kimi-p1:F3 (bestätigt)  | `NodeInfo::is_lane` wird gespeichert, aber niemals gelesen || Feld NodeInfo::is_lane (jungle_map.rs:654) nur geschrieben (:772/:793); ':796 if is_lane' liest die lokale Variable, kein '.is_lane'-Zugriff im Repo (neu)
- [CHECK] DC-be-jungle-kimi-p1:F6 (bestätigt)  | `Calibration` besitzt eine ungenutzte IPC-artige Serde-Form || Calibration (jungle_capture.rs:103) wird nur in CalibrationProposal kopiert, nicht serialisiert; Derive+serde-Attribut entbehrlich, Compiler sichert ab. Nutzen gering

### crates/companion-backend/src/augment_capture.rs
- [OK] DC-be-augment-kimi-p1:F1 (bestätigt) `crates/companion-backend/src/augment_capture.rs`:585-590 | `Ocr::lines` ist ein unbenutzter Wrapper || Ocr::lines (augment_capture.rs:585, Datei cfg(windows)) reiner Wrapper auf lines_cancellable, keine Aufrufer im Repo; Entfernung nur mit Windows-Clippy (gates.sh win) belegen
- [CHECK] Q-be-vision-muse:F6 (bestätigt) crates/companion-backend/src/augment_capture.rs:580-588 | Toter OCR-Wrapper `Ocr::lines` und nur dateiintern genutztes `max_dimension` || Ocr::lines ist tot (schon bestätigt). max_dimension wird nur dateiintern genutzt, also nur Sichtbarkeit.
- [CHECK] DC-be-augment-muse:F3 (bestätigt) crates/companion-backend/src/augment_capture.rs:585-589 | `Ocr::lines` wird nirgends aufgerufen (auch nicht von Tests) || Ocr::lines (augment_capture.rs:586) ohne Aufrufer; Produkt nutzt lines_cancellable
- [CHECK] BE-augment-relic-muse:F2 (abgeschwächt) crates/companion-backend/src/augment_capture.rs:586-589, crates/companion-backend/src/augm… | Toter OCR-Wrapper `Ocr::lines` und Wegwerf-Wrapper `slots_complete` || Ocr::lines ist tot (schon von DC-be-augment bestätigt). slots_complete hat einen Produktivaufrufer und drei Testaufrufer; es inline zu ersetzen ist reine Stilfrage.

### crates/companion-backend/src/augment_picks.rs
- [OK] DUP-backend-a-terra:F5 (bestätigt) `crates/companion-backend/src/augment_picks.rs:82-96`, `crates/companion-backend/src/augme… | Gemeinsame EOG-Spielerabbildung doppelt || zwei PlayerPicks-Konstruktionen in augment_picks.rs
- [OK] DC-be-augment-kimi-p1:F2 (bestätigt) `crates/companion-backend/src/augment_picks.rs`:82-96, `crates/companion-backend/src/augme… | Arena- und Mayhem-Pfade konstruieren `PlayerPicks` doppelt || PlayerPicks-Aufbau augment_picks.rs:82-96 ≡ :120-133 (jscpd 14 Z.); kleiner Helfer
- [CHECK] DC-be-augment-muse:F4 (abgeschwächt) crates/companion-backend/src/augment_picks.rs:154, crates/companion-backend/src/augment_pr… | Zu weite `pub`-Sichtbarkeit mehrerer nur intern/testweise genutzter Items || Sichtbarkeit-Sammelliste, Compiler-Lauf nötig
- [CHECK] DUP-cross-crate-muse-p2s1:F10 (bestätigt) crates/companion-backend/src/augment_picks.rs:66-110, crates/companion-backend/src/augment… | `PlayerPicks`-Bau in beiden EOG-Zweigen dupliziert (`augment_picks`) || wie DC-be-augment-muse F7
- [CHECK] BE-augment-relic-muse:F7 (bestätigt) crates/companion-backend/src/augment_picks.rs:82-95 und crates/companion-backend/src/augme… | Duplizierte PlayerPicks-Konstruktion in beiden EOG-Zweigen (Arena/Mayhem) || augment_picks.rs:82-95 und 120-133: die PlayerPicks-Konstruktion ist wortgleich (gelesen).
- [OK] DC-be-augment-muse:F7 (bestätigt) crates/companion-backend/src/augment_picks.rs:82-96, crates/companion-backend/src/augment_… | Duplizierte `PlayerPicks`-Konstruktion in `picks_from_eog` (Arena- und Mayhem-Zweig) || PlayerPicks-Konstruktion Arena/Mayhem bis auf ids gleich (jscpd)

### crates/companion-backend/src/augment_selection.rs
- [CHECK] DUP-backend-a-muse:F9 (bestätigt) crates/companion-backend/src/augment_selection.rs:170-181, crates/companion-backend/src/au… | Provider-URL für Augment-Tiers zweimal gebaut (selection::source_url vs. augment_provider::Context) || deckt sich mit T5 (Augment-Quell-URL iesdev 2×)
- [CHECK] DUP-cross-crate-muse-p2s1:F7 (bestätigt) crates/companion-backend/src/augment_selection.rs:170-182, crates/companion-backend/src/au… | Mode→String- und Provider-URL-Abbildung verstreut und dubletter Source-of-Truth || deckt sich mit T5 (Augment-Quell-URL 2×)
- [CHECK] DUP-cross-crate-muse-p2s1:F9 (bestätigt) crates/companion-backend/src/augment_selection.rs:63-75, crates/companion-backend/src/augm… | Zwei identische `Rect`-Typen (Selection-JSON vs. Vision-Geometrie) || wie DUP-backend-a-muse F8 (Rect 2×)

### crates/companion-backend/src/augment_vision.rs
- [CHECK] BE-augment-relic-terra:F2 (bestätigt) `crates/companion-backend/src/augment_vision.rs:362-373`, `:397-411`, `:607-644` | Historischer ID-Cutoff lebt nur für alte Katalogtests weiter || deckt sich mit DC-Befund augment_in_mode/catalog_for_mode
- [CHECK] DC-be-augment-terra:F1 (bestätigt) `crates/companion-backend/src/augment_vision.rs:362-373`, `crates/companion-backend/src/au… | Historischen ID-Grenzfilter durch realitätsnahe Testkataloge ersetzen || catalog_for_mode 0 Prod-Refs (nur Testmodul :619ff); augment_in_mode nur von catalog_for_mode genutzt
- [E3-TEST] DC-be-augment-kimi-p2:F1 (bestätigt) `crates/companion-backend/src/augment_vision.rs:365-373`, `crates/companion-backend/src/au… | Überholter ID-1000-Modusfilter und sein veralteter Regressionstest || = DC-be-augment-terra F1 (catalog_for_mode/augment_in_mode 0 Prod-Refs, Laufzeit nutzt catalog_from_mode_metadata). Kimi-Vorschlag, den Test mode_split_resolves_recorded_duplicate_names zu löschen, nur mit deiner Freigab…
- [CHECK] Q-be-vision-terra:F4 (bestätigt) `crates/companion-backend/src/augment_vision.rs:366-373`, `:397-411`; Tests `:618-644` | Historischer ID-basierter Augment-Katalogpfad ist nur noch Testcode || = augment_in_mode/catalog_for_mode
- [CHECK] DC-be-augment-kimi-p2:F2 (bestätigt) `crates/companion-backend/src/augment_vision.rs:43-49`, `crates/companion-backend/src/augm… | Zwei nur von Tests benutzte Komfort-Wrapper um produktiv genutzte APIs || = DC-be-augment-terra F2 (packed_bgra/card_frames nur cfg(test))
- [CHECK] Q-be-vision-terra:F5 (bestätigt) `crates/companion-backend/src/augment_vision.rs:44-48`, `:266-274` | Reine Test-Wrapper aus der Vision-Produktions-API entfernen || = packed_bgra/card_frames
- [CHECK] BE-augment-relic-terra:F3 (bestätigt) `crates/companion-backend/src/augment_vision.rs:44-48`, `:266-274`, `:493-524` | Zwei produktiv ungenutzte Vision-Wrapper können in Tests entfallen || packed_bgra/card_frames nur Tests
- [CHECK] DC-be-augment-terra:F2 (bestätigt) `crates/companion-backend/src/augment_vision.rs:44-48`, `:266-275` | Zwei reine Test-Wrapper aus der Produktions-API nehmen || packed_bgra/card_frames nur in cfg(test)-Modul aufgerufen
- [CHECK] DUP-cross-crate-muse-p2s1:F4 (bestätigt) crates/companion-backend/src/augment_vision.rs:266-273, crates/companion-backend/src/augme… | Drei `pub`-Wrapper/Helfer ohne Produktaufrufer (`card_frames`, `Ocr::lines`, `ReemitFilter::unregister`) || deckt sich mit DC-be-augment-muse F2/F3 und ReemitFilter (T3)
- [CHECK] DC-be-augment-muse:F1 (bestätigt) crates/companion-backend/src/augment_vision.rs:362-372, crates/companion-backend/src/augme… | Historischer ID-Modus-Filter `augment_in_mode`/`catalog_for_mode` nur noch von Tests benutzt || augment_in_mode/catalog_for_mode nur Definition + cfg(test)-Modul in augment_vision.rs
- [CHECK] Q-be-vision-muse:F4 (bestätigt) crates/companion-backend/src/augment_vision.rs:366-373, 397-411 | Toter Modus-Filter `augment_in_mode` / `catalog_for_mode` (nur Tests) || Deckt sich mit BE-augment-relic F1.
- [CHECK] DUP-backend-a-muse:F10 (bestätigt) crates/companion-backend/src/augment_vision.rs:366-373, crates/companion-backend/src/augme… | Nur von Tests genutzte bzw. historisch tote Vision-API (`catalog_for_mode`, `augment_in_mode`, `packed_bgra`, … || deckt sich mit DC-be-augment-muse F1/F2
- [CHECK] DUP-cross-crate-muse-p2s1:F3 (bestätigt) crates/companion-backend/src/augment_vision.rs:366-373, crates/companion-backend/src/augme… | Tote Legacy-Modusaufteilung `augment_in_mode` / `catalog_for_mode` in `augment_vision` || deckt sich mit DC-be-augment-muse F1
- [CHECK] Q-be-vision-muse:F5 (bestätigt) crates/companion-backend/src/augment_vision.rs:44-48 | Allokierender Wrapper `packed_bgra` ist produktiv tot || Deckt sich mit BE-augment-relic F1.
- [CHECK] DC-be-augment-muse:F2 (bestätigt) crates/companion-backend/src/augment_vision.rs:44-48, crates/companion-backend/src/augment… | Test-only Wrapper `packed_bgra` und `card_frames` in `augment_vision` || packed_bgra/card_frames nur augment_vision.rs inkl. Unit-Tests -> cfg(test)
- [E3-TEST] BE-augment-relic-muse:F1 (bestätigt) crates/companion-backend/src/augment_vision.rs:44-49, crates/companion-backend/src/augment… | Nur von Tests benutzte Vision-Helfer in `augment_vision` (packed_bgra, card_frames, augment_in_mode, catalog_f… || Alle vier nur in Tests derselben Datei aufgerufen (grep). Die Tests müssen auf packed_bgra_into, CardScanner und catalog_from_mode_metadata umgeschrieben werden, nicht gelöscht; das braucht E3.
- [E3-TEST] BE-augment-relic-muse:F9 (abgeschwächt) crates/companion-backend/src/augment_vision.rs:503-525 und crates/companion-backend/src/au… | Dublette Frame-Aufbauten in zwei Vision-Tests (jscpd) — Builder extrahieren statt Tests kürzen || Nur Testcode. Den Aufbau in einen Builder zu ziehen ist eine Teständerung (E3).
- [E3-TEST] Q-be-vision-muse:F10 (abgeschwächt) crates/companion-backend/src/augment_vision.rs:505-515, 533-543 | Dupliziertes Drei-Karten-Pixelsetup in zwei `augment_vision`-Tests (jscpd-Paar) || Deckt sich mit BE-augment-relic F9 (Test, E3).
- [OK] DUP-backend-a-muse:F8 (bestätigt) crates/companion-backend/src/augment_vision.rs:7-18, crates/companion-backend/src/augment_… | Zwei identische `Rect`-Typen (Vision vs. Selection) mit manueller Konvertierung im Overlay || augment_vision::Rect ≡ augment_selection::Rect (gleiche Felder) mit Handkonvertierung in augment_overlay
- [CHECK] BE-augment-relic-muse:F6 (bestätigt) crates/companion-backend/src/augment_vision.rs:8-13, crates/companion-backend/src/augment_… | Zwei identische `Rect`-Typen (augment_vision vs. augment_selection) mit manueller Konvertierung || Deckt sich mit dem schon bestätigten Befund Rect 2× im Backend.

### crates/companion-backend/src/jungle_capture.rs
- [OK] Q-be-vision-terra:F7 (bestätigt) `crates/companion-backend/src/jungle_capture.rs:25`, `:167` | Explizit ignorierte historische Konstante entfernen || NO_PRIOR_SIZE_FRAC nur 'let _'
- [OK] BE-jungle-watcher-muse:F6 (bestätigt) crates/companion-backend/src/jungle_capture.rs:25, crates/companion-backend/src/jungle_cap… | Tote Konstante NO_PRIOR_SIZE_FRAC in jungle_capture.rs || NO_PRIOR_SIZE_FRAC wird nur per let _ = angefasst (:167); der Kommentar sagt selbst, dass sie nicht gebraucht wird.

### crates/companion-backend/src/jungle_map.rs
- [OK] DC-be-jungle-terra:F2 (bestätigt) `crates/companion-backend/src/jungle_map.rs:633-636`, `crates/companion-backend/src/jungle… | Drei Testhelfer werden unnötig im Produkt gebaut || index_by_name/variant_count nur Testmodule; posterior() keine Prod-Methodenaufrufe
- [CHECK] DUP-backend-b-terra:F5 (bestätigt) `crates/companion-backend/src/jungle_map.rs:633-636`; `crates/companion-backend/src/jungle… | Sammlung produktionsseitig ungenutzter Testhelfer || Testhelfer prod=0 (Stichprobe)
- [OK] DC-be-jungle-terra:F3 (bestätigt) `crates/companion-backend/src/jungle_map.rs:653-654,772,793`, `crates/companion-backend/sr… | Nicht gelesenes Graph-Feld und absichtlich ignorierte Konstante || is_lane nur gesetzt (jungle_map.rs:772,793), nie gelesen; NO_PRIOR_SIZE_FRAC nur in let _ (jungle_capture.rs:167)
- [CHECK] BE-jungle-watcher-terra:F2 (bestätigt) `crates/companion-backend/src/jungle_map.rs:653-654`, `:765-772`, `:779-799` | Ungelesenes Klassifikationsfeld im Jungle-Graphen || NodeInfo::is_lane write-only
- [CHECK] DC-be-jungle-muse:F2 (abgeschwächt) crates/companion-backend/src/jungle_map.rs:634, crates/companion-backend/src/jungle_object… | pub-Sichtbarkeit ohne externen Aufrufer (Sammelfinding) || Sichtbarkeit-Sammelliste; Stichproben plausibel, Compiler-Lauf nötig
- [E3-TEST] BE-jungle-watcher-muse:F2 (bestätigt) crates/companion-backend/src/jungle_map.rs:634-637 | index_by_name in jungle_map.rs ist nur Testhelfer — entfernen oder auf cfg(test) stellen || index_by_name wird nur in den Tests derselben Datei aufgerufen (:883-897). Ein Umbau braucht E3.
- [OK] BE-jungle-watcher-muse:F5 (bestätigt) crates/companion-backend/src/jungle_map.rs:654, crates/companion-backend/src/jungle_map.rs… | Feld is_lane in NodeInfo wird berechnet, aber nie gelesen || Das Feld NodeInfo.is_lane wird nur gesetzt (:772/:793) und nie gelesen; NodeInfo ist ohne serde. Die lokale Variable is_lane bleibt nötig.

### crates/companion-backend/src/jungle_objectives.rs
- [CHECK] BE-jungle-watcher-muse:F4 (bestätigt) crates/companion-backend/src/jungle_objectives.rs:23-26, crates/companion-backend/src/jung… | ObjectiveTimings/derive_with sind tote Erweiterbarkeit — nur Default wird je verwendet || ObjectiveTimings und derive_with kommen nur in jungle_objectives.rs vor. Extern läuft nur derive() mit Default. Das ist tote Konfigurierbarkeit, Einsparung aber klein (die Parameterübergabe bleibt sinnvoll lesbar).

### crates/companion-backend/src/jungle_route.rs
- [OK] DUP-cross-crate-muse-p2s2:F2 (bestätigt) crates/companion-backend/src/jungle_route.rs:44-56, crates/companion-ipc/src/commands.rs:2… | Drei `Side`-Enums für dieselbe Drahtform „blue“/„red“ || JungleRouteSide in backend (jungle_route.rs:44) und ipc (commands.rs:260, Kommentar nennt noch src-tauri als Vorbild) plus core overlay Side; Backend kann ipc-Typ nutzen; Drahtform blue/red bleibt
- [E3-TEST] BE-jungle-watcher-muse:F8 (abgeschwächt) crates/companion-backend/src/jungle_route.rs:688-719 (vs. 711-719 laut Input) | jscpd-Paar in jungle_route-Tests (new_valid_root... vs. missing_side...) — Testgerüst-Dopplung || Testgerüst-Dopplung (E3).

### crates/companion-backend/src/jungle_tracker.rs
- [CHECK] DUP-cross-crate-sol-p2s3:F3 (bestätigt) - `crates/companion-backend/src/jungle_tracker.rs:381–393` - Gegenstelle: `crates/companio… | Identischen optionalen JSON-Storage-Reader nach Storage verschieben || = bekanntes Duplikat read_value relic_tracker.rs:389 ≡ jungle_tracker.rs:381
- [OK] DUP-cross-crate-sol-p2s3:F4 (bestätigt) - `crates/companion-backend/src/jungle_tracker.rs:857–877` - `crates/companion-backend/src… | Doppelte HUD- und Layout-Ableitung im Jungle Tracker || jungle_tracker.rs:858-872 ≡ :934-946 bis auf Fehlerabbildung (unavailable(..) vs &str)
- [CHECK] DUP-backend-b-muse:F8 (abgeschwächt) crates/companion-backend/src/jungle_tracker.rs:549-562, crates/companion-backend/src/score… | Capture-Warteschleifen auf frischen Frame in Jungle-Kalibrierung und Scoreboard-Probe || Capture-Warteschleifen ähnlich, unterschiedliche Timeouts/Abbruch; kleiner Gewinn
- [CHECK] DUP-cross-crate-muse-p2s3:F4 (abgeschwächt) crates/companion-backend/src/jungle_tracker.rs:968-992 | Zwei Backend-Parser für dieselbe `Rect`-JSON-Form mit unterschiedlicher Strenge || zwei Rect-JSON-Parser mit unterschiedlicher Strenge -> Strenge ist Verhalten, Zusammenlegung nur mit Tests

### crates/companion-backend/src/jungle_vision.rs
- [CHECK] DUP-cross-crate-sol-p2s3:F5 (bestätigt) - `crates/companion-backend/src/jungle_vision.rs:445–455` - `crates/companion-backend/src/… | Vier produktiv ungenutzte Vision-Getter bereinigen || = DC-be-jungle-terra F1/F2
- [OK] DC-be-jungle-terra:F1 (bestätigt) `crates/companion-backend/src/jungle_vision.rs:445-451`, `crates/companion-backend/src/jun… | Drei unbenutzte Vision-Accessor-Methoden || Template::name/icon_size/Detector::icon_size: keine Methodenaufrufe gefunden (icon_size-Treffer sind Feld/Parameter)
- [CHECK] BE-jungle-watcher-terra:F1 (bestätigt) `crates/companion-backend/src/jungle_vision.rs:445-455`, `:690-692`; `crates/companion-bac… | Unbenutzte und ausschließlich von Unit-Tests genutzte Abfragehelfer || deckt sich mit DC-Befund jungle_vision/estimator
- [CHECK] Q-be-vision-terra:F6 (bestätigt) `crates/companion-backend/src/jungle_vision.rs:445-455`, `:690-692`; `crates/companion-bac… | Mehrere ungenutzte oder unnötig öffentliche Vision-Accessor || Getter wie gemeldet (deckt sich mit DC/BE); Ocr::lines prod 0 (nur lines_cancellable genutzt); Rest Sichtbarkeit
- [CHECK] Q-be-vision-muse:F7 (bestätigt) crates/companion-backend/src/jungle_vision.rs:445-455, 690-692; crates/companion-backend/s… | Ungenutzte Getter an `Template`, `Detector` und `Estimator::posterior` || Deckt sich mit BE-jungle-watcher F1 und F3.
- [E3-TEST] BE-jungle-watcher-muse:F1 (bestätigt) crates/companion-backend/src/jungle_vision.rs:445-455, crates/companion-backend/src/jungle… | Nur testgenutzte pub-Getter in jungle_vision.rs entfernen bzw. auf #[cfg(test)] einschränken || Template::name und icon_size wurden schon bestätigt (DC-be-jungle). variant_count wird nur im Test jungle_vision.rs:1296 aufgerufen. Der Test müsste umgestellt werden (E3).
- [CHECK] DUP-cross-crate-muse-p2s3:F6 (bestätigt) crates/companion-backend/src/jungle_vision.rs:445-455, crates/companion-backend/src/jungle… | Vier ungenutzte `pub`-Getter auf `Template`/`Detector` in `jungle_vision.rs` || deckt sich mit DC-be-jungle-muse F1
- [CHECK] DC-be-jungle-muse:F1 (bestätigt) crates/companion-backend/src/jungle_vision.rs:445-456, crates/companion-backend/src/jungle… | Vier ungenutzte Getter in jungle_vision || Template::name/icon_size, Detector::icon_size ohne Aufrufer; variant_count nur Unit-Test jungle_vision.rs:1296

### crates/companion-backend/src/loadscreen_manager.rs
- [CHECK] DUP-cross-crate-sol-p2s3:F2 (bestätigt) - `crates/companion-backend/src/loadscreen_manager.rs:1174–1184` - Gegenstellen: - `crates… | History-Teilnehmerauflösung wird dreimal implementiert || PUUID->participantId->participant 3x (loadscreen_manager.rs:1174-1184, profile_parser.rs:28, :334); First-Match-Semantik gleich
- [CHECK] DC-be-sessions-terra:F1 (abgeschwächt) - `crates/companion-backend/src/loadscreen_manager.rs:1730` - `crates/companion-backend/sr… | Mehrere nur intern benötigte Implementierungsdetails unnötig exportiert || Sichtbarkeits-Verengung (pub->privat) ohne Zeilenersparnis; Kandidaten plausibel (z. B. hide_loadscreen nur in eigener Datei), aber reine Hygiene
- [E3-TEST] DC-be-sessions-kimi-p1:F1 (bestätigt) `crates/companion-backend/src/loadscreen_manager.rs`:2442-2443, 2554 | Zwei wirkungslose Payload-Selbstvergleiche in Loadscreen-Tests || loadscreen_manager.rs:2442-2443 und :2554 vergleichen payload(&loading) mit sich selbst ohne Zwischenschritt -> tautologisch (neu, Testqualität). Besser durch echten replay_loading_screen-Vergleich ersetzen als nur strei…
- [OK] DUP-cross-crate-muse-p2s3:F8 (bestätigt) crates/companion-backend/src/loadscreen_manager.rs:528-534, crates/companion-backend/src/l… | Identischer Drei-Bedingungen-Guard in `current` und `request_context` (loadscreen_manager) || Drei-Bedingungen-Guard in loadscreen_manager current() und request_context() identisch. Achtung: request_context darf nicht einfach current() aufrufen, weil beide denselben Mutex sperren (Deadlock) -> Prädikat als Funkti…

### crates/companion-backend/src/relic_tracker.rs
- [OK] DUP-cross-crate-sol-p2s5:F1 (bestätigt) `crates/companion-backend/src/relic_tracker.rs:389-400`; Vergleich: `crates/companion-back… | Identischen SQLite-/JSON-Lesehelfer der Tracker zentralisieren || relic_tracker.rs:389-400 und jungle_tracker.rs:381-392 per diff zeichengleich (SQLite-/JSON-Lesehelfer); ~12 Z.
- [CHECK] DUP-cross-crate-muse-p2s5:F10 (bestätigt) crates/companion-backend/src/relic_tracker.rs:389-400, crates/companion-backend/src/scoreb… | `app_state`-Wertlesen (gleiche SQL-Abfrage) in drei Scope-Dateien plus Zwilling außerhalb || deckt sich mit T5 (Lesehelfer app_state 2+×)

### crates/companion-backend/src/relic_vision.rs
- [OK] DC-be-augment-kimi-p3:F1 (bestätigt) `crates/companion-backend/src/relic_vision.rs:9-20`, `crates/companion-backend/src/relic_v… | Map12-Messprofil und geometrische Basistypen doppelt gepflegt || relic_vision.rs:142-175 Map12-Rect (2164/1042/381/383) und 4 Anker = core minimap.rs MAP12_MEASURED_PROFILE heal:1..4 (at() umgerechnet identisch, nachgerechnet); Point/FloatRect ≡ core minimap Point/Rect. Backend hängt …
- [CHECK] DC-be-augment-muse:F6 (bestätigt) crates/companion-backend/src/relic_vision.rs:24, crates/companion-backend/src/relic_vision… | `RelicGeometry.source`/`GeometrySource` wird produktiv nie gelesen || Backend-GeometrySource/RelicGeometry.source nur zugewiesen und in Tests gelesen (core hat eigenen gleichnamigen Typ)
- [OK] BE-augment-relic-muse:F8 (bestätigt) crates/companion-backend/src/relic_vision.rs:307-318 und crates/companion-backend/src/reli… | Duplizierte Pixel-Auspack-/Luma-Schleifen für Disk und Ring in relic_vision || relic_vision.rs:307-336: Auspacken der Pixel und Luma-Rechnung sind in der Disk- und der Ring-Schleife identisch. Die Bodies danach unterscheiden sich. Ein Helfer müsste in der heißen Schleife bleiben; das ist ein Perfor…
