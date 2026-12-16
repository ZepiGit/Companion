//! The seam between the backend modules and the shell that runs them.
//!
//! The LCU, live client, game watcher, loading-screen, tracker and overlay
//! modules look up state, emit events, spawn tasks, run closures on the UI
//! thread and reach the overlay windows through a [`Handle`]. State and
//! events come from [`Backend`]; everything that only the shell can do (its
//! windows, the Win32 layer, its directories) is a method of [`Host`], which
//! the shell implements once.
//!
//! The calls into modules that live in this crate are methods of [`Handle`]
//! itself, so backend modules reach the shell through one type.

use crate::backend::Backend;
use crate::lock_ext::LockExt;
use crate::overlay_windows::{
    shell_state, LoadscreenSwitch, OverlaySwitch, OverlayWindows, WindowState,
};
use crate::state::OverlayControl;
use companion_ipc::EventName;
use serde_json::{json, Value};
use std::cell::Cell;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

/// Screen rectangle in pixels, the shell-independent twin of the Win32 layer's
/// `RectPx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectPx {
    /// Bounds as `(x, y, width, height)`, the tuple the window placement
    /// works with; the subtraction and cast live here, once.
    pub fn bounds(self) -> (i32, i32, u32, u32) {
        (
            self.left,
            self.top,
            (self.right - self.left) as u32,
            (self.bottom - self.top) as u32,
        )
    }
}

/// The game window the loading screen is bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadingTarget {
    pub hwnd: isize,
    pub pid: u32,
}

/// Result of one read-only look for the game window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingTargetProbe {
    Present {
        target: LoadingTarget,
        bounds: Option<RectPx>,
        foreground: bool,
    },
    Absent,
    Unknown,
}

/// Lifecycle resets the relic tracker receives from its integrations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelicReset {
    /// The game ended (terminal gameflow phase). Moves the tracker to waiting/off.
    GameEnd,
    /// Live evidence is current but invalid. Moves the tracker to unavailable with this reason.
    Invalidate(&'static str),
}

/// The `loadscreen` window and the Win32 probe that positions it. Every call is
/// a thin pass-through, so the decisions stay in `loadscreen_manager`.
pub trait LoadscreenWindow: Send + Sync {
    /// Looks for the game window; `previous` keeps a bound target pinned to
    /// its process.
    fn probe_loading_target(&self, previous: Option<LoadingTarget>) -> LoadingTargetProbe;
    /// Whether the window exists at all.
    fn exists(&self) -> bool;
    fn outer_position(&self) -> Option<(i32, i32)>;
    fn inner_size(&self) -> Option<(u32, u32)>;
    /// The size the anchor mirror read; the same as `inner_size` for this
    /// undecorated window.
    fn outer_size(&self) -> Option<(u32, u32)>;
    fn is_visible(&self) -> Option<bool>;
    fn set_position(&self, x: i32, y: i32);
    fn set_size(&self, width: u32, height: u32);
    fn set_ignore_cursor_events(&self, ignore: bool);
    fn show(&self) -> Result<(), String>;
    fn hide(&self);
    /// Puts the window back at the top of the topmost band.
    fn reassert_topmost(&self);
    /// Reapplies the window styles that keep the overlays out of Alt-Tab.
    fn reassert_hardening(&self);
}

/// Everything the backend modules need from the process that hosts them.
pub trait Host: Send + Sync + 'static {
    /// Borrowed view over the backend state and the event bus.
    fn backend(&self) -> Backend<'_>;
    /// The shell's own loading-screen window, acted on while the native
    /// windows are not handed over yet. [`Handle::loadscreen_window`] picks
    /// between it and the overlay process's window. The probe does not go
    /// through it; see [`Host::probe_loading_target`].
    fn shell_loadscreen_window(&self) -> &dyn LoadscreenWindow;
    /// The shell's own overlay window, acted on while the native windows are
    /// not handed over yet. [`Handle::overlay_windows`] picks between it and
    /// the overlay process's window.
    fn shell_overlay_window(&self) -> &dyn OverlayWindows;
    /// Looks for the game window for the loading screen; `previous` keeps a
    /// bound target pinned to its process. This is a host probe, not a
    /// window call: the loading-screen switch asks the host even while the
    /// overlay process's window is active.
    fn probe_loading_target(&self, previous: Option<LoadingTarget>) -> LoadingTargetProbe;
    /// Bounds (x, y, width, height in physical px) of the primary monitor,
    /// the overlay's place while League is not found. A property of the
    /// machine, not of either window, so the overlay switch asks the host.
    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)>;
    /// Runs `job` on the thread that owns the windows. `Err` when that thread
    /// is gone. [`Handle::run_on_main_thread`] gives every job its own turn, so
    /// a host without such a thread may run them on a pool.
    fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String>;
    /// The app cache directory (asset caches).
    fn app_cache_dir(&self) -> Result<PathBuf, String>;

    /// Re-arms the fullscreen hint for the next match.
    fn reset_fullscreen_hint(&self);
    fn league_game_is_foreground(&self) -> bool;
    /// Reasserts the overlay in the topmost band and checks for fullscreen.
    /// `false` when no game window was found.
    fn reassert_and_check(&self) -> bool;
    /// Reapplies the window styles that keep both overlay windows out of
    /// Alt-Tab. Runs on the UI thread after a window change.
    fn reassert_hardening(&self);
    /// Process id that owns the game window; `None` without one.
    fn league_game_pid(&self) -> Option<u32>;
    /// Client area of the game window in screen pixels.
    fn league_game_client_bounds(&self) -> Option<RectPx>;
    /// The monitor the game window is on.
    fn league_monitor_rect(&self) -> Option<RectPx>;
}

