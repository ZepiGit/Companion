# 44 — `InProcBackend` und Vertragstest
Status: resolved
Blocked by: 43
Phase: P4
Type: task

## Ziel
`companion_backend::InProcBackend` implementiert `trait Backend`: jeder der 62 Commands ist per Name mit JSON-Argumenten aufrufbar, jedes der 18 Events kommt im Strom an.

## Lies zuerst
- `crates/companion-ipc/src/{backend,commands,events}.rs`, `src-tauri/src/commands.rs`, `contract.md` Abschnitt 1
- Tauri-Doku zur Umbenennung von Command-Argumenten (snake_case → camelCase), Quelle im Answer

## Ändere/Erzeuge
- `crates/companion-backend/src/inproc.rs`, `src/startup.rs` (startet die Hintergrundaufgaben aus `contract.md` Abschnitt 5 ohne Tauri), `tests/contract.rs`, `CHANGELOG.md`

## Schritte
1. `InProcBackend::invoke(cmd, args)`: ein `match` über alle `CommandName`-Varianten; je Arm ein Argument-Struct mit `#[serde(rename_all = "camelCase")]`, das dieselben Namen annimmt wie Tauri, dann der Aufruf der Backend-Funktion, dann `serde_json::to_value`. Fehler behalten ihren Text.
2. `subscribe()` liefert den Strom des `EventBus`.
3. `startup::start(backend)` startet Game-Watcher, Hold-Key-Poller, Observer und Bridge in derselben Reihenfolge wie der setup-Hook; unter Nicht-Windows startet es nur die plattformneutralen Aufgaben.
4. `tests/contract.rs`:
   - Jede `CommandName`-Variante ergibt mit leeren Argumenten entweder ein Ergebnis oder einen Argument-Fehler, nie „unknown command".
   - Für jeden Command aus dem Mock (`tools/preview/mock-bootstrap.js:368-695`) werden die dort verwendeten Argumentnamen akzeptiert (der Test liest eine aus dem Mock exportierte Liste; ergänze dafür `tools/oracle/export-command-args.mjs`).
   - `storage_set` gefolgt von `subscribe` liefert `app-storage-changed` mit gleichem Key.
5. Die Tauri-Wrapper in `src-tauri/src/commands.rs` bleiben, wie sie sind.

## Orakel
`tests/contract.rs`. Mutationsprobe: entferne einen `match`-Arm, sieh den Test rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- 62 von 62 Commands sind im `match`; die Zahl steht im Answer.
- Commit `feat(backend): add the in-process backend and the contract test`.

## Grenzen
Kein Command ändert Namen, Argumente oder Ergebnisform.

## Answer

**Gebaut.** `companion_backend::InProcBackend` (`crates/companion-backend/src/inproc.rs`) implementiert `companion_ipc::backend::Backend`.

- **Commands:** `invoke` ist ein einziges `match` über `CommandName`, **ohne Wildcard**: 62 von 62 Varianten (Enum, `CommandName::ALL`, Dispatch-Arme und `argument_names` per Skript gezählt und als Menge verglichen, keine Dublette). Das Ticket nennt 62; das stimmt mit dem Enum überein (die 59 stammten aus Ticket 20, drei Commands kamen mit Ticket 25 dazu). Jeder Arm bindet die JSON-Argumente an ein eigenes Struct mit `#[serde(rename_all = "camelCase")]` (wo vorhanden die Structs aus `companion-ipc`), ruft die Backend-Funktion und macht `serde_json::to_value`; Fehlertexte bleiben unverändert (`Err(String)` der Funktion). Ein Argumentfehler hat die Form `invalid args for command `x`: missing field `y``; `null` zählt als `{}`, Nicht-Objekte sind ein Argumentfehler.
- **Argumentnamen, Tauri-Doku:** Tauri erwartet die Argumente als JSON-Objekt mit camelCase-Schlüsseln (`invoke('my_custom_command', { invokeMessage: 'Hello!' })`), `rename_all = "snake_case"` schaltet das um: https://v2.tauri.app/develop/calling-rust/ (Abschnitt „Passing Arguments“). Der Test `an_argument_must_be_the_camel_case_name_tauri_accepts` belegt `myChampionId` als angenommen und `my_champion_id` als abgelehnt.
- **Ereignisstrom:** `subscribe()` ist der `EventBus`-Kanal als `Stream` (handgeschrieben über `futures_util::Stream`, keine neue Abhängigkeit); `Lagged` wird wie beim Forwarder geloggt und übersprungen.
- **Host ohne Fenster:** `InProcBackend::headless(config_dir, cache_dir, app_version, runtime)` baut `StandaloneParts` (alle Zustände besitzend, `pub`, damit eine Shell mit Fenstern einen eigenen `Host` darum baut) und einen `HeadlessHost`: Shell-Fenster existieren nicht, die Win32-Sonden antworten „kein Spielfenster“. `InProcBackend::new(handle, …)` nimmt jeden anderen `Handle`.
- **Start:** `startup::start` startet `plan()` in der Reihenfolge des setup-Hooks: SQLite-Init + Tracker-Config, Gameflow-Listener (Relikt-Reset), Settings, Caches, Mayhem-Preload, Game-Watcher; unter Windows danach Hold-Key-Poller, Augment-Observer, Native-Overlay-Bridge. Nicht-Windows: nur die ersten sechs. Die Reihenfolge ist Daten (`startup::plan`, getestet ohne Watcher zu starten).
- **Mock-Namen:** `tools/oracle/export-command-args.mjs` liest den `switch (command)` aus `tools/preview/mock-bootstrap.js` (per Suche gefunden, nicht per Zeilennummer) und schreibt `crates/companion-backend/tests/fixtures/mock-command-args.json` (63 Commands in 57 Handlern, 62 + `get_app_version`, das nur der Mock kennt). In `package.json` hängt der Export in `oracle` und `oracle:check` (zwei Zeilen), also im Gate `js`. Der Test liest die Datei per `include_str!`. Für jeden Namen, den ein Handler liest, muss ein Command des Handlers ihn als Feld seines Argument-Structs führen (die Feldnamen liest `argument_names` aus dem abgeleiteten `Deserialize`, nicht aus einer Handliste). Gemeinsame Handler (`set_overlay_move_mode`/`preview_overlay` lesen `enable` und `show`) prüfen die Vereinigung.

