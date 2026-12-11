# Ticket W1-core-overlay

## Owned paths
- `crates/companion-core/src/overlay/**`
- `crates/companion-core/src/overlay_cards/**`
- `crates/companion-core/src/overlay_cards.rs`
- `crates/companion-core/src/overlay_control.rs`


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
Write `.scratch/cleanup-audit/reports/W1-core-overlay.md` (create it) and repeat a short summary as your final answer:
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

## Findings by file (42 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### (location not given: find by symbol)
- [CHECK] DC-core-ov-kimi-p2:F04 (abgeschwächt)  | Doppelte Center-Alpha-Berechnung || 1 Zeile doppelte Berechnung, kosmetisch
- [CHECK] DC-core-ov-kimi-p2:F05 (abgeschwächt)  | Rein dateiinterne Implementierungen unnötig als `pub` exportiert || Sichtbarkeitshygiene
- [OK] DC-core-ov-kimi-p2:F02 (bestätigt)  | Ungenutzte Getter `MinimapController::live` und `manual` || MinimapController::manual ohne Aufrufer; live() nur andere Typen

### crates/companion-core/src/overlay/augments.rs
- [CHECK] DC-core-ov-muse:F1 (bestätigt) crates/companion-core/src/overlay/augments.rs:1165, crates/companion-core/src/overlay/jung… | Golden-`dispatch`-Funktionen laufen im Produktionscode, werden aber nur von Tests aufgerufen || deckt sich mit T1 (overlay::*::dispatch nur tests/overlay_b.rs)

