//! Starts the backend's background tasks in launch order.
//!
//! The order is data ([`plan`]) and [`start`] runs exactly that plan, so what
//! is started and in which order can be checked without launching a watcher
//! (the backend contract tests pin the plan). Off Windows only the
//! platform-neutral tasks are in the plan: the hold-key poller, the augment
//! observer and the native overlay bridge read the keyboard or capture the
//! game window through Win32.
//!
//! The foreground hook and the window hardening are not backend tasks: they
//! live in `companion-win`, which depends on this crate, and the desktop
//! shell starts them after [`start`]. The pipe host and the tray belong to
//! that shell too.

use crate::backend::Backend;
use crate::host::{Handle, RelicReset};
use crate::inproc::InProcBackend;
use crate::lock_ext::LockExt;
use crate::relic_tracker::RelicTimersSnapshot;
use crate::settings;
use crate::{jungle_tracker, mayhem, relic_tracker};
use companion_ipc::EventName;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// One background task of the `setup` hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    /// The bus sink that ends the relic session on a confirmed game end. First,
    /// because it must be in place before anything can publish.
    LifecycleSink,
    /// SQLite init, then the tracker configs that live in it.
    StorageInit,
    /// `settings.json` into the runtime state.
    Settings,
    /// Provider and Mayhem caches from the cache directory.
    Caches,
    /// Warms the Mayhem and Arena augment tiers once.
    MayhemPreload,
    /// Data Dragon loader, live-client poller and LCU client.
    GameWatcher,
    /// Global key state for the overlay hold and the item-target hotkeys.
    HoldKeyPoller,
    /// Augment badges on the selection cards.
    AugmentObserver,
    /// Snapshot channel to the native DX11 renderer.
    NativeOverlayBridge,
}

/// The tasks to launch, in launch order, for this platform.
pub fn plan() -> Vec<Task> {
    let mut plan = vec![
        Task::LifecycleSink,
        Task::StorageInit,
        Task::Settings,
        Task::Caches,
        Task::MayhemPreload,
        Task::GameWatcher,
    ];
    if cfg!(windows) {
        plan.extend([
            Task::HoldKeyPoller,
            Task::AugmentObserver,
            Task::NativeOverlayBridge,
        ]);
    }
    plan
}

/// Launches every task of [`plan`]. Returns once they are started; nothing
/// waits for the storage init (commands that need it wait themselves). Fails
/// when the sink is already set (a second `start`) or `settings.json` cannot be
/// rewritten, as the `setup` hook did.
pub fn start(backend: &InProcBackend) -> Result<(), String> {
    for task in plan() {
        launch(backend, task)?;
    }
    Ok(())
}

/// The native overlay bridge serves only the frozen DirectX renderer under
/// `native-overlay/`, which nothing shipped starts, so it stays off unless
/// explicitly opted in. Only the exact value `1` enables it; unset, empty or
/// padded values leave the pipe server unstarted. The bridge state itself is
/// independent of the server thread, so recording and publishing stay usable
/// (and harmless) while no server listens.
fn native_bridge_enabled(value: Option<&str>) -> bool {
    value == Some("1")
}

