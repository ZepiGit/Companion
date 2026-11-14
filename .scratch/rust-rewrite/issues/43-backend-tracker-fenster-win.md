# 43 — Backend: Tracker, Vision, Config, Updates, Bridge, Win32-Schicht (Vanguard-relevant)
Status: resolved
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
**Umgesetzt.** Neue Crate `crates/companion-win` (Workspace-Mitglied, nur Windows, sonst leer) mit `win_overlay.rs` per `git mv`. Per `git mv` nach `crates/companion-backend/src/`: `hold_keys`, `game_config`, `native_overlay_bridge`, `overlay_window`, `updates`, `augment_overlay`, `augment_capture`, `augment_selection`, `jungle_tracker`, `jungle_capture`, `jungle_vision`, `jungle_estimator`, `jungle_map`, `jungle_objectives`, `relic_tracker`, `relic_vision`. Windows-only hinter `#[cfg(windows)]` (Modul-Ebene in `lib.rs`): `augment_capture`, `augment_overlay`, `hold_keys`, `native_overlay_bridge`. `jungle_tracker`/`relic_tracker` kompilieren auf jedem Target (ihr Capture-Beobachter ist dateiintern `cfg(windows)`), ihre Tests laufen nativ. `git diff -M --stat`: `game_config.rs`, `augment_capture.rs`, `augment_selection.rs`, `jungle_capture/estimator/map/objectives/vision.rs`, `relic_vision.rs` reine Renames (0 Zeilen). `lcu_client.rs`, `live_client.rs`, `loadscreen_manager.rs`, `game_watcher.rs` sind nicht angefasst (0 Zeilen).

`src-tauri/src/` enthält danach: `main.rs`, `commands.rs` (alle Tauri-Wrapper, auch die vorher in `storage.rs`/`static_data_cmd.rs`), `host.rs` (Fenster-Adapter `TauriHost`, `TauriLoadscreen`, neu `TauriOverlay`), `event_tap.rs` und `overlay_host.rs` (siehe Abweichungen), Re-Exports `lib.rs`, `settings.rs`, `state.rs`, `lock_ext.rs` sowie `fixtures/mode-context.json` (Daten für JS- und Core-Tests). `shims/` ist entfernt (kein Nutzer mehr; `main.rs` nutzt die Backend-Pfade direkt).

**Design (Schritt 2/3).**
- Trait `OverlayWindows` (`companion_backend::overlay_windows`, von `companion_win` re-exportiert): `exists`, `is_visible`, `set_position`, `set_size`, `set_focusable`, `set_ignore_cursor_events`, `show`, `hide`, `reassert_topmost` (= `set_always_on_top(false)` + `(true)`), `set_interactive` (Default: `set_focusable(i)` + `set_ignore_cursor_events(!i)`), `hwnd(WindowTarget)`, `primary_monitor`. Jede Methode ist genau ein Tauri-Fensteraufruf von vorher, in der Reihenfolge des Aufrufers; damit bleibt `show_overlay` (Position, Größe, focusable, show, ignore_cursor) Aufruf für Aufruf gleich.
- `win_overlay.rs` (companion-win) und `overlay_window.rs` (Backend) bekommen den Trait über das `Handle`: `Handle::overlay_windows()` / `overlay_window()` (None, wenn das Fenster fehlt) und `Handle::loadscreen_window()` wählen einmal pro Aufruf-Batch zwischen dem Shell-Fenster (`Host::shell_overlay_window`/`shell_loadscreen_window`, in src-tauri die Tauri-Fenster) und `NativeWindows` (Overlay-Prozess). Gewählt wird `NativeWindows`, sobald der Overlay-Host den nativen Renderer startet (`overlay_host::spawn_supervisor` → `activate_native_windows`; Env-Variable im Setup oder `overlayRenderer_v1` nach dem Storage-Init). Solange `overlayRenderer_v1 = "webview"` gilt, geht jeder Aufruf an die Tauri-Fenster (`TauriOverlay`, `TauriLoadscreen`).
- `NativeWindows` hält je Fenster (Overlay, Loadscreen) den Zustand `{visible, x, y, width, height, focusable, ignore_cursor_events}` in einem `watch`-Kanal; `messages()` ist der `Window`-Nachrichtenstrom für `serve_with_windows` (beginnt mit dem aktuellen Zustand beider Fenster, danach jede Änderung; `reassert_topmost` schickt den Zustand erneut, weil das Kind bei jeder Nachricht Topmost und Hardening neu setzt). `interactive` = `focusable && !ignore_cursor_events` (die Fensterlogik setzt beide immer gemeinsam; der Loadscreen ist immer durchklickbar). Der 100-ms-Spiegel (`MIRROR_INTERVAL`, `AnchorState`, `read_anchor`, `mirror_message`, `mirror_loop`, `mirror_of`, `MirrorStream`) ist aus `overlay_host.rs` entfernt; `serve_session` übergibt `native_windows.messages()`.
- `Host` schrumpft: die Hooks in jetzt verschobene Module (`show_overlay`, `hide_overlay`, `assert_overlay_on_top`, `minimap_hud`, `jungle_*`, `relic_generation`, `reset_relic_tracker`, `observe_relics`, `native_overlay_*`, `augment_overlay_*`) sind `Handle`-Methoden mit gleichem Namen, die direkt ins Modul rufen — `live_client.rs` und `lcu_client.rs` bleiben dadurch byte-gleich. Neu im `Host` sind nur Shell-Primitive: `shell_overlay_window`, `app_cache_dir` (vorher `app.path().app_cache_dir()` im Jungle-Tracker), `reassert_hardening`, `league_game_pid`, `league_game_client_bounds`, `league_monitor_rect`; `loadscreen_window` heißt `shell_loadscreen_window`. Die Shell implementiert sie 1:1 über `companion_win::win_overlay` bzw. Tauri.
- Backend-Sicht `Backend` trägt zusätzlich `jungle_tracker`, `relic_tracker`, `native_windows` und (Windows) `augment_overlay`, `native_overlay`; `app.state::<T>()` → `app.backend().<feld>`, `app.emit(...)` → `app.backend().events.publish_sync(...)` (synchrone Senke wie Ticket 42; Fehlerbehandlung unverändert `let _ =` bzw. `if let Err`), `tauri::async_runtime::spawn` → `app.runtime().spawn`, in `download_assets` (läuft schon auf dieser Runtime) `tokio::task::spawn_blocking`.

