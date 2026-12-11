# Ticket W1-be-seam

## Owned paths
- `crates/companion-backend/src/backend.rs`
- `crates/companion-backend/src/command_args.rs`
- `crates/companion-backend/src/events.rs`
- `crates/companion-backend/src/game_context.rs`
- `crates/companion-backend/src/host.rs`
- `crates/companion-backend/src/inproc.rs`
- `crates/companion-backend/src/lib.rs`
- `crates/companion-backend/src/lock_ext.rs`
- `crates/companion-backend/src/overlay_window.rs`
- `crates/companion-backend/src/overlay_windows.rs`
- `crates/companion-backend/src/paths.rs`
- `crates/companion-backend/src/settings.rs`
- `crates/companion-backend/src/shell_commands.rs`
- `crates/companion-backend/src/startup.rs`
- `crates/companion-backend/src/state.rs`
- `crates/companion-backend/src/storage.rs`
- `crates/companion-backend/src/updates.rs`
- `crates/companion-backend/src/url.rs`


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
Write `.scratch/cleanup-audit/reports/W1-be-seam.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-34** — orchestrator decision: `ReemitFilter` has no production user. Delete it together with the unit tests that only exercise it (rule 3 DEAD WITH OWN TESTS); list the deleted tests.
  - Kategorie: Dead Code/Backend
  - Datei:Zeile: backend/src/events.rs:197-258 + Tests :502-545
  - Beschreibung: `ReemitFilter`: Tauri-Rest ohne Produktionsnutzer
  - Nachweis: rg: Definition + 3 eigene Tests
  - Empfehlung: nur mit ausdrücklicher Freigabe gemeinsam mit seinen 3 Tests entfernen; sonst als Legacy markieren
  - notwendige Tests: `cargo test -p companion-backend`, Clippy beide Workspaces
  - Quell-IDs: DC-14, BE-01, A-01
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-36** — orchestrator decision: `quit_sequence` has no production caller (the app uses its own `quit_steps`). Delete it with the unit tests that only exercise it; list them.
  - Kategorie: Backend
  - Datei:Zeile: backend/src/startup.rs:282-296 + Tests :393-438
  - Beschreibung: `quit_sequence` durch `quit_steps()` der App ersetzt
  - Nachweis: rg: Definition, Doc-Verweis, 2 Tests
  - Empfehlung: vorher „Exit auch bei abgelaufenem Flush“ in desktop_quit.rs absichern; dann `#[cfg(test)]` oder Entfernen (Testabbau mit Freigabe)
  - notwendige Tests: startup-Tests, `--test desktop_quit` (windows-app)
  - Quell-IDs: DC-16, BE-03
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-35** — orchestrator decision: step 1 only: put `spawn_forwarder`/`BusReceiver`/`DeliveredEvent` behind `#[cfg(test)]` if and only if every user is `#[cfg(test)]` code of this crate. `host::fake` counts: check how it is gated. If an integration test or a feature-gated module uses them, skip and report under "Needs test-support feature". Do not remove the broadcast path.
  - Kategorie: Backend/Architektur
  - Datei:Zeile: events.rs:94-101, 172-177, 262-308; host.rs:788-795
  - Beschreibung: `spawn_forwarder`/`BusReceiver`/lossy broadcast ohne Produktions-Subscriber; host::fake beobachtet einen Pfad, den das Produkt nicht nutzt
  - Nachweis: alle `subscribe()`/`spawn_forwarder`-Aufrufe liegen in Testcode
  - Empfehlung: Schritt 1: hinter `#[cfg(test)]` bzw. nach host::fake. Schritt 2 (Owner): Tests auf `subscribe_lossless` umstellen, dann broadcast-Kanal entfernen
  - notwendige Tests: events/host/storage/loadscreen_manager/overlay_window-Tests, windows-app
  - Quell-IDs: DC-15, BE-02, A-02
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] Body-identical tests in `events.rs`: `subscriber_receives_the_event_with_untouched_payload` and `a_publish_right_after_subscribing_is_received` are reported as identical (same payload, same assertions). Compare them; if they are identical in everything but the name, delete the second one and list it under "Deleted tests". If they differ, keep both.