fn launch(backend: &InProcBackend, task: Task) -> Result<(), String> {
    let handle = backend.handle();
    match task {
        Task::LifecycleSink => install_lifecycle_sink(handle)?,
        Task::StorageInit => {
            // On the blocking pool: antivirus scanners can block the first
            // file access of the database for seconds.
            let task_handle = handle.clone();
            let config_dir = backend.config_dir().to_owned();
            handle.runtime().spawn_blocking(move || {
                // A failure is already on the bus as a `status` event.
                let _ = init_storage_in(&task_handle, &config_dir);
            });
        }
        Task::Settings => load_settings(handle, backend.config_dir())?,
        Task::Caches => init_caches(handle),
        Task::MayhemPreload => {
            let task_handle = handle.clone();
            handle
                .runtime()
                .spawn(async move { mayhem::preload(&task_handle.backend()).await });
        }
        Task::GameWatcher => {
            // The watcher fills the shared champion map from Data Dragon; the
            // `get_draft_intel` command reads it.
            let champions = handle.backend().champions.clone();
            handle
                .runtime()
                .spawn(crate::game_watcher::run(handle.clone(), champions));
        }
        Task::HoldKeyPoller => {
            // Idle until the UI registers keys through `set_monitored_keys`.
            #[cfg(windows)]
            crate::hold_keys::spawn_poll(handle.clone());
        }
        Task::AugmentObserver => {
            // Records only during an Arena or Mayhem game with augments enabled.
            #[cfg(windows)]
            crate::augment_overlay::spawn_observer(handle.clone());
        }
        Task::NativeOverlayBridge => {
            // Opt-in only (see `native_bridge_enabled`): the frozen native
            // renderer is not shipped, so no pipe server runs unless
            // `COMPANION_NATIVE_BRIDGE=1` asks for it. Only the server thread
            // is skipped; the bridge state keeps working either way.
            if native_bridge_enabled(std::env::var("COMPANION_NATIVE_BRIDGE").ok().as_deref()) {
                #[cfg(windows)]
                tracing::info!("Native-Overlay-Bridge per COMPANION_NATIVE_BRIDGE gestartet");
                #[cfg(windows)]
                crate::native_overlay_bridge::start(handle.clone());
            }
        }
    }
    Ok(())
}

/// Installs the sink of the direct publish path (`EventBus::publish_sync`).
/// It runs inside the publishing call, on the publishing thread, like the
/// shell's sink does:
///
/// - The event stream needs no part in it: the bus puts every event on the
///   lossless queues of the subscribers before it calls the sink, so the stream
///   sees the events in publish order, and what an event causes (the
///   `relic-timers` snapshot of a reset) comes after it.
/// - A confirmed terminal `gameflow` phase ends the relic session right there.
///   The LCU client replaces the runtime phase before it publishes and a
///   disconnect clears it, so a listener that ran later (a forwarder task)
///   would compare against a newer phase and miss the end of the game.
///
/// A publish from inside this sink is delivered inline (the bus's reentrancy
/// rule), so the reset's own snapshot does not wait for itself. The sink runs
/// with the bus's serialization gate held: it takes the runtime and relic
/// locks, so no publisher may hold either while it publishes.
fn install_lifecycle_sink(handle: &Handle) -> Result<(), String> {
    let weak = handle.downgrade();
    handle.backend().events.set_sink(move |event| {
        let Some(handle) = weak.upgrade() else {
            return Ok(());
        };
        if event.name == EventName::Gameflow {
            on_gameflow(&handle, event.payload.get());
        }
        Ok(())
    })
}

/// Opens `state.sqlite3` in the config directory and loads the tracker configs
/// stored in it. A task of [`start`], callable on its own for a caller that
/// needs the storage without the watchers. Test-only: production goes through
/// [`start`].
#[cfg(any(test, feature = "test-support"))]
pub fn init_storage(backend: &InProcBackend) -> Result<(), String> {
    init_storage_in(backend.handle(), backend.config_dir())
}

fn init_storage_in(handle: &Handle, config_dir: &Path) -> Result<(), String> {
    let backend = handle.backend();
    if let Err(error) = backend
        .storage
        .initialize(&config_dir.join("state.sqlite3"))
    {
        let _ = backend.events.publish_sync(
            EventName::Status,
            json!({ "source": "storage", "state": format!("init_failed: {error}") }),
        );
        return Err(error);
    }
    load_trackers(handle);
    Ok(())
}

/// Loads the jungle and relic configs after the SQLite initialization and
/// publishes the relic snapshot that was actually loaded. The worker starts on a
/// valid live path, never here.
fn load_trackers(handle: &Handle) {
    if let Some(relic) = load_tracker_configs(
        || jungle_tracker::load_config(handle),
        || relic_tracker::load_config(handle),
    ) {
        relic_tracker::publish_relic_snapshot(handle, &relic);
    }
}