**Tests (`tests/contract.rs`, 12; dazu ein Unit-Test in `startup.rs`):** Dispatch deckt alle Commands; leere Argumente ergeben für jeden Command ein Ergebnis oder einen Argumentfehler, nie „unknown command“, und einen Argumentfehler genau bei den 40 Commands mit Pflichtargumenten (fest gepinnte Liste der 22, die `{}` annehmen); das fehlende Feld im Fehlertext steht in `argument_names`; Mock-Namen angenommen; Mock und Backend bedienen dieselben 62 Commands; `storage_set` dann `subscribe` liefert `app-storage-changed` mit gleichem Key (und der Wert steht in SQLite); der Hauptschalter schreibt `settings.json` und sendet `overlay-control`; Ereignisreihenfolge; Startreihenfolge.

**Rot vor der Umsetzung:** `cargo test --locked -p companion-backend --test contract` → Exit 101, `error[E0432]: unresolved import `companion_backend::inproc`` (`tests/contract.rs:6`) und `...::startup`.

**Mutationsproben (alle wiederhergestellt, `diff` gegen die Sicherung leer):**
- Arm `GetRelicTimersSnapshot` entfernt: Exit 101, `error[E0004]: non-exhaustive patterns: `CommandName::GetRelicTimersSnapshot` not covered`. Das ist roter als ein Testfehler: das `match` ist ohne Wildcard, ein fehlender Arm bricht den Build, der Vertragstest kann gar nicht erst laufen.
- Derselbe Arm antwortet `Err("unknown command: …")`: `every_command_with_empty_arguments_gives_a_result_or_an_argument_error` rot (`contract.rs:115`), Exit 101.
- `rename_all` von `DraftIntelArgs` entfernt: drei Tests rot (`missing field `my_champion_id``, `the mock reads `enemyIds` for ["get_draft_intel"]`).
- `JungleRouteArgs.champion_key` auf `key` umbenannt: Mock-Test rot (`the mock reads `championKey``).
- `storage_set` veröffentlicht den Wert als Key: `storage_set_reaches_the_event_stream_with_the_same_key` rot (`left: key "de"`, `right: key "uiLang_v1"`).

**Gates (Worktree-Wurzel, mit Cargo-Lock):** `scripts/gates.sh rust` Exit 0 (Backend-Lib 582, `contract` 12, `companion-app` 104); `scripts/gates.sh win` Exit 0 (Clippy `-D warnings` für `x86_64-pc-windows-gnu`, Workspace und `companion-app`; übersetzt die Windows-Zweige von `inproc.rs` und `startup.rs` mit); `scripts/gates.sh js` Exit 0 (720/720, `oracle:check` inklusive `mock-command-args.json ok`). Keine neue Dependency, `supply` daher nicht gefahren. Rauchlauf (nicht eingecheckt): `startup::start` im Tempverzeichnis unter Linux, `storage_initialize` kehrt nach dem Init zurück, `state.sqlite3` steht im Config-Dir.

