//! Shared runtime state of the app. Lives in `companion-backend`; the
//! in-process backend owns one instance and every task reads it through the
//! `Handle` (`handle.backend().state`).
//!
//! This state used to live in module-level `static`s spread across
//! `game_watcher`, `win_overlay` and `hold_keys`. That coupled unrelated modules
//! and made the state unreachable in tests, since statics are shared per process.
//!
//! **Lock granularity is deliberate.** Each field has its own primitive. One
//! `Mutex<Inner>` would be simpler, but it would merge locks that are independent
//! today and create a deadlock surface that does not exist now. Existing code
//! keeps locks short and never holds one across an `await` (see `fetch_profile`
//! and `match_history::sync`). That only holds while the locks stay separate.
//!
//! Two statics stay out on purpose:
//! - `companion_win::win_overlay::APP_HANDLE`: `win_event_proc` is the
//!   `SetWinEventHook` callback and has a fixed signature with no user-data
//!   parameter. A `static` is the only way to reach the `Handle`, and through
//!   it this state, from there. This is a Win32 limit, not a design flaw.
//! - The `CLIENT: OnceLock<reqwest::Client>` pools in `local_http`, `mayhem`
//!   and `recommendations::transport`. They are connection-pool singletons,
//!   not app state, and moving them would only make them harder to reach.

use crate::lock_ext::LockExt;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Ties the enabled flag and its revision together, so readers never see a new
/// switch value with an old revision. The wire type of `overlay-control` is
/// this state itself.
pub type OverlayControl = companion_ipc::OverlayControlPayload;

/// LCU credentials: port and auth token from the League client lockfile. Kept
/// here rather than in `game_watcher` so that `state` depends on no other module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lcu {
    pub port: u16,
    pub token: String,
}

/// One-shot latch. `try_emit` returns `true` only on the first call after
/// creation or `reset()`. Used for the fullscreen hint, which shows at most once
/// per game.
#[derive(Default)]
pub struct OnceLatch(AtomicBool);

impl OnceLatch {
    /// `true` on the first call since creation or `reset()`, then `false` until the next reset.
    pub fn try_emit(&self) -> bool {
        self.0
            .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    }

    pub fn reset(&self) {
        self.0.store(false, Ordering::Relaxed);
    }

