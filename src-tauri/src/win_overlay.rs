//! Robustere Overlay-Sichtbarkeit über dem LoL-Spielfenster — ausschließlich
//! über legitime Windows-Fenstermanager-/DWM-Mechanismen:
//!
//!   - Fenster-Flags (WS_EX_NOACTIVATE/TOOLWINDOW), damit das Overlay nie Fokus
//!     stiehlt und nicht im Alt-Tab auftaucht. `tao` überschreibt den Ex-Style
//!     bei jeder Fensteränderung komplett — deshalb wird die Härtung nach jeder
//!     Mutation auf dem UI-Thread nachgezogen (`reassert_hardening`).
//!   - `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, …)` statt reinem Zeit-Polling:
//!     sobald das LoL-Spielfenster (Klasse "RiotWindowClass") in den
//!     Vordergrund kommt, wird das Overlay SOFORT wieder ans Topmost-Band
//!     geholt (dieselbe Toggle-Technik wie der bestehende Poll-Fallback in
//!     game_watcher::poll_live_client, nur ereignisgetrieben statt verzögert).
//!   - Eine pragmatische Erkennung von "echtem exklusivem Vollbild" (Fullscreen
//!     Optimizations aus): Deckt das Spielfenster seinen Monitor komplett ab
//!     UND liegt das Overlay trotz Reassert NICHT über ihm in der Z-Reihenfolge,
//!     kann DWM das Overlay nicht mehr komponieren — dann einmalig pro Runde
//!     ein Hinweis-Event ans Hauptfenster (Empfehlung: Randlos/Fenstermodus).
//!
//! Bewusst NICHT enthalten (Sicherheits-Leitplanke): keine Prozess-Injection,
//! keine DirectX/Vulkan-Hooks, kein Lesen/Schreiben im LoL-Prozess. Alles hier
//! sind reine Fenstermanager-Abfragen (GetClassName/GetWindowRect/EnumWindows/
//! GetWindowLongPtrW) — exakt das, was jede Screenshot-, Streaming- oder
//! Fenstermanagement-Software ebenfalls tut. Kein einziger Handle wird auf den
//! LoL-Prozess selbst geöffnet (kein OpenProcess, kein ReadProcessMemory).
//!
//! Fensterklasse "RiotWindowClass" (Titel "League of Legends (TM) Client",
//! Prozess "League of Legends.exe" — NICHT der LCU-Client/Lobby-Prozess) ist
//! seit Jahren stabil und wird u. a. in zahllosen AutoHotkey-Community-Skripten
//! per `ahk_class RiotWindowClass` referenziert.

use std::sync::OnceLock;

use crate::state::AppState;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, IsIconic, SetWindowLongPtrW, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_EX_TOOLWINDOW,
};

/// Fensterklasse des LoL-Spiel-Renderfensters (siehe Modul-Doku).
const LEAGUE_GAME_WINDOW_CLASS: &str = "RiotWindowClass";

// ─── Reine, testbare Logik (kein Win32-Aufruf) ──────────────────────────────

/// Bildschirm-Rechteck in px — plattformunabhängig, damit sich Vergleiche ohne
/// echtes Fenster/Monitor unit-testen lassen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for RectPx {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// Deckt `win` den kompletten Monitor `mon` ab (Fullscreen-Kandidat)?
/// `tolerance_px` fängt Rundungs-/DPI-Off-by-One-Differenzen ab (in der
/// Praxis 0–2 px bei Skalierung ungleich 100 %).
pub fn rect_covers_monitor(win: RectPx, mon: RectPx, tolerance_px: i32) -> bool {
    win.left <= mon.left + tolerance_px
        && win.top <= mon.top + tolerance_px
        && win.right >= mon.right - tolerance_px
        && win.bottom >= mon.bottom - tolerance_px
}

/// Ist `class_name` die Fensterklasse des LoL-Spielfensters?
pub fn is_league_game_window_class(class_name: &str) -> bool {
    class_name.eq_ignore_ascii_case(LEAGUE_GAME_WINDOW_CLASS)
}

