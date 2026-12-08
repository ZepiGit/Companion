//! Visibility and placement of the overlay window.
//!
//! This is a leaf module. `target_monitor_bounds` is needed by both the overlay
//! and the loading screen, and `assert_overlay_on_top` is called from the live
//! poll. If these lived in the orchestrator, `game_watcher -> live_client ->
//! game_watcher` would form a cycle. All three callers import this module instead.
//!
//! The Win32 hardening (topmost band, focus stealing, foreground hook) stays in
//! `win_overlay`. This module only shows, hides, and positions the window through
//! [`OverlayWindows`].

use crate::host::Handle;
use crate::lock_ext::LockExt;
use crate::overlay_windows::OverlayWindows;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForegroundOwner {
    Game,
    Overlay,
    Own,
    Other,
}

impl ForegroundOwner {
    pub fn keeps_game_foreground(self) -> bool {
        matches!(self, Self::Game | Self::Overlay)
    }
}

/// An activated overlay stands in for League only while its game window exists
/// and is not minimized; otherwise the normal background hide must still run.
pub fn foreground_owner(
    fg_pid: u32,
    own_pid: u32,
    game_pid: Option<u32>,
    overlay_pid: Option<u32>,
    game_available: bool,
) -> ForegroundOwner {
    if fg_pid != 0 && game_pid == Some(fg_pid) && game_available {
        ForegroundOwner::Game
    } else if fg_pid != 0 && overlay_pid == Some(fg_pid) {
        if game_available {
            ForegroundOwner::Overlay
        } else {
            ForegroundOwner::Other
        }
    } else if fg_pid != 0 && fg_pid == own_pid {
        ForegroundOwner::Own
    } else {
        ForegroundOwner::Other
    }
}

/// The renderer process alone owns its styles; its HWND is only a probe here.
pub fn may_host_harden_window(window_pid: u32, host_pid: u32) -> bool {
    window_pid != 0 && window_pid == host_pid
}

/// These are hints, not proof of the game's presentation mode. A live z-order
/// answer overrides game.cfg, which may still describe a previous window mode.
pub fn exclusive_fullscreen_signal(
    quns_is_d3d_fullscreen: bool,
    overlay_reachable: Option<bool>,
    window_mode_fullscreen: Option<bool>,
    probes_evaluated: bool,
) -> bool {
    quns_is_d3d_fullscreen
        || match overlay_reachable {
            Some(reachable) => !reachable,
            None => probes_evaluated && window_mode_fullscreen == Some(true),
        }
}

/// Claims one off-thread config read per game window and queue generation.
/// A stalled read blocks further workers, even across games; late completions
/// release that slot without replacing the current game's result.
#[derive(Default)]
pub struct FullscreenConfig {
    session: Option<(u64, isize)>,
    value: Option<bool>,
    pending: Option<(u64, isize)>,
    probes_evaluated: bool,
    requested: bool,
}

impl FullscreenConfig {
    pub const fn new() -> Self {
        Self {
            session: None,
            value: None,
            pending: None,
            probes_evaluated: false,
            requested: false,
        }
    }

    pub fn request(&mut self, session: (u64, isize)) -> bool {
        self.observe_session(session);
        if self.pending.is_some() || self.requested {
            return false;
        }
        self.requested = true;
        self.pending = Some(session);
        true
    }

    fn observe_session(&mut self, session: (u64, isize)) {
        if self.session != Some(session) {
            self.session = Some(session);
            self.value = None;
            self.requested = false;
            self.probes_evaluated = false;
        }
    }

    pub fn evaluate_probes(&mut self, session: (u64, isize)) -> bool {
        self.observe_session(session);
        let evaluated = self.probes_evaluated;
        self.probes_evaluated = true;
        evaluated
    }

    pub fn complete(&mut self, session: (u64, isize), value: Option<bool>) {
        if self.pending != Some(session) {
            return;
        }
        self.pending = None;
        if self.session == Some(session) {
            self.value = value;
        }
    }

    pub fn value(&self) -> Option<bool> {
        self.value
    }
}

