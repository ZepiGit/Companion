//! Sichtbarkeit und Platzierung des Overlay-Fensters.
//!
//! Eigenes Blattmodul, weil `target_monitor_bounds` sowohl vom Overlay als auch
//! vom Ladebildschirm gebraucht wird und `assert_overlay_on_top` vom
//! Live-Poll. Blieben diese Funktionen im Orchestrator, entstünde
//! `game_watcher -> live_client -> game_watcher`. Hier importieren alle drei
//! Seiten dieselbe Blattschicht, ohne Rückkante.
//!
//! Die Win32-Härtung des Fensters (Topmost-Band, Fokus-Diebstahl, Foreground-
//! Hook) liegt weiterhin in `win_overlay`; dieses Modul steuert nur Anzeigen,
//! Verstecken und Geometrie über die Tauri-Fenster-API.

use crate::lock_ext::LockExt;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

static LAST_DECISION: Mutex<Option<(bool, &'static str)>> = Mutex::new(None);

pub(crate) fn log_decision(visible: bool, reason: &'static str) {
    let mut previous = LAST_DECISION.lock_recover();
    if *previous == Some((visible, reason)) {
        return;
    }
    *previous = Some((visible, reason));
    drop(previous);
    tracing::info!(visible, reason, "Overlay-Fensterentscheidung");
}

fn visibility_reason(state: &crate::state::AppState, foreground: bool) -> &'static str {
    use std::sync::atomic::Ordering;
    if !state.overlays_enabled() {
        "master_off"
    } else if state.overlay_interactive() {
        "move_mode"
    } else if state.overlay_preview.load(Ordering::Acquire) {
        "preview"
    } else if !state.in_game.load(Ordering::Acquire) {
        "not_in_game"
    } else if !foreground {
        "not_foreground"
    } else {
        "in_game_foreground"
    }
}

/// Grenzen (x, y, Breite, Höhe — physische px) des Monitors, auf dem LoL läuft;
/// sonst des primären Monitors. Overlay und Ladebildschirm sollen auf dem
/// RICHTIGEN Bildschirm liegen, auch wenn LoL nicht auf dem primären läuft
/// (H2-Bug: show_loadscreen/show_overlay nahmen bisher immer den primären).
pub(crate) fn target_monitor_bounds(w: &tauri::WebviewWindow) -> Option<(i32, i32, u32, u32)> {
    if let Some(r) = crate::win_overlay::league_monitor_rect() {
        return Some((
            r.left,
            r.top,
            (r.right - r.left) as u32,
            (r.bottom - r.top) as u32,
        ));
    }
    // Fallback: LoL-Spielfenster (noch) nicht gefunden → primärer Monitor.
    let mon = w.primary_monitor().ok()??;
    let pos = mon.position();
    let size = mon.size();
    Some((pos.x, pos.y, size.width, size.height))
}

/// Overlay einblenden: als bildschirmfüllende, transparente Leinwand über dem
/// Monitor, auf dem LoL läuft (Fallback: primär). Die einzelnen Panels
/// positionieren sich absolut IM Fenster (Frontend, dort persistiert) — deshalb
/// deckt das Overlay-Fenster jetzt den GANZEN Monitor ab statt an einer festen
/// Ecke zu kleben. Klicks werden durchgereicht, nie Fokus gestohlen. Externes
/// Top-Level-Fenster, kein Kontakt zum Spielprozess (Vanguard-safe). Funktioniert
/// bei "Randlos"/"Fenster", nicht bei exklusivem Vollbild.
/// Alle drei Funktionen unten reihen ihre Fensterarbeit auf dem UI-Thread ein.
/// Grund (Bug 2026-09-08): `tao` schreibt den kompletten GWL_EXSTYLE bei jeder
/// Fensteränderung neu und löscht dabei WS_EX_TOOLWINDOW/NOACTIVATE. Die
/// Korrektur (`win_overlay::reassert_hardening`) wirkt nur, wenn sie NACH
/// diesem Neuschreiber läuft — und das ist ausschließlich auf dem UI-Thread
/// garantiert, weil taos `execute_in_thread` dort sofort ausführt statt zu
/// posten. Aufrufer sind überwiegend Async-Tasks (Live-Poll), also muss das
/// Einreihen hier passieren und nicht bei jedem Aufrufer.
fn on_ui_thread(app: &AppHandle, work: impl FnOnce(&AppHandle) + Send + 'static) {
    let handle = app.clone();
    let mut work = Some(work);
    let _ = app.run_on_main_thread(move || {
        if let Some(work) = work.take() {
            work(&handle);
        }
        crate::win_overlay::reassert_hardening(&handle);
    });
}