- [EXPLICIT] X3: the storage tests use a fixed path under `std::env::temp_dir()` (around the tests near line 1017 of `storage.rs`). Switch them to `tempfile::tempdir()` (already a dev-dependency, see the tests in `startup.rs`), keeping every assertion. Parallel test processes must not share a path.

- [EXPLICIT] `SetJungleTrackerConfigArgs` (defined in `companion-ipc`, never constructed): the backend binds the same command with its own type. Do NOT delete the ipc type. If the backend's own args type is field-for-field and serde-attribute identical, replace the backend type with the ipc type; otherwise skip and report the difference.

## Findings by file (53 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### (location not given: find by symbol)
- [CHECK] DC-be-seam-kimi-p1:F1 (bestätigt)  | Der lossy Broadcast-/Forwarder-Pfad hat keinen Produktivkonsumenten || = lossy Forwarder/BusReceiver test-only (BE-seam-persistence-sol F1/F2, Q-be-runtime-sol-p1 F4)
- [CHECK] DC-be-seam-kimi-p1:F2 (bestätigt)  | `CatalogCall` und `catalog_args` sind Reste des gelöschten Pipe-Dispatchers || = DC-be-seam-sol F1 (catalog_args/CatalogCall prod=0)
- [CHECK] DC-be-seam-kimi-p1:F3 (bestätigt)  | `ReemitFilter` ist ungenutzte Tauri-Reemit-Infrastruktur || = DC-be-seam-sol F2 (ReemitFilter, Tauri-Altpfad)
- [CHECK] DC-be-seam-kimi-p1:F4 (bestätigt)  | `FakeHost` dupliziert `StandaloneParts` vollständig || = FakeHost≡StandaloneParts (Q-be-runtime-sol-p1-solnach F2)