### crates/companion-core/src/overlay/callouts.rs
- [CHECK] DC-core-ov-kimi-p1:F1 (bestätigt) `crates/companion-core/src/overlay/callouts.rs:672-674`, `crates/companion-core/src/overla… | Zwei nicht benötigte pub-Items in Callouts und Item-Diff || FALLBACK_APP_LOCALE test-only (deckt sich mit GPT); CatalogEntry::new 0 Aufrufer (neu, von GPT nicht gemeldet)

### crates/companion-core/src/overlay/inhibitors.rs
- [OK] DC-core-ov-muse:F6 (abgeschwächt) crates/companion-core/src/overlay/inhibitors.rs:18, crates/companion-core/src/overlay/reli… | Zahlreiche `pub`-Items werden nur in der eigenen Datei (oder nur per `dispatch`) gebraucht — Sichtbarkeit zu w… || Sichtbarkeit: Stichproben (AXIS_WIDTH, SPAWN_OFFSET, panel_hold_visible) bestätigt, Liste nicht vollständig geprüft; core-Items über Crates hinweg -> Compiler beider Workspaces
- [CHECK] DC-core-ov-muse:F5 (bestätigt) crates/companion-core/src/overlay/inhibitors.rs:238-260, crates/companion-core/src/overlay… | `PlacementGeometry`/`RelicGeometry` samt `From<Geometry>` sind fast identische Klone || PlacementGeometry (inhibitors) und RelicGeometry (core relics) fast gleich; Backend-RelicGeometry (relic_vision) ist ein anderer Typ und bleibt
- [CHECK] DUP-core-a-muse:F8 (bestätigt) crates/companion-core/src/overlay/inhibitors.rs:248-260, crates/companion-core/src/overlay… | Anker-Serialisierung `anchors.iter().map(\|(k,p)\| (k.clone(), to_value(p).unwrap()))` zweimal identisch || deckt sich mit DC-core-ov-muse F5 (Geometrie-Zwillinge inhibitors/relics)

### crates/companion-core/src/overlay/item_diff/view.rs
- [CHECK] DUP-cross-crate-muse-p3:F4 (bestätigt) crates/companion-core/src/overlay/item_diff/view.rs:409,431,451 (JADE-Logik :424), crates/… | Data-Dragon-URL-Bau und JADE-Offset an sechs Stellen handgeschrieben statt über `assets_url` || DDragon-URLs außerhalb assets_url handgebaut: next_buy.rs:250, item_diff/view.rs:409/431/451, preview.rs:29 (CDN), rec_model/skills.rs:122, items/db.rs:374, profile_collection/view.rs:55 -> über assets_url bündeln; Golde…

### crates/companion-core/src/overlay/jungle_route.rs
- [CHECK] DC-core-ov-terra:F1 (bestätigt) `crates/companion-core/src/overlay/jungle_route.rs:325`, `:383`, `:419`, `:552`, `:1325`; … | Golden-Dispatcher und exklusive Adapter werden im Produkt mitgebaut || Kein Produktaufruf von core::overlay::{jungle_route,jungler,augments,…}::dispatch; nur Golden-Tests (v.py: Prod-Treffer von 'dispatch' sind fremde Funktionen in overlay/app)

### crates/companion-core/src/overlay/jungler_page.rs
- [CHECK] DC-core-ov-terra:F2 (bestätigt) `crates/companion-core/src/overlay/jungler_page.rs:254`, `:886`, `:916`, `:941`, `:1000`, … | Heatmap-Zeichenprotokoll ist ausschließlich Testinstrumentierung || record/take_draws nur über store.rs:925-933 jungler_record/jungler_take_draws, die ihrerseits nur Tests aufrufen

### crates/companion-core/src/overlay/next_buy.rs
- [CHECK] DC-core-ov-kimi-p3:F4 (bestätigt) `crates/companion-core/src/overlay/next_buy.rs:18`, `crates/companion-core/src/overlay/nex… | TTL-/Backoff-Konstanten ohne Produktivverbraucher || = VERSION_TTL/REVALIDATE_BACKOFF
- [CHECK] DC-core-ov-terra:F3 (bestätigt) `crates/companion-core/src/overlay/next_buy.rs:314-318`; `crates/companion-core/src/overla… | Tote beziehungsweise nur für Tests exportierte Konstanten || VERSION_TTL 0 Refs; FALLBACK_APP_LOCALE nur Tests; REVALIDATE_BACKOFF nur Re-Export catalog.rs:101 + Tests; CLDR_COMMIT wird vom Generator tools/locale referenziert (Provenienz) -> dort behalten
- [OK] DC-core-ov-kimi-p3:F2 (bestätigt) `crates/companion-core/src/overlay/next_buy.rs:362-432` | Aktive Champion-Build-Auswahl ist zweimal implementiert || active_build_source/active_build_champion: gleiche Präambel (BUILDS_V2/CURRENT_CHAMP, picked_is_live, id-Match), beide produktiv genutzt -> gemeinsamer Helfer
- [CHECK] DUP-cross-crate-sol-p3:F3 (bestätigt) `crates/companion-core/src/overlay/next_buy.rs:362-432` | Aktive Build-Auswahl wird für Items und Champion-ID doppelt berechnet || = active_build_source/champion (DC-core-ov-kimi-p3 F2)
- [WAVE2-JS] DC-core-ov-kimi-p3:F3 (bestätigt) `crates/companion-core/src/overlay/next_buy.rs:434-444`, `crates/companion-core/src/overla… | Identische JS-Truthiness-Helfer statt vorhandener Crate-Hilfsfunktion || = truthy-Duplikate
- [CHECK] DUP-core-a-muse:F6 (bestätigt) crates/companion-core/src/overlay/next_buy.rs:239-254, crates/companion-core/src/overlay_c… | Zwei divergierende `icon_url(db, id)`-Implementierungen für Item-Icons (neben kanonischem `Assets::icon_url`) || icon_url 2× privat (next_buy.rs:239, overlay_cards/preview.rs:414) neben Assets::icon_url; Abweichungen vor Zusammenlegung prüfen
- [CHECK] DC-core-ov-muse:F2 (bestätigt) crates/companion-core/src/overlay/next_buy.rs:318, crates/companion-core/src/overlay/callo… | Zwei tote bzw. nur von Tests benutzte Konstanten || VERSION_TTL nur Definition (tot); FALLBACK_APP_LOCALE nur Definition + tests/overlay_callouts.rs
- [CHECK] ARCH-core-muse:F7 (bestätigt) crates/companion-core/src/overlay/next_buy.rs:318, crates/companion-core/src/overlay/next_… | Doppelte TTL-Konstanten; `VERSION_TTL` in `overlay/next_buy.rs` ist tot || VERSION_TTL ist tot (schon bestätigt).