/// One main-thread job at a time. The window jobs read the state and then
/// apply it (decide "visible", then show), and the window logic relies on no
/// other job running in between: a show decided before a hide must not land
/// after it. A UI thread gave that for free; the desktop and the headless host
/// run their jobs on the blocking pool, side by side. Process-wide, like the
/// one UI thread it stands in for. Taken only around the run of a job, never
/// around the queueing.
static MAIN_THREAD_TURN: Mutex<()> = Mutex::new(());

thread_local! {
    /// Set while this thread runs a job in its turn. A host that runs a job
    /// inline on the queueing thread (as a UI thread does with its own posts)
    /// runs a job queued from inside a job right away, and that job must not
    /// wait for the turn its own thread holds.
    static IN_TURN: Cell<bool> = const { Cell::new(false) };
}

/// Runs `job` once no other main-thread job runs.
fn run_in_turn(job: impl FnOnce()) {
    if IN_TURN.get() {
        job();
        return;
    }
    let _turn = MAIN_THREAD_TURN.lock_recover();
    IN_TURN.set(true);
    // Dropped before the turn, also when the job panics: the blocking pool
    // reuses the thread.
    let _leave = LeaveTurn;
    job();
}

struct LeaveTurn;

impl Drop for LeaveTurn {
    fn drop(&mut self) {
        IN_TURN.set(false);
    }
}

/// One shell window's state for the handover to the native windows, read only
/// when the window exists.
fn shell_window_state(
    exists: bool,
    read: impl FnOnce() -> (Option<bool>, Option<(i32, i32)>, Option<(u32, u32)>),
    interactive: bool,
) -> Option<WindowState> {
    if !exists {
        return None;
    }
    let (visible, position, size) = read();
    shell_state(visible, position, size, interactive)
}

/// Cloneable, `'static` stand-in for the shell's app handle: the long-running
/// tasks own one. Derefs to [`Host`]; the runtime is the one the shell runs its
/// tasks on, so spawning from a thread outside it (the UI thread) works.
#[derive(Clone)]
pub struct Handle {
    host: Arc<dyn Host>,
    runtime: tokio::runtime::Handle,
}

impl Handle {
    pub fn new(host: impl Host, runtime: tokio::runtime::Handle) -> Self {
        Self {
            host: Arc::new(host),
            runtime,
        }
    }

    /// The runtime tasks are spawned on.
    pub fn runtime(&self) -> tokio::runtime::Handle {
        self.runtime.clone()
    }

    /// Queues `job` on the host's main thread; the job runs in its turn (see
    /// `run_in_turn`), whichever thread the host gives it.
    pub fn run_on_main_thread(&self, job: impl FnOnce() + Send + 'static) -> Result<(), String> {
        self.host
            .run_on_main_thread_boxed(Box::new(move || run_in_turn(job)))
    }