### crates/companion-backend/src/command_args.rs
- [CHECK] BE-seam-persistence-sol:F3 (bestätigt) `crates/companion-backend/src/command_args.rs:298–326`; `crates/companion-backend/src/star… | Drei Fassaden existieren nur noch für Tests || = CatalogCall/init_storage-Fassade/quit_sequence
- [CHECK] DC-be-seam-sol:F1 (bestätigt) `crates/companion-backend/src/command_args.rs:299–325` | Zweiter Katalogbinder besitzt keinen Produktaufrufer mehr || catalog_args/CatalogCall prod=0
- [E3-TEST] DC-be-seam-muse:F2 (bestätigt) crates/companion-backend/src/command_args.rs:301-325 | `catalog_args`/`CatalogCall` nur von Tests benutzt (Produkt bindet über `CatalogArgs`/`bind`) || deckt sich mit DC-ipc-tooling-terra/BE-seam (CatalogCall nur tests/catalog_args.rs); Test-Umbau E3
- [CHECK] DUP-cross-crate-muse-p2s1:F2 (bestätigt) crates/companion-backend/src/command_args.rs:301-326 | `command_args::catalog_args` ist eine tote Parallel-Bindung zu `bind` || deckt sich mit DC-be-seam-muse F2 (catalog_args/CatalogCall nur Tests)

### crates/companion-backend/src/events.rs
- [CHECK] DUP-cross-crate-sol-p2s1:F1 (bestätigt) - `crates/companion-backend/src/events.rs:197-257` - `crates/companion-backend/src/command… | Testadapter und historische Hilfs-APIs stehen weiterhin im Produktionsmodul || = ReemitFilter, CatalogCall/catalog_args, Vision-Test-Wrapper, ID-Cutoff (bekannt, T2/T3)
- [E3-TEST] DUP-cross-crate-sol-p2s1:F4 (bestätigt) - `crates/companion-backend/src/events.rs:316-333` - `crates/companion-backend/src/events.… | Ein Event-Test ist vollständig redundant; zwei Vision-Tests duplizieren dieselbe Bildfixture || events.rs:317 subscriber_receives_the_event_with_untouched_payload und :349 a_publish_right_after_subscribing_is_received sind körpergleich (gleiche Payload/Assertions). Testentfernung nur mit Freigabe (E3); Vision-Fixtu…
- [CHECK] Q-be-runtime-sol-p1:F4 (bestätigt) `crates/companion-backend/src/events.rs:196-258,264-307`; Testhost `crates/companion-backe… | Tauri-Reemit-Filter und Forwarder-Infrastruktur sind nur noch Testcode || = ReemitFilter/EventBus-Forwarder test-only (BE-seam-persistence-sol F1/F2)
- [CHECK] DC-be-seam-sol:F2 (bestätigt) `crates/companion-backend/src/events.rs:196–258`, `:264–308`; `crates/companion-backend/sr… | Alte Shell-Helfer sind nur noch Testcode, werden aber produktiv exportiert || ReemitFilter nur Tests (Tauri-Altpfad)
- [CHECK] ARCH-seam-sol-p1:F2 (bestätigt) `crates/companion-backend/src/events.rs:198-258,497-542` | `ReemitFilter` ist ausschließlich verbliebener Tauri-Testcode || = ReemitFilter (Tauri-Rest)
- [CHECK] BE-seam-persistence-sol:F1 (bestätigt) `crates/companion-backend/src/events.rs:198–258` | Der Tauri-Re-Emit-Filter hat keinen Produktaufrufer mehr || = ReemitFilter test-only
- [CHECK] DUP-backend-b-terra:F1 (bestätigt) `crates/companion-backend/src/events.rs:199-258` | Verwaister Tauri-Reemit-Filter liegt noch im Produktcode || = DC-be-seam F2
- [CHECK] Q-be-runtime-sol-p1-solnach:F3 (bestätigt) `crates/companion-backend/src/events.rs:199–258, 264–308` | Frühere Tauri-Brückenhelfer sind ausschließlich noch Testinfrastruktur || = ReemitFilter/Forwarder test-only (Q-be-runtime-sol-p1 F4 auf Terra)
- [CHECK] ARCH-seam-sol-p1:F1 (bestätigt) `crates/companion-backend/src/events.rs:35-40,55-56,73-80,95-101,134-137,172-176,264-308` | Die best-effort Event-Bus-Schiene hat keine Produktkonsumenten mehr || = EventBus::subscribe/spawn_forwarder test-only (BE-seam-persistence-sol F2)
- [CHECK] BE-seam-persistence-sol:F2 (bestätigt) `crates/companion-backend/src/events.rs:38–40,55–56,73–76,94–100,132–137,171–176,264–308` | Broadcast-Kanal und Forwarder werden nur noch von Tests gelesen || EventBus::subscribe und spawn_forwarder nur in host.rs cfg(test)-Modulen (Z.456/811) und events-Tests; prod nutzt subscribe_lossless. Risiko mittel: Kern des Event-Busses, publish-Pfad wird angefasst; Event-Namen/Payload…
- [OK] BE-seam-persistence-muse:F9 (bestätigt) crates/companion-backend/src/events.rs:1-28, 201-205, 289; backend.rs:1-10; paths.rs:3-15;… | Stale Tauri-Doku in Shard-Dateien nach Cutover (Kommentarhygiene, auch als F1-Beleg) || Im Backend-src gibt es 43 Treffer für 'Tauri'. Veraltete Kommentare nach dem Cutover; reine Doku-Hygiene.
- [OK] ARCH-seam-muse-p1:F7 (bestätigt) crates/companion-backend/src/events.rs:2-8,54,201-213,289-290; crates/companion-backend/sr… | Veraltete Tauri-Kommentare beschreiben gelöschte Shell-/Tap-Architektur || Deckt sich mit BE-seam-persistence F9 (Tauri-Kommentare). Dazu kommt der veraltete StubBackend-Text in backend_web.rs.
- [CHECK] Q-be-runtime-muse-p1:F1 (bestätigt) crates/companion-backend/src/events.rs:218-258 (Tests: 502-542) | `ReemitFilter` ist toter Tauri-Altlast-Code, nur von seinen eigenen Tests genutzt || Deckt sich mit BE-seam-persistence F1.
- [E3-TEST] BE-seam-persistence-muse:F1 (bestätigt) crates/companion-backend/src/events.rs:218-259 | ReemitFilter ohne Produktivaufrufer (Tauri-Ära-Leiche) || ReemitFilter kommt nur in events.rs vor (Definition und Tests :504-538); es gibt keinen Produktivaufrufer. Die Tests dafür würden mitfallen (E3).
- [CHECK] DC-be-seam-muse:F1 (bestätigt) crates/companion-backend/src/events.rs:218-260 | `ReemitFilter` (inkl. `unregister`) hat keinen Produktaufrufer mehr || deckt sich mit DC-be-seam-sol F2 (ReemitFilter ohne Produktaufrufer)
- [CHECK] DC-be-seam-muse:F4 (bestätigt) crates/companion-backend/src/events.rs:267-308 | `spawn_forwarder`/`BusReceiver` werden produktiv nicht benutzt (nur Test-Fake) || deckt sich mit T2 (EventBus spawn_forwarder nur Test-Fake in host.rs); Risiko mittel
- [E3-TEST] DUP-backend-b-muse:F13 (bestätigt) crates/companion-backend/src/events.rs:317-332, crates/companion-backend/src/events.rs:349… | Zwei Events-Tests sind sachlich identisch || deckt sich mit T7 (events.rs:317 ≡ :349); Testlöschung nur mit E3
- [E3-TEST] Q-be-runtime-muse-p1:F2 (abgeschwächt) crates/companion-backend/src/events.rs:37,55-64,94-101,132-141,173-176,262-308 | Lossy-Broadcast-Schiene (`broadcast`-Channel, `subscribe()`, `spawn_forwarder`) ist produktiv ungenutzt || Deckt sich mit BE-seam-persistence F2: Test-Seam für Host-Tests (E3).
- [CHECK] ARCH-seam-muse-p1:F2 (abgeschwächt) crates/companion-backend/src/events.rs:56,94-103,132-179,267-308 | Verlustbehafteter `broadcast`-Kanal + `spawn_forwarder` haben keinen Prod-Leser mehr || Deckt sich mit BE-seam-persistence F2 (Test-Seam).

### crates/companion-backend/src/host.rs
- [OK] Q-be-runtime-sol-p1-solnach:F2 (bestätigt) `crates/companion-backend/src/host.rs:624–698` | `FakeHost` dupliziert den bereits vorhandenen Zustandscontainer || FakeHost (host.rs:624-645, cfg(test)) wiederholt die Felder von inproc::StandaloneParts (inproc.rs:54ff) 1:1 inkl. cfg(windows)-Felder; nur Testcode

### crates/companion-backend/src/inproc.rs
- [CHECK] ARCH-seam-muse-p2:F3 (bestätigt) crates/companion-backend/src/inproc.rs:275-283, 710-735 (`EventStream`); Zwilling in crate… | Zwei identische Lossless-Stream-Adapter (`subscribe_lossless` → `AppEvent`) in InProc- und Desktop-Backend || Deckt sich mit Q-be-runtime-p1 F3 (Stream-Unwrap 2-3×).
- [OK] DUP-cross-crate-muse-p2s2:F10 (bestätigt) crates/companion-backend/src/inproc.rs:549-572 | Wortgleiche `GetItemDb`-/`GetStaticMeta`-Arme in `inproc` || GetItemDb/GetStaticMeta-Arme in inproc.rs bis auf Funktion gleich; ~10 Zeilen

### crates/companion-backend/src/overlay_window.rs
- [CHECK] DC-be-sessions-muse:F4 (bestätigt) crates/companion-backend/src/overlay_window.rs:291-304 und :317-333 | `show_overlay`/`hide_overlay` duplizieren die Sichtbarkeits-Vorarbeit || show_overlay/hide_overlay teilen 4 Zeilen Sichtbarkeitsvorarbeit; Mikro-Duplikat ~5 Zeilen

### crates/companion-backend/src/overlay_windows.rs
- [OK] DC-be-sessions-kimi-p3:F1 (abgeschwächt) `crates/companion-backend/src/overlay_windows.rs`:62-97,187-205,383-449; `crates/companion… | Mehrere `pub`-Exports haben ausschließlich Crate-interne Konsumenten || Sichtbarkeits-Verengung pub->pub(crate) ohne Zeilenersparnis (= DC-be-sessions-terra F1, T12 Sichtbarkeitshygiene)