pub fn publish_fullscreen_hint(
    state: &crate::state::AppState,
    events: &crate::events::EventBus,
    quns_d3d: bool,
    overlay_reachable: Option<bool>,
    window_mode_fullscreen: Option<bool>,
    probes_evaluated: bool,
) {
    let active = exclusive_fullscreen_signal(
        quns_d3d,
        overlay_reachable,
        window_mode_fullscreen,
        probes_evaluated,
    );
    if !probes_evaluated && !quns_d3d && overlay_reachable.is_none() {
        return;
    }
    // Unknown probes are not evidence that an existing conflict disappeared.
    if !active && overlay_reachable.is_none() && window_mode_fullscreen.is_none() {
        return;
    }
    let changed = if active {
        state.fullscreen_hint.try_emit()
    } else {
        let was_active = !state.fullscreen_hint.try_emit();
        state.fullscreen_hint.reset();
        was_active
    };
    if changed {
        tracing::info!(
            active,
            quns_d3d,
            ?overlay_reachable,
            ?window_mode_fullscreen,
            "Overlay-Vollbildhinweis geändert"
        );
        let _ = events.publish_sync(
            companion_ipc::EventName::OverlayHint,
            serde_json::json!({ "kind": "exclusive_fullscreen", "active": active }),
        );
    }
}

/// `in_game` is the live-client flag set only after a finite, positive gameTime;
/// loading-screen start evidence must never substitute for that clock.
pub fn should_reshow_overlay(in_game: bool, visible: bool) -> bool {
    in_game && !visible
}

