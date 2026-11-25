# 62 — Dioxus: Desktop-Shell mit `InProcBackend`
Status: resolved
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

- **Start** (`desktop/host.rs::boot`): Datenverzeichnis, rotierendes Log unter `paths::log_dir`, eine Instanz, dann `InProcBackend` und `startup::start`. Danach Vordergrund-Hook und Overlay-Host. `boot` schreibt die Registry nicht. Ein WebView2-Pfad, der keine Verzeichnis ist, bricht den Start ab. `DesktopBackend` ist der `AppBackend` des Fensters; ohne `boot` (Headless-Tests) bleibt der Stub.
- **Fenster:** ohne Dekoration, Mindestgröße 1080×720, WebView2-Daten unter `<Daten>/webview2`, Kontextmenü aus. Navigation nur die eigene Origin `dioxus://`. Titelleiste ziehbar; die drei Buttons stoppen den Drag.
- **Schließen:** `use_wry_event_handler` stellt den Dioxus-Kontext her. `minimizeTray_v1` wird im Handler aus dem aktuellen Pref-Signal gelesen. `"1"` versteckt, jeder andere Wert beendet nach `shutdown`. Anzeigen setzt `set_minimized(false)` vor `set_visible` und `set_focus`.
- **Autostart:** nur der Nutzerklick auf `#auto-start`. Ein fehlgeschlagener Registry-Zugriff lässt den gespeicherten Wert stehen (`stored_after_click`). Der Wert ist der Exe-Pfad, in Anführungszeichen, wenn er ein Leerzeichen enthält.
- **Eine Instanz:** Mutex `Local\LoLCompanion.SingleInstance`. Der zweite Start schreibt `show` auf `\\.\pipe\LoLCompanion.Show` und wiederholt, solange die Pipe fehlt oder belegt ist. Der erste setzt ein Flag und weckt den Loop per `request_redraw`; der Handler im Dioxus-Kontext zeigt das Fenster.
- **Overlay:** bei `overlayRenderer_v1 = native` oder `COMPANION_OVERLAY=native` startet `companion-overlay.exe` neben der Exe, Pipe nur für diese PID, 16 Commands, 10 Events. Das Kind liegt vor `accept` in einem Job mit `KILL_ON_JOB_CLOSE`. Quit droppt den Job. Stirbt das Kind vor dem Connect, endet die Runde und der nächste Start darf beginnen. EOF setzt `host_eof`; der nächste Frame schließt das eframe-Fenster.
- **Smoke:** `--smoke` beendet 5 s nach dem ersten Render mit Exit 0. `--remote-debugging-port=` geht an WebView2. `native-smoke.spec.js` überspringt das Onboarding, zählt fünf Tabs unter `#tabs-nav`, öffnet den App-Subtab und prüft `#about-version` sichtbar gleich `0.2.0`. Nur mit `NATIVE_CDP_URL`. Der CI-Schritt legt `ui/assets/brand-mark.svg` nach `target/.../release/assets/` neben die Exe, bevor der Smoke läuft.

**Tests.** `cargo test --locked --manifest-path crates/companion-app/Cargo.toml --test desktop_shell` → 12 passed. Darunter: Origin statt Präfix (`http://dioxus.` abgelehnt), Fremd-Autorität unter dem eigenen Schema abgelehnt, WebView-Pfad ist eine Datei → Fehler, fehlgeschlagener Klick behält den alten Wert, Klickziel ist die kanonische Repository-URL, Anzeigen setzt Unminimize vor Focus, zweiter Start wiederholt eine fehlende Pipe, der Win32-Code eines fehlgeschlagenen Pipe-Öffnens bleibt erhalten (2/231/5), Overlay-Kind ist vor dem `accept` gebunden.

