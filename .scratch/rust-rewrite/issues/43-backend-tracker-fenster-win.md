# 43 — Backend: Tracker, Vision, Config, Updates, Bridge, Win32-Schicht (Vanguard-relevant)
Status: ready
Blocked by: 42
Phase: P4
Type: task

## Ziel
Die restlichen Module liegen außerhalb der Tauri-Shell: Tracker und Vision in `companion-backend`, die Win32-Schicht in `companion-win`; die Fensterlogik steuert den Overlay-Prozess direkt statt über Anker-Fenster.

## Lies zuerst
- `spec.md` Regel 6, `porting-map.md` Abschnitt 8
- `src-tauri/src/{win_overlay,overlay_window,hold_keys,game_config,updates,native_overlay_bridge,augment_overlay,augment_capture,augment_picks,jungle_tracker,jungle_capture,relic_tracker,overlay_host}.rs`
- `crates/companion-ipc/src/pipe.rs` (kopierte SID/SDDL-Helfer)

## Ändere/Erzeuge
- `Cargo.toml` (Mitglied `crates/companion-win`), `git mv src-tauri/src/win_overlay.rs crates/companion-win/src/`
- `git mv` der Tracker-, Vision-, Config-, Update- und Bridge-Module nach `crates/companion-backend/src/` (Windows-only Module hinter `#[cfg(windows)]`)
- `crates/companion-backend/src/overlay_windows.rs` (neu), `src-tauri/src/commands.rs`, `src-tauri/src/main.rs`, `CHANGELOG.md`

## Schritte
1. Sichere vorher je Vanguard-Datei die Liste der Win32-Aufrufe und Tastencodes: `grep -n "GetAsyncKeyState\|SetWinEventHook\|SetWindowPos\|SetWindowLongPtrW\|EnumWindows\|GetClassNameW\|SHQueryUserNotificationState\|VK_\|WindowMode" <datei>`.
2. `companion-win`: `win_overlay.rs` zieht um. Seine Aufrufe auf Tauri-Fenster (`w.show()`, `w.hide()`, `set_always_on_top`) ersetzt ein Trait `OverlayWindows { show, hide, reassert_topmost, set_interactive, hwnd }`, den der Aufrufer übergibt.
3. `overlay_windows.rs` im Backend implementiert `OverlayWindows` über den Overlay-Host: es sendet `Window`-Nachrichten an das Kind. Damit entfällt das Spiegeln der Anker-Fenster; entferne den 100-ms-Spiegel aus `overlay_host.rs`. Solange `overlayRenderer_v1 = "webview"` gilt, implementiert `src-tauri` denselben Trait weiter über die Tauri-Fenster.
4. `hold_keys.rs`, `game_config.rs`: verschieben; einziger Ersatz `app.emit` → `publish`.
5. `native_overlay_bridge.rs`: verschieben; die SID/SDDL-Helfer leben künftig einmal in `companion-ipc::pipe` und werden von der Bridge genutzt.
6. Nachher dieselben `grep`-Listen wie in Schritt 1; `diff` gegen vorher: null Unterschiede außer Zeilennummern.

## Orakel
`diff` der grep-Listen; umgezogene Tests (nativ, soweit nicht `cfg(windows)`). Windows: „Offen bis Push: `cargo test` der `cfg(windows)`-Module, Selbsttest des Overlays".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- `src-tauri/src/` enthält nur noch `main.rs`, `commands.rs`, Fenster-Adapter und Re-Exports.
- Liste der inhaltlich geänderten Zeilen im Answer; „Review durch Michel nötig" vermerkt.
- Commit `refactor(backend): move trackers and the win32 layer out of the tauri shell`.

## Grenzen
Keine neue Tastenabfrage, kein neuer Hook, keine Änderung an Capture-Intervallen oder OCR. `native-overlay/` bleibt unberührt.

## Answer