    /// The overlay window the window logic acts on: the shell's while the
    /// native windows are not handed over yet, the overlay process's once
    /// they are.
    pub fn overlay_windows(&self) -> Box<dyn OverlayWindows + '_> {
        let native = self.backend().native_windows;
        Box::new(OverlaySwitch {
            shell: self.host.shell_overlay_window(),
            native: native.is_active().then_some(&native.overlay),
            host: &*self.host,
        })
    }

    /// [`Handle::overlay_windows`], or `None` when the overlay window does not
    /// exist.
    pub fn overlay_window(&self) -> Option<Box<dyn OverlayWindows + '_>> {
        let windows = self.overlay_windows();
        windows.exists().then_some(windows)
    }

    /// The loading-screen window, picked like [`Handle::overlay_windows`].
    pub fn loadscreen_window(&self) -> Box<dyn LoadscreenWindow + '_> {
        let native = self.backend().native_windows;
        Box::new(LoadscreenSwitch {
            shell: self.host.shell_loadscreen_window(),
            native: native.is_active().then_some(&native.loadscreen),
            host: &*self.host,
        })
    }

    /// Hands both overlay windows to the overlay process when the native
    /// renderer starts. On the UI thread, where the window logic makes its
    /// window changes, so none of them falls between reading the shell's
    /// windows and switching: the overlay process's windows take over the shell
    /// windows' current state and send it right away (what the anchor mirror
    /// sent when a session started), the window logic drives them from then on,
    /// and only then are the shell's windows hidden — their pages draw nothing
    /// under the native renderer. A second call changes nothing.
    pub fn activate_native_windows(&self) -> Result<(), String> {
        let handle = self.clone();
        self.run_on_main_thread(move || handle.switch_to_native_windows())
    }

    fn switch_to_native_windows(&self) {
        let native = self.backend().native_windows;
        if native.is_active() {
            return;
        }
        let overlay = self.host.shell_overlay_window();
        let loadscreen = self.host.shell_loadscreen_window();
        let move_mode = self
            .backend()
            .state
            .overlay_move_mode
            .load(std::sync::atomic::Ordering::Acquire);
        let overlay_state = shell_window_state(
            overlay.exists(),
            || {
                (
                    overlay.is_visible(),
                    overlay.outer_position(),
                    overlay.outer_size(),
                )
            },
            move_mode,
        );
        let loadscreen_state = shell_window_state(
            loadscreen.exists(),
            || {
                (
                    loadscreen.is_visible(),
                    loadscreen.outer_position(),
                    loadscreen.outer_size(),
                )
            },
            false,
        );
        native.activate_with(overlay_state, loadscreen_state);
        overlay.hide();
        loadscreen.hide();
    }

    pub(crate) fn show_overlay(&self) {
        crate::overlay_window::show_overlay(self);
    }

    pub(crate) fn hide_overlay(&self) {
        crate::overlay_window::hide_overlay(self);
    }

    pub(crate) fn assert_overlay_on_top(&self) {
        crate::overlay_window::assert_overlay_on_top(self);
    }

    /// Read-only HUD metadata and the real client geometry. Shared by active consumers,
    /// so it takes the remembered game.cfg location, and the parser caches the file
    /// for five seconds. A missing value stays null on purpose.
    pub(crate) fn minimap_hud(&self) -> Option<Value> {
        let bounds = self.league_game_client_bounds()?;
        let path = crate::game_config::cached_lol_config_path().ok()?;
        let config = crate::game_config::parse_game_config(&path).ok()?;
        Some(json!({
            "gameClientRectPx":{"x":bounds.left,"y":bounds.top,
                "width":bounds.right-bounds.left,"height":bounds.bottom-bounds.top},
            "gameForeground":self.league_game_is_foreground(),
            "flipMinimap":config.flip_minimap,"minimapScaleMilli":config.minimap_scale_milli,
            "globalScaleMilli":config.global_scale_milli
        }))
    }

    pub(crate) fn jungle_poll_ticket(&self) -> u64 {
        crate::jungle_tracker::poll_ticket(self)
    }

    pub(crate) fn jungle_on_game_end(&self) {
        crate::jungle_tracker::on_game_end(self);
        crate::scoreboard_probe::on_game_end(self);
    }

    pub(crate) fn jungle_on_live(&self, raw: &Arc<Value>, context: &Value) {
        crate::jungle_tracker::on_live(self, raw, context);
        crate::scoreboard_probe::on_live(self, context);
    }

    pub(crate) fn relic_generation(&self) -> u64 {
        crate::relic_tracker::generation(self.backend().relic_tracker)
    }

    pub(crate) fn reset_relic_tracker(&self, reset: RelicReset) {
        crate::relic_tracker::reset_relic_tracker(self, reset);
    }

    pub(crate) fn observe_relics(&self, raw: &Arc<Value>, context: &Value, ticket: u64) {
        crate::relic_tracker::observe_relics(self, raw, context, ticket);
    }

    /// The native overlay bridge is Windows-only; elsewhere there is nothing
    /// to invalidate.
    pub(crate) fn native_overlay_invalidate(&self) {
        #[cfg(windows)]
        self.backend().native_overlay.invalidate();
    }

    /// The evidence binding of this live reply, already serialized; `None`
    /// when the bridge did not accept it (always outside Windows).
    pub(crate) fn native_overlay_record_live(
        &self,
        requested_control: OverlayControl,
        context: &Value,
        observed: Option<u64>,
        hud: Option<&Value>,
    ) -> Option<Value> {
        #[cfg(windows)]
        {
            crate::native_overlay_bridge::record_live(
                self,
                requested_control,
                context,
                observed,
                hud,
            )
            .and_then(|binding| serde_json::to_value(binding).ok())
        }
        #[cfg(not(windows))]
        {
            let _ = (requested_control, context, observed, hud);
            None
        }
    }

    /// The augment badges capture the game window, so they run on Windows only.
    pub(crate) fn augment_overlay_on_live(
        &self,
        game_mode: &str,
        champion: &str,
        raw_champion: &str,
        context: &Value,
    ) {
        #[cfg(windows)]
        crate::augment_overlay::on_live(self, game_mode, champion, raw_champion, context);
        #[cfg(not(windows))]
        let _ = (game_mode, champion, raw_champion, context);
    }

    pub(crate) fn spawn_augment_picks(&self, lcu: crate::state::Lcu, game_id: Option<i64>) {
        let app = self.clone();
        let account = self.backend().state.own_puuid.lock_recover().clone();
        self.runtime.spawn(async move {
            let state = app.backend().state;
            let current = || {
                state.current_lcu.lock_recover().as_ref() == Some(&lcu)
                    && *state.own_puuid.lock_recover() == account
                    && !matches!(
                        state.gameflow_phase.lock_recover().as_str(),
                        "ChampSelect" | "GameStart" | "InProgress" | "Reconnect"
                    )
            };
            // WaitingForStats can precede both EOG blocks. Never accept a previous
            // game's block while the current one is still being published.
            for delay in [0, 750, 1500, 3000, 5000] {
                if delay > 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                }
                for path in [
                    "/lol-end-of-game/v1/eog-stats-block",
                    "/lol-end-of-game/v1/gameclient-eog-stats-block",
                ] {
                    if !current() {
                        return;
                    }
                    let Some(mut body) = crate::lcu_client::lcu_get(&lcu, path).await else {
                        continue;
                    };
                    if game_id.is_some() && body["gameId"].as_i64() != game_id {
                        continue;
                    }
                    bind_arena_player(&mut body, account.as_deref());
                    let Some(picks) = crate::augment_picks::picks_from_eog(&body) else {
                        continue;
                    };
                    let value = crate::augment_picks::with_catalog_names(picks.to_json()).await;
                    if current() {
                        let _ = app
                            .backend()
                            .events
                            .publish_sync(EventName::AugmentPicks, value);
                    }
                    return;
                }
            }
        });
    }

    pub(crate) fn augment_overlay_on_game_end(&self) {
        #[cfg(windows)]
        crate::augment_overlay::on_game_end(self);
    }
}