**Schritt 4/5.** `hold_keys.rs`: einziger inhaltlicher Ersatz `app.emit("global-key", …)` → `publish_sync(EventName::GlobalKey, …)` plus `AppHandle`/`State` → `Handle`/`&AppState` (Tabelle unten). `game_config.rs`: kein `app.emit`, reiner Rename (0 Zeilen). Bridge: die doppelten Helfer (`ProcessToken`, `LocalAllocation`, `current_user_sid`, `security_sddl`, `client_pid` und der ACL-Teil von `create_server`) gibt es nur noch in `companion_ipc::pipe` (`pub fn current_user_sid`, `security_sddl`, `client_pid`, neu `create_with_user_acl(options, name, sid)`); beide `create_server` bauen nur noch ihre `ServerOptions` (Bridge: nur ausgehend, `first_pipe_instance(true)`, `max_instances(1)`, `out_buffer_size(65536)`, wie vorher) und rufen den gemeinsamen Teil. SDDL `D:P(A;;GRGW;;;<SID>)`, Pipe-Name, Optionen und Reihenfolge der Aufrufe unverändert; die Bridge-Tests (inkl. `own_pipe_is_exclusive_outbound_and_reconnects`) laufen gegen die geteilten Funktionen.

**Vanguard-Listen vor/nach dem Umzug (Schritt 1/7).** Vorher auf `77f547f` vor der ersten Änderung je Datei gesichert (`/tmp/vg43/before`), nachher dieselben Befehle auf den neuen Pfaden, `diff` nach `sed -E 's/^[0-9]+://'` (`/tmp/vg43/compare.sh`). Ticket-Liste `GetAsyncKeyState|SetWinEventHook|SetWindowPos|SetWindowLongPtrW|EnumWindows|GetClassNameW|SHQueryUserNotificationState|VK_|WindowMode`:

| Datei | Win32/Tasten (Zeilen) |
|---|---|
| `win_overlay.rs` | identisch (16) |
| `hold_keys.rs` | identisch (14) |
| `game_config.rs` | identisch (42) |
| alle übrigen verschobenen Dateien | identisch (0) |

Zusätzliche Listen je Datei (Timing `Duration::from_|interval|sleep|timeout|Instant::|_MS|_SECS|TICK|IDLE|RETRY|BACKOFF|TTL|is_multiple_of`, Konstanten/Statics, Capture/OCR `Capture::start|Ocr::new|capture_roi|compute_bounds|detect_calibration|per_monitor_dpi_thread|find_game|is_foreground|geometry(|Rect {|RelicGeometry|recognize|OcrEngine|language|threshold|scale`, Endpunkte `https?://|"/lol-|.get(|.header(|USER_AGENT|…`, `unsafe|windows::|Win32`): identisch für `augment_capture`, `augment_selection`, `game_config`, `jungle_capture/estimator/map/objectives/vision`, `relic_vision`, `ipc pipe.rs` sowie `lcu_client`, `live_client`, `loadscreen_manager`, `game_watcher`. Die übrigen Unterschiede sind ausschließlich (Zeile für Zeile geprüft, `/tmp/vg43/diff-*.txt`):
- Pfad `lol_companion::…` → `crate::…` (`jungle_tracker`, `relic_tracker`, gleiche Aufrufe/Argumente; in `jungle_tracker` zieht rustfmt `compute_bounds(local_client, Some(context.scale), context.flip)` und `capture_roi(…)` danach auf eine Zeile);
- `const EVENT: &str = "…"` → `EventName::…` (gleicher Wire-Name) in `jungle_tracker`, `relic_tracker`, `augment_overlay`; `static APP_HANDLE: OnceLock<AppHandle>` → `<Handle>`;
- `crate::win_overlay::league_game_is_foreground()` → `app.league_game_is_foreground()` (`overlay_window`, Bridge; derselbe Win32-Aufruf über die Shell);
- `hold_keys`: `in_game(&state), has_keys(&state)` → `(state)` (Borrow), Poll-Konstanten 30/250 ms identisch;
- `updates`: `GH_UA`-Konstante → `user_agent(version)` (gleicher String `LoLCompanion/<Shell-Version>`, siehe Abweichungen), URL und `ACCEPT` identisch;
- `win_overlay`: die `RawWindowHandle`-Zeile steht jetzt im Shell-Adapter `TauriOverlay::hwnd`;
- Bridge `unsafe`: die SID/SDDL/PID-Blöcke liegen nur noch in `companion_ipc::pipe` (dort Liste identisch, 19 Zeilen);
- `overlay_host`: entfernt `MIRROR_INTERVAL` (100 ms) samt `sleep` und `WindowRect`-Bau des Spiegels (Schritt 3).

Keine geänderte Zeile betrifft eine Tastenabfrage, einen Hook, ein Capture- oder OCR-Parameter, ein Poll-Intervall oder einen Endpunkt.