**Abweichungen und Begründung:**
1. Das `match` hat keinen Wildcard-Arm (siehe Mutationsprobe 1). Der Test „nie unknown command“ bleibt sinnvoll, weil er Arme fängt, die absichtlich oder aus Versehen so antworten.
2. Sieben Commands führt der Leer-Argument-Lauf nicht aus (`set_borderless_windowed`, `restore_game_config` schreiben `game.cfg`; `check_update`, `get_mayhem_tiers`, `get_season_ranks`, `get_item_db`, `get_static_meta` gehen ins Netz). Für sie gilt die Kompilierzeit-Abdeckung und `argument_names`.
3. Das Backend-Ende der Commands, die in `src-tauri/src/main.rs` wohnen (Overlay-Schalter, Move-Mode, Loadscreen-Schalter, Spielkonfiguration, Relikt, Replay), ist in `inproc.rs` nachgebaut, weil `main.rs` sie nicht in `companion-backend` hat und die Tauri-Wrapper unverändert bleiben sollen. `persist_overlay_control` und `confirmed_terminal_gameflow` (in `startup.rs`) sind Kopien. Beide Fassungen leben bis zum Cutover nebeneinander; danach entfällt `main.rs`.
4. Der Gameflow-Listener hört am Kanal (`spawn_forwarder`), nicht an einer synchronen Senke: im Tauri-Fall lief er im `publish_sync`-Aufruf, hier kommt er asynchron an. `confirmed_terminal_gameflow` prüft gegen den aktuellen Laufzeitzustand, ein verspätetes Ereignis löscht also keine neue Sitzung. Ein Unit-Test pinnt die Regel; die Reihenfolge gegenüber dem Tracker ist unter Last nicht getestet.
5. Der Vordergrund-Hook und das Härten der Fenster (`companion-win`) stehen nicht in `startup`: `companion-win` hängt von `companion-backend` ab, ein Rückverweis wäre ein Zyklus. Die Shell mit Fenstern startet beide nach `startup::start`, wie sie im setup-Hook zuletzt kommen. Pipe-Host und Tray sind Shell-Teile.
6. `publish_native_overlay_minimap` antwortet außerhalb von Windows mit einem Fehler (es gibt keine Bridge); `get_augment_selection_snapshot` liefert dort den Leerlauf-Snapshot, `set_augment_overlay_enabled` und `set_monitored_keys` tun nichts. Unter Windows ist der Fenstername der Bridge fest `"overlay"` (die Pipe-Sitzung steht für den Anker, wie `dispatch_overlay` in `main.rs`).
7. Zusätzlich zur Ticketliste geändert: `crates/companion-backend/src/lib.rs` (zwei Module, ein Re-Export), `package.json` (zwei Zeilen), `tools/oracle/export-command-args.mjs`, `crates/companion-backend/tests/fixtures/mock-command-args.json`.

Offen bis Push: Windows-Laufzeit von `startup::start` (Hold-Key-Poller, Augment-Observer, Native-Overlay-Bridge unter `InProcBackend`, bisher nur per Cross-Clippy übersetzt); der `HeadlessHost` hat keine Win32-Sonden (`league_game_is_foreground`, Spielfenster-Rect und -Monitor antworten „keins“), die Desktop-Shell (Ticket 62) braucht dafür einen eigenen `Host` über `StandaloneParts` und startet danach Vordergrund-Hook und Fensterhärtung; Gameflow-Listener-Reihenfolge gegen den Relic-Tracker unter echter Last; `check_update` bekommt die App-Version vom Aufrufer (Ticket 63 legt die Quelle fest).

CHANGELOG-Zeile: - **In-Process-Backend und Vertragstest (Ticket 44):** `companion_backend::InProcBackend` setzt den Trait `Backend` direkt auf den Backend-Modulen um: alle 62 Commands per Name mit JSON-Argumenten in einem `match` ohne Wildcard (camelCase-Structs wie Tauri, Fehlertexte unverändert), `subscribe()` liefert den `EventBus`-Strom, `startup::start` startet die Hintergrundaufgaben des setup-Hooks in derselben Reihenfolge (unter Nicht-Windows nur die plattformneutralen). `tests/contract.rs` prüft jeden Command mit leeren Argumenten, die Argumentnamen des Preview-Mocks (neuer Export `tools/oracle/export-command-args.mjs`, im Gate `oracle:check`) und `storage_set` → `app-storage-changed`. **Warum:** die Dioxus-Desktop-Shell ruft das Backend ohne Tauri und ohne Pipe. **Gates:** rust, win, js grün; Mutationsproben (Arm entfernt, Umbenennung, falscher Key) belegt. **Review durch Michel nötig:** Startup verdrahtet Game-Watcher und Hold-Key-Poller.