### crates/companion-backend/src/startup.rs
- [CHECK] ARCH-seam-sol-p2-solnach:F3 (bestätigt) `crates/companion-backend/src/startup.rs:150–170,287–300` | Startup-Produkt-API enthält eine Testfassade und einen unbenutzten Quit-Ablauf || quit_sequence test-only (= DC-be-seam-sol F3); init_storage (startup.rs:166) pub-Fassade nur für tests/contract.rs:451
- [CHECK] DUP-cross-crate-sol-p2s5:F4 (bestätigt) `crates/companion-backend/src/startup.rs:166-170`, `:287-296`, `:393-435`; Vergleich: `cra… | Testseitige Startup-Exports an die tatsächlich ausgeführten Produktpfade anbinden || = init_storage-Fassade + quit_sequence test-only (BE-seam-persistence-sol F3, DC-be-seam-sol F3); Quit-Garantien zuerst am echten Ablauf absichern
- [CHECK] DC-be-seam-sol:F3 (bestätigt) `crates/companion-backend/src/startup.rs:281–296` | `quit_sequence` testet einen nicht mehr verwendeten Beenden-Pfad || quit_sequence: einzige Prod-Erwähnung ist Doc-Kommentar
- [CHECK] DUP-cross-crate-muse-p2s5:F14 (bestätigt) crates/companion-backend/src/startup.rs:150, crates/companion-backend/src/startup.rs:189, … | Drei nur intern genutzte `pub fn` in startup.rs ohne externe Aufrufer || deckt sich mit DC-be-seam-muse F7
- [OK] DC-be-seam-muse:F7 (bestätigt) crates/companion-backend/src/startup.rs:150,189,214,253,302; crates/companion-backend/src/… | Mehrere `pub`-Items in `startup.rs`/`host.rs` sind nur dateiintern benutzt (Sichtbarkeit zu weit) || install_lifecycle_sink/load_trackers/load_settings/on_gameflow/FLUSH_BOUND nur startup.rs, WeakHandle nur host.rs; Sichtbarkeit verengen
- [CHECK] ARCH-seam-muse-p2:F11 (abgeschwächt) crates/companion-backend/src/startup.rs:201-211; einziger Produktaufrufer startup.rs:189-1… | `load_tracker_configs` — Closure-Injektion für genau einen Produktaufrufer || load_tracker_configs hat den Test startup.rs:441/455 als zweiten Aufrufer; die Closure-Injektion ist der Test-Seam.
- [E3-TEST] BE-seam-persistence-muse:F3 (bestätigt) crates/companion-backend/src/startup.rs:281-297 | quit_sequence ohne Prod-Aufrufer – die App quit_steps()-Ordnung in chrome.rs ist die lebende Wahrheit || quit_sequence wird nur in den startup.rs-Tests aufgerufen (:410/:433); chrome.rs nutzt quit_steps. Die Tests pinnen eine nicht mehr gelebte Ordnung, daher E3.
- [OK] Q-be-runtime-muse-p2:F2 (bestätigt) crates/companion-backend/src/startup.rs:287-297 | `quit_sequence` ist produktiv ungenutzte Abstraktion mit tests-getriebener Existenz || Deckt sich mit BE-seam-persistence F3 (quit_sequence nur in Tests).
- [CHECK] DUP-backend-b-muse:F10 (bestätigt) crates/companion-backend/src/startup.rs:287-297, crates/companion-backend/src/events.rs:25… | Nur testgenutzte oder tote pub-Oberfläche (Sammelfund) || Sammelfund deckt sich mit T2/T3 (quit_sequence, ReemitFilter, CatalogCall, jungle_vision-Getter)
- [CHECK] ARCH-seam-muse-p2:F1 (bestätigt) crates/companion-backend/src/startup.rs:287-298 (Funktion), 395-437 (beide zugehörigen Tes… | `startup::quit_sequence` ist tot — der echte Quit-Pfad lebt in `desktop/chrome.rs` || Deckt sich mit BE-seam-persistence F3.

### crates/companion-backend/src/state.rs
- [CHECK] ARCH-seam-sol-p2-solnach:F4 (bestätigt) `crates/companion-backend/src/state.rs:30–44,99–135`; `crates/companion-backend/src/storag… | Backend pflegt bereits vorhandene IPC-Datentypen nochmals || = Loading-Enums backend state.rs vs ipc payloads.rs (ARCH-seam-sol-p2 F2 Terra)
- [CHECK] Q-be-runtime-sol-p2-solnach:F4 (bestätigt) `crates/companion-backend/src/state.rs:49–53`; `crates/companion-backend/src/live_client.r… | LCU-Transportgleichheit über den Typ statt wiederholte Feldvergleiche ausdrücken || Lcu hat genau port+token (state.rs:50-53), derive(PartialEq, Eq) deckungsgleich mit den 5 manuellen Vergleichen; Prüfzeitpunkte im Poller erhalten (lcu_client.rs/live_client.rs sensibel)
- [OK] ARCH-seam-sol-p2:F2 (bestätigt) `crates/companion-backend/src/state.rs:99-135`; Vergleich: `crates/companion-ipc/src/paylo… | Drei Loading-Wire-Enums werden im Backend erneut definiert || LoadingLifecycle/Presentation/Reason in backend state.rs:99-135 variantengleich zu ipc payloads.rs:626-663 (beide camelCase); Backend serialisiert eigene Kopie. Zusammenführung auf ipc-Typ (+Default) hält Wire byte-gleic…