static LAST_DECISION: Mutex<Option<(bool, &'static str)>> = Mutex::new(None);
static LAST_FOREGROUND: Mutex<Option<(String, u32, ForegroundOwner)>> = Mutex::new(None);

pub fn log_foreground(class: String, pid: u32, owner: ForegroundOwner) {
    let mut previous = LAST_FOREGROUND.lock_recover();
    if previous
        .as_ref()
        .is_some_and(|(old_class, old_pid, old_owner)| {
            old_class == &class && *old_pid == pid && *old_owner == owner
        })
    {
        return;
    }
    *previous = Some((class.clone(), pid, owner));
    drop(previous);
    tracing::info!(class, pid, ?owner, "Overlay-Vordergrundbesitzer geändert");
}

pub fn log_decision(visible: bool, reason: &'static str) {
    let mut previous = LAST_DECISION.lock_recover();
    if *previous == Some((visible, reason)) {
        return;
    }
    *previous = Some((visible, reason));
    drop(previous);
    tracing::info!(visible, reason, "Overlay-Fensterentscheidung");
}

fn log_visibility(app: &Handle, visible: bool, reason: &'static str) {
    let native = app.backend().native_windows;
    if visible
        && (!app.overlay_windows().exists() || (native.is_active() && native.child_pid().is_none()))
    {
        log_decision(false, "no_overlay_process");
    } else {
        log_decision(visible, reason);
    }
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
pub(crate) fn target_monitor_bounds(
    app: &Handle,
    w: &dyn OverlayWindows,
) -> Option<(i32, i32, u32, u32)> {
    if let Some(r) = app.league_monitor_rect() {
        return Some((
            r.left,
            r.top,
            (r.right - r.left) as u32,
            (r.bottom - r.top) as u32,
        ));
    }
    // No League window yet: fall back to the primary monitor.
    w.primary_monitor()
}

/// Runs `work` on the UI thread, then reapplies the window hardening.
///
/// `tao` rewrites the whole GWL_EXSTYLE on every window change and drops
/// WS_EX_TOOLWINDOW and WS_EX_NOACTIVATE. `win_overlay::reassert_hardening` only
/// takes effect if it runs after that rewrite. Only the UI thread guarantees
/// this, because tao's `execute_in_thread` runs there immediately instead of
/// posting. Most callers are async tasks (the live poll), so the queuing lives here
/// and not in each caller.
///
/// `work` decides from the current state and then changes the window. The job
/// runs in the handle's turn, so no other window job (a hide queued right after
/// a show, a foreground hook) runs between that decision and the change.
fn on_ui_thread(app: &Handle, work: impl FnOnce(&Handle) + Send + 'static) {
    let handle = app.clone();
    let mut work = Some(work);
    let _ = app.run_on_main_thread(move || {
        if let Some(work) = work.take() {
            work(&handle);
        }
        handle.reassert_hardening();
    });
}

/// Shows the overlay as a transparent full-monitor canvas on the League monitor.
/// Panels position themselves inside the window, so the window covers the whole
/// monitor. Clicks pass through and focus is never taken. It is an external
/// top-level window with no contact to the game process (Vanguard-safe). It works
/// in borderless and windowed modes, not in exclusive fullscreen.
pub fn show_overlay(app: &Handle) {
    on_ui_thread(app, |app| {
        let state = app.backend().state;
        let foreground = app.league_game_is_foreground();
        let visible = state.overlay_visible(foreground);
        log_visibility(app, visible, visibility_reason(state, foreground));
        if visible {
            if let Some(w) = app.overlay_window() {
                place_and_show_overlay(app, &*w);
            }
        }
    });
}

/// Both the foreground hook and the live poll use this full-monitor placement.
pub fn place_and_show_overlay(app: &Handle, w: &dyn OverlayWindows) {
    if let Some((x, y, width, height)) = target_monitor_bounds(app, w) {
        w.set_position(x, y);
        w.set_size(width, height);
    }
    let interactive = app.backend().state.overlay_interactive();
    w.set_focusable(interactive);
    w.show();
    w.set_ignore_cursor_events(!interactive);
}

pub fn hide_overlay(app: &Handle) {
    on_ui_thread(app, |app| {
        let state = app.backend().state;
        let foreground = app.league_game_is_foreground();
        let visible = state.overlay_visible(foreground);
        log_visibility(app, visible, visibility_reason(state, foreground));
        if visible {
            return;
        }
        if let Some(w) = app.overlay_window() {
            w.hide();
        }
    });
}

/// The game render window makes itself topmost when it starts, which puts it above
/// the overlay. This toggles the overlay back to the top of the topmost band. It
/// only changes window order and does not touch the game process.
pub fn assert_overlay_on_top(app: &Handle) {
    on_ui_thread(app, |app| {
        if !app.backend().state.overlays_enabled() {
            return;
        }
        if let Some(w) = app.overlay_window() {
            if w.is_visible().unwrap_or(false) {
                w.reassert_topmost();
            }
        }
    });
}

/// Move mode: the overlay must accept mouse and keyboard input (for the augment
/// search), or nothing can be positioned. `set_focusable` removes WS_EX_NOACTIVATE.
/// `on_ui_thread` then reapplies only TOOLWINDOW, so the window still stays out of
/// Alt-Tab. Leaving move mode restores both.
pub fn set_overlay_interactive(app: &Handle) {
    on_ui_thread(app, |app| {
        let interactive = app.backend().state.overlay_interactive();
        if let Some(w) = app.overlay_window() {
            w.set_interactive(interactive);
        }
    });
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    #[test]
    fn foreground_owner_matrix() {
        for (pid, game, overlay, available, expected) in [
            (7, Some(7), Some(8), true, ForegroundOwner::Game),
            (8, Some(7), Some(8), true, ForegroundOwner::Overlay),
            (9, Some(7), Some(8), true, ForegroundOwner::Own),
            (10, Some(7), Some(8), true, ForegroundOwner::Other),
            (0, Some(0), Some(0), true, ForegroundOwner::Other),
            (7, None, None, false, ForegroundOwner::Other),
            (8, None, Some(8), false, ForegroundOwner::Other),
            (8, Some(7), Some(8), false, ForegroundOwner::Other),
            (7, Some(7), Some(8), false, ForegroundOwner::Other),
        ] {
            assert_eq!(foreground_owner(pid, 9, game, overlay, available), expected);
        }
    }

    #[test]
    fn fullscreen_hint_uses_all_three_signals_without_guessing_unknowns() {
        for (quns, reachable, configured, expected) in [
            (false, None, None, false),
            (false, None, Some(false), false),
            (false, None, Some(true), true),
            (false, Some(true), None, false),
            (false, Some(true), Some(false), false),
            (false, Some(true), Some(true), false),
            (false, Some(false), None, true),
            (false, Some(false), Some(false), true),
            (false, Some(false), Some(true), true),
            (true, None, None, true),
            (true, Some(true), Some(false), true),
            (true, Some(false), Some(true), true),
        ] {
            assert_eq!(
                exclusive_fullscreen_signal(quns, reachable, configured, true),
                expected
            );
        }
    }

    #[test]
    fn config_fallback_waits_for_the_first_live_probe_evaluation() {
        let mut config = FullscreenConfig::new();
        let session = (1, 10);
        assert!(!exclusive_fullscreen_signal(
            false,
            None,
            Some(true),
            config.evaluate_probes(session),
        ));
        assert!(!exclusive_fullscreen_signal(
            false,
            Some(true),
            Some(true),
            config.evaluate_probes(session),
        ));
        assert!(exclusive_fullscreen_signal(
            false,
            None,
            Some(true),
            config.evaluate_probes(session),
        ));
        assert!(!config.evaluate_probes((2, 10)));
        assert!(exclusive_fullscreen_signal(true, None, None, false));
        assert!(exclusive_fullscreen_signal(false, Some(false), None, false));
    }

    #[test]
    fn a_pending_config_worker_blocks_new_games_until_it_completes() {
        let mut config = FullscreenConfig::new();
        let first = (1, 10);
        let second = (2, 10);
        assert!(config.request(first));
        assert!(!config.request(second));
        assert!(!config.request(second));
        config.complete(first, Some(true));
        assert_eq!(config.value(), None);
        assert!(config.request(second));
        assert!(!config.request(second));
        config.complete(second, None);
        assert!(!config.request(second));
        assert!(config.request((3, 10)));
    }

    #[test]
    fn late_attach_reshows_without_loading_screen_start_evidence() {
        let state = crate::state::AppState::default();
        state
            .in_game
            .store(true, std::sync::atomic::Ordering::Release);
        assert!(!state
            .game_started
            .load(std::sync::atomic::Ordering::Acquire));
        assert!(should_reshow_overlay(
            state.in_game.load(std::sync::atomic::Ordering::Acquire),
            false
        ));
        assert!(!should_reshow_overlay(false, false));
        assert!(!should_reshow_overlay(true, true));
    }

    #[test]
    fn only_host_owned_windows_may_be_hardened() {
        assert!(may_host_harden_window(9, 9));
        assert!(!may_host_harden_window(8, 9));
        assert!(!may_host_harden_window(0, 9));
        assert!(!may_host_harden_window(0, 0));
    }

    #[test]
    fn foreground_routing_keeps_only_game_and_its_available_overlay() {
        for (pid, game, available, keep) in [
            (7, Some(7), true, true),
            (8, Some(7), true, true),
            (8, Some(7), false, false),
            (8, None, false, false),
            (9, Some(7), true, false),
            (10, Some(7), true, false),
        ] {
            assert_eq!(
                foreground_owner(pid, 9, game, Some(8), available).keeps_game_foreground(),
                keep
            );
        }
    }

    #[test]
    fn fullscreen_config_reads_once_and_ignores_old_game_completions() {
        let mut config = FullscreenConfig::default();
        let first = (1, 10);
        assert!(config.request(first));
        assert!(
            !config.request(first),
            "one request even while it is in flight"
        );
        assert_eq!(config.value(), None);
        config.complete(first, Some(true));
        assert_eq!(config.value(), Some(true));
        assert!(!config.request(first));
        let second = (2, 10);
        assert!(config.request(second), "a new round may reuse the HWND");
        config.complete(first, Some(true));
        assert_eq!(config.value(), None);
        config.complete(second, None);
        assert!(!config.request(second), "failed reads are not polled again");
        assert!(
            config.request((2, 11)),
            "a replacement game window has its own config"
        );
    }

    #[test]
    fn fullscreen_hint_publishes_changes_clears_and_rearms_in_the_same_game() {
        let state = crate::state::AppState::default();
        let events = crate::events::EventBus::default();
        let mut receiver = events.subscribe();
        let update = |quns, reachable, configured| {
            publish_fullscreen_hint(&state, &events, quns, reachable, configured, true);
        };
        let assert_event = |active,
                            receiver: &mut tokio::sync::broadcast::Receiver<
            std::sync::Arc<companion_ipc::AppEvent>,
        >| {
            let event = receiver.try_recv().expect("hint transition event");
            assert_eq!(event.name, companion_ipc::EventName::OverlayHint);
            let value: serde_json::Value =
                serde_json::from_str(event.payload.get()).expect("hint JSON");
            assert_eq!(
                value,
                serde_json::json!({"kind": "exclusive_fullscreen", "active": active})
            );
        };
        update(false, None, None);
        update(false, Some(true), Some(true));
        assert!(receiver.try_recv().is_err());
        update(false, None, Some(true));
        assert_event(true, &mut receiver);
        update(false, None, Some(true));
        update(false, None, None);
        assert!(receiver.try_recv().is_err());
        update(false, Some(true), Some(true));
        assert_event(false, &mut receiver);
        update(false, Some(true), Some(true));
        assert!(receiver.try_recv().is_err());
        update(true, Some(true), Some(false));
        assert_event(true, &mut receiver);
        update(false, None, Some(false));
        assert_event(false, &mut receiver);
        update(false, Some(false), Some(false));
        assert_event(true, &mut receiver);
        state.fullscreen_hint.reset();
        update(false, Some(false), None);
        assert_event(true, &mut receiver);
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn champ_select_and_loading_evidence_do_not_allow_late_attach() {
        let state = crate::state::AppState::default();
        assert!(!state.overlay_visible(true));
        assert!(!should_reshow_overlay(
            crate::game_watcher::in_game(&state),
            false
        ));
        state
            .game_started
            .store(true, std::sync::atomic::Ordering::Release);
        assert!(!should_reshow_overlay(
            crate::game_watcher::in_game(&state),
            false
        ));
        state
            .game_started
            .store(false, std::sync::atomic::Ordering::Release);
        state
            .in_game
            .store(true, std::sync::atomic::Ordering::Release);
        assert!(state.overlay_visible(true));
        assert!(should_reshow_overlay(
            crate::game_watcher::in_game(&state),
            false
        ));
        assert!(!state.overlay_visible(false));
    }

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
