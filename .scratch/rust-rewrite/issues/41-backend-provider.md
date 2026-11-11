# 41 — Backend: Provider, Historie, Draft
Status: ready
Blocked by: 40
Phase: P4
Type: task

## Ziel
Alle Module ohne Spielzugriff — Provider, Match-Historie, Draft-Analyse — liegen in `companion-backend`, ihre Commands sind normale `async fn`, und ihre Tests laufen nativ auf Linux.

## Lies zuerst
- `porting-map.md` Abschnitt 9, `contract.md` Abschnitte 1 und 5
- `src-tauri/src/{recommendations,mobalytics_direct,lolalytics_direct,mayhem,season_archive,data_dragon,augment_provider,augment_catalog,jungle_route,riot_api,draft_intel,pick_advisor,match_history,profile_parser}.rs` — jeweils die `use`-Zeilen, die Command-Signaturen und jede Stelle mit `AppHandle`, `State<`, `app.emit`
- `src-tauri/src/lib.rs`, `src-tauri/src/fixtures/`

## Ändere/Erzeuge
- `git mv` der genannten Dateien und von `src-tauri/src/fixtures/` nach `crates/companion-backend/src/`
- `crates/companion-backend/src/lib.rs`, `src-tauri/src/commands.rs` (neu: die Tauri-Wrapper), `src-tauri/src/main.rs`, `CHANGELOG.md`

## Schritte
1. Je Modul: verschieben, dann jede Command-Funktion in zwei Teile trennen — die Logik als `pub async fn name(backend: &Backend, args…) -> …` im Backend, der `#[tauri::command]`-Wrapper gleichen Namens in `src-tauri/src/commands.rs`, der nur den Zustand holt und weiterreicht. Namen, Argumente und Rückgabetypen bleiben gleich.
2. `app.emit(...)` in diesen Modulen (`status` aus `data_dragon.rs`, `mayhem-tiers`, `match-history`) wird `backend.events.publish(...)` mit demselben Namen und Payload.
3. Arbeite Modul für Modul; nach jedem Modul `scripts/gates.sh rust && scripts/gates.sh win`.
4. Die 19 `#[ignore]`-Tests behalten Attribut und Begründung.

## Orakel
Die umgezogenen Modultests laufen nativ: `cargo test -p companion-backend`. Der Namens-Test aus Ticket 20 bleibt grün (62 Commands). Mutationsprobe an einem Provider-Parser deiner Wahl.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- Testzahlen je Modul vor und nach dem Umzug stehen im Answer und sind gleich.
- `git diff -M --stat` zeigt die Dateien als Renames.
- Commit `refactor(backend): move providers, history and draft modules out of the tauri shell`.

## Grenzen
Kein Provider-Verhalten ändert sich: gleiche URLs, gleiche Timeouts, gleiche Cache-Dateien. `lcu_client.rs`, `live_client.rs`, `game_watcher.rs` bleiben für Ticket 42.

## Answer
