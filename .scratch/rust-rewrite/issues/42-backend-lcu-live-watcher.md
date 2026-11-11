# 42 — Backend: LCU, Live-Client, Game-Watcher (Vanguard-relevant)
Status: ready
Blocked by: 41
Phase: P4
Type: task

## Ziel
`lcu_client.rs`, `live_client.rs`, `local_http.rs`, `game_watcher.rs`, `game_context.rs` und die Logik von `loadscreen_manager.rs` liegen in `companion-backend`; ihr Verhalten gegenüber Client und Spiel ist Zeichen für Zeichen dasselbe.

## Lies zuerst
- `spec.md` Regel 6 (Ausnahme für die Tickets 42 und 43) und `CLAUDE.md:7-24`
- Die sechs Dateien vollständig; markiere jede Zeile mit `AppHandle`, `State<`, `app.emit`, `app.state`, Fensteraufrufen

## Ändere/Erzeuge
- `git mv` der Dateien nach `crates/companion-backend/src/`
- `src-tauri/src/commands.rs` (Wrapper), `src-tauri/src/main.rs`, `CHANGELOG.md`

## Schritte
1. Vorher: `git stash`-frei arbeiten; sichere je Datei die Liste aller URL-Pfade, HTTP-Methoden und WebSocket-Subscriptions: `grep -n '"/\(lol-\|riotclient\|liveclientdata\)\|\.get(\|\.post(\|\.patch(\|\.delete(\|OnJsonApiEvent' <datei> > /tmp/vg-before-<datei>.txt`.
2. Verschiebe die Dateien. Die einzige inhaltliche Änderung ist der mechanische Ersatz: `AppHandle`/`State<…>` → `&Backend`, `app.emit(name, payload)` → `backend.events.publish(name, payload)`.
3. `loadscreen_manager.rs`: die Fensteraufrufe (Position, Größe, Sichtbarkeit des Tauri-Fensters `loadscreen`) bleiben in `src-tauri` als kleiner Adapter, der einen Trait `LoadscreenWindow` implementiert; die Session-Logik zieht um.
4. Nachher dieselben `grep`-Listen erzeugen und mit `diff` gegen die Vorher-Listen vergleichen: null Unterschiede außer Zeilennummern.
5. Trage unter `## Answer` jede inhaltlich geänderte Zeile ein (Datei, alte Zeile, neue Zeile).

## Orakel
`diff` der grep-Listen ist leer bis auf Zeilennummern; umgezogene Tests laufen nativ. Mutationsprobe an einem Parser-Test deiner Wahl.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- Die Liste der geänderten Zeilen steht im Answer; keine betrifft URL, Methode, Subscription, Header, TLS-Einstellung oder Poll-Intervall.
- Unter `## Answer` steht „Review durch Michel nötig: Vanguard-relevante Dateien verschoben".
- Commit `refactor(backend): move the lcu, live client and watcher modules`.

## Grenzen
Kein neuer Endpunkt, kein neuer Schreibzugriff, keine Intervalländerung. `import_runes`/`import_spells` bleiben nutzerausgelöste Opt-ins.

## Answer