/// Loads the jungle and relic configs after SQLite initialization. Each load is
/// independent, so a jungle failure does not skip the relic load. Returns only a
/// relic snapshot that was actually loaded, for publishing.
fn load_tracker_configs(
    jungle: impl FnOnce() -> Result<(), String>,
    relic: impl FnOnce() -> Result<RelicTimersSnapshot, String>,
) -> Option<RelicTimersSnapshot> {
    if let Err(error) = jungle() {
        tracing::warn!("Jungle Tracker Einstellungen: {error}");
    }
    relic()
        .map_err(|error| tracing::warn!("Relikt-Tracker Einstellungen: {error}"))
        .ok()
}

/// Loads `settings.json` into the runtime state.
fn load_settings(handle: &Handle, config_dir: &Path) -> Result<(), String> {
    let backend = handle.backend();
    let mut loaded = settings::load(config_dir);
    if loaded.loadscreen_live_only && !loaded.loadscreen_live {
        loaded.loadscreen_live_only = false;
        settings::save(config_dir, loaded)?;
    }
    *backend.settings.0.lock_recover() = loaded;
    backend.state.overlay_control.lock_recover().enabled = loaded.overlays_enabled;
    backend
        .state
        .loadscreen_on
        .store(loaded.loadscreen, Ordering::Relaxed);
    backend
        .state
        .loadscreen_live
        .store(loaded.loadscreen_live, Ordering::Relaxed);
    backend
        .state
        .loadscreen_live_only
        .store(loaded.loadscreen_live_only, Ordering::Relaxed);
    Ok(())
}

/// Loads the recommendation cache and the Mayhem augment tiers from disk.
fn init_caches(handle: &Handle) {
    if let Ok(dir) = handle.app_cache_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let backend = handle.backend();
        backend
            .rec_cache
            .init_persistence(dir.join("rec_cache.json"));
        backend.mayhem_tiers.init(dir.join("mayhem_tiers.json"));
    }
}

/// Longest [`flush_caches`] waits before the caller quits anyway. A disk write
/// takes milliseconds; the bound only keeps the process from lingering
/// invisibly on a stuck disk.
const FLUSH_BOUND: Duration = Duration::from_secs(3);

/// Gets the recommendation cache and the Mayhem tiers onto the disk before the
/// process exits. Their writes run on the blocking pool, which the process does
/// not wait for, so both exit paths (tray Quit, closing the main window) await
/// this first. Returns `false` if [`FLUSH_BOUND`] ran out.
pub async fn flush_caches(backend: &Backend<'_>) -> bool {
    flush_caches_within(backend, FLUSH_BOUND).await
}

async fn flush_caches_within(backend: &Backend<'_>, bound: Duration) -> bool {
    let flushed = tokio::time::timeout(
        bound,
        futures_util::future::join(backend.rec_cache.flush(), backend.mayhem_tiers.flush()),
    )
    .await;
    if flushed.is_err() {
        tracing::warn!("cache flush did not finish within {bound:?}");
    }
    flushed.is_ok()
}

/// Takes the overlay and loading-screen windows off the screen, wherever they
/// are drawn (the shell's webview windows or the overlay process's windows).
pub fn hide_overlays_for_exit(handle: &Handle) {
    handle.overlay_windows().hide();
    handle.loadscreen_window().hide();
}

/// A confirmed game end closes the relic session. The payload is checked
/// against the current runtime state, the lock is held only for that, and the
/// reset happens afterwards. A late terminal event after a new gameflow started
/// must not clear the new session.
fn on_gameflow(handle: &Handle, payload: &str) {
    let Ok(payload) = serde_json::from_str::<Value>(payload) else {
        return;
    };
    let confirmed = {
        let runtime = handle.backend().state.runtime.lock_recover();
        confirmed_terminal_gameflow(&payload, runtime.gameflow.as_ref())
    };
    if confirmed {
        relic_tracker::reset_relic_tracker(handle, RelicReset::GameEnd);
    }
}