/// Exklusiv-Vollbild aus zwei unabhängigen Signalen ableiten. Die Z-Reihenfolge
/// allein reicht NICHT: der Fenstermanager pflegt sie auch dann weiter, wenn
/// DWM wegen exklusivem Vollbild gar nicht komponiert — das Overlay kann also
/// "über" dem Spiel stehen und trotzdem unsichtbar sein. Primärsignal ist
/// deshalb `SHQueryUserNotificationState == QUNS_RUNNING_D3D_FULL_SCREEN`
/// (dokumentierte Shell-API genau für diesen Fall); der Z-Order-Check bleibt
/// als Sekundärsignal für Konstellationen, in denen das Spiel das Overlay im
/// Topmost-Band dauerhaft verdrängt.
pub fn exclusive_fullscreen_signal(
    quns_is_d3d_fullscreen: bool,
    overlay_reachable: Option<bool>,
) -> bool {
    quns_is_d3d_fullscreen || overlay_reachable == Some(false)
}

/// Steht `overlay` in einer Z-Reihenfolge (oberstes zuerst, wie von
/// `EnumWindows` geliefert) VOR `target`? `None`, wenn eines der beiden nicht
/// in der Liste vorkommt (z. B. schon geschlossen) — dann ist keine Aussage
/// möglich, KEIN falsches "false".
pub fn overlay_above_target<T: PartialEq>(
    z_order_top_to_bottom: &[T],
    overlay: &T,
    target: &T,
) -> Option<bool> {
    let overlay_idx = z_order_top_to_bottom.iter().position(|w| w == overlay)?;
    let target_idx = z_order_top_to_bottom.iter().position(|w| w == target)?;
    Some(overlay_idx < target_idx)
}

// ─── Win32-Anbindung (Fenstermanager-APIs, kein Prozesskontakt) ─────────────

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

/// Vor einer neuen Runde aufrufen (Champ-Select-Eintritt), damit der
/// Vollbild-Hinweis für die nächste Partie wieder feuern kann.
///
/// Nimmt den AppHandle des Aufrufers, statt ihn aus `APP_HANDLE` zu holen: der
/// wird erst von `install_foreground_hook` gesetzt, und der Watcher startet im
/// `setup` ein paar Anweisungen davor. Über den durchgereichten Handle kann der
/// Reset nicht ins Leere laufen, und die Funktion hängt nicht an einem Static,
/// den nur der Win32-Callback wirklich braucht.
pub fn reset_fullscreen_hint(app: &AppHandle) {
    app.state::<AppState>().fullscreen_hint.reset();
}

fn hwnd_of(win: &WebviewWindow) -> Option<HWND> {
    match win.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// Setzt WS_EX_TOOLWINDOW: das Fenster darf nicht im Alt-Tab-Switcher stehen.
///
/// WARUM NUR DIESES EINE BIT (Bug „Overlay klaut Fokus / man kommt nicht mehr
/// ins Spiel zurück", 2026-09-08): `tao` verwaltet den Ex-Style des Fensters
/// selbst und schreibt ihn bei JEDER Fensteränderung KOMPLETT neu —
/// `WindowState::apply_diff` endet in `SetWindowLongW(hwnd, GWL_EXSTYLE,
/// style_ex)`, wobei `style_ex` ausschließlich aus taos eigenen `WindowFlags`
/// berechnet wird (tao 0.35.3, window_state.rs). Alles, was wir hier von Hand
/// dazusetzen, ist nach dem nächsten `show()`, `set_always_on_top()` oder
/// `set_ignore_cursor_events()` wieder weg. Deshalb bleibt jedes Bit dort, wo
/// tao es kennt, und wird über die Fensterkonfiguration gesteuert:
///
///   - TOPMOST kommt aus `alwaysOnTop: true`.
///   - NOACTIVATE kommt aus `focusable: false` (verhindert Fokus-Diebstahl).
///     Der Verschiebe-Modus nimmt es gezielt per `set_focusable(true)` zurück —
///     ein hier von Hand gesetztes NOACTIVATE würde genau das kaputt machen.
///   - LAYERED/TRANSPARENT kommen aus `set_ignore_cursor_events(true)`. Von Hand
///     gesetzt würde LAYERED ohne `SetLayeredWindowAttributes` dazu führen, dass
///     Windows das Fenster gar nicht mehr zeichnet.
///
/// TOOLWINDOW kennt tao für App-Fenster überhaupt nicht, und `skipTaskbar`
/// räumt nur die Taskleiste, nicht den Alt-Tab-Switcher. Dieses Bit ist damit
/// der einzige Grund, warum die Härtung nach jeder Fensteränderung ERNEUT
/// laufen muss (siehe `reassert_hardening`).
///
/// Reines GWL_EXSTYLE-Bit-Setzen am EIGENEN Fenster, kein Kontakt zu fremden
/// Prozessen.
pub fn harden_overlay_window(win: &WebviewWindow) {
    let Some(hwnd) = hwnd_of(win) else { return };
    unsafe {
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let want = cur | (WS_EX_TOOLWINDOW.0 as isize);
        if want != cur {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want);
        }
    }
}