fn bind_arena_player(body: &mut Value, account: Option<&str>) {
    let Some(account) = account.filter(|id| !id.is_empty()) else {
        return;
    };
    let Some(players) = body
        .pointer_mut("/statsBlock/players")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    if players.iter().any(|p| p["isLocalPlayer"] == true) {
        return;
    }
    let matches: Vec<usize> = players
        .iter()
        .enumerate()
        .filter_map(|(index, player)| (player["puuid"].as_str() == Some(account)).then_some(index))
        .collect();
    if let [index] = matches.as_slice() {
        players[*index]["isLocalPlayer"] = json!(true);
    }
}

/// A [`Handle`] that does not keep the host alive. The bus's sink lives inside
/// the host's own state; if it held a strong handle, the host would own itself.
#[derive(Clone)]
pub(crate) struct WeakHandle {
    host: Weak<dyn Host>,
    runtime: tokio::runtime::Handle,
}

impl WeakHandle {
    /// The handle, unless the host is gone.
    pub(crate) fn upgrade(&self) -> Option<Handle> {
        Some(Handle {
            host: self.host.upgrade()?,
            runtime: self.runtime.clone(),
        })
    }
}

impl Handle {
    pub(crate) fn downgrade(&self) -> WeakHandle {
        WeakHandle {
            host: Arc::downgrade(&self.host),
            runtime: self.runtime.clone(),
        }
    }
}

impl Deref for Handle {
    type Target = dyn Host;

    fn deref(&self) -> &Self::Target {
        &*self.host
    }
}

/// Re-sends the runtime state that may have been published before the renderer
/// listened (the delayed storage start): LCU status, gameflow, locale,
/// summoner, champ select, the loading screen and the scoreboard geometry.
///
/// It publishes through [`crate::events::EventBus::publish_sync`], the path
/// every live runtime event takes, so the replayed state is delivered in one
/// order with them and no older event can arrive after it. The snapshot is
/// cloned under the runtime lock and published after the guard is dropped: the
/// listeners behind the sink take that lock themselves.
pub fn replay_runtime_snapshot(app: &Handle) -> Result<(), String> {
    let backend = app.backend();
    let snapshot = backend.state.runtime.lock_recover().clone();
    if let Some(status) = snapshot.lcu_status {
        backend.events.publish_sync(
            EventName::Status,
            serde_json::json!({ "source": "lcu", "state": status }),
        )?;
    }
    for (event, payload) in [
        (EventName::Gameflow, snapshot.gameflow),
        (EventName::Locale, snapshot.locale),
        (EventName::Summoner, snapshot.summoner),
        (EventName::ChampSelect, snapshot.champ_select),
    ] {
        if let Some(payload) = payload {
            backend.events.publish_sync(event, payload)?;
        }
    }
    crate::loadscreen_manager::replay_loading_screen(app);
    crate::scoreboard_probe::replay(app);
    Ok(())
}