    /// Whether [`try_emit`](Self::try_emit) has fired since creation or the
    /// last `reset()`, without consuming the one shot.
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// State of the globally watched companion keys. `keys` holds (name, virtual-key
/// code). `down` uses the same indices and stores the last polled state.
#[derive(Default)]
pub struct HoldState {
    pub keys: Vec<(String, u16)>,
    pub down: Vec<bool>,
}

/// Latest authoritative state of the one-shot LCU events. The main window requests
/// this snapshot once its listeners are registered. Emitters update the snapshot
/// under the mutex and publish on the event bus only after dropping it, so replay
/// and live events never hold the same lock re-entrantly.
#[derive(Clone, Debug, Default)]
pub struct RuntimeSnapshot {
    pub lcu_status: Option<String>,
    pub gameflow: Option<Value>,
    pub locale: Option<Value>,
    pub summoner: Option<Value>,
    pub champ_select: Option<Value>,
}

/// The loading-screen wire enums live in `companion-ipc`; the backend state
/// uses the same types, so the serialized payload bytes cannot drift apart.
/// Their defaults are `Idle`/`Hidden`, spelled out in
/// `LoadingState`'s manual `Default` below.
pub use companion_ipc::{LoadingLifecycle, LoadingPresentation, LoadingReason};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingStartCause {
    GameStartEvent,
    LateAttachEvent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingEndCause {
    PhaseEnded,
    NewGame,
    UserOptOut,
    ProcessExited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadingRequestTicket {
    pub generation: u64,
    pub connection_revision: u64,
    pub queue_generation: u64,
}

#[derive(Clone, Debug)]
pub struct LoadingDraftIdentity {
    pub queue_generation: u64,
    pub game_id: Option<i64>,
    pub own_puuid: Option<String>,
    pub local_cell_id: Option<i64>,
    pub draft: Value,
    pub gameflow: Option<Value>,
}

/// Authoritative state of ONE loading screen session. All emits go through the
/// single commit path in `loadscreen_manager`: hold the lock briefly, clone,
/// drop, then emit. Receivers compare generation and revision and ignore late
/// payloads. No emit needs a held lock.
#[derive(Clone, Debug)]
pub struct LoadingState {
    pub lifecycle: LoadingLifecycle,
    pub presentation: LoadingPresentation,
    pub reason: Option<LoadingReason>,
    pub queue_generation: u64,
    pub connection_revision: u64,
    pub own_puuid: Option<String>,
    pub roster_puuids: Vec<Option<String>>,
    pub late_attach: bool,
    pub end_cause: Option<LoadingEndCause>,
    pub target_pid: Option<u32>,
    pub target_hwnd: Option<isize>,
    pub target_foreground: bool,
    pub missing_process_checks: u8,
    pub pulse_epoch: u64,
    /// Session counter. A new game or invalidation bumps it. An async result with
    /// an old counter fails this comparison.
    pub generation: u64,
    /// Monotonic within a generation. Activation sets it to 1, and each real data
    /// or diagnostic change adds 1. An unchanged replay never increments it.
    pub revision: u64,
    /// Kept for both renderers. True exactly in AwaitTarget, Loading and
    /// Reconnecting. Visibility and suppression never decide data lifetime.
    pub active: bool,
    /// LCU gameId of the match. 0 means unknown, because the endpoint returned no id.
    pub game_id: i64,
    /// Transport credentials that can be rebound. They are not match identity.
    /// Stale responses are dropped by connection_revision, not by new matches.
    pub lcu_port: u16,
    pub lcu_token: String,
    /// A match that already started must not reload after a short API outage.
    pub started_game_id: i64,
    /// Mode (CLASSIC, ARAM, CHERRY, ...) when known from the gameflow session.
    pub mode: Option<String>,
    /// mapId, when the gameflow session provides it.
    pub map_id: Option<i64>,
    /// Full player state: roster plus stats already enriched. Team 1 comes first
    /// in LCU order, then team 2.
    pub players: Vec<Value>,
}

/// Manual because the lifecycle/presentation types are `companion-ipc`'s and
/// carry no `Default`: a fresh session is `Idle`/`Hidden`, everything else
/// empty or zero, exactly as the derived default read before.
impl Default for LoadingState {
    fn default() -> Self {
        Self {
            lifecycle: LoadingLifecycle::Idle,
            presentation: LoadingPresentation::Hidden,
            reason: None,
            queue_generation: 0,
            connection_revision: 0,
            own_puuid: None,
            roster_puuids: Vec::new(),
            late_attach: false,
            end_cause: None,
            target_pid: None,
            target_hwnd: None,
            target_foreground: false,
            missing_process_checks: 0,
            pulse_epoch: 0,
            generation: 0,
            revision: 0,
            active: false,
            game_id: 0,
            lcu_port: 0,
            lcu_token: String::new(),
            started_game_id: 0,
            mode: None,
            map_id: None,
            players: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueueModeState {
    pub generation: u64,
    /// Raw value from the gameflow API. Browse settings never set the mode.
    pub mode: String,
    pub queue_id: Option<i64>,
    pub map_id: Option<i64>,
    pub game_id: Option<i64>,
    pub game_patch: Option<String>,
    /// Only a variant field delivered directly. Never derived from queue_id.
    pub mode_variant: Option<String>,
    /// The champion actually assigned to the local player, never a hover or pick intent.
    pub local_champion_id: Option<i64>,
    /// The local PUUID was found in the roster of a fresh, running gameflow session.
    pub own_roster_proven: bool,
    /// Observed transition of this draft generation into a match.
    pub draft_transition: bool,
    /// Gameflow phase of the same queue generation. Not browse or UI state.
    pub phase: String,
}

/// The app's runtime state. The in-process backend owns one instance; every
/// task reaches it through the `Handle` (`handle.backend().state`).
pub struct AppState {
    /// The only runtime source for the native main switch. Settings is persistence
    /// only. Per-module switches stay independent.
    pub(crate) overlay_control: Mutex<OverlayControl>,
    /// Current LCU credentials once connected, otherwise `None`. Set on connect and
    /// cleared on disconnect. For every reader, `None` means the client is not connected.
    pub(crate) current_lcu: Mutex<Option<Lcu>>,

    /// Replayable runtime event state, including the last status reported as "lcu".
    /// That status is also its own dedupe source.
    pub runtime: Mutex<RuntimeSnapshot>,

    /// Whether a match is running (live client API reachable).
    pub(crate) in_game: AtomicBool,

    /// Match-start marker. It separates the loading screen from a running game, so
    /// the keep-on-top loop does not hide the overlay too early.
    pub game_started: AtomicBool,

    /// Authoritative queue and match context from the LCU, never browse state.
    /// Champ select and live share the filled fields. `generation` binds async
    /// replies to the session that requested them.
    pub(crate) queue_mode: Mutex<QueueModeState>,
    pub queue_generation: AtomicU64,
    /// Loading screen overlay enabled. The only runtime source for this switch.
    /// `settings::OverlayPos.loadscreen` is only the persisted form, loaded here at
    /// startup. It used to sit beside this field and was kept in sync by hand in
    /// `main.rs`, which left two sources of truth that could drift apart.
    pub(crate) loadscreen_on: AtomicBool,

    /// Independent switch: produce loading data even without the native overlay
    /// (live tab view). The persisted form is `settings::OverlayPos.loadscreen_live`.
    /// It also has one runtime source, and the file is read or written only on
    /// startup or change. Defaults to false.
    pub(crate) loadscreen_live: AtomicBool,

    /// Loading screen only in the live tab. It suppresses the native overlay window
    /// without touching `loadscreen_on`, which stays set and applies again as soon
    /// as this option turns off. Only meaningful together with `loadscreen_live`,
    /// and turning the live view off clears this flag too. Persisted as
    /// `settings::OverlayPos.loadscreen_live_only`.
    pub(crate) loadscreen_live_only: AtomicBool,

    /// Authoritative loading session (generation, revision, players, match identity).
    /// Hold the locks only briefly, to clone or mutate. Never hold one across an await.
    pub(crate) loading: Mutex<LoadingState>,
    /// The RAW draft survives a UI clear and an LCU reconnect within the same queue.
    pub(crate) loading_draft: Mutex<Option<LoadingDraftIdentity>>,
    /// Only the first observed phase may release a cold late attach.
    pub(crate) loadscreen_bootstrap_seen: AtomicBool,
    pub(crate) loadscreen_late_attach_candidate: AtomicBool,
    /// `None` means not read yet. It does not mean uncalibrated.
    pub(crate) loading_calibration_enabled: Mutex<Option<bool>>,
    pub(crate) loading_changed: tokio::sync::Notify,
    pub(crate) champion_load: crate::data_dragon::Demand,
    pub(crate) history_gate: crate::game_watcher::HistoryGate,
    pub(crate) live_changed: tokio::sync::Notify,

    /// Mirror of the last gameflow phase ("" = unknown). Informational only, for the
    /// loading screen watchdog, which detects phase changes that arrive without a
    /// separate event.
    pub(crate) gameflow_phase: Mutex<String>,

    /// Global, monotonically increasing sequence of `champ-select` snapshots. It is
    /// never reset. An LCU reconnect keeps counting, so the sequence never goes
    /// backwards and frontend guards stay valid.
    pub(crate) champ_select_seq: AtomicU64,

    /// PUUID of the logged-in player, if known. Identifies the local player in rosters
    /// (self flag) without assuming teams.
    pub(crate) own_puuid: Mutex<Option<String>>,

    /// Has this match already shown the fullscreen hint? It resets on `ChampSelect`,
    /// so the hint may fire again for the next match.
    pub fullscreen_hint: OnceLatch,

    /// Invalidates a fetch that is still running when the phase or match changes.
    pub(crate) loadscreen_generation: AtomicU64,

    /// Hold keys and item-target keys for the overlay: registered keys and their state.
    // Read only by the Windows hold-key poller.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) hold: Mutex<HoldState>,
    #[cfg(windows)]
    pub(crate) keys_changed: tokio::sync::Notify,
    pub(crate) overlay_changed: tokio::sync::Notify,
    pub(crate) scoreboard: Mutex<crate::scoreboard_probe::ProbeState>,

    /// The overlay move mode is active (the frontend sent `set_overlay_move_mode(true)`).
    /// Only the foreground enforcement reads it. While moving, no background transition
    /// may hide the overlay or leave the topmost band. Otherwise the mode would be
    /// unusable outside a game, and alt-tabbing away mid-positioning would take the
    /// work surface. No persisted counterpart: pure UI state.
    pub overlay_move_mode: AtomicBool,

    /// The overlay preview is active (the frontend sent `preview_overlay(true)` from the
    /// overlay settings in the main window). It has the same goal as move mode: the
    /// periodic foreground enforcement must not remove the preview window while the user
    /// is looking at it. `set_overlay_move_mode` can be on top of this. Preview and move
    /// are two separate frontend actions on the same window.
    pub overlay_preview: AtomicBool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            overlay_control: Mutex::new(OverlayControl::default()),
            current_lcu: Mutex::new(None),
            runtime: Mutex::new(RuntimeSnapshot::default()),
            in_game: AtomicBool::new(false),
            game_started: AtomicBool::new(false),
            queue_mode: Mutex::new(QueueModeState::default()),
            queue_generation: AtomicU64::new(0),
            // Defaults to true like the old static. The real value comes from
            // settings.json at startup. If the file is missing, the loading screen stays on.
            loadscreen_on: AtomicBool::new(true),
            loadscreen_live: AtomicBool::new(false),
            loadscreen_live_only: AtomicBool::new(false),
            loading: Mutex::new(LoadingState::default()),
            loading_draft: Mutex::new(None),
            loadscreen_bootstrap_seen: AtomicBool::new(false),
            loadscreen_late_attach_candidate: AtomicBool::new(false),
            loading_calibration_enabled: Mutex::new(None),
            loading_changed: tokio::sync::Notify::new(),
            champion_load: Default::default(),
            history_gate: Default::default(),
            live_changed: tokio::sync::Notify::new(),
            gameflow_phase: Mutex::new(String::new()),
            champ_select_seq: AtomicU64::new(0),
            own_puuid: Mutex::new(None),
            fullscreen_hint: OnceLatch::default(),
            loadscreen_generation: AtomicU64::new(0),
            hold: Mutex::new(HoldState::default()),
            #[cfg(windows)]
            keys_changed: tokio::sync::Notify::new(),
            overlay_changed: tokio::sync::Notify::new(),
            scoreboard: Mutex::new(crate::scoreboard_probe::ProbeState::default()),
            overlay_move_mode: AtomicBool::new(false),
            overlay_preview: AtomicBool::new(false),
        }
    }
}

impl AppState {
    pub fn overlay_snapshot(&self) -> OverlayControl {
        *self.overlay_control.lock_recover()
    }

    pub fn overlays_enabled(&self) -> bool {
        self.overlay_snapshot().enabled
    }

    pub fn set_overlay_control(&self, enabled: bool) -> OverlayControl {
        let mut control = self.overlay_control.lock_recover();
        if control.enabled != enabled {
            control.enabled = enabled;
            control.revision += 1;
            self.overlay_changed.notify_waiters();
        }
        if !enabled {
            self.overlay_move_mode.store(false, Ordering::Release);
            self.overlay_preview.store(false, Ordering::Release);
        }
        *control
    }

    /// Gates a UI flag on the master switch: the stored value is the request
    /// and-ed with `enabled`, taken under the control lock so a master-off
    /// racing this call cannot be overtaken by the flag store.
    fn set_gated_flag(&self, flag: &AtomicBool, want: bool) -> bool {
        let control = self.overlay_control.lock_recover();
        let effective = want && control.enabled;
        if flag.swap(effective, Ordering::AcqRel) != effective {
            self.overlay_changed.notify_waiters();
        }
        effective
    }

    pub fn set_overlay_move(&self, enable: bool) -> bool {
        self.set_gated_flag(&self.overlay_move_mode, enable)
    }

    pub fn set_overlay_preview(&self, show: bool) -> bool {
        self.set_gated_flag(&self.overlay_preview, show)
    }

    /// Read this only while the UI command runs. A queued show or foreground command
    /// must not overtake a master switch that was turned off in the meantime.
    pub fn overlay_visible(&self, foreground: bool) -> bool {
        self.overlays_enabled()
            && (self.overlay_move_mode.load(Ordering::Acquire)
                || self.overlay_preview.load(Ordering::Acquire)
                || (self.in_game.load(Ordering::Acquire) && foreground))
    }

    pub fn overlay_interactive(&self) -> bool {
        self.overlays_enabled() && self.overlay_move_mode.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_off_invalidates_queued_show_move_and_preview_without_changing_modules() {
        let state = AppState::default();
        state.in_game.store(true, Ordering::Release);
        assert!(state.set_overlay_move(true));
        assert!(state.set_overlay_preview(true));
        assert!(state.overlay_visible(true));
        assert_eq!(
            state.set_overlay_control(false),
            OverlayControl {
                enabled: false,
                revision: 1
            }
        );
        assert!(!state.overlay_visible(true));
        assert!(!state.overlay_interactive());
        assert!(!state.set_overlay_move(true));
        assert!(!state.set_overlay_preview(true));
        assert!(state.loadscreen_on.load(Ordering::Acquire));
        assert_eq!(state.set_overlay_control(false).revision, 1);
        assert_eq!(state.set_overlay_control(true).revision, 2);
        assert!(!state.overlay_interactive());
        assert!(!state.overlay_visible(false));
        assert!(state.overlay_visible(true));
    }

    #[test]
    fn once_latch_fires_once_until_reset() {
        let latch = OnceLatch::default();
        assert!(latch.try_emit(), "erster Aufruf feuert");
        assert!(!latch.try_emit(), "zweiter nicht");
        latch.reset();
        assert!(latch.try_emit(), "nach reset wieder");
    }
}