/// Härtung für Overlay UND Ladebildschirm nachziehen.
///
/// MUSS auf dem Thread der Tauri-Event-Loop laufen und NACH der auslösenden
/// Fensteränderung: nur dort führt taos `ThreadExecutor::execute_in_thread` den
/// Style-Neuschreiber sofort aus (sonst wird er per `PostMessageW` in die
/// Warteschlange gelegt und überholt unsere Korrektur). Aus einem Async-Task
/// heraus deshalb immer über `run_on_main_thread` einreihen.
pub(crate) fn reassert_hardening(app: &AppHandle) {
    for label in ["overlay", "loadscreen"] {
        if let Some(w) = app.get_webview_window(label) {
            harden_overlay_window(&w);
        }
    }
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn window_rect(hwnd: HWND) -> Option<RectPx> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    Some(r.into())
}

fn monitor_rect_for(hwnd: HWND) -> Option<RectPx> {
    unsafe {
        let hmon: HMONITOR = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut info).as_bool() {
            return None;
        }
        Some(info.rcMonitor.into())
    }
}

unsafe extern "system" fn collect_z_order(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let out = &mut *(lparam.0 as *mut Vec<isize>);
    out.push(hwnd.0 as isize);
    windows::core::BOOL(1)
}

/// Alle Top-Level-Fenster in Z-Reihenfolge (oberstes zuerst) — reine
/// Fenstermanager-Abfrage, kein Prozesskontakt.
fn z_order_snapshot() -> Vec<isize> {
    let mut out: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect_z_order),
            LPARAM(&mut out as *mut Vec<isize> as isize),
        );
    }
    out
}

/// Overlay + Ladebildschirm (falls sichtbar) sofort zurück an die Spitze des
/// Topmost-Bands holen (gleiche Toggle-Technik wie der bestehende
/// Poll-Fallback), dann pragmatisch prüfen, ob das noch reicht.
fn on_league_foreground(app: &AppHandle, game_hwnd: HWND) {
    // Fenstermutationen laufen gebündelt auf dem UI-Thread, damit die
    // Härtung unmittelbar NACH taos Style-Neuschreiber greift (siehe
    // `reassert_hardening`). Aufrufer sind der Foreground-Hook (schon UI-Thread)
    // und der Live-Poll (Async-Task) — nur die eingereihte Variante ist für
    // beide korrekt.
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(w) = handle.get_webview_window("overlay") else {
            return;
        };
        let state = handle.state::<AppState>();
        if !league_game_is_foreground()
            || state
                .overlay_move_mode
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        if state
            .game_started
            .load(std::sync::atomic::Ordering::Acquire)
            && crate::game_watcher::in_game(state.inner())
            && !w.is_visible().unwrap_or(false)
        {
            let _ = w.show();
        }
        let _ = w.set_always_on_top(false);
        let _ = w.set_always_on_top(true);
        reassert_hardening(&handle);
    });

    // Reine Lese-Abfragen (GetWindowRect/EnumWindows/SHQueryUserNotificationState)
    // brauchen den UI-Thread nicht und dürfen die Einreihung nicht abwarten.
    if let Some(w) = app.get_webview_window("overlay") {
        check_exclusive_fullscreen(app, &w, game_hwnd);
    }

    crate::loadscreen_manager::sync_window(app);
}