**Geänderte Zeilen der Vanguard-Dateien** (Ausgangspunkt `git diff -M -U0 HEAD`, je Hunk entfernte und hinzugefügte Zeilen gepaart; `(neu)` = hinzugefügt, `(entfällt)` = entfernt; von rustfmt umbrochene Zeilen erscheinen mehrfach). Muster: `AppHandle` → `Handle`; `app.state::<AppState>()` → `app.backend().state`; `app.emit(name, …)` → `app.backend().events.publish_sync(EventName::…, …)`; Tauri-Fensteraufrufe → `OverlayWindows` (`get_webview_window(label)` → `overlay_window()`/`overlay_windows()`, `set_always_on_top(false)`+`(true)` → `reassert_topmost()`, `hwnd_of(&WebviewWindow)` → `hwnd_of(windows, WindowTarget)`); `crate::game_watcher`/`crate::loadscreen_manager`/`crate::overlay_window`/`crate::state` → `companion_backend::…`; `pub(crate)` → `pub`, wo die Shell aus einer anderen Crate ruft. `lcu_client.rs`, `live_client.rs`: 0 Zeilen.

**win_overlay.rs** (56 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
| 32 | `use crate::state::AppState;` | `use companion_backend::host::Handle;` |
| 33 | `use raw_window_handle::{HasWindowHandle, RawWindowHandle};` | `use companion_backend::overlay_windows::OverlayWindows;` |
| 34 | `use tauri::{AppHandle, Emitter, Manager, WebviewWindow};` | `use companion_ipc::protocol::WindowTarget;` |
|  | `(neu)` | `use companion_ipc::EventName;` |
| 75 | `pub(crate) struct LoadingTarget {` | `pub struct LoadingTarget {` |
| 81 | `pub(crate) enum LoadingTargetProbe {` | `pub enum LoadingTargetProbe {` |
| 142 | `pub(crate) fn reassert_loading_topmost(app: &AppHandle) {` | `pub fn reassert_loading_topmost(app: &Handle) {` |
| 143 | `let Some(w) = app.get_webview_window("loadscreen") else {` | `let Some(hwnd) = hwnd_of(&*app.overlay_windows(), WindowTarget::Loadscreen) else {` |
| 144 | `return;` | `(entfällt)` |
| 145 | `};` | `(entfällt)` |
| 146 | `let Some(hwnd) = hwnd_of(&w) else {` | `(entfällt)` |
| 196 | `pub(crate) fn probe_loading_target(previous: Option<LoadingTarget>) -> LoadingTargetProbe {` | `pub fn probe_loading_target(previous: Option<LoadingTarget>) -> LoadingTargetProbe {` |
| 270 | `static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();` | `static APP_HANDLE: OnceLock<Handle> = OnceLock::new();` |
| 275 | `/// Takes the caller's AppHandle instead of reading 'APP_HANDLE'. That static is` | `/// Takes the caller's Handle instead of reading 'APP_HANDLE'. That static is` |
| 280 | `pub fn reset_fullscreen_hint(app: &AppHandle) {` | `pub fn reset_fullscreen_hint(app: &Handle) {` |
| 281 | `app.state::<AppState>().fullscreen_hint.reset();` | `app.backend().state.fullscreen_hint.reset();` |
| 284 | `fn hwnd_of(win: &WebviewWindow) -> Option<HWND> {` | `fn hwnd_of(windows: &dyn OverlayWindows, target: WindowTarget) -> Option<HWND> {` |
| 285 | `match win.window_handle().ok()?.as_raw() {` | `windows.hwnd(target).map(\|hwnd\| HWND(hwnd as *mut _))` |
| 286 | `RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),` | `(entfällt)` |
| 287 | `_ => None,` | `(entfällt)` |
| 288 | `}` | `(entfällt)` |
| 315 | `pub fn harden_overlay_window(win: &WebviewWindow) {` | `pub fn harden_overlay_window(windows: &dyn OverlayWindows, target: WindowTarget) {` |
| 316 | `let Some(hwnd) = hwnd_of(win) else { return };` | `let Some(hwnd) = hwnd_of(windows, target) else {` |
|  | `(neu)` | `return;` |
|  | `(neu)` | `};` |
| 333 | `pub(crate) fn reassert_hardening(app: &AppHandle) {` | `pub fn reassert_hardening(app: &Handle) {` |
| 334 | `for label in ["overlay", "loadscreen"] {` | `let windows = app.overlay_windows();` |
| 335 | `if let Some(w) = app.get_webview_window(label) {` | `for target in [WindowTarget::Overlay, WindowTarget::Loadscreen] {` |
| 336 | `harden_overlay_window(&w);` | `harden_overlay_window(&*windows, target);` |
| 337 | `}` | `(entfällt)` |
| 391 | `fn on_league_foreground(app: &AppHandle, game_hwnd: HWND) {` | `fn on_league_foreground(app: &Handle, game_hwnd: HWND) {` |
| 399 | `let Some(w) = handle.get_webview_window("overlay") else {` | `let Some(w) = handle.overlay_window() else {` |
| 402 | `let state = handle.state::<AppState>();` | `let state = handle.backend().state;` |
| 414 | `&& crate::game_watcher::in_game(state.inner())` | `&& companion_backend::game_watcher::in_game(state)` |
| 417 | `crate::overlay_window::log_decision(true, "foreground_hook");` | `companion_backend::overlay_window::log_decision(true, "foreground_hook");` |
| 418 | `let _ = w.show();` | `w.show();` |
| 420 | `let _ = w.set_always_on_top(false);` | `w.reassert_topmost();` |
| 421 | `let _ = w.set_always_on_top(true);` | `(entfällt)` |
| 430 | `&& crate::game_watcher::in_game(state.inner())` | `&& companion_backend::game_watcher::in_game(state)` |
| 433 | `check_exclusive_fullscreen(&handle, &w, game_hwnd);` | `check_exclusive_fullscreen(&handle, &*w, game_hwnd);` |
| 437 | `crate::loadscreen_manager::sync_window(app);` | `companion_backend::loadscreen_manager::sync_window(app);` |
| 440 | `fn on_league_background(app: &AppHandle) {` | `fn on_league_background(app: &Handle) {` |
| 449 | `let state = handle.state::<AppState>();` | `let state = handle.backend().state;` |
| 458 | `crate::overlay_window::log_decision(` | `companion_backend::overlay_window::log_decision(` |
| 466 | `if let Some(w) = handle.get_webview_window("overlay") {` | `if let Some(w) = handle.overlay_window() {` |
| 467 | `let _ = w.hide();` | `w.hide();` |
| 470 | `crate::loadscreen_manager::sync_window(&handle);` | `companion_backend::loadscreen_manager::sync_window(&handle);` |
| 478 | `fn check_exclusive_fullscreen(app: &AppHandle, overlay_win: &WebviewWindow, game_hwnd: HWND) {` | `fn check_exclusive_fullscreen(app: &Handle, overlay_win: &dyn OverlayWindows, game_hwnd: HWND) {` |
| 479 | `if !app.state::<AppState>().overlays_enabled() {` | `if !app.backend().state.overlays_enabled() {` |
| 495 | `let Some(overlay_hwnd) = hwnd_of(overlay_win) else {` | `let Some(overlay_hwnd) = hwnd_of(overlay_win, WindowTarget::Overlay) else {` |
| 507 | `&& app.state::<AppState>().fullscreen_hint.try_emit()` | `&& app.backend().state.fullscreen_hint.try_emit()` |
| 509 | `let _ = app.emit(` | `let _ = app.backend().events.publish_sync(` |
| 510 | `"overlay-hint",` | `EventName::OverlayHint,` |
| 582 | `pub fn reassert_and_check(app: &AppHandle) -> bool {` | `pub fn reassert_and_check(app: &Handle) -> bool {` |
| 625 | `pub fn install_foreground_hook(app: AppHandle) {` | `pub fn install_foreground_hook(app: Handle) {` |
| 769 | `let latch = crate::state::OnceLatch::default();` | `let latch = companion_backend::state::OnceLatch::default();` |

**hold_keys.rs** (13 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
|  | `(neu)` | `use crate::host::Handle;` |
|  | `(neu)` | `use companion_ipc::EventName;` |
| 16 | `use tauri::{AppHandle, Emitter, Manager, State};` | `(entfällt)` |
| 94 | `/// Tauri command that replaces the monitored keys. Unknown names are dropped and` | `/// Command that replaces the monitored keys. Unknown names are dropped and` |
| 99 | `#[tauri::command]` | `pub fn set_monitored_keys(state: &AppState, keys: Vec<String>) {` |
| 100 | `pub fn set_monitored_keys(state: State<'_, AppState>, keys: Vec<String>) {` | `(entfällt)` |
| 142 | `pub fn spawn_poll(app: AppHandle) {` | `pub fn spawn_poll(app: Handle) {` |
| 144 | `// Fetch the state on every pass. The AppHandle lives for the whole` | `// Fetch the state on every pass. The Handle lives for the whole` |
| 147 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 148 | `for (key, down) in poll_once(&state) {` | `for (key, down) in poll_once(state) {` |
| 149 | `let _ = app.emit(` | `let _ = app.backend().events.publish_sync(` |
| 150 | `"global-key",` | `EventName::GlobalKey,` |
| 154 | `let ms = poll_interval_ms(crate::game_watcher::in_game(&state), has_keys(&state));` | `let ms = poll_interval_ms(crate::game_watcher::in_game(state), has_keys(state));` |

**game_config.rs** (0 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|


**Umgezogene Tests.** Nativ (`cargo test -p companion-backend --lib -- --list`): `augment_selection` 26, `game_config` 20, `jungle_capture` 12, `jungle_estimator` 11, `jungle_map` 5, `jungle_objectives` 6, `jungle_tracker` 4, `jungle_vision` 14, `overlay_window` 1, `relic_tracker` 18 + 2 (aus der Shell: `w2_relic_worker_requires_tracker_binding_of_this_session` aus `host.rs`, `w2_relic_reset_classification_skips_only_settled_states` aus `main.rs`, mit `observe_relics`/`relic_worker_bound` bzw. `reset_relic_tracker`/`relic_reset_settled`/`publish_relic_snapshot`), `relic_vision` 6, `updates` 5 + 1 neu. Windows-only (gleiche Zahl wie vorher): `win_overlay` 15, `hold_keys` 8, `native_overlay_bridge` 13, `augment_overlay` 38, `augment_capture` 1 — zusätzlich lokal unter wine gelaufen: `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --target x86_64-pc-windows-gnu -p companion-win -p companion-backend --lib` → Backend 639 passed, 0 failed, 19 ignored (= 579 nativ + 60 Windows-only), companion-win 15 passed. Shell: `main.rs` 8 (einer verschoben), `overlay_host.rs` 7 (der Spiegel-Test entfällt mit dem Spiegel), `event_tap.rs` unverändert. Backend-Lib nativ: 579 passed, 19 ignored.

**Neue Naht-Tests** (`overlay_windows::tests`, Fake-Host mit protokollierendem `FakeOverlay` und Fake-Session über `tokio::io::duplex`):
1. `the_webview_renderer_gets_the_shell_window_calls_in_their_old_order`: Webview-Pfad — `show_overlay` ruft am Shell-Fenster exakt `set_position(-2560,0)`, `set_size(2560,1440)`, `set_focusable(false)`, `show`, `set_ignore_cursor_events(true)`, danach `reassert_hardening`; `set_overlay_interactive`, `assert_overlay_on_top` (`reassert_topmost`), `hide_overlay` (No-op bei sichtbarem Soll) wie vorher; das Fenster des Overlay-Prozesses bleibt unberührt.
2. `the_native_renderer_takes_every_window_call_and_the_shell_window_none`: nativer Pfad — kein Fensteraufruf an der Shell (nur die Monitorabfrage), Endzustand im Overlay-Prozess.
3. `the_overlay_process_gets_the_window_states_the_anchor_mirror_sent`: Äquivalenz — dieselbe Schrittfolge (im Spiel, Move-Mode an/aus, Topmost, Spielende, Vorschau ohne League → Primärmonitor) einmal über die Tauri-Fenster-Attrappe, deren Zustand so gelesen wird wie der entfernte Spiegel (`is_visible`, äußere Geometrie, `interactive` = Move-Mode-Flag), einmal über `NativeWindows`; nach jedem Schritt identisches `(target, visible, rect, interactive)`.
4. `a_changed_window_goes_out_once_and_a_topmost_reassert_goes_out_again`: Sitzungsstart mit beiden Fenstern (versteckt, nicht interaktiv), unveränderte Aufrufe senden nichts, `reassert_topmost` sendet den Zustand erneut.
5. `the_loading_screen_follows_the_switch_and_the_probe_stays_with_the_shell`: Loadscreen über den Schalter, Win32-Probe bleibt immer bei der Shell.
6. `only_the_shell_windows_have_handles_and_the_monitor_comes_from_the_shell`.
7. `window_changes_reach_the_overlay_process_over_a_session`: echter Weg `messages()` → `ServerSession::serve_with_windows` → `ClientSession::windows()`.

**Mutationsproben** (je zurückgestellt, `cmp` gegen die Sicherung byte-gleich):
1. Schalter immer zur Shell (`Some(_native) => self.shell`): 5 von 7 Naht-Tests rot (nativer Pfad, Äquivalenz, Sitzung, Topmost, Handles).
2. `interactive` mit `||` statt `&&`: zunächst kein Test rot (die Fensterlogik setzt beide Bits immer gemeinsam); daraufhin prüft Test 4 den Startzustand vollständig — danach rot (`left: … interactive true`, `right: … false`).
3. `reassert_topmost` ohne erneutes Senden (`send_if_modified(|_| false)`): `a_changed_window_goes_out_once_and_a_topmost_reassert_goes_out_again` rot (Timeout statt Nachricht).
4. Parser `game_config::parse_config_contents`: `MinimapScale` `* 1000.0` → `* 100.0`: `test_parse_config_reads_minimap_hud_metadata` rot (`left: Some(147)`, `right: Some(1470)`). Nebenbefund: die Probe `WindowMode` `parsed > 2` → `> 3` überlebt (kein Bestandstest für `WindowMode=3`); nicht ergänzt, weil `game_config.rs` als Vanguard-Datei unverändert umzieht.

**Gates** (Worktree `/home/laptop/wt2/companion-t43`):
- `scripts/gates.sh rust` Exit 0 (fmt; clippy `-D warnings`; Tests der vier neutralen Crates, Backend-Lib 579 passed/19 ignored; `companion-app`).
- `scripts/gates.sh win` Exit 0 (clippy `--workspace --target x86_64-pc-windows-gnu --all-targets --all-features -D warnings`: companion-win, Windows-Module des Backends, src-tauri mit Adaptern und Bin-Tests).
- `scripts/gates.sh js` Exit 0 (720/720, `oracle:check` ok; `feature-regressions.test.mjs:186` liest `hold_keys.rs` jetzt unter `crates/companion-backend/src/`).
- `VITE_PORT=6343 scripts/gates.sh live`: HMR-Smoke grün, Playwright 174 passed, 9 failed, Exit 1. Bewertung gegen `baseline.md`: champ-detail:63, preview 15/267/365/443/456/621, settings-previews 29 (1080, 1568) — alle in der Baseline, nichts Neues (settings-previews:315 und jungle-pulse diesmal grün). Die acht geschriebenen `*-chromium-linux.png` sind gelöscht.

**Abweichungen (mit Grund).**
- Der Trait `OverlayWindows` liegt in `companion_backend::overlay_windows` (companion-win re-exportiert ihn), nicht in companion-win: companion-win hängt vom Backend ab (mechanischer Ersatz `AppHandle` → `Handle`, `AppState`, `game_watcher::in_game`, `loadscreen_manager::sync_window`), und das Backend implementiert den Trait über den Overlay-Host; in companion-win wäre das ein Abhängigkeitszyklus.
- Der Trait hat mehr als die fünf genannten Methoden (siehe Design): sonst hätte sich die Tauri-Aufrufreihenfolge im Webview-Pfad geändert (`show_overlay` verschränkt focusable/show/ignore_cursor, dazu Geometrie und Primärmonitor).
- `overlay_window.rs` ist ins Backend gezogen (nicht in der Liste): es ist die Fensterlogik, die laut Ziel den Overlay-Prozess direkt steuert; seine Win32-Abfragen laufen über die neuen Host-Primitive.
- Der Loadscreen läuft ebenfalls über den Schalter (`LoadscreenSwitch`), weil der Spiegel beide Anker abgebildet hat; die Probe des Spielfensters bleibt Shell/Win32.
- Topmost im nativen Modus: das Kind bekommt jetzt bei jedem `reassert_topmost` (im Spiel ~1/s über `reassert_and_check`, Rückfall `assert_overlay_on_top`) den unveränderten Zustand erneut und setzt dabei `HWND_TOPMOST` neu — zu denselben Zeitpunkten, zu denen der Anker umgeschaltet wurde. Der Spiegel schickte nur bei Zustandsänderung. Rect, Sichtbarkeit, Click-through und NOACTIVATE (aus `interactive`) sind identisch (Test 3).
- Beim Umschalten auf den nativen Renderer werden die Tauri-Fenster `overlay`/`loadscreen` versteckt (ein vor dem Umschalten vom Webview-Pfad gezeigtes Fenster bliebe sonst über dem Spiel stehen); Startzustand der nativen Fenster bis zum ersten Fensterbefehl: versteckt, 1920×1080 bzw. 800×600 an (0,0) (der Spiegel las hier die vom OS gewählte Position der versteckten Anker).
- Vollbild-Hinweis (`overlay-hint`) im nativen Modus entfällt, solange die HWNDs des Overlay-Prozesses unbekannt sind (`hwnd()` → `None`, `check_exclusive_fullscreen` kehrt vor dem Hinweis zurück; vorher prüfte er die Z-Order des Tauri-Ankers). Die Hello-HWNDs sind seit Ticket 27 offen. Webview-Pfad unverändert.
- `updates.rs`: die Shell übergibt ihre Paketversion (`env!("CARGO_PKG_VERSION")` von `lol-companion`) an `check_update(version)`; im Backend wäre `CARGO_PKG_VERSION` 0.1.0. `option_env!("LOLCOMPANION_BUILD_NUMBER")` bleibt (gleiche Build-Umgebung). Neuer Test `the_user_agent_and_the_installed_release_carry_the_callers_version`.
- `LOG_DIRECTIVE` = `companion_backend=info,companion_backend::game_config=warn`: `game_config` loggte unter `lol_companion::game_config=warn`; ohne den Zusatz käme der gecachte `game.cfg`-Read bei jedem Live-Tick als Info-Zeile.
- `#![forbid(unsafe_code)]` im Backend → `cfg_attr(not(windows), forbid(unsafe_code))` (die Windows-Module rufen Win32); `jungle_tracker`/`relic_tracker` mit `cfg_attr(not(windows), allow(dead_code, …))` statt Modul-Gating, damit ihre Tests nativ laufen.
- Zusätzlich geänderte Dateien: `crates/companion-backend/src/{backend,host,lib}.rs`, `crates/companion-backend/Cargo.toml` (`png` 0.18.1, `windows` 0.61 mit der Namespace-Liste von src-tauri, `tokio` `net`/`io-util` unter Windows, dev `tempfile` 3 und `io-util`; alles schon im Lock, Lock nur Abhängigkeitslisten + Paket `companion-win`), `crates/companion-ipc/src/pipe.rs` (Schritt 5), `crates/companion-ipc/src/protocol/session.rs` und `tests/protocol.rs` (nur Doku: „Anker-Spiegel" → Fensterzustand), `src-tauri/Cargo.toml` (`companion-win`), `src-tauri/src/lib.rs` (Re-Exports für die Beispiele), `lock_ext.rs` (`RwLockExt` ungenutzt), `ui/tests/feature-regressions.test.mjs:186` (Pfad), Root-`Cargo.toml` (Mitglied).
- `event_tap.rs` und `overlay_host.rs` bleiben in `src-tauri/src/`: beide sind an Tauri gebunden (`listen_any`, Command-Dispatch über `State`); `overlay_host.rs` ist der Adapter zum Overlay-Prozess. `storage.rs` und `static_data_cmd.rs` sind in `commands.rs` aufgegangen (Inhalt unverändert).
- Ablauf: `Status: claimed` wurde zu Beginn nicht gesetzt; Endzustand `resolved`.

**Offen bis Push:** `cargo test` der `cfg(windows)`-Module auf echtem Windows (unter wine lokal grün, siehe oben) und der Bin-Tests von `src-tauri` (`main.rs`, `overlay_host.rs`, `event_tap.rs`; Bin startet unter wine nicht, D1), Selbsttest des Overlays (`companion-overlay.exe --selftest`). Laufzeit unter Windows: Foreground-Hook mit `Handle` (`APP_HANDLE`), `TauriOverlay`-Aufrufe im Webview-Pfad (Hardening nach jeder Änderung, Topmost-Umschalten, Alt-Tab), Umschalten auf den nativen Renderer (Tauri-Fenster versteckt, Kind bekommt Rect/Sichtbarkeit/Interaktiv direkt und Topmost bei jedem Re-Assert), `global-key`, `overlay-hint`, `jungle-tracker`, `relic-timers`, `augment-selection` über `publish_sync` (im Aufruf, gleicher Thread wie früher `app.emit`), Bridge-Pipe mit den geteilten SID/SDDL-Helfern, Vollbild-Hinweis im nativen Modus (braucht die HWNDs des Kindes).

### Nachbesserung (Review)

- [blocker] Vollbild-Hinweis im nativen Renderer (`win_overlay.rs:487–492`): `check_exclusive_fullscreen` liest weiter Spiel-Rect, Monitor und `SHQueryUserNotificationState` wie bisher und übergibt dann an das neue `publish_fullscreen_hint(state, events, quns_d3d, overlay_hwnd, game_hwnd, z_order_snapshot)`. Der Overlay-HWND wird nur noch für das Sekundärsignal gebraucht: ohne HWND bleibt `overlay_reachable = None`, das Primärsignal `QUNS_RUNNING_D3D_FULL_SCREEN` entscheidet allein und `overlay-hint` geht raus. Event-Name `EventName::OverlayHint`, Payload `{"kind":"exclusive_fullscreen"}`, Entprellung über `fullscreen_hint.try_emit()` (einmal pro Runde, `reset_fullscreen_hint` beim Champ Select) und der Weg `publish_sync` sind unverändert; `z_order_snapshot()` (EnumWindows) läuft wie vorher nur ohne Primärsignal und nur mit HWND. Webview-Pfad: identisch, solange der HWND lesbar ist (vorher kehrte ein unlesbarer HWND auch bei D3D-Vollbild ohne Hinweis zurück; jetzt entscheidet dann das Primärsignal). Tests (`win_overlay::tests`, Windows-only, unter wine gelaufen): `the_shell_state_alone_publishes_the_hint_without_an_overlay_handle` (Shell-Signal = D3D-Vollbild, kein HWND → genau ein `overlay-hint` mit der Basis-Payload, zweiter Check still, nach `reset` wieder einer; die Z-Order wird dabei nie gelesen), `without_an_overlay_handle_the_z_order_stays_unknown` (kein Hinweis, Latch unverbraucht), `with_the_overlay_handle_the_z_order_decides_as_before` (über/unter dem Spiel, Primärsignal überspringt die Z-Order). Mutationsprobe: die alte Rückkehr ohne HWND (`if overlay_hwnd.is_none() { return; }`) wieder eingesetzt → `the_shell_state_alone_publishes_the_hint_without_an_overlay_handle` rot (`left: []`, `right: [(OverlayHint, "{\"kind\":\"exclusive_fullscreen\"}")]`), zurückgestellt (`cmp` gleich).
- [blocker] Zustand beim verzögerten Wechsel webview → native (`overlay_host.rs:182–191`): `activate_native_windows` ruft jetzt `Handle::activate_native_windows()` (Backend). Auf dem UI-Thread, wo die Fensterlogik ihre Änderungen macht, liest es die Shell-Fenster so, wie der Spiegel bei Sitzungsbeginn las (`is_visible().unwrap_or(false)`, äußere Position und Größe, `interactive` = Move-Mode-Flag für das Overlay, nie für den Loadscreen), übernimmt beide als Zustand der Overlay-Prozess-Fenster und sendet sie sofort (`NativeWindows::activate_with` → `send_modify`, das Kind setzt dabei Topmost und Hardening neu), schaltet um und versteckt erst danach die Tauri-Fenster. Ein nicht lesbares Fenster behält wie beim Spiegel seinen Stand; ein zweiter Aufruf ändert nichts. Dazu bekommen `OverlayWindows` `outer_position`/`outer_size` und `LoadscreenWindow` `outer_size` (Tauri-Adapter: `outer_position()`/`outer_size()` des Fensters, wie `read_anchor`). Übergangstest `switching_to_the_native_renderer_hands_over_the_windows_as_they_are`: Overlay sichtbar auf dem League-Monitor links vom Primärmonitor (−2560,0, 2560×1440), Loadscreen sichtbar (−2400,100, 1600×900) → Wechsel → das Kind bekommt genau diese beiden `Window`-Nachrichten (Overlay gleich dem, was der Spiegel aus demselben Shell-Zustand gesendet hätte), die Shell-Fenster sind danach versteckt (der Wechsel lief auf dem UI-Thread, Loadscreen zuletzt versteckt), der nächste Topmost-Re-Assert geht ans Kind mit demselben Zustand, ein zweiter Wechsel sendet nichts; dazu `a_switch_during_move_mode_hands_over_an_interactive_overlay`. Mutationsproben (je zurückgestellt, `cmp` gleich): Übernahme ausgeschaltet (`let _ = (window, state);`) → beide Übergangstests rot (`left: (Overlay, false, 0,0 1920×1080, false)`); Shell-Fenster vor dem Lesen versteckt → beide rot (`visible false` statt `true`).

Damit sind die beiden Abweichungen oben zu „Vollbild-Hinweis im nativen Modus entfällt" und „Startzustand der nativen Fenster bis zum ersten Fensterbefehl" überholt: der Hinweis kommt über das Primärsignal (nur das Z-Order-Signal braucht weiter die HWNDs des Kindes), und beim Wechsel übernimmt das Kind den Zustand der Tauri-Fenster.

**Zeilentabelle-Ergänzung `win_overlay.rs`** (gegenüber dem Stand der ersten Runde; ersetzt dort die Zeilen 490–492 und 498–507 der Tabelle; die drei Tests und ihre Hilfsfunktionen sind Testcode und stehen nicht in der Tabelle). `hold_keys.rs`, `game_config.rs`, `lcu_client.rs`, `live_client.rs` sind in dieser Runde nicht berührt.

| Zeile (Runde 1) | alt | neu |
|---|---|---|
|  | `(neu)` | `use companion_backend::events::EventBus;` |
|  | `(neu)` | `use companion_backend::state::AppState;` |
| 490 | `let Some(overlay_hwnd) = hwnd_of(overlay_win, WindowTarget::Overlay) else {` | `publish_fullscreen_hint(` |
| 491 | `return;` | `app.backend().state,` |
| 492 | `};` | `app.backend().events,` |
|  | `(neu)` | `quns_d3d,` |
|  | `(neu)` | `hwnd_of(overlay_win, WindowTarget::Overlay),` |
|  | `(neu)` | `game_hwnd,` |
|  | `(neu)` | `z_order_snapshot,` |
|  | `(neu)` | `);` |
|  | `(neu)` | `}` |
|  | `(neu)` | `/// The signals of the fullscreen check once the game covers its monitor, and the` |
|  | `(neu)` | `/// hint once per round. Only the secondary signal needs the overlay's own handle:` |
|  | `(neu)` | `/// the overlay process's windows have none on this side, so there the z-order` |
|  | `(neu)` | `/// stays unknown and the shell state alone decides.` |
|  | `(neu)` | `fn publish_fullscreen_hint(` |
|  | `(neu)` | `state: &AppState,` |
|  | `(neu)` | `events: &EventBus,` |
|  | `(neu)` | `quns_d3d: bool,` |
|  | `(neu)` | `overlay_hwnd: Option<HWND>,` |
|  | `(neu)` | `game_hwnd: HWND,` |
|  | `(neu)` | `z_order_snapshot: impl FnOnce() -> Vec<isize>,` |
|  | `(neu)` | `) {` |
| 498 | `let order = z_order_snapshot();` | `overlay_hwnd.and_then(\|overlay_hwnd\| {` |
| 499 | `overlay_above_target(&order, &(overlay_hwnd.0 as isize), &(game_hwnd.0 as isize))` | `let order = z_order_snapshot();` |
|  | `(neu)` | `overlay_above_target(&order, &(overlay_hwnd.0 as isize), &(game_hwnd.0 as isize))` |
|  | `(neu)` | `})` |
| 501 | `if exclusive_fullscreen_signal(quns_d3d, reachable)` | `if exclusive_fullscreen_signal(quns_d3d, reachable) && state.fullscreen_hint.try_emit() {` |
| 502 | `&& app.backend().state.fullscreen_hint.try_emit()` | `let _ = events.publish_sync(` |
| 503 | `{` | `(entfällt)` |
| 504 | `let _ = app.backend().events.publish_sync(` | `(entfällt)` |
|  | `(neu)` | `}` |

**Vanguard-Listen erneut** (`/tmp/vg43/compare.sh`): Win32/Tasten-Liste identisch (`win_overlay` 16, `hold_keys` 14, `game_config` 42, übrige 0). Gegenüber der ersten Runde kommt in `win_overlay` nur die Testkonstante `const HINT: &str = r#"{"kind":"exclusive_fullscreen"}"#;` in die Konstantenliste; alle anderen Listen wie in der ersten Runde (Unterschiede zur Basis nur die dort erklärten mechanischen Ersetzungen).

**Gates (Nachbesserung).** `scripts/gates.sh rust` Exit 0 (Backend-Lib 581 passed, 19 ignored: +2 Übergangstests); `scripts/gates.sh win` Exit 0; `scripts/gates.sh js` Exit 0 (720/720, `oracle:check` ok); wine: `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --target x86_64-pc-windows-gnu -p companion-win -p companion-backend --lib` → Backend 641 passed, 19 ignored, companion-win 18 passed (+3 Hinweis-Tests). `live` nicht erneut: keine UI-nahen Pfade geändert.

**Offen bis Push (ergänzt):** unter Windows der Wechsel mit sichtbarem Overlay (Env-Variable oder `overlayRenderer_v1 = "native"` mit laufendem Spiel beim Start) und der Hinweis im nativen Modus bei echtem D3D-Vollbild; das Z-Order-Signal im nativen Modus braucht weiter die HWNDs des Kindes (Hello, Ticket 27).

Review durch Michel nötig: Vanguard-relevante Dateien verschoben

CHANGELOG-Zeile: - **Tracker, Fensterlogik und Win32-Schicht aus der Tauri-Shell (Ticket 43):** `win_overlay` wohnt in der neuen Crate `companion-win`, Tracker (`jungle_tracker`, `relic_tracker`, `augment_overlay`), Vision und Capture (`augment_capture`, `augment_selection`, `jungle_*`, `relic_vision`), `game_config`, `hold_keys`, `updates`, `native_overlay_bridge` und die Overlay-Fensterlogik (`overlay_window`) in `companion-backend`; Fensteraufrufe gehen über den Trait `OverlayWindows`, den im Webview-Modus die Tauri-Fenster und im nativen Modus `NativeWindows` erfüllt, das jede Änderung direkt als `Window`-Nachricht an den Overlay-Prozess schickt (der 100-ms-Anker-Spiegel entfällt; beim Wechsel übernimmt das Kind auf dem UI-Thread den aktuellen Zustand der Tauri-Fenster, bevor sie versteckt werden), der Vollbild-Hinweis braucht den Overlay-HWND nur noch für das Z-Order-Signal, Events laufen über `publish_sync` wie früher `app.emit`, und die SID/SDDL-Helfer der Bridge liegen nur noch in `companion_ipc::pipe`. **Warum:** `src-tauri` ist damit bis auf `main.rs`, `commands.rs`, Fenster-Adapter, Event-Abgriff, Overlay-Host und Re-Exports leer, und die Tracker- und Fensterlogik ist ohne Tauri testbar, ohne dass sich eine Tastenabfrage, ein Hook, ein Win32-Aufruf, ein Capture-/OCR-Parameter, ein Intervall oder ein Endpunkt ändert (grep-Listen vor/nach identisch bis auf die belegten mechanischen Ersetzungen). **Gates:** rust/win/js Exit 0; live 174 von 183, alle neun Fehlschläge stehen in der Baseline; Backend-Lib 581 Tests nativ grün (130 umgezogen, 10 neu, darunter 9 Naht-Tests zu Webview-Reihenfolge, nativer Steuerung, Spiegel-Äquivalenz, Wechsel webview → native und echter Sitzung), die Windows-only-Tests unter wine grün (Backend 641, companion-win 18 inkl. 3 Tests zum Vollbild-Hinweis ohne HWND); Mutationsproben an Schalter, `interactive`, Topmost-Re-Assert, Zustandsübernahme beim Wechsel, Hinweis ohne HWND und `game.cfg`-Parser rot und zurückgestellt.
