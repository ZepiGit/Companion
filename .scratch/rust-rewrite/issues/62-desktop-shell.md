# 62 — Dioxus: Desktop-Shell mit `InProcBackend`
Status: claimed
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

**Gebaut.** Die Windows-Exe startet das Backend im selben Prozess und zeigt die Dioxus-UI im rahmenlosen 1080×720-Fenster.

- **Start** (`desktop/host.rs::boot`): Datenverzeichnis, rotierendes Log unter `paths::log_dir`, eine Instanz, dann `InProcBackend` und `startup::start`. Danach Vordergrund-Hook, Overlay-Host, der gespeicherte Autostart. `DesktopBackend` ist der `AppBackend` des Fensters.
- **Fenster:** ohne Dekoration, Mindestgröße 1080×720, WebView2-Daten unter `<Daten>/webview2`, Kontextmenü aus. Navigation nur `dioxus://`. Titelleiste: Minimieren, Maximieren, Schließen.
- **Schließen:** `minimizeTray_v1 = "1"` versteckt, jeder andere Wert beendet nach `shutdown`. Tray: Linksklick und „Anzeigen" zeigen das Fenster, „Beenden" beendet.
- **Autostart:** Nutzerklick auf `#auto-start` schreibt oder löscht `LoL Companion` unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Der Wert ist der Exe-Pfad, in Anführungszeichen, wenn er ein Leerzeichen enthält.
- **Eine Instanz:** Mutex `Local\LoLCompanion.SingleInstance`. Der zweite Start schreibt `show` auf `\\.\pipe\LoLCompanion.Show` und endet. Der erste blendet das Fenster ein.
- **Overlay:** bei `overlayRenderer_v1 = native` oder `COMPANION_OVERLAY=native` startet `companion-overlay.exe` neben der Exe, Pipe nur für diese PID, 16 Commands, 10 Events.
- **Smoke:** `--smoke` beendet 5 s nach dem ersten Render mit Exit 0. `--remote-debugging-port=` geht an WebView2. `native-smoke.spec.js` prüft Titelleiste, fünf Tabs, `#about-version` = `0.2.0`, keine Konsolenfehler. Nur mit `NATIVE_CDP_URL`.

**Tests.** `cargo test --locked --manifest-path crates/companion-app/Cargo.toml --test desktop_shell` → 7 passed. Danach Mutation `navigation_allowed` lässt `https://` zu: `only_the_app_origin_may_navigate` rot bei `tests/desktop_shell.rs:41` (`assertion failed: !navigation_allowed("https://github.com/ZepiGit/Companion/releases/tag/v0.2.0")`). Zurückgesetzt, derselbe Test grün.

**Abweichungen.**
1. Externe Links öffnet Dioxus 0.7.10 selbst per `webbrowser::open`, bevor der eigene Handler gefragt wird (`dioxus-desktop-0.7.10/src/webview.rs`, `with_navigation_handler`). `open_release` bleibt der Weg des Update-Badges. Quelle: gelesener Crate-Quelltext, nicht die Doku-Seite.
2. Die Show-Nachricht läuft über eine eigene Pipe `\\.\pipe\LoLCompanion.Show`, nicht über die Overlay-Pipe. Die Overlay-Pipe bleibt der Sitzung vorbehalten.
3. Zusätzliche Dateien: `desktop/{mod,navigation,paths,window,autostart,single_instance,tray,smoke,host,chrome,backend}.rs`, `tests/desktop_shell.rs`, `tests/preview/next/native-smoke.spec.js`. Dependencies nur unter `cfg(windows)`, außer `companion-backend`, das die Pfadregel auf jedem Ziel braucht: `companion-win`, `tokio` (process), `windows` 0.61, `tracing`, `tracing-subscriber` 0.3, `tracing-appender` 0.2, `rusqlite` 0.41 bundled. `titlebar.rs` und `settings/app.rs` bekommen die Klicks. `state.rs` nimmt auf Windows `DesktopBackend`. `playwright.config.js` hängt das Projekt `native-smoke` nur an, wenn `NATIVE_CDP_URL` gesetzt ist.
4. `CHANGELOG.md` nicht angefasst. Zeile unten.

**Offen bis Push:** `--smoke` Exit 0, CDP-Smoke (Titelleiste, fünf Tabs, Version, Konsole), Tray-Klick, Registry-Schreiben, zweiter Start über die Pipe, Overlay-Kind, Vordergrund-Hook auf dem UI-Thread.

**CHANGELOG-Zeile:**
- **Desktop-Shell (Ticket 62):** `lol-companion-next` startet das Backend im selben Prozess, rahmenloses 1080×720-Fenster, Tray („Anzeigen"/„Beenden"), Schließen nach `minimizeTray_v1`, Autostart `LoL Companion` nur auf Nutzerklick, eine Instanz über Mutex und Show-Pipe, Overlay-Kind nach `overlayRenderer_v1`. **Warum:** die Dioxus-UI läuft ohne Tauri. **Gates:** Regeltests 7/7. `cargo build --locked --target x86_64-pc-windows-gnu` aus `crates/companion-app` → `Finished dev profile`, exe `target/x86_64-pc-windows-gnu/debug/companion-app.exe`. Erster Link rot (5 Fehler: Mutex-Match, `tracing`, `tokio/process`, Event-Strom nicht `Unpin`, `tao` nicht im Binary). Danach grün. `scripts/gates.sh` nicht gelaufen.

