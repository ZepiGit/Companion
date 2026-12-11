# Ticket W1-overlay-src

## Owned paths
- `crates/companion-overlay/src/** except bridge_frame.rs`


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
Write `.scratch/cleanup-audit/reports/W1-overlay-src.md` (create it) and repeat a short summary as your final answer:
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

- [EXPLICIT] **C-23** — orchestrator decision: merge only helpers that are identical; egui id salts and painted output must stay byte-identical (snapshot tests compare pixels).
  - Kategorie: Overlay (egui)
  - Datei:Zeile: panels/jungler.rs:158 ↔ jungle_route.rs:81; text_at/place; Bold-Fallback ×7; Colors::css-Hex-Literale
  - Beschreibung: egui-Zeichen-/Label-Helfer kopiert
  - Nachweis: diff: Funktionskörper byte-identisch
  - Empfehlung: `panels/text.rs`; Farbkonstanten in theme.rs; keine Snapshot-Regeneration
  - notwendige Tests: `cargo test -p companion-overlay` (107 Snapshots unverändert)
  - Quell-IDs: FE-09, DU-17
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-37** — orchestrator decision: remove the unused `Backend` trait impl, `EventAdapter`, `closed_stream`, `from_receiver` and `startup()` only where no code or test uses them. `startup_into` is used by integration tests: keep it.
  - Kategorie: Dead Code
  - Datei:Zeile: overlay/src/backend_pipe.rs:87-95, 108-151, 186-193
  - Beschreibung: `PipeBackend`: ungenutzte `Backend`-Trait-Impl, EventAdapter, closed_stream, startup()
  - Nachweis: rg: 0 Aufrufer; frühere Review #37 „zurückgestellt“
  - Empfehlung: Owner: entfernen (futures-core-Bedarf prüfen) oder per Test absichern
  - notwendige Tests: Clippy overlay, `--test integration --test hydration`, `gates.sh win`, native-smoke
  - Quell-IDs: DC-12
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-52** — orchestrator decision: remove the placeholder renderer and the unreachable fallback arm only if you can show from the code that no panel reaches it; do not touch `demo_panel` (used by tests/smoke.rs).
  - Kategorie: Overlay (egui)
  - Datei:Zeile: overlay/src/panels/mod.rs:22-45; app.rs:1235, 1655, 1701, 1829
  - Beschreibung: Platzhalter `PanelModel` und unerreichbarer Fallback-Arm
  - Nachweis: Abgleich mit `Panel::MOVABLE`
  - Empfehlung: Fallback auf `_ => {}`; `panels::paint` für Lavapipe-Smoke-Test behalten oder Test umstellen (Freigabe)
  - notwendige Tests: tests/snapshot.rs, move_mode, scenarios
  - Quell-IDs: FE-10
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