pub fn show_overlay(app: &AppHandle) {
    on_ui_thread(app, |app| {
        let state = app.state::<crate::state::AppState>();
        let foreground = crate::win_overlay::league_game_is_foreground();
        let visible = state.overlay_visible(foreground);
        log_decision(visible, visibility_reason(&state, foreground));
        if !visible {
            return;
        }
        if let Some(w) = app.get_webview_window("overlay") {
            // Position UND Größe auf die vollen Monitor-Grenzen (wie show_loadscreen).
            if let Some((x, y, width, height)) = target_monitor_bounds(&w) {
                let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
                let _ = w.set_size(tauri::PhysicalSize::new(width, height));
            }
            let interactive = state.overlay_interactive();
            let _ = w.set_focusable(interactive);
            let _ = w.show();
            let _ = w.set_ignore_cursor_events(!interactive);
        }
    });
}

pub fn hide_overlay(app: &AppHandle) {
    on_ui_thread(app, |app| {
        let state = app.state::<crate::state::AppState>();
        let foreground = crate::win_overlay::league_game_is_foreground();
        let visible = state.overlay_visible(foreground);
        log_decision(visible, visibility_reason(&state, foreground));
        if visible {
            return;
        }
        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.hide();
        }
    });
}

/// Das Spiel-Renderfenster macht sich beim Start selbst TOPMOST und landet
/// damit über dem Overlay. Toggle holt das Overlay zurück an die Spitze des
/// Topmost-Bands (reine Fensterordnung, kein Kontakt zum Spielprozess).
pub(crate) fn assert_overlay_on_top(app: &AppHandle) {
    on_ui_thread(app, |app| {
        if !app.state::<crate::state::AppState>().overlays_enabled() {
            return;
        }
        if let Some(w) = app.get_webview_window("overlay") {
            if w.is_visible().unwrap_or(false) {
                let _ = w.set_always_on_top(false);
                let _ = w.set_always_on_top(true);
            }
        }
    });
}

/// Verschiebe-Modus: das Overlay muss Mausereignisse UND Tastatur annehmen
/// (Augment-Suche), sonst lässt sich nichts positionieren. `set_focusable`
/// nimmt WS_EX_NOACTIVATE gezielt zurück; danach härtet `on_ui_thread` nur noch
/// TOOLWINDOW nach, damit das Fenster trotzdem nicht im Alt-Tab auftaucht.
/// Beim Verlassen wird beides wiederhergestellt.
pub(crate) fn set_overlay_interactive(app: &AppHandle) {
    on_ui_thread(app, |app| {
        let interactive = app.state::<crate::state::AppState>().overlay_interactive();
        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.set_focusable(interactive);
            let _ = w.set_ignore_cursor_events(!interactive);
        }
    });
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    #[test]
    fn overlay_gate_reasons_distinguish_master_game_focus_and_preview() {
        let state = crate::state::AppState::default();
        assert_eq!(visibility_reason(&state, true), "not_in_game");
        state
            .in_game
            .store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(visibility_reason(&state, false), "not_foreground");
        assert_eq!(visibility_reason(&state, true), "in_game_foreground");
        state.set_overlay_preview(true);
        assert_eq!(visibility_reason(&state, false), "preview");
        state.set_overlay_control(false);
        assert_eq!(visibility_reason(&state, true), "master_off");
    }
}