fn on_league_background(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if league_game_is_foreground() {
            return;
        }
        // Vorschau/Verschieben ist ausdrücklicher Nutzerwunsch und bleibt
        // auch außerhalb der Partie sichtbar. Laufzeitflags erst hier lesen,
        // damit ein älterer Hook-Auftrag den neuen Modus nicht überholt.
        let state = handle.state::<AppState>();
        if !state
            .overlay_move_mode
            .load(std::sync::atomic::Ordering::Acquire)
            && !state
                .overlay_preview
                .load(std::sync::atomic::Ordering::Acquire)
        {
            if let Some(w) = handle.get_webview_window("overlay") {
                let _ = w.hide();
            }
        }
        crate::loadscreen_manager::hide_loadscreen(&handle);
        reassert_hardening(&handle);
    });
}

/// Einmal pro Runde: Wenn das Spielfenster seinen Monitor komplett ausfüllt
/// (Vollbild-Kandidat) UND das Overlay trotz Reassert nicht über ihm in der
/// Z-Reihenfolge liegt, kann DWM nicht mehr komponieren (echtes exklusives
/// Vollbild, FSO aus) — dann Hinweis ans Hauptfenster emittieren.
fn check_exclusive_fullscreen(app: &AppHandle, overlay_win: &WebviewWindow, game_hwnd: HWND) {
    let Some(game_rect) = window_rect(game_hwnd) else {
        return;
    };
    let Some(mon_rect) = monitor_rect_for(game_hwnd) else {
        return;
    };
    if !rect_covers_monitor(game_rect, mon_rect, 2) {
        return; // Randlos/Fenstermodus — Overlay funktioniert normal, nichts zu tun
    }
    // Primärsignal: läuft gerade eine exklusive D3D-Vollbild-Anwendung?
    let quns_d3d = unsafe { SHQueryUserNotificationState() }
        .map(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
        .unwrap_or(false);
    let Some(overlay_hwnd) = hwnd_of(overlay_win) else {
        return;
    };
    // Das Sekundärsignal (Z-Reihenfolge aller Top-Level-Fenster) ist nur nötig,
    // wenn das Primärsignal nicht schon entschieden hat.
    let reachable = if quns_d3d {
        None
    } else {
        let order = z_order_snapshot();
        overlay_above_target(&order, &(overlay_hwnd.0 as isize), &(game_hwnd.0 as isize))
    };
    if exclusive_fullscreen_signal(quns_d3d, reachable)
        && app.state::<AppState>().fullscreen_hint.try_emit()
    {
        let _ = app.emit(
            "overlay-hint",
            serde_json::json!({ "kind": "exclusive_fullscreen" }),
        );
    }
}

/// LoL-Spielfenster über seine Fensterklasse suchen — reine
/// Fenstermanager-Abfrage (FindWindowW), kein Prozesskontakt.
fn find_league_game_window() -> Option<HWND> {
    let class: Vec<u16> = LEAGUE_GAME_WINDOW_CLASS
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let hwnd = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) }.ok()?;
    (!hwnd.0.is_null()).then_some(hwnd)
}