/// A shell stand-in for the tests of the modules that take a [`Handle`]. Every
/// hook writes its name into one shared log, so a test reads the call order.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use crate::events::spawn_forwarder;
    use crate::inproc::StandaloneParts;
    use crate::lock_ext::LockExt;
    use companion_ipc::AppEvent;
    use std::sync::{Mutex, TryLockError};

    pub(crate) type Log = Arc<Mutex<Vec<String>>>;

    fn note(log: &Log, call: impl Into<String>) {
        log.lock_recover().push(call.into());
    }

    #[derive(Default)]
    pub(crate) struct FakeWindow {
        pub(crate) missing: bool,
        pub(crate) position: Option<(i32, i32)>,
        pub(crate) size: Option<(u32, u32)>,
        pub(crate) visible: Option<bool>,
        pub(crate) log: Log,
    }

    impl LoadscreenWindow for FakeWindow {
        fn probe_loading_target(&self, _previous: Option<LoadingTarget>) -> LoadingTargetProbe {
            note(&self.log, "probe_loading_target");
            LoadingTargetProbe::Unknown
        }
        fn exists(&self) -> bool {
            !self.missing
        }
        fn outer_position(&self) -> Option<(i32, i32)> {
            self.position
        }
        fn inner_size(&self) -> Option<(u32, u32)> {
            self.size
        }
        fn outer_size(&self) -> Option<(u32, u32)> {
            self.size
        }
        fn is_visible(&self) -> Option<bool> {
            self.visible
        }
        fn set_position(&self, x: i32, y: i32) {
            note(&self.log, format!("set_position({x},{y})"));
        }
        fn set_size(&self, width: u32, height: u32) {
            note(&self.log, format!("set_size({width},{height})"));
        }
        fn set_ignore_cursor_events(&self, ignore: bool) {
            note(&self.log, format!("set_ignore_cursor_events({ignore})"));
        }
        fn show(&self) -> Result<(), String> {
            note(&self.log, "show");
            Ok(())
        }
        fn hide(&self) {
            note(&self.log, "hide");
        }
        fn reassert_topmost(&self) {
            note(&self.log, "reassert_topmost");
        }
        fn reassert_hardening(&self) {
            note(&self.log, "reassert_hardening");
        }
    }

    /// The shell's overlay window in the tests. It logs every call into its
    /// own log and keeps the state a real window has after it, so a test can
    /// also read what the anchor mirror read from the shell window before.
    #[derive(Default)]
    pub(crate) struct FakeOverlay {
        pub(crate) primary: Option<(i32, i32, u32, u32)>,
        pub(crate) state: Arc<Mutex<Option<crate::overlay_windows::WindowState>>>,
        pub(crate) log: Log,
    }

    impl FakeOverlay {
        fn change(&self, change: impl FnOnce(&mut crate::overlay_windows::WindowState)) {
            let mut state = self.state.lock_recover();
            // A window nobody placed yet: hidden at its configured size, the
            // same fresh state `NativeWindows::default` starts from.
            change(state.get_or_insert(crate::overlay_windows::WindowState::hidden(1920, 1080)));
        }

        fn current(&self) -> crate::overlay_windows::WindowState {
            self.state
                .lock_recover()
                .unwrap_or_else(|| crate::overlay_windows::WindowState::hidden(1920, 1080))
        }
    }

    impl OverlayWindows for FakeOverlay {
        fn exists(&self) -> bool {
            true
        }
        fn is_visible(&self) -> Option<bool> {
            Some(self.current().visible)
        }
        fn outer_position(&self) -> Option<(i32, i32)> {
            let state = self.current();
            Some((state.x, state.y))
        }
        fn outer_size(&self) -> Option<(u32, u32)> {
            let state = self.current();
            Some((state.width, state.height))
        }
        fn set_position(&self, x: i32, y: i32) {
            note(&self.log, format!("set_position({x},{y})"));
            self.change(|state| {
                state.x = x;
                state.y = y;
            });
        }
        fn set_size(&self, width: u32, height: u32) {
            note(&self.log, format!("set_size({width},{height})"));
            self.change(|state| {
                state.width = width;
                state.height = height;
            });
        }
        fn set_focusable(&self, focusable: bool) {
            note(&self.log, format!("set_focusable({focusable})"));
            self.change(|state| state.focusable = focusable);
        }
        fn set_ignore_cursor_events(&self, ignore: bool) {
            note(&self.log, format!("set_ignore_cursor_events({ignore})"));
            self.change(|state| state.ignore_cursor_events = ignore);
        }
        fn show(&self) {
            note(&self.log, "show");
            self.change(|state| state.visible = true);
        }
        fn hide(&self) {
            note(&self.log, "hide");
            self.change(|state| state.visible = false);
        }
        fn reassert_topmost(&self) {
            note(&self.log, "reassert_topmost");
        }
        fn hwnd(&self, target: companion_ipc::protocol::WindowTarget) -> Option<isize> {
            Some(match target {
                companion_ipc::protocol::WindowTarget::Overlay => 1,
                companion_ipc::protocol::WindowTarget::Loadscreen => 2,
            })
        }
        fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
            note(&self.log, "primary_monitor");
            self.primary
        }
    }

    pub(crate) struct FakeHost {
        parts: StandaloneParts,
        pub(crate) window: FakeWindow,
        pub(crate) overlay: FakeOverlay,
        /// What the Win32 probes answer; shared, so a test can change them
        /// after the host moved into its handle.
        pub(crate) foreground: Arc<std::sync::atomic::AtomicBool>,
        pub(crate) monitor: Arc<Mutex<Option<RectPx>>>,
        log: Log,
    }

    impl FakeHost {
        pub(crate) fn new(window: FakeWindow) -> (Self, Log) {
            let log = window.log.clone();
            let host = Self {
                parts: StandaloneParts::default(),
                window,
                overlay: FakeOverlay::default(),
                foreground: Default::default(),
                monitor: Default::default(),
                log: log.clone(),
            };
            (host, log)
        }
    }

    impl Host for FakeHost {
        fn backend(&self) -> Backend<'_> {
            self.parts.backend()
        }
        fn shell_loadscreen_window(&self) -> &dyn LoadscreenWindow {
            &self.window
        }
        fn shell_overlay_window(&self) -> &dyn OverlayWindows {
            &self.overlay
        }
        fn probe_loading_target(&self, _previous: Option<LoadingTarget>) -> LoadingTargetProbe {
            note(&self.log, "probe_loading_target");
            LoadingTargetProbe::Unknown
        }
        fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
            if let Some(primary) = self.overlay.primary_monitor() {
                return Some(primary);
            }
            let native = self.parts.backend().native_windows;
            if native.is_active() {
                OverlayWindows::primary_monitor(&native.overlay)
            } else {
                None
            }
        }
        fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String> {
            note(&self.log, "run_on_main_thread");
            job();
            Ok(())
        }
        fn app_cache_dir(&self) -> Result<PathBuf, String> {
            Err("no cache directory in tests".into())
        }
        fn reset_fullscreen_hint(&self) {
            note(&self.log, "reset_fullscreen_hint");
        }
        fn league_game_is_foreground(&self) -> bool {
            note(&self.log, "league_game_is_foreground");
            self.foreground.load(std::sync::atomic::Ordering::Acquire)
        }
        fn reassert_and_check(&self) -> bool {
            note(&self.log, "reassert_and_check");
            false
        }
        fn reassert_hardening(&self) {
            note(&self.log, "host.reassert_hardening");
        }
        fn league_game_pid(&self) -> Option<u32> {
            None
        }
        fn league_game_client_bounds(&self) -> Option<RectPx> {
            None
        }
        fn league_monitor_rect(&self) -> Option<RectPx> {
            note(&self.log, "league_monitor_rect");
            *self.monitor.lock_recover()
        }
    }

    /// A handle over a [`FakeHost`] with the given window, plus the call log.
    /// Needs a tokio runtime, so call it from `#[tokio::test]`.
    pub(crate) fn handle(window: FakeWindow) -> (Handle, Log) {
        let (host, log) = FakeHost::new(window);
        (Handle::new(host, tokio::runtime::Handle::current()), log)
    }

    /// One event as a shell listener saw it, together with the gameflow phase
    /// the runtime state held at that moment. The phase is what the relic reset
    /// compares the event against.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct Delivery {
        pub(crate) name: EventName,
        pub(crate) payload: String,
        pub(crate) runtime_phase: Option<String>,
    }

    pub(crate) type Deliveries = Arc<Mutex<Vec<Delivery>>>;

    /// Wires the bus the way the shell does: the sink takes the direct path
    /// (`publish_sync`) and a forwarder task takes the queued one (`publish`).
    /// Both record into one list, so a test sees which path an event took by
    /// when it arrives. A listener that waits for the runtime lock would
    /// deadlock in the shell; here it records `<runtime locked>` instead of
    /// hanging the test.
    pub(crate) fn wire_shell(app: &Handle) -> Deliveries {
        let deliveries = Deliveries::default();
        let record = {
            let (app, deliveries) = (app.clone(), Arc::clone(&deliveries));
            move |event: Arc<AppEvent>| {
                let runtime_phase = match app.backend().state.runtime.try_lock() {
                    Ok(runtime) => phase_of(runtime.gameflow.as_ref()),
                    Err(TryLockError::Poisoned(poisoned)) => {
                        phase_of(poisoned.into_inner().gameflow.as_ref())
                    }
                    Err(TryLockError::WouldBlock) => Some("<runtime locked>".to_owned()),
                };
                deliveries.lock().unwrap().push(Delivery {
                    name: event.name,
                    payload: event.payload.get().to_owned(),
                    runtime_phase,
                });
            }
        };
        let bus = app.backend().events;
        let sink = record.clone();
        bus.set_sink(move |event| {
            sink(event);
            Ok(())
        })
        .unwrap();
        // Not joined: the task ends with the test runtime.
        let _ = spawn_forwarder(bus, record);
        deliveries
    }

    fn phase_of(gameflow: Option<&Value>) -> Option<String> {
        gameflow.and_then(|value| value["phase"].as_str().map(str::to_owned))
    }

    /// Lets the queued path deliver whatever it holds. The direct path needs no
    /// wait; an event that only shows up after this went through the queue.
    pub(crate) async fn settle() {
        for _ in 0..64 {
            tokio::task::yield_now().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{handle, settle, wire_shell, FakeWindow};
    use super::replay_runtime_snapshot;
    use crate::lock_ext::LockExt;
    use companion_ipc::EventName;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::Duration;

    #[test]
    fn arena_local_requires_a_unique_account_not_a_champion_match() {
        let mut body = json!({"statsBlock":{"players":[
            {"championId": 42, "puuid":"enemy"}, {"championId":42, "puuid":"own"}
        ]}});
        super::bind_arena_player(&mut body, Some("own"));
        assert_eq!(body["statsBlock"]["players"][1]["isLocalPlayer"], true);
        assert!(body["statsBlock"]["players"][0]["isLocalPlayer"].is_null());
    }

    /// A replay delivers the current state in order with the live events around
    /// it. The newer event published right after must reach the shell behind the
    /// replayed state, never in front of it, or an older state would end up as
    /// the last word (the draft board would clear and the replayed snapshot
    /// would then be dropped as a duplicate).
    #[tokio::test]
    async fn a_replay_is_delivered_in_order_with_the_events_around_it() {
        let (app, _log) = handle(FakeWindow::default());
        let seen = wire_shell(&app);
        let events = app.backend().events;
        events
            .publish_sync(EventName::Gameflow, json!({ "phase": "Lobby" }))
            .unwrap();
        {
            let mut runtime = app.backend().state.runtime.lock_recover();
            runtime.lcu_status = Some("connected".into());
            runtime.gameflow = Some(json!({ "phase": "ChampSelect" }));
            runtime.champ_select = Some(json!({ "active": true, "seq": 7 }));
        }
        replay_runtime_snapshot(&app).unwrap();
        events
            .publish_sync(EventName::Gameflow, json!({ "phase": "GameStart" }))
            .unwrap();
        settle().await;

        let seen = seen.lock().unwrap();
        // The loading-screen payload is checked field by field below.
        let order: Vec<_> = seen
            .iter()
            .map(|d| match d.name {
                EventName::LoadingScreen => (d.name, ""),
                _ => (d.name, d.payload.as_str()),
            })
            .collect();
        assert_eq!(
            order,
            [
                (EventName::Gameflow, r#"{"phase":"Lobby"}"#),
                (EventName::Status, r#"{"source":"lcu","state":"connected"}"#),
                (EventName::Gameflow, r#"{"phase":"ChampSelect"}"#),
                (EventName::ChampSelect, r#"{"active":true,"seq":7}"#),
                (EventName::LoadingScreen, ""),
                (EventName::Gameflow, r#"{"phase":"GameStart"}"#),
            ]
        );
        let loading: serde_json::Value =
            serde_json::from_str(&seen[4].payload).expect("the replayed loading payload");
        assert_eq!(loading["active"], false);
        assert_eq!(loading["generation"], 0);
        assert_eq!(loading["revision"], 0);
    }

    /// The shell's emit can fail (a closed webview, an unserializable payload).
    /// The replay command used to end with that error; it must still do so, and
    /// stop at the failed event instead of replaying the rest of the state.
    async fn replay_with_a_sink_that_fails_on(
        failing: EventName,
    ) -> (Result<(), String>, Vec<EventName>) {
        let (app, _log) = handle(FakeWindow::default());
        let delivered = Arc::new(Mutex::new(Vec::new()));
        {
            let delivered = Arc::clone(&delivered);
            app.backend()
                .events
                .set_sink(move |event| {
                    delivered.lock().unwrap().push(event.name);
                    if event.name == failing {
                        Err(format!("emit of {} failed", event.name))
                    } else {
                        Ok(())
                    }
                })
                .unwrap();
        }
        {
            let mut runtime = app.backend().state.runtime.lock_recover();
            runtime.lcu_status = Some("connected".into());
            runtime.gameflow = Some(json!({ "phase": "ChampSelect" }));
            runtime.locale = Some(json!({ "locale": "de_DE" }));
            runtime.summoner = Some(json!({ "name": "x" }));
            runtime.champ_select = Some(json!({ "active": true, "seq": 7 }));
        }
        let result = replay_runtime_snapshot(&app);
        settle().await;
        let delivered = delivered.lock().unwrap().clone();
        (result, delivered)
    }

    #[tokio::test]
    async fn a_failed_replay_emit_ends_the_replay_with_that_error_and_stops() {
        let (result, delivered) = replay_with_a_sink_that_fails_on(EventName::Gameflow).await;
        assert_eq!(result, Err("emit of gameflow failed".to_owned()));
        assert_eq!(
            delivered,
            [EventName::Status, EventName::Gameflow],
            "nothing may be replayed after the failed event"
        );
    }

    #[tokio::test]
    async fn a_failed_status_emit_ends_the_replay_before_any_other_event() {
        let (result, delivered) = replay_with_a_sink_that_fails_on(EventName::Status).await;
        assert_eq!(result, Err("emit of status failed".to_owned()));
        assert_eq!(delivered, [EventName::Status]);
    }

    #[tokio::test]
    async fn a_failure_on_the_last_replayed_event_still_ends_with_the_error() {
        let (result, delivered) = replay_with_a_sink_that_fails_on(EventName::ChampSelect).await;
        assert_eq!(result, Err("emit of champ-select failed".to_owned()));
        assert_eq!(
            delivered,
            [
                EventName::Status,
                EventName::Gameflow,
                EventName::Locale,
                EventName::Summoner,
                EventName::ChampSelect
            ],
            "the loading screen replay is skipped after the failure"
        );
    }

    /// The desktop and the headless host run main-thread jobs on the blocking
    /// pool. A show job that decided "visible" while the preview was on must
    /// apply before a hide job queued after the preview went off decides;
    /// otherwise the show lands last and the overlay stays up against the state.
    #[test]
    fn a_job_on_the_blocking_pool_applies_before_the_next_one_decides() {
        // The headless host queues on this runtime's blocking pool, as the desktop host does.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let backend = crate::inproc::InProcBackend::headless(
            dir.path().join("config"),
            dir.path().join("cache"),
            "0.0.0-test",
            runtime.handle().clone(),
        );
        let app = backend.handle();
        let wanted = Arc::new(AtomicBool::new(true));
        let shown = Arc::new(AtomicBool::new(false));
        let steps = Arc::new(Mutex::new(Vec::new()));
        let (decided_tx, decided_rx) = mpsc::channel();
        let (hidden_tx, hidden_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel();

        let (show_wanted, show_shown, show_steps, show_done) = (
            Arc::clone(&wanted),
            Arc::clone(&shown),
            Arc::clone(&steps),
            done_tx.clone(),
        );
        app.run_on_main_thread(move || {
            let visible = show_wanted.load(Ordering::SeqCst);
            show_steps.lock().unwrap().push("show decides");
            decided_tx.send(()).unwrap();
            // Without turns the hide job runs on another pool thread meanwhile
            // and reports here; in turns it cannot start yet and the wait runs out.
            let _ = hidden_rx.recv_timeout(Duration::from_millis(200));
            show_shown.store(visible, Ordering::SeqCst);
            show_steps.lock().unwrap().push("show applies");
            show_done.send(()).unwrap();
        })
        .unwrap();
        decided_rx.recv().unwrap();
        wanted.store(false, Ordering::SeqCst);
        let (hide_wanted, hide_shown, hide_steps) =
            (Arc::clone(&wanted), Arc::clone(&shown), Arc::clone(&steps));
        app.run_on_main_thread(move || {
            let visible = hide_wanted.load(Ordering::SeqCst);
            hide_steps.lock().unwrap().push("hide decides");
            hide_shown.store(visible, Ordering::SeqCst);
            hide_steps.lock().unwrap().push("hide applies");
            let _ = hidden_tx.send(());
            done_tx.send(()).unwrap();
        })
        .unwrap();
        for _ in 0..2 {
            done_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        }

        assert_eq!(
            *steps.lock().unwrap(),
            [
                "show decides",
                "show applies",
                "hide decides",
                "hide applies"
            ]
        );
        assert!(
            !shown.load(Ordering::SeqCst),
            "the overlay follows the state"
        );
    }

    /// A host that runs jobs inline, as a UI thread does with its own posts,
    /// runs a job queued from inside a job right there. That job must not wait
    /// for the turn its own thread already holds.
    #[tokio::test]
    async fn a_job_queued_from_inside_a_job_runs_inline_without_waiting_for_the_turn() {
        let (app, _log) = handle(FakeWindow::default());
        let (done_tx, done_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let steps = Arc::new(Mutex::new(Vec::new()));
            let (outer_app, outer_steps) = (app.clone(), Arc::clone(&steps));
            app.run_on_main_thread(move || {
                outer_steps.lock().unwrap().push("outer starts");
                let inner_steps = Arc::clone(&outer_steps);
                outer_app
                    .run_on_main_thread(move || inner_steps.lock().unwrap().push("inner runs"))
                    .unwrap();
                outer_steps.lock().unwrap().push("outer ends");
            })
            .unwrap();
            let _ = done_tx.send(steps.lock().unwrap().clone());
        });
        let steps = done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the nested job waited for its own thread's turn");
        worker.join().unwrap();
        assert_eq!(steps, ["outer starts", "inner runs", "outer ends"]);
    }

    /// A panicking job poisons the lock of the turn and leaves the thread; the
    /// next job, on any thread, still gets its turn.
    #[tokio::test]
    async fn a_job_after_a_panicking_job_still_gets_its_turn() {
        let (app, _log) = handle(FakeWindow::default());
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            app.run_on_main_thread(|| panic!("a failing window job"))
        }));
        assert!(panicked.is_err());
        assert!(!super::IN_TURN.get(), "the panic left the turn");
        let (ran_tx, ran_rx) = mpsc::channel();
        let other = app.clone();
        std::thread::spawn(move || {
            other
                .run_on_main_thread(move || ran_tx.send(()).unwrap())
                .unwrap()
        })
        .join()
        .unwrap();
        ran_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the turn survived the panic");
    }

    #[tokio::test]
    async fn the_handle_spawns_on_its_own_runtime_from_any_thread() {
        let (app, _log) = handle(FakeWindow::default());
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn({
            let app = app.clone();
            move || {
                app.runtime().spawn(async move {
                    let _ = tx.send(42);
                });
            }
        })
        .join()
        .unwrap();
        assert_eq!(rx.await.unwrap(), 42);
    }
}
