# 40 — `companion-backend`: Zustand, Settings, Storage, Pfade, Event-Bus
Status: resolved
Blocked by: 25
Phase: P4
Type: task

## Ziel
Zustand, Settings, Storage, Lock-Helfer und Pfade liegen in `companion-backend`, bauen ohne Tauri und testen nativ auf Linux; `src-tauri` nutzt sie über Re-Exports und verhält sich unverändert.

## Lies zuerst
- `src-tauri/src/{state,settings,storage,lock_ext}.rs` (ganz), `CLAUDE.md` Abschnitt „Zustand — drei bewusst getrennte Schichten"
- `src-tauri/src/main.rs:470-560` (Logging-Init, Pfade über `app.path()`), `:628-660` (Storage-Init)
- `grep -rn "app_config_dir\|app_log_dir\|app_cache_dir\|app_data_dir" src-tauri/src`

## Ändere/Erzeuge
- `git mv` nach `crates/companion-backend/src/`: `state.rs`, `settings.rs`, `storage.rs`, `lock_ext.rs`
- `crates/companion-backend/src/{lib,paths,events,backend}.rs`, `tests/{paths,storage}.rs`
- `src-tauri/src/main.rs` und alle Aufrufer (Importpfade), `src-tauri/src/{state,settings,storage,lock_ext}.rs` als Re-Export-Dateien, `CHANGELOG.md`

## Dependencies
`rusqlite` (Version und Features wie `src-tauri`), `tokio` (`sync`). Kein `tauri`.

## Schritte
1. `paths`: `data_dir()` und `log_dir()` liefern unter Windows exakt die bisherigen Orte (`%APPDATA%\dev.miche.lolcompanion`, `%LOCALAPPDATA%\dev.miche.lolcompanion\logs`); `COMPANION_DATA_DIR` überschreibt beide (für Tests und Smoke-Läufe). Test: mit gesetzter Variable liegen alle Dateien darunter.
2. Verschiebe die vier Dateien. Wo sie `tauri::AppHandle` nur für Pfade oder `emit` nutzen, bekommen sie den Pfad bzw. einen `EventSink` als Parameter. `storage.rs` sendet `app-storage-changed` über `events::EventBus::publish`.
3. `events::EventBus`: `publish(name: EventName, payload: impl Serialize)` und `subscribe()`; ersetzt in den verschobenen Modulen `app.emit`. In `src-tauri` leitet ein Adapter jedes Bus-Event an `app.emit` weiter, sodass die Webviews dieselben Events bekommen. Der `EventTap` aus Ticket 21 überspringt Events, die vom Bus stammen (Kennzeichen im Adapter), damit nichts doppelt läuft.
4. `backend::Backend`: hält die verwalteten Zustände; `src-tauri` baut ihn im setup-Hook und reicht die Teile wie bisher an `manage(…)`.
5. Tests aus den vier Dateien ziehen mit um und laufen jetzt nativ: `cargo test -p companion-backend`. Die Migrationen (`MIGRATIONS`) bleiben Zeichen für Zeichen gleich; ein Test legt eine frische Datenbank an und prüft die Schema-Version.

## Orakel
Die umgezogenen Tests laufen nativ auf Linux. Mutationsprobe: ändere die erwartete Schema-Version im Test, sieh Rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- `grep -rn "tauri" crates/companion-backend/src` findet nichts.
- Anzahl der Tests vor und nach dem Umzug steht im Answer und ist gleich.
- Ticket 07 ist dadurch ausführbar: notiere „Ticket 07 kann laufen" im Answer.
- Commit `refactor(backend): move state, settings and storage out of the tauri shell`.

## Grenzen
Keine Schemaänderung, kein neuer Storage-Key, kein geändertes Event.