## Findings by file (72 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### crates/companion-overlay/src/app.rs
- [CHECK] FE-ov-panels-terra:F4 (abgeschwächt) `crates/companion-overlay/src/app.rs:349-358,1450`; `crates/companion-overlay/src/catalog.… | Testexklusive Beobachtungs- und Injektions-API aus dem normalen Produktbuild ausgrenzen || with_*-Clock/Motion-Seams prod=0, aber von tests/ (Integrationstests) genutzt -> cfg(test) nicht möglich, nur Feature-Gate
- [CHECK] DC-ov-a-kimi-p1:F4 (bestätigt) `crates/companion-overlay/src/app.rs:407-413`, `crates/companion-overlay/src/app.rs:1952-1… | Zwei referenzlose App-Hilfsfunktionen || replace_state (app.rs:409) und default_plate (app.rs:1955) ohne jeden weiteren Treffer in crates/tests/tools/scripts. Deckt sich mit DC-ov-a-terra/ARCH-overlay-native-terra.
- [CHECK] Q-overlay-terra:F3 (bestätigt) `crates/companion-overlay/src/app.rs:409-412,1952-1957`; `crates/companion-overlay/src/cat… | Nicht aufgerufene Hilfsmethoden entfernen || = 0-Ref-Methoden
- [OK] DC-ov-a-terra:F3 (bestätigt) `crates/companion-overlay/src/app.rs:409-412,1953-1957`; `crates/companion-overlay/src/cat… | Vier unreferenzierte Overlay-Helfer entfernen || replace_state/default_plate/fail_load: 0 Referenzen
- [CHECK] DUP-cross-crate-sol-p5:F3 (bestätigt) `crates/companion-overlay/src/app.rs:409-412,1953-1957`; `crates/companion-overlay/src/cat… | Nicht referenzierte Helfer und doppelt gepflegte Startliste || = unreferenzierte Overlay-Helfer/Startliste (DUP-overlay-ipc-terra F3)
- [CHECK] ARCH-overlay-native-muse:F5 (bestätigt) `crates/companion-overlay/src/app.rs:409-412,1955-1957`, `crates/companion-overlay/src/cat… | Nachweislich ungenutzte pub-Funktionen und überbreite Sichtbarkeiten in overlay/win — Sammel-Finding || Deckt sich mit DUP-p5 F2 und DC-ov-a-kimi-p2 (replace_state, default_plate, fail_load).
- [CHECK] FE-ov-panels-terra:F2 (bestätigt) `crates/companion-overlay/src/app.rs:409-412`, `:1953-1957`; `crates/companion-overlay/src… | Ungenutzte Methoden und ein toter Fehler-Wrapper || replace_state/default_plate/fail_load 0 Refs; Claim::fail nur aus fail_load
- [CHECK] ARCH-overlay-native-terra:F3 (bestätigt) `crates/companion-overlay/src/app.rs:409-412`, `:1955-1957`; `crates/companion-overlay/src… | Nicht referenzierte Overlay-Helfer und duplizierte Startkonstante || = replace_state/default_plate/STARTUP_COMMANDS 0 Refs
- [OK] DUP-overlay-ipc-terra:F3 (bestätigt) `crates/companion-overlay/src/app.rs:409-412`, `:1955-1957`; `crates/companion-overlay/src… | Nicht referenzierte interne Helfer und Startliste || STARTUP_COMMANDS u.a. 0 Refs
- [E3-TEST] DUP-cross-crate-muse-p5:F3 (abgeschwächt) crates/companion-overlay/src/app.rs:278-280, crates/companion-overlay/src/app.rs:349-358, … | Test-only-API steht als pub-Produktfläche im Overlay (`panel_boxes`, `with_reduced_motion`, `painted`, jungler… || Diese Items nutzen nur die Integrationstests des Overlays. Das ist die Test-API der Crate; sie aus pub zu nehmen heißt Tests ändern (E3).
- [CHECK] DUP-overlay-ipc-muse:F9 (bestätigt) crates/companion-overlay/src/app.rs:408-412, crates/companion-overlay/src/app.rs:1953-1957… | IOS-Klasse-Produkte ohne Prod-Aufrufer: `replace_state`, `default_plate`, tote Konstanten || deckt sich mit DC-ov-a-kimi-p1 F4 und T3
- [CHECK] FE-ov-panels-muse:F1 (bestätigt) crates/companion-overlay/src/app.rs:409, crates/companion-overlay/src/app.rs:1955 | Tote pub-APIs in `app.rs` ohne einen einzigen Aufrufer || Deckt sich mit DUP-p5 F2.
- [CHECK] DC-ov-a-muse:F1 (bestätigt) crates/companion-overlay/src/app.rs:409, crates/companion-overlay/src/app.rs:1955, crates/… | Wirklich toter Code: `replace_state`, `default_plate`, `fail_load`/`Claim::fail` || deckt sich mit DC-ov-a-kimi-p1 F1/F4 (replace_state, default_plate, fail_load ohne Aufrufer)
- [OK] DUP-cross-crate-muse-p5:F2 (bestätigt) crates/companion-overlay/src/app.rs:409-412, crates/companion-overlay/src/app.rs:1953-1957… | Tote pub-Wrapper ohne jeden Aufrufer (`replace_state`, `default_plate`, `STARTUP_COMMANDS`, `fail_load`, `Pipe… || replace_state, default_plate, STARTUP_COMMANDS, fail_load und PipeBackend::startup: repo-weit nur die Definition, kein Aufrufer (grep über crates, tools, scripts).