/// Only a terminal gameflow event that still matches the current
/// `AppState.runtime.gameflow` ends the relic session. The LCU source stores the
/// state before it emits. A delayed or replayed old terminal event, arriving after
/// a new gameflow became active, must not clear the new session.
fn confirmed_terminal_gameflow(payload: &Value, current: Option<&Value>) -> bool {
    let phase = payload["phase"].as_str();
    matches!(
        phase,
        Some("PreEndOfGame" | "EndOfGame" | "TerminatedInError")
    ) && current.and_then(|current| current["phase"].as_str()) == phase
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w2_terminal_gameflow_requires_current_phase() {
        for phase in ["PreEndOfGame", "EndOfGame", "TerminatedInError"] {
            let payload = json!({ "phase": phase });
            assert!(confirmed_terminal_gameflow(&payload, Some(&payload)));
            // A late terminal event after a new active gameflow.
            assert!(!confirmed_terminal_gameflow(
                &payload,
                Some(&json!({ "phase": "ChampSelect" }))
            ));
            assert!(!confirmed_terminal_gameflow(&payload, None));
        }
        for phase in ["InProgress", "Lobby", "ChampSelect", "WaitingForStats", ""] {
            let payload = json!({ "phase": phase });
            assert!(!confirmed_terminal_gameflow(&payload, Some(&payload)));
        }
        let malformed = json!({ "phase": 3 });
        assert!(!confirmed_terminal_gameflow(&malformed, Some(&malformed)));
    }

    /// A writer that never finishes must not keep the process alive: past the
    /// bound `flush_caches_within` gives up and says so.
    #[tokio::test]
    async fn a_stuck_writer_makes_the_flush_give_up_within_its_bound() {
        let dir = tempfile::tempdir().unwrap();
        let backend = InProcBackend::headless(
            dir.path().join("config"),
            dir.path().join("cache"),
            "0.0.0-test",
            tokio::runtime::Handle::current(),
        );
        init_caches(backend.handle());
        let file = dir.path().join("cache").join("rec_cache.json");

        // The queued write cannot snapshot for 1.5 s: far longer than the bound.
        let stuck = backend
            .handle()
            .backend()
            .rec_cache
            .queue_write_behind_a_busy_map("k", json!(1), Duration::from_millis(1500));
        let bound = Duration::from_millis(200);
        let started = std::time::Instant::now();
        let finished = flush_caches_within(&backend.handle().backend(), bound).await;
        let waited = started.elapsed();

        assert!(!finished, "a stuck write cannot count as flushed");
        assert!(waited >= bound, "gave up early: {waited:?}");
        assert!(
            waited < Duration::from_millis(1200),
            "ignored the bound: {waited:?}"
        );
        assert!(!file.exists());

        // The write completes once the writer is free; nothing is left behind.
        stuck.join().unwrap();
        assert!(flush_caches_within(&backend.handle().backend(), Duration::from_secs(5)).await);
        assert!(std::fs::read_to_string(&file).unwrap().contains("\"k\""));
    }

    #[test]
    fn native_bridge_starts_only_on_exactly_one() {
        assert!(!native_bridge_enabled(None));
        assert!(!native_bridge_enabled(Some("")));
        assert!(!native_bridge_enabled(Some("0")));
        assert!(native_bridge_enabled(Some("1")));
        assert!(!native_bridge_enabled(Some("true")));
        assert!(!native_bridge_enabled(Some(" 1 ")));
    }

    #[test]
    fn w2_tracker_configs_load_independently() {
        let relic_loaded = std::cell::Cell::new(false);
        let loaded = load_tracker_configs(
            || Err("jungle kaputt".into()),
            || {
                relic_loaded.set(true);
                Ok(RelicTimersSnapshot::default())
            },
        );
        assert!(
            relic_loaded.get(),
            "Junglefehler überspringt Relicload nicht"
        );
        assert!(loaded.is_some());

        let jungle_loaded = std::cell::Cell::new(false);
        let loaded = load_tracker_configs(
            || {
                jungle_loaded.set(true);
                Ok(())
            },
            || Err("sqlite kaputt".into()),
        );
        assert!(jungle_loaded.get());
        assert!(
            loaded.is_none(),
            "kein erfundener Relic-Snapshot bei Ladefehler"
        );
    }
}