### crates/companion-backend/src/storage.rs
- [OK] DC-be-seam-kimi-p3:F2 (bestätigt) `crates/companion-backend/src/storage.rs:289-290`, `crates/companion-backend/src/storage.r… | Exportdokumentation ist doppelt und verweist mehrfach auf die entfernte Tauri-/JS-Struktur || Doku-Absatz storage.rs:761-768 wortgleich doppelt; Tauri-Verweise (:289, :341, :345, :768) veraltet seit D-71 (neu, nur Kommentare)
- [CHECK] DC-be-seam-kimi-p3:F1 (bestätigt) `crates/companion-backend/src/storage.rs:476-543`, `crates/companion-backend/src/storage.r… | LCU- und V5-Timeline-Caches duplizieren dieselbe Persistenzlogik || = Timeline-Caches storage.rs (ARCH-seam-sol-p2-solnach F5)
- [CHECK] Q-be-runtime-sol-p2-solnach:F2 (bestätigt) `crates/companion-backend/src/storage.rs:476–547,644–656` | Identische Timeline-Cache-Mechanik für LCU und V5 zusammenführen || = Timeline-Caches storage.rs (ARCH-seam-sol-p2-solnach F5)
- [OK] ARCH-seam-sol-p2-solnach:F5 (bestätigt) `crates/companion-backend/src/storage.rs:476–550,644–657` | Timeline-Caches duplizieren denselben Speicheralgorithmus || storage.rs:476-505 cache/cached_match_timeline ≡ :521-540/:644 cache/cached_v5_timeline bis auf Tabellenname (beide LIMIT 200). Nur Code bündeln; Tabellen/Migrationen unverändert
- [CHECK] ARCH-seam-muse-p2:F6 (bestätigt) crates/companion-backend/src/storage.rs:476-518 und 521-543, 644-657 | `cache_match_timeline`/`cached_match_timeline` und `cache_v5_timeline`/`cached_v5_timeline` sind viermal diese… || Deckt sich mit Q-be-runtime-p2 F4; Lese- und Schreibpaar je zweimal.
- [CHECK] DUP-cross-crate-muse-p2s6:F1 (bestätigt) crates/companion-backend/src/storage.rs:476-518, crates/companion-backend/src/storage.rs:5… | LCU- und V5-Timeline-Cache sind zeilenidentische Parallelimplementationen in storage.rs || deckt sich mit T5 (Timeline-Caches)
- [OK] Q-be-runtime-muse-p2:F4 (bestätigt) crates/companion-backend/src/storage.rs:476-518,521-549,644-656 | Duplizierte Timeline-Cache-Implementierung für LCU- und V5-Tabelle in `storage.rs` || cache_match_timeline und cache_v5_timeline in storage.rs:476/521: gleiche SQL-Struktur (INSERT mit cached_at-Zähler, DELETE-Rotation), nur die Tabelle unterscheidet sich. Ein Helfer mit Tabellennamen ist möglich; das Sch…
- [OK] DC-be-seam-muse:F9 (bestätigt) crates/companion-backend/src/storage.rs:760-768 | Doppelter Doc-Absatz an `redacted_snapshot` || Doku-Absatz storage.rs:761-768 doppelt; zweiter erwähnt veraltete 'Tauri shell'
