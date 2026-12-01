# 24 — Overlay-Host in `src-tauri`
Status: resolved
Blocked by: 21, 23, 08
Phase: P2
Type: task

## Ziel
Mit `overlayRenderer_v1 = "native"` (oder `COMPANION_OVERLAY=native`) startet die Tauri-App `companion-overlay.exe`, versorgt sie mit Events, beantwortet ihre Requests und spiegelt Sichtbarkeit und Geometrie der Anker-Fenster; ohne den Schalter verhält sich die App wie bisher.

## Lies zuerst
- `spec.md` Abschnitt „Architektur" (Anker-Fenster), `contract.md` Abschnitt 3
- `src-tauri/src/main.rs:120-470` (die zwölf Commands, die das Overlay ruft), `src-tauri/src/overlay_window.rs` (nur lesen), `src-tauri/src/state.rs` (`overlay_move_mode`)
- `ui/overlay.js:1-120`, `ui/loadscreen.js:1-40`, `ui/storage.js:9-13`

## Ändere/Erzeuge
- `src-tauri/src/overlay_host.rs` (neu), `src-tauri/src/main.rs` (Modul, Start im setup-Hook)
- `ui/overlay.js`, `ui/loadscreen.js` (je ein früher Ausstieg), `ui/tests/overlay-native-renderer.test.mjs` (neu)
- `README.md` (Abschnitt zum nativen Overlay), `CHANGELOG.md`

## Schritte
1. **Schalter:** `renderer_is_native()` liest zuerst `COMPANION_OVERLAY`, dann den Storage-Key `overlayRenderer_v1`; Default `webview`.
2. **Kind-Prozess** (nur bei `native`): `companion-overlay.exe` liegt neben der eigenen exe. Starte es mit `--pipe`, hänge es an ein Job-Objekt mit `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, damit es mit der App endet. Stirbt das Kind, starte es neu mit Backoff 1 s, 2 s, 5 s, höchstens fünfmal je Minute.
3. **Sitzung:** `pipe::listen()`, `accept(kind_pid)`, dann `ServerSession` aus Ticket 22. Event-Quelle ist `EventTap::subscribe()`, gefiltert auf die Events aus `contract.md` Abschnitt 3.
4. **Requests:** `dispatch(app, cmd, args)` ruft für die zwölf Overlay-Commands die bestehenden Command-Funktionen mit `app.state::<…>()` auf und gibt deren Ergebnis als JSON zurück. Jeder andere Command ergibt `Err("command not available to the overlay")`.
5. **Fenster spiegeln:** Alle 100 ms, solange ein Kind verbunden ist, liest der Host von den Tauri-Fenstern `overlay` und `loadscreen` Sichtbarkeit, äußere Position und Größe sowie `overlay_move_mode` aus `AppState` und sendet bei Änderung eine `Window`-Nachricht.
6. **Kein Doppel-Overlay:** `ui/overlay.js` und `ui/loadscreen.js` prüfen direkt nach dem Storage-Start `AppStorage.getItem("overlayRenderer_v1") === "native"` und beenden dann ihre Initialisierung, bevor sie etwas rendern. Der Node-Test belegt beide Zweige.
7. Unit-Tests für `renderer_is_native` (Reihenfolge Env vor Storage) und für die Backoff-Folge.

## Orakel
`ui/tests/overlay-native-renderer.test.mjs` (Default rendert, `native` rendert nichts); Unit-Tests. Mutationsprobe am JS-Ausstieg. Laufzeit: „Offen bis Push: Host startet Kind, Kind verbindet sich (Windows-CI, Job `native-smoke`)".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- Ohne Schalter ist `git diff` im Laufzeitverhalten leer: der Host-Task startet nicht.
- `git diff --stat` zeigt unter `src-tauri/src/` nur `overlay_host.rs` und `main.rs`.
- Commit `feat: add the overlay host that feeds the native overlay process`.

## Grenzen
Keine Änderung an `overlay_window.rs`, `win_overlay.rs`, `loadscreen_manager.rs`, `hold_keys.rs`.

## Answer
