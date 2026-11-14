//! Starts the backend's background tasks without Tauri, in the order the
//! shell's `setup` hook starts them.
//!
//! The order is data ([`plan`]) and [`start`] runs exactly that plan, so what
//! is started and in which order can be checked without launching a watcher.
//! Off Windows only the platform-neutral tasks are in the plan: the hold-key
//! poller, the augment observer and the native overlay bridge read the keyboard
//! or capture the game window through Win32.
//!
//! Two things of the `setup` hook are not here. The foreground hook and the
//! window hardening come last in the hook and live in `companion-win`, which
//! depends on this crate; the shell that owns the windows starts them after
//! [`start`]. The pipe host and the tray are shell parts.

use crate::host::{Handle, RelicReset};
use crate::inproc::InProcBackend;
use crate::lock_ext::LockExt;
use crate::settings;
use crate::{jungle_tracker, mayhem, relic_tracker};
use companion_ipc::EventName;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::Ordering;

/// One background task of the `setup` hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    /// SQLite init, then the tracker configs that live in it.
    StorageInit,
    /// Ends the relic session on a confirmed game end.
    GameflowListener,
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
        Task::StorageInit,
        Task::GameflowListener,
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
/// only when `settings.json` cannot be rewritten, as the `setup` hook did.
pub fn start(backend: &InProcBackend) -> Result<(), String> {
    for task in plan() {
        launch(backend, task)?;
    }
    Ok(())
}

fn launch(backend: &InProcBackend, task: Task) -> Result<(), String> {
    let handle = backend.handle();
    match task {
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
        Task::GameflowListener => {
            // `spawn_forwarder` spawns from the calling context, and its
            // subscription exists before the task does, so no `gameflow` event
            // published right after this call is missed.
            let _runtime = handle.runtime().enter();
            let listener = handle.clone();
            crate::events::spawn_forwarder(handle.backend().events, move |event| {
                if event.name == EventName::Gameflow {
                    on_gameflow(&listener, event.payload.get());
                }
            });
        }
        Task::Settings => load_settings(handle, backend.config_dir())?,
        Task::Caches => {
            if let Ok(dir) = handle.app_cache_dir() {
                let _ = std::fs::create_dir_all(&dir);
                let backend = handle.backend();
                backend
                    .rec_cache
                    .init_persistence(dir.join("rec_cache.json"));
                backend.mayhem_tiers.init(dir.join("mayhem_tiers.json"));
            }
        }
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
            #[cfg(windows)]
            crate::native_overlay_bridge::start(handle.clone());
        }
    }
    Ok(())
}

/// Opens `state.sqlite3` in the config directory and loads the tracker configs
/// stored in it. This is the first task of [`start`], callable on its own for
/// a caller that needs the storage without the watchers.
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
    // Each load is independent, so a jungle failure does not skip the relic
    // load. Only a relic snapshot that was actually loaded is published; the
    // worker starts on a valid live path, never here.
    if let Err(error) = jungle_tracker::load_config(handle) {
        tracing::warn!("Jungle Tracker Einstellungen: {error}");
    }
    match relic_tracker::load_config(handle) {
        Ok(relic) => relic_tracker::publish_relic_snapshot(handle, &relic),
        Err(error) => tracing::warn!("Relikt-Tracker Einstellungen: {error}"),
    }
    Ok(())
}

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

/// A confirmed game end closes the relic session. The payload is checked
/// against the current runtime state, the lock is held only for that, and the
/// reset happens afterwards.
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
/// state before it publishes. A delayed or replayed old terminal event, arriving
/// after a new gameflow became active, must not clear the new session.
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
    fn a_terminal_gameflow_ends_the_session_only_while_it_is_current() {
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
}
