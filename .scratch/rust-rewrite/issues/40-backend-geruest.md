# 40 — `companion-backend`: Zustand, Settings, Storage, Pfade, Event-Bus
Status: ready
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