### crates/companion-overlay/src/backend_pipe.rs
- [CHECK] ARCH-seam-sol-p3:F3 (bestätigt) - `crates/companion-overlay/src/backend_pipe.rs:22-27`, `:79-93` - `crates/companion-ipc/s… | Nicht konsumierte Komfort-APIs und unnötige Exporte zusammen bereinigen || = STARTUP_COMMANDS/startup-Komfort-APIs
- [OK] ARCH-overlay-native-muse:F3 (abgeschwächt) `crates/companion-overlay/src/backend_pipe.rs:10,23-28,81-95,108-193`, `crates/companion-o… | `PipeBackend` trägt ein unbenutztes `Backend`-Impl, `startup()`/`startup_into()` und `STARTUP_COMMANDS` — Über… || startup und STARTUP_COMMANDS sind tot (bestätigt, DUP-p5 F2). PipeBackend selbst wird produktiv genutzt (cli.rs:846). Dass die Backend-Trait-Impl ungenutzt sei, ist nicht belegt; sie dient den Integrationstests (integrat…
- [OK] ARCH-seam-sol-p3:F1 (bestätigt) `crates/companion-overlay/src/backend_pipe.rs:108-151`, `:187-193`; `crates/companion-ipc/… | Ungenutzte Backend-Trait-Fassade und leere Stream-Konstruktoren entfernen || = PipeBackend-Backend-Impl/closed_stream/from_receiver
- [OK] DC-ov-b-terra:F1 (bestätigt) `crates/companion-overlay/src/backend_pipe.rs:23-27`, `:86-93`, `:108-151`, `:187-193` | Unbenutzter `PipeBackend`-Traitadapter und Start-Reste || impl Backend for PipeBackend (backend_pipe.rs:108) ungenutzt: cli.rs:846ff nutzt nur backend.session(), Tests nur new()+startup_into(); keine generische Backend-Nutzung; STARTUP_COMMANDS 0 Refs
- [CHECK] DC-ov-b-terra:F2 (bestätigt) `crates/companion-overlay/src/backend_pipe.rs:79-85`; `crates/companion-overlay/src/move_m… | Zwei nur von Tests benutzte Weiterleitungs-APIs || startup_into nur Tests (5)
- [OK] DUP-cross-crate-sol-p5:F2 (bestätigt) `crates/companion-overlay/src/backend_pipe.rs:86-151,187-193`; aktiver Pfad in `crates/com… | Ungenutzter Pipe-Traitadapter neben direkter Session-Nutzung || = impl Backend for PipeBackend ungenutzt (DC-ov-b-terra F1)
- [CHECK] DUP-overlay-ipc-terra:F2 (bestätigt) `crates/companion-overlay/src/backend_pipe.rs:87-93`, `:108-151`, `:187-193` | Ungenutzter `Backend`-Adapter neben direkter Pipe-Session || impl Backend for PipeBackend ungenutzt, deckt sich
- [OK] ARCH-overlay-native-terra:F1 (bestätigt) `crates/companion-overlay/src/backend_pipe.rs:89-93`, `:108-151`, `:187-193` | Ungenutzter `Backend`-Adapter um die Overlay-Pipe || = DUP-overlay-ipc F2 (Backend-Impl ungenutzt)
- [OK] DC-ov-b-haiku-p1-t1:F1 (bestätigt) crates/companion-overlay/src/backend_pipe.rs:22-27, 87-93 | Tote Startup-Helfer `startup()` und `STARTUP_COMMANDS` in backend_pipe.rs || STARTUP_COMMANDS/PipeBackend::startup ohne Aufrufer (grep crates/); deckt sich mit früherem Befund
- [CHECK] ARCH-seam-muse-p3:F1 (bestätigt) crates/companion-overlay/src/backend_pipe.rs:23-27, crates/companion-overlay/src/backend_p… | Tote und nur-testgenutzte API in `PipeBackend` || Deckt sich mit DUP-p5 F2 (STARTUP_COMMANDS, startup). startup_into ist Test-API.
- [OK] DC-ov-b-muse:F1 (bestätigt) crates/companion-overlay/src/backend_pipe.rs:23-28, crates/companion-overlay/src/backend_p… | Toter Rand von `backend_pipe.rs` — `STARTUP_COMMANDS`, `startup()`, `startup_into()` (Produktion) und das `Bac… || deckt sich mit T3 (impl Backend for PipeBackend, STARTUP_COMMANDS/startup ohne Aufrufer)
- [E3-TEST] DC-ov-b-haiku-p1-t1:F2 (abgeschwächt) crates/companion-overlay/src/backend_pipe.rs:79-85 | `startup_into` wird nur von Tests genutzt || startup_into nur in tests/hydration.rs (4x), tests/integration.rs:94; Testanpassung braucht Freigabe (E3)

### crates/companion-overlay/src/catalog.rs
- [CHECK] DUP-cross-crate-sol-p5:F5 (bestätigt) `crates/companion-overlay/src/catalog.rs:218-229,543-550,911-932`. | Katalog-Testwrapper installieren vereinfachte Reports || = DC-ov-a-terra F4
- [CHECK] DC-ov-a-terra:F4 (bestätigt) `crates/companion-overlay/src/catalog.rs:218-229,543-550` | Test-Wrapper installiert Kataloge anders als der Produktpfad || finish_load nur Tests
- [E3-TEST] DC-ov-a-kimi-p1:F1 (bestätigt) `crates/companion-overlay/src/catalog.rs:218-229`, `crates/companion-overlay/src/catalog.r… | Überholte Katalog-Comfort-API ohne Produktpfad || fail_load nur Definition (catalog.rs:555); finish_load nur tests/catalog.rs:711,722,1469; Prod über install_reported/fail_reported. Integrationstests sehen kein cfg(test) → Testumstellung nötig (E3). Deckt sich mit DC-ov…
- [OK] DC-ov-a-kimi-p1:F2 (bestätigt) `crates/companion-overlay/src/catalog.rs:767-795` | `load_item_db` und `Loaded` sind ein zweiter, nur testseitiger Ladepfad || load_item_db/Loaded ohne Prod-Aufrufer. KORREKTUR: Kimi übersah tests/panel_wards.rs:944 → nicht nur nach tests/catalog.rs verschieben, sondern gemeinsamer Integrationstest-Helfer (tests/common) nötig. Deckt sich mit DC-…
- [CHECK] DUP-cross-crate-sol-p5:F1 (bestätigt) `crates/companion-overlay/src/catalog.rs:768-795,868-953`; Produktstart in `crates/compani… | Alter Kataloglader prüft einen anderen Ablauf als das Produkt || = Overlay load_item_db test-only (Q-overlay-terra F1, ARCH-overlay-native F2)
- [CHECK] DC-ov-a-terra:F1 (bestätigt) `crates/companion-overlay/src/catalog.rs:769-795` | Alter Katalog-Lader existiert nur noch für Tests || load_item_db 0 Prod-Refs, 15 Test-Refs
- [CHECK] ARCH-overlay-native-terra:F2 (bestätigt) `crates/companion-overlay/src/catalog.rs:769-795`, `:545-561`, `:955-961` | Test-Ladepfad dupliziert den produktiven Katalog-Synchronisierer || = load_item_db/finish_load/fail_load test-only bzw. 0 Refs
- [CHECK] Q-overlay-terra:F1 (bestätigt) `crates/companion-overlay/src/catalog.rs:770-795`, `:220-230`, `:545-550` | Katalog-Ladeweg existiert nur noch für Tests || = load_item_db test-only
- [OK] FE-ov-panels-terra:F3 (bestätigt) `crates/companion-overlay/src/catalog.rs:770-795`, `:90-94` | Alten Kataloglader nur für Tests aus dem Produktmodul herauslösen || load_item_db test-only
- [E3-TEST] DUP-cross-crate-muse-p5:F12 (abgeschwächt) crates/companion-overlay/src/catalog.rs:204-207, crates/companion-overlay/src/catalog.rs:7… | Catalog-/Preview-/Gate-Helfer mit nur Testaufrufern (`waits_for_the_manifest`, `note_asset_versions`, `load_it… || scenario_names und answer_jungle_route haben nur Aufrufer in tests/scenarios.rs, also Test-API (E3).
- [CHECK] FE-ov-panels-muse:F2 (abgeschwächt) crates/companion-overlay/src/catalog.rs:220, crates/companion-overlay/src/catalog.rs:268, … | Test-only-Katalog-Lader in `catalog.rs`, den die Produktion nie aufruft || Deckt sich mit DUP-p5 F12. fail_load ist tot, load_item_db ist Test-API.
- [CHECK] DC-ov-a-muse:F7 (abgeschwächt) crates/companion-overlay/src/catalog.rs:535, crates/companion-overlay/src/panels/augment_b… | Überbreite `pub`-Sichtbarkeit für nur-dateiintern genutzte Items (theme.rs/preview-Panels) || Sichtbarkeit-Sammelliste nicht einzeln geprüft; Compiler-Lauf nötig
- [E3-TEST] DC-ov-a-muse:F4 (abgeschwächt) crates/companion-overlay/src/catalog.rs:545, crates/companion-overlay/src/catalog.rs:712, … | Test-only-Wrapper/-Zugriffe in catalog.rs: `finish_load`, `note_asset_versions`, `waits_for_the_manifest` || finish_load/waits_for_the_manifest nur tests/catalog.rs; note_asset_versions zusätzlich in tests/panel_jungler.rs und tests/panel_wards.rs -> mehrere Integrationstests, E3
- [CHECK] DC-ov-a-muse:F3 (abgeschwächt) crates/companion-overlay/src/catalog.rs:770, crates/companion-overlay/src/catalog.rs:778 | `load_item_db`/`Loaded` nur von Tests benutzt || load_item_db nur Tests, aber wie bei Kimi übersehen: auch tests/panel_wards.rs:944 -> gemeinsamer Test-Helfer

### crates/companion-overlay/src/gate.rs
- [CHECK] DC-ov-b-terra:F4 (bestätigt) `crates/companion-overlay/src/gate.rs:402-406` | Timer-Gruppenhelfer prüft einen nicht verwendeten Renderpfad || timers_visible nur Tests
- [CHECK] DUP-overlay-ipc-terra:F5 (bestätigt) `crates/companion-overlay/src/gate.rs:402-406`, `crates/companion-overlay/src/app.rs:454-4… | Timer-Gate wird nur durch einen Test des eigenen Ersatzpfads ausgeführt || timers_visible test-only
- [OK] DC-ov-b-muse:F4 (abgeschwächt) crates/companion-overlay/src/gate.rs:21, crates/companion-overlay/src/layout.rs:25-27, cra… | `pub`-Sichtbarkeiten ohne externe Nutzer — auf `pub(crate)`/privat verengen (Sammel-Finding) || Sichtbarkeit-Sammelliste, Stichprobe EVIDENCE_TTL intern bestätigt; Compiler-Lauf nötig
- [CHECK] DC-ov-b-muse:F3 (bestätigt) crates/companion-overlay/src/gate.rs:403-406 | `PanelGate::timers_visible` — nur vom eigenen Test benutzt, Produktpfad fehlt || timers_visible nur tests/gate.rs

### crates/companion-overlay/src/jungle_route.rs
- [CHECK] DUP-cross-crate-muse-p5:F4 (bestätigt) crates/companion-overlay/src/jungle_route.rs:148-164, crates/companion-overlay/src/panels/… | Kubische Bezier-Löser doppelt implementiert (`ease_out` vs. `ease`) || jungle_route.rs:148 ease_out und loadscreen.rs:79 ease: zwei Löser für kubische Bezier-Kurven. Ob die Kurvenparameter gleich sind, wurde nicht geprüft; beim Zusammenführen die Goldens beachten.

### crates/companion-overlay/src/lib.rs
- [E3-TEST] ARCH-overlay-native-muse:F4 (bestätigt) `crates/companion-overlay/src/lib.rs:48-61`, `crates/companion-overlay/tests/smoke.rs:1-15… | Spike-`demo_panel` samt `smoke.rs` ist Produkt-freier Testballast in der Lib || Deckt sich mit TEST-ov-c F1.
- [CHECK] ARCH-overlay-native-terra:F4 (bestätigt) `crates/companion-overlay/src/lib.rs:51-61` | Spike-Demopanel liegt noch in der Produktbibliothek || demo_panel nur tests/smoke.rs
- [CHECK] DC-ov-b-terra:F5 (bestätigt) `crates/companion-overlay/src/lib.rs:51-61` | Demo-Panel aus der Produktbibliothek in den Smoke-Test verschieben || demo_panel nur tests/smoke.rs
- [E3-TEST] DC-ov-b-muse:F2 (bestätigt) crates/companion-overlay/src/lib.rs:54-61, crates/companion-overlay/tests/smoke.rs:1-13 | `demo_panel` (lib-Spike) und sein einziger Test `tests/smoke.rs` || deckt sich mit T7 (demo_panel + tests/smoke.rs); Testlöschung nur mit E3

### crates/companion-overlay/src/minimap.rs
- [CHECK] DUP-cross-crate-muse-p5:F5 (abgeschwächt) crates/companion-overlay/src/minimap.rs:142-153, crates/companion-overlay/src/panels/augme… | Zwei `origin_of`-Implementierungen mit unterschiedlichem Rounding || minimap.rs:142 und augment_badges.rs:189 runden laut Muse unterschiedlich. Eine Zusammenführung ändert die Pixellage, also mit Snapshot-Beleg.

### crates/companion-overlay/src/panels/augment_badges.rs
- [CHECK] DUP-cross-crate-muse-p5:F9 (bestätigt) crates/companion-overlay/src/panels/augment_badges.rs:275-277, crates/companion-overlay/sr… | Identischer Child-Ui-Builder dreimal (`new_child(UiBuilder::new().max_rect(rect).layout(layout))`) || Drei identische Builder-Einzeiler; klein.

### crates/companion-overlay/src/panels/jungle_route.rs
- [OK] FE-ov-panels-terra:F5 (bestätigt) `crates/companion-overlay/src/panels/jungle_route.rs:79-104`, `crates/companion-overlay/sr… | Identische Textlayout-Helfer der Jungle-Panels zusammenführen || = lay_out-Duplikat
- [OK] DC-ov-a-terra:F5 (bestätigt) `crates/companion-overlay/src/panels/jungle_route.rs:79-104`; `crates/companion-overlay/sr… | Identische Textlayout-Helfer in beiden Jungle-Panels || jscpd 28-Z.-Klon jungle_route.rs:79-106 <-> jungler.rs:156-183
- [OK] DUP-cross-crate-sol-p5:F4 (bestätigt) `crates/companion-overlay/src/panels/jungle_route.rs:79-104`; `crates/companion-overlay/sr… | Identischer Textlayout-Helfer in beiden Jungle-Panels || = Jungle-lay_out-Duplikat (T4)
- [CHECK] Q-overlay-terra:F5 (bestätigt) `crates/companion-overlay/src/panels/jungle_route.rs:83-104`; `crates/companion-overlay/sr… | Identische Textlayout-Funktion in zwei Panels || = lay_out-Duplikat
- [CHECK] DC-ov-a-muse:F6 (bestätigt) crates/companion-overlay/src/panels/jungle_route.rs:79, crates/companion-overlay/src/panel… | jscpd-Klon `lay_out` in jungle_route.rs und jungler.rs || deckt sich mit DC-ov-a-kimi-p1 F3 (lay_out 28 Zeilen identisch)
- [CHECK] DUP-cross-crate-muse-p5:F1 (bestätigt) crates/companion-overlay/src/panels/jungle_route.rs:83-104, crates/companion-overlay/src/p… | Identisches `lay_out` in `jungle_route` und `jungler`, dritte Variante in `heatmap` || Nach Entfernen der Einrückung liefert diff zwischen jungle_route.rs:83-104 und jungler.rs:160-181 nichts. heatmap ist eine Variante.

### crates/companion-overlay/src/panels/mod.rs
- [CHECK] FE-ov-panels-terra:F1 (bestätigt) `crates/companion-overlay/src/panels/mod.rs:21-45`, `crates/companion-overlay/src/app.rs:1… | Ersetzten generischen Panel-Platzhalter aus dem Produktpfad lösen || unerreichbarer _ => paint_panel_at, deckt sich
- [CHECK] DC-ov-a-terra:F2 (bestätigt) `crates/companion-overlay/src/panels/mod.rs:22-25,35-45`; `crates/companion-overlay/src/ap… | Unerreichbarer Platzhalter-Renderer bleibt im Produktpfad || paint()-Fallback '_ => paint_panel_at' unerreichbar: Schleife iteriert Panel::MOVABLE (gate.rs:71) = genau die 6 explizit gematchten Varianten
- [CHECK] DUP-cross-crate-sol-p5:F7 (bestätigt) `crates/companion-overlay/src/panels/mod.rs:22-25,35-45`; `crates/companion-overlay/src/ap… | Platzhalter-Renderer ist über den heutigen Produktaufruf nicht erreichbar || = unerreichbarer Platzhalter-Renderer (Q-overlay-terra F2)
- [CHECK] Q-overlay-terra:F2 (bestätigt) `crates/companion-overlay/src/panels/mod.rs:22-25,36-44`; `crates/companion-overlay/src/ap… | Unerreichbarer Panel-Platzhalter bleibt im Produktpfad || = unerreichbarer Panel-Fallback
- [CHECK] DC-ov-a-muse:F2 (bestätigt) crates/companion-overlay/src/panels/mod.rs:25, crates/companion-overlay/src/panels/mod.rs:… | Unerreichbarer Placeholder-Pfad `panels::paint`/`PanelModel`/`paint_panel_at` || deckt sich mit T3 (Platzhalter-Renderer panels::paint/PanelModel)
- [E3-TEST] FE-ov-panels-muse:F6 (bestätigt) crates/companion-overlay/src/panels/mod.rs:30 | `PanelCtx.scale` wird gesetzt, aber nirgends gelesen || PanelCtx.scale (panels/mod.rs:33) wird gesetzt, aber nie gelesen: es gibt keine ctx.scale-Leser in src (grep). Die Tests setzen es 18×; ein Entfernen ändert Konstruktoren in Tests (E3).

### crates/companion-overlay/src/panels/next_buy.rs
- [CHECK] DC-ov-a-kimi-p2:F1 (bestätigt) `crates/companion-overlay/src/panels/next_buy.rs:131-136`, `crates/companion-overlay/src/p… | Next-Buy-Standardwrapper ohne Produktaufrufer || next_buy::plate_size und paint sind Wrapper mit MIN_CONTENT_WIDTH. Das Produkt nutzt nur plate_size_with und paint_with (app.rs:1581/1861). paint hat nur einen Testaufrufer (tests/panel_next_buy.rs), plate_size gar keine…
- [E3-TEST] FE-ov-panels-muse:F7 (bestätigt) crates/companion-overlay/src/panels/next_buy.rs:134, crates/companion-overlay/src/panels/n… | Nur für Tests existierende `plate_size`/`paint`-Wrapper in `next_buy` und `jungler`, toter `loadscreen::env`-W… || Deckt sich mit DC-ov-a-kimi-p2 F1 (next_buy), dazu jungler::plate_size und paint. loadscreen::env ist ein Wrapper um state.loadscreen_env und wird nur in tests/panel_loadscreen.rs aufgerufen (Test-API, E3).

### crates/companion-overlay/src/preview.rs
- [OK] DC-ov-b-terra:F3 (bestätigt) `crates/companion-overlay/src/preview.rs:29`, `:329-338` | Typisierter Preview-Routeadapter existiert nur für seinen Test || answer_jungle_route nur 1 Test-Ref

### crates/companion-overlay/src/store.rs
- [CHECK] DUP-cross-crate-sol-p5:F10 (bestätigt) `crates/companion-overlay/src/store.rs:251-253,289-293`; `crates/companion-overlay/src/pre… | Dieselbe System-Wallclock-Berechnung liegt zweimal vor || store.rs:289 unix_now_ms und preview.rs:549 system_wall_ms wörtlich gleich; 4 Zeilen, kosmetisch
- [E3-TEST] ARCH-overlay-native-muse:F6 (abgeschwächt) `crates/companion-overlay/src/store.rs:530-549,925-936,1427-1442` | Nur-Test-API auf `OverlayState` (`with_page_clock`, `with_wall_clock`, `jungler_record`, Event-Getter) bleibt … || Test-API auf OverlayState (E3).
- [CHECK] DC-ov-a-kimi-p2:F3 (bestätigt) `crates/companion-overlay/src/store.rs:70-73`, `crates/companion-overlay/src/store.rs:112-… | Ungenutzte beziehungsweise redundante Store-Zugriffsmethoden || Parsed::typed() (store.rs:113) hat im Repo keinen Aufrufer (grep '.typed()' leer). Received::received_at() wird nur in tests/hydration.rs:534/543 aufgerufen; das Produkt liest das Feld direkt. typed ist tot, received_at …

### crates/companion-overlay/src/theme.rs
- [CHECK] DC-ov-a-muse:F5 (abgeschwächt) crates/companion-overlay/src/theme.rs:434, crates/companion-overlay/src/theme.rs:566 | Font-Wrapper `install_fonts`/`install_fonts_with` ohne Produktnutzer || install_fonts: kein Produktnutzer, aber von ~18 Integrationstests genutzt (Test-API); install_fonts_with nur theme.rs -> Test-Feature statt Löschen
- [OK] DUP-cross-crate-muse-p5:F7 (bestätigt) crates/companion-overlay/src/theme.rs:898-904, crates/companion-overlay/src/panels/jungler… | Bold-Font-Auswahl (`has_bold` → `BOLD_FAMILY`/Monospace) sechsmal handgestrickt statt über `theme`-Helfer || BOLD_FAMILY wird sechsmal an Panel-Stellen per Hand gewählt (grep).

### crates/companion-overlay/src/window.rs
- [E3-TEST] DC-ov-b-muse:F6 (abgeschwächt) crates/companion-overlay/src/window.rs:343-355, crates/companion-overlay/src/window.rs:362… | jscpd-Klonpaar in `window.rs`-Tests — zwei fast identische `apply_plan`-Assertion-Blöcke || zwei apply_plan-Tests mit unterschiedlicher Erwartung (topmost) – ähnliche Testfälle, keine Redundanz; höchstens Hilfsfunktion, E3