/// Monitor-Rechteck (physische px) des Bildschirms, auf dem das LoL-Spielfenster
/// liegt — damit Overlay/Ladebildschirm auf dem RICHTIGEN Monitor landen (LoL
/// muss nicht auf dem primären laufen). None, wenn kein Spielfenster gefunden
/// wird (der Caller nimmt dann den Primärmonitor als Fallback). Reine
/// Fenstermanager-Abfrage (MonitorFromWindow/GetMonitorInfo), kein Prozesskontakt.
/// Read-only-Fenstergeometrie: Clientbereich statt Monitorfläche im Fenstermodus.
pub fn league_game_client_bounds() -> Option<RectPx> {
    let hwnd = find_league_game_window()?;
    if unsafe { IsIconic(hwnd).as_bool() } {
        return None;
    }
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect).ok()?;
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    let mut origin = POINT { x: 0, y: 0 };
    if !unsafe { ClientToScreen(hwnd, &mut origin).as_bool() } {
        return None;
    }
    Some(RectPx {
        left: origin.x,
        top: origin.y,
        right: origin.x + rect.right - rect.left,
        bottom: origin.y + rect.bottom - rect.top,
    })
}

pub fn league_game_is_foreground() -> bool {
    find_league_game_window().is_some_and(|game| unsafe { GetForegroundWindow() } == game)
}

pub fn league_monitor_rect() -> Option<RectPx> {
    monitor_rect_for(find_league_game_window()?)
}

/// Aus dem Sekunden-Poll während der Partie aufrufen (game_watcher). Der
/// Foreground-Hook greift nur bei Fokus-WECHSELN — im Normalablauf wird das
/// Spielfenster aber Foreground, BEVOR das Overlay sichtbar ist, und bleibt es
/// dann; ohne diesen Poll-Pfad liefe Reassert+Vollbild-Check also nie.
/// Liefert false, wenn kein Spielfenster gefunden wurde — der Caller kann dann
/// seinen bisherigen Topmost-Toggle als Fallback fahren.
pub fn reassert_and_check(app: &AppHandle) -> bool {
    let Some(game_hwnd) = find_league_game_window() else {
        return false;
    };
    if unsafe { GetForegroundWindow() } == game_hwnd {
        on_league_foreground(app, game_hwnd);
    } else {
        on_league_background(app);
    }
    true
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // id_object == 0 (OBJID_WINDOW) && id_child == 0 (CHILDID_SELF): nur echte
    // Top-Level-Fensterwechsel, keine internen Steuerelement-Events.
    if event != EVENT_SYSTEM_FOREGROUND || id_object != 0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }
    if !is_league_game_window_class(&window_class_name(hwnd)) {
        if let Some(app) = APP_HANDLE.get() {
            on_league_background(app);
        }
        return;
    }
    if let Some(app) = APP_HANDLE.get() {
        on_league_foreground(app, hwnd);
    }
}