**Abweichungen.**
1. Der Repository-Link bleibt ein `href`: das Markup ist byte-gleich zu `ui/index.html:803` und wird von `tests/settings_ssr.rs:351` geprüft. Der Klick ruft `open_release` mit der kanonischen URL `https://github.com/ZepiGit/Companion/`, weil `valid_release_url` (`crates/companion-backend/src/updates.rs:135`) nur URLs unter diesem Präfix annimmt; die alte Adresse im `href` leitet GitHub weiter. Dioxus 0.7.10 würde den `href` selbst per `webbrowser::open` öffnen, bevor der eigene Handler gefragt wird (`dioxus-desktop-0.7.10/src/webview.rs`); deshalb `event.prevent_default()`. Quelle: gelesener Crate-Quelltext, nicht die Doku-Seite.
2. Die Show-Nachricht läuft über eine eigene Pipe `\\.\pipe\LoLCompanion.Show`, nicht über die Overlay-Pipe. Die Overlay-Pipe bleibt der Sitzung vorbehalten.
3. Der Review hat die Opt-in-Schreibzugriffe auf `game.cfg` und LCU als die der alten Shell erkannt. Keine neuen Endpunkte, nichts Automatisches, nichts auf der Overlay-Pipe. Nichts davon wurde still abgeschaltet.
4. Der Exe-Name bleibt `companion-app.exe` bis Ticket 63. `lol-companion-next.exe` und `lol-companion.exe` sind die späteren Namen.
5. Der Empfehlungs-Cache liegt unter `%LOCALAPPDATA%/dev.miche.lolcompanion`, dem Tauri-`app_cache_dir`. `COMPANION_DATA_DIR` legt ihn unter `<root>/cache`.
6. Zusätzliche Dateien: `desktop/{mod,navigation,paths,window,autostart,single_instance,tray,smoke,host,chrome,backend}.rs`, `tests/desktop_shell.rs`, `tests/preview/next/native-smoke.spec.js`. Dependencies nur unter `cfg(windows)`, außer `companion-backend`, das die Pfadregel auf jedem Ziel braucht: `companion-win`, `tokio` (process), `windows` 0.61, `tracing`, `tracing-subscriber` 0.3, `tracing-appender` 0.2, `rusqlite` 0.41 bundled. `titlebar.rs` und `settings/app.rs` bekommen die Klicks. `state.rs` nimmt auf Windows `DesktopBackend`. `playwright.config.js` hängt das Projekt `native-smoke` nur an, wenn `NATIVE_CDP_URL` gesetzt ist.
7. `CHANGELOG.md` nicht angefasst. Zeile unten. Der Windows-Feature-Satz hat zusätzlich `Win32_System_JobObjects`.

**Runde 2 (Review).** Befund 5 ist dieser Abschnitt (Abweichung 1 neu geschrieben).
1. [Befund 1, blocker] `write_show` verliert den Win32-Code nicht mehr: `win32_io_error` (`desktop/single_instance.rs`) liest ihn aus den unteren 16 Bit des HRESULT und gibt `io::Error::from_raw_os_error` zurück, `pipe_missing_or_busy` liegt daneben und ist auf Linux geprüft. Vorher war `kind() == Other` und `raw_os_error() == None`, der Retry griff nie und der zweite Start brach nach dem ersten `CreateFileW` ab. Test `a_failed_show_pipe_open_keeps_its_win32_code` (2 → `NotFound`+retry, 231 → `Some(231)`+retry, 5 → kein retry); `a_second_start_retries_a_missing_or_busy_show_pipe` unverändert.
2. [Befund 2, blocker] `#about-repository` öffnet wieder: Klick auf `settings::app::CANONICAL_REPOSITORY_URL` = `https://github.com/ZepiGit/Companion/`, `href` bleibt `…/LoLCompanion`. Ohne den Schrägstrich lehnt `valid_release_url` ab (`starts_with("https://github.com/ZepiGit/Companion/")`), der Klick lief also weiter ins `Err`. Gepinnt von `a_failed_registry_write_keeps_the_stored_switch_value` (App-Seite) und `valid_release_url_rejects_foreign_hosts_and_metachars` (Backend-Seite).
3. [Befund 3] Der tote Close-Handoff (`CLOSE_PENDING`, `note_native_close`, `take_native_close`) ist gelöscht; der `WAKE`-Kommentar nennt jetzt `request_redraw`/`WM_PAINT` und den Dioxus-Handler in `main.rs`.
4. [Befund 4] Entscheidung zu den Konstanten: `boot_writes_registry`, `quit_ends_child`, `page_exits_on_host_eof`, `change_for` und `on_close` sind gelöscht, samt ihren `debug_assert!`-Aufrufen und Assertions. Sie konnten nie rot werden, und `change_for`/`on_close` hatten keinen Produktionsaufrufer. `watch_child` bleibt: es nimmt drei Eingaben und unterscheidet die Ergebnisse wirklich; sein Aufruf in `bind_child` dokumentiert den Zustand vor `accept`.
5. [Befund 7] Navigation prüft die Autorität: nur leer, `index.html` und `assets` (die Segmente, die Dioxus und das eigene Markup bedienen). `dioxus://evil.example/x` fällt durch, Test erweitert.
6. [Befund 6] Overlay-Kind: `kill_on_drop(true)` und auf dem `OpenProcess`-Fehlerpfad wird der Job-Handle geschlossen.
7. [Befund 9] Der Run-Key bleibt nicht offen: `current_exe()` läuft vor `RegOpenKeyExW`.
8. [Befund 8] Kommentar am Anchor nennt den wahren Grund (Markup-Parität zu `ui/index.html:803`).

