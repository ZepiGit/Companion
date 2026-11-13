//! The seam between the watcher modules and the shell that runs them.
//!
//! The LCU, live client, game watcher and loading-screen modules were written
//! against Tauri's `AppHandle`: it looked up state, emitted events, spawned
//! tasks, ran closures on the UI thread and reached the overlay windows. The
//! backend must not depend on Tauri, so those modules take a [`Handle`]
//! instead. State and events come from [`Backend`], everything that only the
//! shell can do (windows, Win32 probes, the trackers that have not moved yet)
//! is a method of [`Host`], which the shell implements once.
//!
//! The hook list shrinks as the remaining shell modules move into the backend.

use crate::backend::Backend;
use crate::lock_ext::LockExt;
use crate::state::OverlayControl;
use companion_ipc::EventName;
use serde_json::Value;
use std::ops::Deref;
use std::sync::Arc;

/// Screen rectangle in pixels, the shell-independent twin of the Win32 layer's
/// `RectPx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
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

/// Everything the watcher modules need from the process that hosts them.
pub trait Host: Send + Sync + 'static {
    /// Borrowed view over the backend state and the event bus.
    fn backend(&self) -> Backend<'_>;
    fn loadscreen_window(&self) -> &dyn LoadscreenWindow;
    /// Runs `job` on the thread that owns the windows. `Err` when that thread
    /// is gone.
    fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String>;
    /// Calls `handler` with the JSON payload of every `app-storage-changed`
    /// event from now on.
    fn on_app_storage_changed_boxed(&self, handler: Box<dyn Fn(&str) + Send + Sync>);

    /// Re-arms the fullscreen hint for the next match.
    fn reset_fullscreen_hint(&self);
    fn show_overlay(&self);
    fn hide_overlay(&self);
    fn assert_overlay_on_top(&self);
    fn league_game_is_foreground(&self) -> bool;
    /// Reasserts the overlay in the topmost band and checks for fullscreen.
    /// `false` when no game window was found.
    fn reassert_and_check(&self) -> bool;
    /// Game client geometry and `game.cfg` HUD values; `None` while either is
    /// unknown.
    fn minimap_hud(&self) -> Option<Value>;

    fn jungle_poll_ticket(&self) -> u64;
    fn jungle_on_game_end(&self);
    fn jungle_on_live(&self, raw: &Arc<Value>, context: &Value);
    fn relic_generation(&self) -> u64;
    fn reset_relic_tracker(&self, reset: RelicReset);
    fn observe_relics(&self, raw: &Arc<Value>, context: &Value, ticket: u64);
    fn native_overlay_invalidate(&self);
    /// The evidence binding of this live reply, already serialized; `None`
    /// when the bridge did not accept it.
    fn native_overlay_record_live(
        &self,
        requested_control: OverlayControl,
        context: &Value,
        observed: Option<u64>,
        hud: Option<&Value>,
    ) -> Option<Value>;
    fn augment_overlay_on_live(
        &self,
        game_mode: &str,
        champion: &str,
        raw_champion: &str,
        context: &Value,
    );
    fn augment_overlay_on_game_end(&self);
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

    pub fn run_on_main_thread(&self, job: impl FnOnce() + Send + 'static) -> Result<(), String> {
        self.host.run_on_main_thread_boxed(Box::new(job))
    }

    pub fn on_app_storage_changed(&self, handler: impl Fn(&str) + Send + Sync + 'static) {
        self.host.on_app_storage_changed_boxed(Box::new(handler));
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
/// summoner, champ select and the loading screen.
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
    Ok(())
}