/// Einmal beim App-Start aufrufen (selber Thread wie die spätere
/// Tauri-Event-Loop, sonst liefert der Hook keine Callbacks). Ereignisbasierte
/// Ergänzung zum bestehenden Zeit-Poll-Fallback in
/// `game_watcher::poll_live_client` — reagiert sofort statt erst beim nächsten
/// Tick, wenn das LoL-Spielfenster in den Vordergrund kommt. Der Hook wird
/// absichtlich nie wieder ausgehängt: er soll die gesamte Prozesslaufzeit
/// leben, Windows räumt ihn beim Prozessende automatisch ab.
pub fn install_foreground_hook(app: AppHandle) {
    let _ = APP_HANDLE.set(app);
    unsafe {
        let _ = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RectPx {
        RectPx {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn rect_covers_monitor_exact_match() {
        let mon = rect(0, 0, 1920, 1080);
        assert!(rect_covers_monitor(mon, mon, 0));
    }

    #[test]
    fn rect_covers_monitor_within_tolerance() {
        let mon = rect(0, 0, 1920, 1080);
        // 1px Rundungsdifferenz auf allen Seiten — muss noch als Vollbild gelten.
        let win = rect(-1, -1, 1921, 1081);
        assert!(rect_covers_monitor(win, mon, 2));
        let win_off = rect(1, 1, 1919, 1079); // 1px zu klein
        assert!(rect_covers_monitor(win_off, mon, 2));
    }

    #[test]
    fn rect_covers_monitor_rejects_windowed_size() {
        let mon = rect(0, 0, 1920, 1080);
        let win = rect(100, 100, 1500, 900); // deutlich kleiner → Fenstermodus
        assert!(!rect_covers_monitor(win, mon, 2));
    }

    #[test]
    fn rect_covers_monitor_rejects_second_monitor_size_mismatch() {
        // Spielfenster liegt auf einem KLEINEREN zweiten Monitor als der
        // (größere) Referenz-Monitor übergeben wurde — kein Vollbild-Match.
        let mon = rect(1920, 0, 3840, 1080); // 1920×1080 zweiter Monitor
        let win = rect(0, 0, 1280, 720); // eigentlich Monitor 1, viel kleiner
        assert!(!rect_covers_monitor(win, mon, 2));
    }

    #[test]
    fn league_window_class_matches_case_insensitive() {
        assert!(is_league_game_window_class("RiotWindowClass"));
        assert!(is_league_game_window_class("riotwindowclass"));
        assert!(is_league_game_window_class("RIOTWINDOWCLASS"));
    }

    #[test]
    fn league_window_class_rejects_other_classes() {
        // z. B. LCU-Client (CEF-basiert) oder ganz andere Fenster
        assert!(!is_league_game_window_class("Chrome_WidgetWin_1"));
        assert!(!is_league_game_window_class(""));
        assert!(!is_league_game_window_class("RiotWindowClassExtra"));
    }

    #[test]
    fn overlay_above_target_true_when_overlay_earlier_in_z_order() {
        // EnumWindows liefert oberstes Fenster zuerst.
        let order = vec![10i64, 20, 30, 40];
        assert_eq!(overlay_above_target(&order, &10, &30), Some(true));
    }

    #[test]
    fn overlay_above_target_false_when_overlay_later_in_z_order() {
        let order = vec![10i64, 20, 30, 40];
        assert_eq!(overlay_above_target(&order, &30, &10), Some(false));
    }

    #[test]
    fn overlay_above_target_none_when_window_missing() {
        let order = vec![10i64, 20, 30];
        assert_eq!(overlay_above_target(&order, &10, &999), None);
        assert_eq!(overlay_above_target(&order, &999, &10), None);
    }

    #[test]
    fn once_latch_fires_exactly_once_until_reset() {
        let latch = crate::state::OnceLatch::default();
        assert!(latch.try_emit(), "erster Aufruf muss feuern");
        assert!(!latch.try_emit(), "zweiter Aufruf darf nicht erneut feuern");
        assert!(!latch.try_emit(), "bleibt stumm bis reset()");
        latch.reset();
        assert!(latch.try_emit(), "nach reset() muss er wieder feuern");
    }

    #[test]
    fn exclusive_fullscreen_when_quns_reports_d3d_fullscreen() {
        // Primärsignal (SHQueryUserNotificationState) sticht immer — egal, was
        // die Z-Reihenfolge sagt (auch wenn das Overlay dort erreichbar wäre).
        assert!(exclusive_fullscreen_signal(true, Some(true)));
        assert!(exclusive_fullscreen_signal(true, Some(false)));
        assert!(exclusive_fullscreen_signal(true, None));
    }

    #[test]
    fn exclusive_fullscreen_when_overlay_unreachable_despite_quns_negative() {
        // Sekundärsignal: QUNS meldet kein Vollbild, aber das Overlay liegt trotz
        // Reassert NICHT über dem Spiel → DWM komponiert es nicht mehr.
        assert!(exclusive_fullscreen_signal(false, Some(false)));
    }

    #[test]
    fn no_exclusive_fullscreen_when_neither_signal_fires() {
        // Overlay erreichbar (über dem Spiel) und QUNS negativ → alles normal.
        assert!(!exclusive_fullscreen_signal(false, Some(true)));
        // Keine Z-Order-Aussage möglich (Fenster fehlt) und QUNS negativ → KEIN
        // falsches „Vollbild" annehmen.
        assert!(!exclusive_fullscreen_signal(false, None));
    }
}