**Belege Runde 2.** `cargo test --locked --test desktop_shell` aus `crates/companion-app` → `test result: ok. 12 passed`. `--test settings_ssr` → 15 passed. `cargo test -p companion-backend --lib updates` → 9 passed (darunter `valid_release_url_rejects_foreign_hosts_and_metachars`). `cargo check --locked --target x86_64-pc-windows-gnu` aus `crates/companion-app` → `Finished`, Exit 0. Mutationsprobe in einem Lauf: `win32_io_error` auf `io::Error::other` zurück, `navigation_allowed` auf die reine Schema-Regel zurück, `CANONICAL_REPOSITORY_URL` auf `…/LoLCompanion` zurück → genau drei rot (`a_failed_show_pipe_open_keeps_its_win32_code:182`, `only_the_app_origin_may_navigate:59`, `a_failed_registry_write_keeps_the_stored_switch_value:157`), 9 grün; danach alle drei Dateien aus der Kopie zurück, `cmp` byte-gleich, erneut 12/12 grün.

**Runde 3 (Review).** Alle neun Runde-2-Befunde sind bestätigt erledigt. Fünf neue Minors, alle behoben:
1. Die `watch_child`-Berufung in `bind_child` verwarf ihren Rückgabewert und lieferte für „gebunden, `accept` noch offen" `Ended` — das Gegenteil der Beschriftung. `desktop/overlay_life.rs` ist samt `ChildWatch`, Re-Export und Test gelöscht; der Kommentar nennt jetzt das `select!` auf `child.wait`.
2. `stored_after_click` borgte `MINIMIZE_TRAY_ON` für `autoStart_v1`. `autostart.rs` hat jetzt ein eigenes `AUTOSTART_ON = "1"`, damit ein Literal nicht zwei Vertragsschlüssel verschiebt.
3. `APP_SCHEME` war ein Duplikat von `APP_ORIGIN` ohne Produktionsnutzer und mit abweichendem Doc-Text. Gelöscht; der Test baut die Asset-URL aus `APP_ORIGIN`.
4. `SHOW_RETRY` stand unter `#[cfg_attr(not(windows), allow(dead_code))]`. Jetzt `#[cfg(windows)]` — kein `allow`-Flicken über einer plattformgebundenen Konstante.
5. Der Kommentar im Navigations-Test behauptete, der Handler müsse `http://dioxus.` abweisen; tatsächlich lehnt Dioxus' Wrapper diese Präfixe vorher ab. Der Kommentar sagt jetzt, dass die Regel das zweite Netz ist.

**Belege Runde 3.** `cargo test --locked --test desktop_shell` aus `crates/companion-app` → 11 passed (der gelöschte Overlay-Test entfällt), `--test settings_ssr` → 15 passed, `cargo check --locked --target x86_64-pc-windows-gnu` → Exit 0.

**Offen bis Push:** `--smoke` Exit 0, CDP-Smoke (Titelleiste, fünf Tabs, Version, Konsole), Tray-Klick, Registry-Schreiben, zweiter Start über die Pipe, Overlay-Kind (auch der `kill_on_drop`-Pfad), Vordergrund-Hook auf dem UI-Thread.

**CHANGELOG-Zeile:**
- **Desktop-Shell (Ticket 62):** `lol-companion-next` startet das Backend im selben Prozess, rahmenloses 1080×720-Fenster, Tray („Anzeigen"/„Beenden"), Schließen nach `minimizeTray_v1`, Autostart `LoL Companion` nur auf Nutzerklick, eine Instanz über Mutex und Show-Pipe, Overlay-Kind nach `overlayRenderer_v1`. **Warum:** die Dioxus-UI läuft ohne Tauri. **Gates:** Regeltests 11/11, `settings_ssr` 15/15, `updates` 9/9, `cargo check --locked --target x86_64-pc-windows-gnu` grün. `cargo build --locked --target x86_64-pc-windows-gnu` aus `crates/companion-app` → `Finished dev profile`, exe `target/x86_64-pc-windows-gnu/debug/companion-app.exe`. Erster Link rot (5 Fehler: Mutex-Match, `tracing`, `tokio/process`, Event-Strom nicht `Unpin`, `tao` nicht im Binary). Danach grün. `scripts/gates.sh rust|win|js` Exit 0; `next` 372 passed mit den zwei Baseline-Roten `settings-previews.spec.js:29` ×2 aus `baseline.md`.

