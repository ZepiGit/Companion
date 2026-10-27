//! Visibility and placement of the overlay window.
//!
//! This is a leaf module. `target_monitor_bounds` is needed by both the overlay
//! and the loading screen, and `assert_overlay_on_top` is called from the live
//! poll. If these lived in the orchestrator, `game_watcher -> live_client ->
//! game_watcher` would form a cycle. All three callers import this module instead.
//!
//! The Win32 hardening (topmost band, focus stealing, foreground hook) stays in
//! `win_overlay`. This module only shows, hides, and positions the window through
//! the Tauri window API.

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

/// Bounds (x, y, width, height in physical px) of the monitor that League runs
/// on, or of the primary monitor if League is not found. The overlay and the
/// loading screen must use that monitor even when League is not on the primary one.
pub(crate) fn target_monitor_bounds(w: &tauri::WebviewWindow) -> Option<(i32, i32, u32, u32)> {
    if let Some(r) = crate::win_overlay::league_monitor_rect() {
        return Some((
            r.left,
            r.top,
            (r.right - r.left) as u32,
            (r.bottom - r.top) as u32,
        ));
    }
    // No League window yet: fall back to the primary monitor.
    let mon = w.primary_monitor().ok()??;
    let pos = mon.position();
    let size = mon.size();
    Some((pos.x, pos.y, size.width, size.height))
}

/// Runs `work` on the UI thread, then reapplies the window hardening.
///
/// `tao` rewrites the whole GWL_EXSTYLE on every window change and drops
/// WS_EX_TOOLWINDOW and WS_EX_NOACTIVATE. `win_overlay::reassert_hardening` only
/// takes effect if it runs after that rewrite. Only the UI thread guarantees
/// this, because tao's `execute_in_thread` runs there immediately instead of
/// posting. Most callers are async tasks (the live poll), so the queuing lives here
/// and not in each caller.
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

/// Shows the overlay as a transparent full-monitor canvas on the League monitor.
/// Panels position themselves inside the window, so the window covers the whole
/// monitor. Clicks pass through and focus is never taken. It is an external
/// top-level window with no contact to the game process (Vanguard-safe). It works
/// in borderless and windowed modes, not in exclusive fullscreen.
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
            // Set position and size to the full monitor bounds, as show_loadscreen does.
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

/// The game render window makes itself topmost when it starts, which puts it above
/// the overlay. This toggles the overlay back to the top of the topmost band. It
/// only changes window order and does not touch the game process.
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

/// Move mode: the overlay must accept mouse and keyboard input (for the augment
/// search), or nothing can be positioned. `set_focusable` removes WS_EX_NOACTIVATE.
/// `on_ui_thread` then reapplies only TOOLWINDOW, so the window still stays out of
/// Alt-Tab. Leaving move mode restores both.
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
