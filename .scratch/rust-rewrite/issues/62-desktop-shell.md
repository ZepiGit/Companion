# 62 — Dioxus: Desktop-Shell mit `InProcBackend`
Status: ready
Blocked by: 44, 60
Phase: P5
Type: task

## Ziel
`lol-companion-next.exe` startet das Backend im selben Prozess, zeigt die Dioxus-UI im rahmenlosen Fenster, hat Tray, Schließ-Verhalten, Autostart-Schalter und startet den Overlay-Prozess — ohne Tauri.

## Lies zuerst
- `src-tauri/src/main.rs` (setup-Hook, Tray `:741-761`, Close `:765-774`, Logging `:479-551`), `src-tauri/tauri.conf.json` (Fenster, CSP)
- `crates/companion-backend/src/{inproc,startup,paths}.rs`, `crates/companion-app/src/main.rs` (Spike aus Ticket 09)
- Dioxus-0.7-Doku: `Config` (`with_window`, `with_data_directory`, `with_navigation_handler`, `with_disable_context_menu`, `with_windows_browser_args`), Tray, `WindowCloseBehaviour` (Quelle im Answer)

## Ändere/Erzeuge
- `crates/companion-app/src/main.rs`, `src/desktop/{mod,window,tray,autostart,single_instance,smoke}.rs`
- `tests/preview/next/native-smoke.spec.js` (läuft nur mit `NATIVE_CDP_URL`), `.github/workflows/verify.yml` (Job `native-smoke` erweitert), `CHANGELOG.md`

## Schritte
1. Start: `paths` → Logging → `Backend` → `startup::start` → Dioxus-Fenster 1080×720, Mindestgröße 1080×720, ohne Dekoration; `InProcBackend` als Context.
2. Navigation: der Handler lässt nur die eigene App-URL zu; externe Links öffnen ausschließlich über `open_release`. Das WebView2-Datenverzeichnis liegt unter dem Datenordner.
3. Tray: Linksklick zeigt das Fenster; Menü „Anzeigen", „Beenden". Schließen beendet die App; mit `minimizeTray_v1 = "1"` versteckt es das Fenster.
4. Autostart: `autoStart_v1` schreibt bzw. entfernt den Eintrag `LoL Companion` unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; nur auf Nutzerklick.
5. Eine Instanz: ein zweiter Start bringt das vorhandene Fenster nach vorn (benannter Mutex + Nachricht über die Pipe).
6. Overlay: `overlay_host` aus dem Backend startet `companion-overlay.exe` nach `overlayRenderer_v1`.
7. Smoke: `--smoke` beendet nach erfolgreichem Start mit Exit 0; mit `--remote-debugging-port` verbindet sich `native-smoke.spec.js` per CDP und prüft: Titelleiste sichtbar, fünf Tabs, `#about-version` zeigt die Version, keine Konsolenfehler.

## Orakel
Lokal: `scripts/gates.sh win` und der Web-Preview bleiben grün; Unit-Tests für Autostart-Pfad (pur: Registry-Wert als String) und Navigationsregel. Windows: „Offen bis Push: `--smoke`, CDP-Smoke, Tray, Autostart".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- `cargo build --locked --target x86_64-pc-windows-gnu -p companion-app` linkt lokal.
- Daten liegen am selben Ort wie bei der Tauri-App; mit `COMPANION_DATA_DIR` an einem anderen (Test belegt die Pfadwahl).
- Commit `feat(app): add the desktop shell with the in-process backend`.

## Grenzen
Der Registry-Eintrag für Autostart ist der einzige neue Schreibzugriff außerhalb des Datenordners und bleibt Opt-in.

## Answer