### crates/companion-core/src/overlay/panels.rs
- [CHECK] DC-core-ov-kimi-p3:F1 (bestätigt) `crates/companion-core/src/overlay/panels.rs:84-86`, `crates/companion-core/src/overlay/pa… | Nur Golden-Tests genutzte Produktionshelfer in `panels` und `timeline` || dispatch/panel_hold_visible/finite_or_null nur über Golden-dispatch (test-only); Tone::class ohne jeden Aufrufer
- [CHECK] DC-core-ov-muse:F3 (bestätigt) crates/companion-core/src/overlay/panels.rs:66, crates/companion-core/src/prefs.rs:635 | Hold-Konfiguration existiert doppelt — als rohes JSON (`panels.rs`) und typisiert (`prefs.rs`), mit semantisch… || hold_config_for 2× produktiv – overlay::panels (JSON, via overlay_cards/hold.rs) und prefs (typisiert, companion-overlay gate.rs:426). Die itemdiff-Regel steckt im Overlay in gate.rs:355 (ItemDiff immer Taste), daher kei…

### crates/companion-core/src/overlay/timeline.rs
- [WAVE2-JS] DC-core-ov-muse:F4 (bestätigt) crates/companion-core/src/overlay/timeline.rs:410, crates/companion-core/src/overlay/next_… | `js_truthy` dreimal im Shard kopiert (zwei davon ohne NaN-Behandlung) || deckt sich mit T4 (truthy-Varianten); NaN-Behandlung unterschiedlich -> beim Zusammenlegen Verhalten je Aufrufer prüfen
- [WAVE2-JS] DUP-cross-crate-muse-p3:F1 (bestätigt) crates/companion-core/src/overlay/timeline.rs:410-420 (kanonisch vorhandene `pub(crate)`-V… | JS-Wahrheit (`js_truthy`/`truthy`) zwölfmal implementiert, NaN-Behandlung divergiert || deckt sich mit T4 (truthy 8×+, NaN-Divergenz)

### crates/companion-core/src/overlay_cards/control.rs
- [CHECK] DC-core-cards-kimi-p2:F5 (bestätigt) `crates/companion-core/src/overlay_cards/control.rs:24-31` | `ActionKind::command` ist nur ein Testhelfer in der Produktiv-API || ActionKind::command nur in 2 Tests; Produkt mappt parallel in app runtime.rs:549 auf CommandName -> zwei Mappings derselben Wahrheit

### crates/companion-core/src/overlay_cards/jungle.rs
- [OK] DC-core-cards-kimi-p3:F3 (bestätigt) `crates/companion-core/src/overlay_cards/jungle.rs:136-295` | Jungle-`emissions`-Zähler einschließlich aller Inkremente ist ungenutzt || JungleSettings::emissions ohne Leser (alle .emissions()-Aufrufer sind OverlayControl); Zähler + 5 Inkremente tot (neu)
- [CHECK] DC-core-cards-kimi-p3:F7 (bestätigt) `crates/companion-core/src/overlay_cards/jungle.rs:572-574`, `crates/companion-core/src/ov… | `proposal()` und `highwater()` sind reine Test-Getter mit vorhandenen Produktionsäquivalenten || proposal() nur in state.rs-Testmodul (ab Z.738 cfg(test)) und overlay_chains-Tests; highwater() nur tests/overlay_cards.rs

### crates/companion-core/src/overlay_cards/model.rs
- [OK] DUP-core-a-muse:F7 (bestätigt) crates/companion-core/src/overlay_cards/model.rs:258-267, crates/companion-core/src/overla… | `Inputs`-Struktur wird in `overlay_cards/model.rs` viermal von Hand gebaut statt `inputs()` zu nutzen || deckt sich mit DC-core-cards-muse F8
- [OK] DC-core-cards-muse:F8 (bestätigt) crates/companion-core/src/overlay_cards/model.rs:258-336 | Vierfache `Inputs`-Konstruktion statt des vorhandenen Helpers || Inputs{..} 5× in model.rs, Helper inputs() existiert; ~20 Zeilen
- [CHECK] FE-core-views-muse:F2 (abgeschwächt) crates/companion-core/src/overlay_cards/model.rs:259-336 | `Inputs`-Objekt in OverlayModel vierfach identisch aufgebaut statt `inputs()` zu nutzen || Deckt sich mit ARCH-core F5. Grund ist vermutlich der Borrow-Checker.
- [CHECK] ARCH-core-muse:F5 (abgeschwächt) crates/companion-core/src/overlay_cards/model.rs:283 | `Inputs`-Konstruktion in `OverlayModel` fünfmal dupliziert statt `inputs()` zu nutzen || Inputs wird in model.rs:291/311/326 nachgebaut, obwohl inputs() (:257) existiert. Grund vermutlich der Borrow-Checker: die Methoden nehmen &mut self, und inputs() leiht self. Ein Vereinheitlichen ist nicht trivial.
- [CHECK] DC-core-cards-muse:F2 (bestätigt) crates/companion-core/src/overlay_cards/model.rs:96-100,145-165 | `StorageEffects.poll_keys` wird vom Produkt verworfen || StorageEffects-Rückgabe von storage_changed in runtime.rs:198 verworfen; poll_keys nur Unit-Tests in model.rs