/// A shell stand-in for the tests of the modules that take a [`Handle`]. Every
/// hook writes its name into one shared log, so a test reads the call order.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use crate::backend::BackendParts;
    use crate::data_dragon::ChampMap;
    use crate::events::spawn_forwarder;
    use companion_ipc::AppEvent;
    use std::sync::{Mutex, TryLockError};

    pub(crate) type Log = Arc<Mutex<Vec<String>>>;

    #[derive(Default)]
    pub(crate) struct FakeWindow {
        pub(crate) missing: bool,
        pub(crate) position: Option<(i32, i32)>,
        pub(crate) size: Option<(u32, u32)>,
        pub(crate) visible: Option<bool>,
        pub(crate) probe: Option<LoadingTargetProbe>,
        pub(crate) log: Log,
    }

    impl FakeWindow {
        fn note(&self, call: impl Into<String>) {
            self.log.lock().unwrap().push(call.into());
        }
    }

    impl LoadscreenWindow for FakeWindow {
        fn probe_loading_target(&self, _previous: Option<LoadingTarget>) -> LoadingTargetProbe {
            self.note("probe_loading_target");
            self.probe.unwrap_or(LoadingTargetProbe::Unknown)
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
        fn is_visible(&self) -> Option<bool> {
            self.visible
        }
        fn set_position(&self, x: i32, y: i32) {
            self.note(format!("set_position({x},{y})"));
        }
        fn set_size(&self, width: u32, height: u32) {
            self.note(format!("set_size({width},{height})"));
        }
        fn set_ignore_cursor_events(&self, ignore: bool) {
            self.note(format!("set_ignore_cursor_events({ignore})"));
        }
        fn show(&self) -> Result<(), String> {
            self.note("show");
            Ok(())
        }
        fn hide(&self) {
            self.note("hide");
        }
        fn reassert_topmost(&self) {
            self.note("reassert_topmost");
        }
        fn reassert_hardening(&self) {
            self.note("reassert_hardening");
        }
    }

    pub(crate) struct FakeHost {
        parts: BackendParts,
        champions: ChampMap,
        rec_cache: crate::recommendations::RecCache,
        mayhem_tiers: crate::mayhem::MayhemTiers,
        augment_tiers: crate::augment_provider::AugmentTierCache,
        jungle_route: crate::jungle_route::JungleRouteCache,
        pub(crate) window: FakeWindow,
        log: Log,
    }

    impl FakeHost {
        pub(crate) fn new(window: FakeWindow) -> (Self, Log) {
            let log = window.log.clone();
            let host = Self {
                parts: BackendParts::default(),
                champions: ChampMap::default(),
                rec_cache: Default::default(),
                mayhem_tiers: Default::default(),
                augment_tiers: Default::default(),
                jungle_route: Default::default(),
                window,
                log: log.clone(),
            };
            (host, log)
        }

        fn note(&self, call: &str) {
            self.log.lock().unwrap().push(call.into());
        }
    }

    impl Host for FakeHost {
        fn backend(&self) -> Backend<'_> {
            Backend {
                state: &self.parts.state,
                settings: &self.parts.settings,
                storage: &self.parts.storage,
                events: &self.parts.events,
                champions: &self.champions,
                rec_cache: &self.rec_cache,
                mayhem_tiers: &self.mayhem_tiers,
                augment_tiers: &self.augment_tiers,
                jungle_route: &self.jungle_route,
            }
        }
        fn loadscreen_window(&self) -> &dyn LoadscreenWindow {
            &self.window
        }
        fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String> {
            self.note("run_on_main_thread");
            job();
            Ok(())
        }
        fn on_app_storage_changed_boxed(&self, _handler: Box<dyn Fn(&str) + Send + Sync>) {
            self.note("on_app_storage_changed");
        }
        fn reset_fullscreen_hint(&self) {
            self.note("reset_fullscreen_hint");
        }
        fn show_overlay(&self) {
            self.note("show_overlay");
        }
        fn hide_overlay(&self) {
            self.note("hide_overlay");
        }
        fn assert_overlay_on_top(&self) {
            self.note("assert_overlay_on_top");
        }
        fn league_game_is_foreground(&self) -> bool {
            self.note("league_game_is_foreground");
            false
        }
        fn reassert_and_check(&self) -> bool {
            self.note("reassert_and_check");
            false
        }
        fn minimap_hud(&self) -> Option<Value> {
            self.note("minimap_hud");
            None
        }
        fn jungle_poll_ticket(&self) -> u64 {
            0
        }
        fn jungle_on_game_end(&self) {
            self.note("jungle_on_game_end");
        }
        fn jungle_on_live(&self, _raw: &Arc<Value>, _context: &Value) {
            self.note("jungle_on_live");
        }
        fn relic_generation(&self) -> u64 {
            0
        }
        fn reset_relic_tracker(&self, _reset: RelicReset) {
            self.note("reset_relic_tracker");
        }
        fn observe_relics(&self, _raw: &Arc<Value>, _context: &Value, _ticket: u64) {
            self.note("observe_relics");
        }
        fn native_overlay_invalidate(&self) {
            self.note("native_overlay_invalidate");
        }
        fn native_overlay_record_live(
            &self,
            _requested_control: OverlayControl,
            _context: &Value,
            _observed: Option<u64>,
            _hud: Option<&Value>,
        ) -> Option<Value> {
            self.note("native_overlay_record_live");
            None
        }
        fn augment_overlay_on_live(
            &self,
            _game_mode: &str,
            _champion: &str,
            _raw_champion: &str,
            _context: &Value,
        ) {
            self.note("augment_overlay_on_live");
        }
        fn augment_overlay_on_game_end(&self) {
            self.note("augment_overlay_on_game_end");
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
    use crate::game_watcher::emit_status;
    use crate::lock_ext::LockExt;
    use companion_ipc::EventName;
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    use tokio::sync::broadcast::error::TryRecvError;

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
        let order: Vec<_> = seen.iter().map(|d| (d.name, d.payload.as_str())).collect();
        assert_eq!(
            order,
            [
                (EventName::Gameflow, r#"{"phase":"Lobby"}"#),
                (EventName::Status, r#"{"source":"lcu","state":"connected"}"#),
                (EventName::Gameflow, r#"{"phase":"ChampSelect"}"#),
                (EventName::ChampSelect, r#"{"active":true,"seq":7}"#),
                (
                    EventName::LoadingScreen,
                    seen.get(4).map_or("", |d| d.payload.as_str())
                ),
                (EventName::Gameflow, r#"{"phase":"GameStart"}"#),
            ]
        );
    }

    /// The shell's emit can fail (a closed webview, a payload Tauri refuses).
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

    #[tokio::test]
    async fn the_idle_lcu_status_is_published_once_and_other_sources_every_time() {
        let (app, _log) = handle(FakeWindow::default());
        let mut events = app.backend().events.subscribe();
        for _ in 0..3 {
            emit_status(&app, "lcu", "client_offline");
        }
        emit_status(&app, "lcu", "connecting");
        emit_status(&app, "ddragon", "ok");
        emit_status(&app, "ddragon", "ok");
        let mut seen = Vec::new();
        while let Ok(event) = events.try_recv() {
            assert_eq!(event.name, EventName::Status);
            seen.push(event.payload.get().to_string());
        }
        assert_eq!(
            seen,
            [
                r#"{"source":"lcu","state":"client_offline"}"#,
                r#"{"source":"lcu","state":"connecting"}"#,
                r#"{"source":"ddragon","state":"ok"}"#,
                r#"{"source":"ddragon","state":"ok"}"#,
            ]
        );
        assert!(matches!(events.try_recv(), Err(TryRecvError::Empty)));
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