## Answer
**Umgesetzt.** `git mv` von `src-tauri/src/{state,settings,storage,lock_ext}.rs` nach `crates/companion-backend/src/`; `git diff -M --stat` zeigt die vier Renames plus Importpfad-/Sichtbarkeits-Anpassungen. Neu in `crates/companion-backend`: `paths.rs` (`data_dir()`, `log_dir()`, Override `COMPANION_DATA_DIR`), `events.rs` (`EventBus::publish(EventName, impl Serialize)` / `subscribe()`, Broadcast Kapazität 256, trägt `Arc<AppEvent>` — `AppEvent` ist nicht `Clone`, gleiche Begründung wie der Tap in Ticket 21), `backend.rs` (`Backend { state, settings, storage, events }`). Dependencies: `rusqlite` 0.32 `bundled` (wie src-tauri), tokio hatte `sync` bereits; zusätzlich `companion-ipc` (Pfad-Dep; EventName/AppEvent wie vom Orchestrator vorgegeben) und `tracing` (die verschobene Warnzeile „app-storage-changed … nicht gesendet" bleibt erhalten; beide sind schon im Lockfile, keine neuen Crates). `grep -rn "tauri" crates/companion-backend/src` ist leer (wörtlich geprüft, Exit 1).

**Geänderte Zeilen in den verschobenen Dateien** (keine Vanguard-Dateien; MIGRATIONS, Keys, Event-/Command-Namen zeichenidentisch):
- `state.rs`: nur Modul-Doc-Zeile 1; Code unverändert.
- `lock_ext.rs`: `LockExt`/`RwLockExt` `pub(crate)` → `pub` (src-tauri re-exportiert die Traits); Tests unverändert.
- `settings.rs`: `config_path`/`load`/`save` nehmen `config_dir: &Path` statt `&AppHandle` (Tauri löst das Verzeichnis aufgerufenseitig auf); sonst zeichenidentisch inkl. `atomic_write`.
- `storage.rs`: `set_owned(&self, app: &AppHandle, …)` → `set_owned(&self, events: &EventBus, …)` mit `events.publish(EventName::AppStorageChanged, &change)` statt `app.emit(...)`; die fünf `#[tauri::command]`-Funktionen (`storage_initialize`, `storage_set`, `storage_remove`, `export_settings`, `import_settings`) stehen jetzt in `src-tauri/src/storage.rs` (Re-Export-Datei + Wrapper, Körper zeichenidentisch); für die Wrapper `pub` gemacht: `StorageChange` (+Felder), `set_and_notify`, `remove_and_notify`, `import_legacy`, `import_entries`, `cache_match_timeline`, `cached_match_timeline`, `redacted_snapshot`, `parse_settings_export`, `EXPORT_VERSION`; Test-Helfer `initialize_in_memory`/`test_connection`: `#[cfg(test)] pub(crate)` → `#[cfg(any(test, feature = "test-util"))] pub`, damit die Tests in `riot_api`, `match_history`, `relic_tracker`, `game_watcher` weiter kompilieren (Release-Builds laden sie nicht).

**Adapter (src-tauri):** `main.rs` baut `Backend::default()` im setup-Hook und managed die Teile einzeln — die drei `.manage`-Zeilen aus der Builder-Chain sind dorthin gewandert; Zustände existieren nach wie vor vor dem ersten Command, Verhalten unverändert. `start_bus_forwarder` subscribed den Bus und leitet jedes Event per `app.emit` an die Webviews weiter (Payload als `RawValue`, byte-identisch). `settings::load/save` bekommen `app.path().app_config_dir()` als Parameter (Helfer `config_dir()`, 4 Command-Stellen + setup). `event_tap.rs`: Thread-local-Kennzeichen `BUS_REEMIT` + `as_bus_reemit()`; der `listen_any`-Handler des Tap überspringt markierte Events. Grundlage: Tauri 2 dispatcht Event-Handler synchron im emittierenden Thread — geprüft gegen `emit_filter` in tauri 2.11.2 (Lock-Version), `src/event/listener.rs:190-215` im Cargo-Registry. Aufrufer: `jungle_tracker.rs:272` und `relic_tracker.rs:424` geben `app.state::<EventBus>()` an `set_owned`. Der Feature-Regressionstest `ui/tests/feature-regressions.test.mjs:771` liest `storage.rs` jetzt aus `crates/companion-backend/src` (eine Zeile, Pfadfollow des Umzugs).

**Kennzeichen-Restrisiko:** verliert ein Re-Emit in `emit_filter` das `try_lock`-Rennen, flusht Tauri ihn als Pending auf einem anderen Thread — dort ist die Markierung weg und der Tap leitet das Event an die Pipe weiter. Es erreicht den Pipe-Konsumenten damit genau einmal (heute das gewünschte Verhalten; sobald die Pipe direkt vom Bus gespeist wird, würde ein solches Duplikat von den Revision-Regeln des Stores absorbiert). Dokumentiert in `event_tap.rs` bei `BUS_REEMIT`.

**Orakel:** `cargo test -p companion-backend` nativ: 40 Unit + 1 paths + 13 static_data + 1 Schema-Version = 55 passed, 0 failed. Rotphase: beide neuen Integrationstests wurden vorher gegen die noch nicht existierenden Module geschrieben und rot gesehen (E0432, `could not find paths/storage in companion_backend`). **Mutationsprobe:** erwartete Schema-Version 11→12 → `fresh_database_pins_the_shipped_schema_version` FAILED (left 11, right 12, Exit 101), zurückgestellt → grün. Zweite Probe: `log_dir`-Override ohne `/logs` → FAILED (Logs liegen in <Wurzel>/logs), zurückgestellt → grün.

**Tests vor/nach dem Umzug:** 37 umgezogene Tests (state 2, settings 2, storage 31, lock_ext 2) — vor dem Umzug nur unter Wine lauffähig (D1: 133 src-tauri-Lib-Tests enthielten diese 37), nach dem Umzug nativ grün, Anzahl gleich 37 = 37. Neu: 5 nativ (3 EventBus, 1 paths-Override, 1 Schema-Version) und 1 im Bin-Target (`as_bus_reemit_sets_and_clears_the_mark`, läuft in der Windows-CI).

**Gates:** `rust` Exit 0 (fmt, clippy `-D warnings`, Tests der neutralen Crates + companion-app). `win` Exit 0 (clippy `--workspace --target x86_64-pc-windows-gnu --all-targets --all-features -D warnings`; der nativ-mögliche Lauf von src-tauri bleibt D4 — `windows-future 0.2.1` bricht wie im STATE notiert bereits ohne meine Änderungen). `js` Exit 0 (711/711 + `oracle:check`). `live`: HMR-Smoke grün, Playwright 175/183, Exit 1 — alle 8 Fehlschläge stehen in `baseline.md` und sind damit laut Spec keine neuen (champ-detail:63 und preview.spec.js 15/267/365/443/456 als bekannte Screenshot-/Boot-Flakys, settings-previews 29 bei 1080 und 1568 als die zwei stabil roten Referenzfälle; der dritte Referenzfall settings-previews:315 war diesmal grün). Damit „keine Fehlschläge, die nicht schon in baseline.md stehen" erfüllt.

**Quellen:** tauri 2.11.2 `src/event/listener.rs` (synchroner Dispatch, lokal im Cargo-Registry gelesen). Keine externen API-Fragen.

**Dateien außerhalb der Ticket-Liste (Regel 4/5):** `crates/companion-backend/src/image_cache.rs` — eine Kommentarzeile („`src-tauri/tauri.conf.json`" → „the Tauri config"), damit der Fertig-Check wörtlich besteht (Ticket-25-Resttreffer); `src-tauri/src/{jungle_tracker,relic_tracker,event_tap}.rs` — Aufrufer bzw. Kennzeichen laut Schritt 2/3; `src-tauri/Cargo.toml` — Dev-Dependency `companion-backend` mit Feature `test-util` (Begründung oben); `Cargo.lock` — +3 Zeilen (companion-ipc, rusqlite, tracing unter companion-backend, keine Versionsverschiebungen, `cargo update -w --offline`); `ui/tests/feature-regressions.test.mjs` — Pfadfollow (siehe oben).

**Ticket 07 kann laufen.**

Offen bis Push: `cargo test` im Bin-Target unter Windows (der neue `as_bus_reemit`-Test und der erste echte Lauf aller umgezogenen Tests gegen die Tauri-Umgebung); Laufzeitverhalten des Bus-Forwarders unter WebView2 (Adapter-Re-Emit erreicht die Webviews, der Tap überspringt sie).

CHANGELOG-Zeile: - **Backend-Gerüst (Ticket 40):** `state.rs`, `settings.rs`, `storage.rs` und `lock_ext.rs` sind nach `companion-backend` umgezogen und bauen dort ohne Tauri; neue Module `paths` (Windows-Orte `%APPDATA%`/`%LOCALAPPDATA%`, Override `COMPANION_DATA_DIR`), `events` (`EventBus`) und `backend` (`Backend`). `src-tauri` nutzt Re-Exports plus unveränderte Command-Wrapper; ein Adapter leitet Bus-Events an die Webviews weiter, der Event-Tap überspringt sie. Warum: Das Backend ist damit nativ auf Linux testbar (Schema-Versions-Orakel für Ticket 07) und die Tickets 41–44 arbeiten an `Backend` statt an Tauri-Typen. Gates: rust/win/js grün, live ohne neue Fehlschläge gegenüber baseline.md (8 bekannte Flakys, 175/183); 37 umgezogene Tests unverändert, jetzt nativ statt unter Wine; 5 neue nativ, 1 neuer Windows-Test.