### crates/companion-core/src/overlay_cards/preview.rs
- [OK] DC-core-cards-kimi-p3:F6 (bestätigt) `crates/companion-core/src/overlay_cards/preview.rs:165-167`, `crates/companion-core/src/o… | Ungenutzter Preview-Getter und ungelesenes `sample`-Feld || Preview page() ohne Aufrufer im Produkt, .sample nirgends gelesen (Stichprobe)
- [WAVE2-JS] DC-core-cards-kimi-p3:F5 (bestätigt) `crates/companion-core/src/overlay_cards/preview.rs:403-411` | Lokale JS-`truthy`-Implementierung dupliziert vorhandenen Core-Helfer || = truthy
- [WAVE2-JS] DC-core-cards-muse:F10 (bestätigt) crates/companion-core/src/overlay_cards/preview.rs:403-411, crates/companion-core/src/live… | Lokale `truthy`/`number`-JS-Helfer statt der vorhandenen Crate-Helfer || deckt sich mit T4 (truthy/number-Varianten)

### crates/companion-core/src/overlay_cards/registry.rs
- [CHECK] ARCH-core-terra:F4 (bestätigt) `crates/companion-core/src/overlay_cards/registry.rs:272-279`, `crates/companion-core/src/… | Test-Adapter aus der Produkt-API herauslösen || = DUP-core-a F6
- [CHECK] FE-core-views-terra:F3 (bestätigt) `crates/companion-core/src/overlay_cards/registry.rs:88-91,272-278` | Zwei reine Test-Adapter aus der Overlay-Registry herausziehen || = ARCH-core F3/F4
- [CHECK] ARCH-core-terra:F3 (bestätigt) `crates/companion-core/src/overlay_cards/registry.rs:88-91` | Test-only-Disclosures nicht durch eine konstante Produktmethode modellieren || has_details() konstant true, nur Tests
- [CHECK] DC-core-cards-terra:F3 (bestätigt) `crates/companion-core/src/overlay_cards/registry.rs:88-91`, `crates/companion-core/src/ov… | Registry-Helfer existieren nur für Integrationstests || has_details/storage_switch nur Tests
- [CHECK] DUP-core-a-terra:F6 (bestätigt) `crates/companion-core/src/overlay_cards/registry.rs:89-91,273-278`, `crates/companion-cor… | Testexklusive Registry- und Locale-Helfer aus der Produkt-API lösen || has_details/storage_switch/FALLBACK_APP_LOCALE nur Tests
- [E3-TEST] DC-core-cards-muse:F3 (bestätigt) crates/companion-core/src/overlay_cards/registry.rs:89-92,273-278 | `has_details()` und `storage_switch()` sind reine Test-Helfer || has_details/storage_switch nur tests/overlay_cards.rs; E3 bei Umbau

### crates/companion-core/src/overlay_control.rs
- [CHECK] DC-core-cards-kimi-p3:F2 (bestätigt) `crates/companion-core/src/overlay_control.rs:34-191` | `OverlayControl`-Disposal-Zustand wird ausschließlich vom Golden-Harness erreicht || dispose/is_disposed nur Golden-Harness; disposed-Guards dadurch im Produkt nie aktiv
- [CHECK] ARCH-core-muse:F8 (bestätigt) crates/companion-core/src/overlay_control.rs:190, crates/companion-core/src/live_board/das… | Tote und nur-testgenutzte Mikro-Helfer in der öffentlichen API || is_disposed und dragging_now sind tot (schon bestätigt). has_details gibt literal true zurück und wird nur in tests/overlay_cards.rs aufgerufen.
