//! The overlay, loading-screen, game-config and relic-opt-in commands. The
//! in-process backend runs them from here (see `inproc`); the caller only
//! passes its own pieces in.
//!
//! What differs per command is where the config directory is and how an
//! event leaves. The directory is a parameter, as in `settings`, resolved
//! only when a command saves. Events go through [`Emit`], which the caller
//! supplies: the in-process backend publishes them on its bus. The payload
//! reaches `emit` already serialized, so the bytes on the wire never depend
//! on the caller.

use crate::game_config;
use crate::game_watcher;
use crate::host::Handle;
use crate::jungle_tracker;
use crate::loadscreen_manager;
use crate::lock_ext::LockExt;
use crate::overlay_window;
use crate::relic_tracker::{self, RelicTimersSnapshot, RelicTracker};
use crate::settings::{self, OverlayPos};
use crate::state::{AppState, OverlayControl};
use companion_ipc::EventName;
use serde::Serialize;
use serde_json::json;
use serde_json::value::RawValue;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// Sends one event to the windows. Nobody waits for it, so a delivery error is
/// the caller's to drop.
pub(crate) type Emit<'a> = &'a dyn Fn(EventName, &RawValue);

fn send(emit: Emit<'_>, name: EventName, payload: impl Serialize) {
    if let Ok(payload) = serde_json::value::to_raw_value(&payload) {
        emit(name, &payload);
    }
}

/// Drag mode. Shows the overlay and makes it interactive (captures clicks
/// instead of passing them through). Restores click-through when it ends. Panel
/// positions live in the frontend, which persists them. The backend stores no
/// overlay window position. The window is a full-screen canvas. This command
/// only toggles visibility, click-through, and the move-mode event.
pub(crate) fn set_overlay_move_mode(app: &Handle, emit: Emit<'_>, enable: bool) {
    let state = app.backend().state;
    let enable = state.set_overlay_move(enable);
    if enable {
        overlay_window::show_overlay(app);
        overlay_window::set_overlay_interactive(app);
        send(emit, EventName::MoveMode, json!({ "on": true }));
    } else {
        overlay_window::set_overlay_interactive(app);
        send(emit, EventName::MoveMode, json!({ "on": false }));
        if !state.overlay_preview.load(Ordering::Acquire)
            && !(game_watcher::in_game(state) && app.league_game_is_foreground())
        {
            overlay_window::hide_overlay(app);
        }
    }
}

/// Shows or hides the overlay for positioning when no game is running.
pub(crate) fn preview_overlay(app: &Handle, show: bool) {
    let state = app.backend().state;
    let show = state.set_overlay_preview(show);
    if show {
        overlay_window::show_overlay(app);
    } else if !state.overlay_move_mode.load(Ordering::Acquire)
        && !(game_watcher::in_game(state) && app.league_game_is_foreground())
    {
        overlay_window::hide_overlay(app);
    }
}

/// Persists the master switch first. The relic tracker is invalidated only after
/// the save succeeds, and still inside the serialized change. A save error leaves
/// the runtime and tracker unchanged. The master switch never rewrites the relic
/// opt-in. The returned snapshot is published after the settings lock is released.
fn persist_overlay_control(
    app_state: &AppState,
    relic: &RelicTracker,
    persisted: &mut OverlayPos,
    enabled: bool,
    save: impl FnOnce(OverlayPos) -> Result<(), String>,
) -> Result<(OverlayControl, Option<RelicTimersSnapshot>), String> {
    let mut desired = *persisted;
    desired.overlays_enabled = enabled;
    save(desired)?;
    *persisted = desired;
    let control = app_state.set_overlay_control(enabled);
    let relic = (!enabled).then(|| relic_tracker::invalidate(relic, "master_disabled"));
    Ok((control, relic))
}

/// Save first, then update the single runtime source. A write error leaves the
/// window, revision, and switch unchanged.
pub(crate) fn set_overlay_control(
    app: &Handle,
    emit: Emit<'_>,
    config_dir: impl FnOnce() -> Result<PathBuf, String>,
    enabled: bool,
) -> Result<OverlayControl, String> {
    let backend = app.backend();
    let mut guard = backend.settings.0.lock_recover();
    let (snapshot, relic) = persist_overlay_control(
        backend.state,
        backend.relic_tracker,
        &mut guard,
        enabled,
        |desired| settings::save(&config_dir()?, desired),
    )?;
    // Invalidate while the change is still serialized. A quick off/on must not
    // end the previous session only after the new one has started.
    let selection = if enabled {
        None
    } else {
        stop_augment_overlay(app)
    };
    let jungle = (!enabled).then(|| jungle_tracker::stop(app));
    if !enabled {
        app.native_overlay_invalidate();
    }
    drop(guard);
    if let Some(jungle) = jungle {
        send(emit, EventName::JungleTracker, jungle);
    }
    if let Some(relic) = relic {
        relic_tracker::publish_relic_snapshot(app, &relic);
    }
    send(emit, EventName::OverlayControl, snapshot);
    if let Some(selection) = selection {
        send(emit, EventName::AugmentSelection, selection);
    }
    if !enabled {
        send(emit, EventName::MoveMode, json!({ "on": false }));
        overlay_window::set_overlay_interactive(app);
        overlay_window::hide_overlay(app);
    } else if backend.state.in_game.load(Ordering::Acquire) {
        overlay_window::show_overlay(app);
    }
    sync_loading_settings(app);
    Ok(snapshot)
}

/// The augment badges capture the game window, so their session exists on
/// Windows only.
#[cfg(windows)]
fn stop_augment_overlay(app: &Handle) -> Option<serde_json::Value> {
    app.backend().augment_overlay.stop()
}

#[cfg(not(windows))]
fn stop_augment_overlay(_app: &Handle) -> Option<serde_json::Value> {
    None
}

/// The one lock → clone → mutate → save → runtime-store → sync path behind
/// the three loading-screen switches. `mutate` runs under the settings lock
/// and may reject before anything is saved; `apply` stores the runtime
/// atomics from the persisted copy, still under the lock, so a parallel
/// settings command cannot write back an older runtime value afterwards.
fn persist_loadscreen_setting(
    app: &Handle,
    config_dir: impl FnOnce() -> Result<PathBuf, String>,
    mutate: impl FnOnce(&mut OverlayPos, &AppState) -> Result<(), String>,
    apply: impl FnOnce(&AppState, &OverlayPos),
) -> Result<(), String> {
    let backend = app.backend();
    let mut guard = backend.settings.0.lock_recover();
    let mut desired = *guard;
    mutate(&mut desired, backend.state)?;
    settings::save(&config_dir()?, desired)?;
    *guard = desired;
    apply(backend.state, &desired);
    drop(guard);
    sync_loading_settings(app);
    Ok(())
}

/// Turns the loading-screen overlay on or off (persisted).
///
/// The runtime value lives in `AppState`. The `settings.json` file is only its
/// persisted form. Both are updated in one place here. Previously a retired static
/// sat next to `settings.loadscreen`, and the two were kept in sync by hand.
pub(crate) fn set_loadscreen_enabled(
    app: &Handle,
    config_dir: impl FnOnce() -> Result<PathBuf, String>,
    enable: bool,
) -> Result<(), String> {
    persist_loadscreen_setting(
        app,
        config_dir,
        |desired, _| {
            desired.loadscreen = enable;
            Ok(())
        },
        |state, _| state.loadscreen_on.store(enable, Ordering::Release),
    )
}

/// Reads the current loading-screen switch for the UI from runtime state, not from
/// the persisted form.
pub(crate) fn loadscreen_enabled(state: &AppState) -> bool {
    state.loadscreen_on.load(Ordering::Acquire)
}

pub(crate) fn loadscreen_live_enabled(state: &AppState) -> bool {
    state.loadscreen_live.load(Ordering::Acquire)
}

pub(crate) fn set_loadscreen_live_enabled(
    app: &Handle,
    config_dir: impl FnOnce() -> Result<PathBuf, String>,
    enable: bool,
) -> Result<(), String> {
    persist_loadscreen_setting(
        app,
        config_dir,
        |desired, _| {
            desired.loadscreen_live = enable;
            if !enable {
                desired.loadscreen_live_only = false;
            }
            Ok(())
        },
        |state, desired| {
            state
                .loadscreen_live_only
                .store(desired.loadscreen_live_only, Ordering::Release);
            state.loadscreen_live.store(enable, Ordering::Release);
        },
    )
}

pub(crate) fn loadscreen_live_only_enabled(state: &AppState) -> bool {
    state.loadscreen_live.load(Ordering::Acquire)
        && state.loadscreen_live_only.load(Ordering::Acquire)
}

pub(crate) fn set_loadscreen_live_only_enabled(
    app: &Handle,
    config_dir: impl FnOnce() -> Result<PathBuf, String>,
    enable: bool,
) -> Result<(), String> {
    persist_loadscreen_setting(
        app,
        config_dir,
        |desired, state| {
            if enable && !state.loadscreen_live.load(Ordering::Acquire) {
                return Err(
                    "Die Ladebildschirm-Ansicht im Live-Tab muss zuerst aktiviert werden.".into(),
                );
            }
            desired.loadscreen_live_only = enable;
            Ok(())
        },
        |state, _| state.loadscreen_live_only.store(enable, Ordering::Release),
    )
}

fn sync_loading_settings(app: &Handle) {
    let state = app.backend().state;
    if !loadscreen_manager::enabled(state) {
        loadscreen_manager::finish_loading(app);
    } else {
        let phase = state.gameflow_phase.lock_recover().clone();
        let lcu = state.current_lcu.lock_recover().clone();
        if matches!(phase.as_str(), "GameStart" | "InProgress") {
            if let Some(lcu) = lcu {
                loadscreen_manager::start_loading(app, &lcu);
            }
        }
    }
    loadscreen_manager::sync_window(app);
    loadscreen_manager::replay_loading_screen(app);
}

/// Checks whether LoL's game.cfg can be found.
pub(crate) fn check_game_config() -> Result<bool, String> {
    Ok(game_config::find_lol_config_path().is_ok())
}

/// Reads the current WindowMode setting (0=Fullscreen, 1=Windowed, 2=Borderless).
pub(crate) fn get_game_window_mode() -> Result<u8, String> {
    let path = game_config::find_lol_config_path().map_err(|e| e.to_string())?;
    let config = game_config::parse_game_config(&path).map_err(|e| e.to_string())?;
    Ok(config.window_mode)
}

/// Sets LoL to borderless windowed mode (WindowMode=2). Returns Ok(true) if the
/// file changed, or Ok(false) if it was already borderless.
pub async fn set_borderless_windowed() -> Result<bool, String> {
    game_config::set_borderless_windowed()
        .await
        .map_err(|e| e.to_string())
}

/// Restores the original game.cfg from the backup.
pub(crate) fn restore_game_config() -> Result<(), String> {
    game_config::restore_original_config().map_err(|e| e.to_string())
}

/// Persists the opt-in and publishes only a successful snapshot. A storage error
/// leaves the runtime and the UI opt-in unchanged.
pub(crate) fn set_relic_tracker_enabled(
    app: &Handle,
    enabled: bool,
) -> Result<RelicTimersSnapshot, String> {
    let snapshot = relic_tracker::set_enabled(app, enabled)?;
    relic_tracker::publish_relic_snapshot(app, &snapshot);
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::{handle, FakeWindow};
    use std::sync::Mutex;

    type Sent = Mutex<Vec<(EventName, String)>>;

    fn recorder(sent: &Sent) -> impl Fn(EventName, &RawValue) + '_ {
        move |name, payload| sent.lock().unwrap().push((name, payload.get().to_owned()))
    }

    #[test]
    fn failed_master_persistence_keeps_runtime_revision_and_preview_unchanged() {
        let state = AppState::default();
        let relic = RelicTracker::default();
        let mut persisted = OverlayPos::default();
        state.set_overlay_move(true);
        state.set_overlay_preview(true);
        let original = state.overlay_snapshot();
        let result = persist_overlay_control(&state, &relic, &mut persisted, false, |_| {
            Err("disk full".into())
        });
        assert_eq!(result, Err("disk full".into()));
        assert_eq!(state.overlay_snapshot(), original);
        assert!(persisted.overlays_enabled);
        assert!(state.overlay_interactive());
        assert!(state.overlay_visible(false));
        assert_eq!(
            persist_overlay_control(&state, &relic, &mut persisted, false, |_| Ok(()))
                .unwrap()
                .0
                .revision,
            1
        );
        assert!(!persisted.overlays_enabled);
        assert!(!state.overlay_visible(true));
    }

    #[test]
    fn w2_master_off_invalidates_relic_only_after_successful_persistence() {
        use crate::relic_tracker::{generation, get_snapshot};
        let state = AppState::default();
        let relic = RelicTracker::default();
        let mut persisted = OverlayPos::default();
        let result = persist_overlay_control(&state, &relic, &mut persisted, false, |_| {
            Err("disk full".into())
        });
        assert!(result.is_err());
        assert_eq!(generation(&relic), 0);
        assert_eq!(get_snapshot(&relic).revision, 0);

        let (_, snapshot) =
            persist_overlay_control(&state, &relic, &mut persisted, false, |_| Ok(())).unwrap();
        let snapshot = snapshot.expect("Masteraus liefert einen Relic-Snapshot");
        assert_eq!(snapshot.revision, 1);
        assert!(snapshot.session_key.is_none());
        assert_eq!(generation(&relic), 1);

        // The master switch does not invalidate and does not rewrite the relic opt-in.
        let (_, snapshot) =
            persist_overlay_control(&state, &relic, &mut persisted, true, |_| Ok(())).unwrap();
        assert!(snapshot.is_none());
        assert_eq!(generation(&relic), 1);
        assert_eq!(get_snapshot(&relic).revision, 1);
    }

    #[tokio::test]
    async fn master_off_persists_then_announces_in_the_pinned_order() {
        let dir = tempfile::tempdir().unwrap();
        let (app, _) = handle(FakeWindow::default());
        let sent = Sent::default();
        let emit = recorder(&sent);

        let control =
            set_overlay_control(&app, &emit, || Ok(dir.path().to_owned()), false).unwrap();

        assert_eq!(
            control,
            OverlayControl {
                enabled: false,
                revision: 1
            }
        );
        assert!(!settings::load(dir.path()).overlays_enabled);
        let sent = sent.lock().unwrap();
        let names: Vec<_> = sent.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                EventName::JungleTracker,
                EventName::OverlayControl,
                EventName::MoveMode
            ]
        );
        assert_eq!(sent[1].1, r#"{"enabled":false,"revision":1}"#);
        assert_eq!(sent[2].1, r#"{"on":false}"#);
    }

    #[tokio::test]
    async fn a_failed_save_changes_nothing_and_announces_nothing() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the directory should be: the save fails.
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, b"").unwrap();
        let (app, _) = handle(FakeWindow::default());
        let sent = Sent::default();

        let result = set_overlay_control(&app, &recorder(&sent), || Ok(blocked.clone()), false);

        assert!(result.is_err());
        assert!(app.backend().state.overlays_enabled());
        assert!(sent.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn move_mode_announces_and_shows_the_overlay() {
        let (app, _) = handle(FakeWindow::default());
        let sent = Sent::default();

        set_overlay_move_mode(&app, &recorder(&sent), true);

        assert_eq!(
            *sent.lock().unwrap(),
            [(EventName::MoveMode, r#"{"on":true}"#.to_owned())]
        );
        assert!(app.backend().state.overlay_interactive());
    }

    #[tokio::test]
    async fn the_live_only_view_needs_the_live_view_and_leaving_the_live_view_clears_it() {
        let dir = tempfile::tempdir().unwrap();
        let (app, _) = handle(FakeWindow::default());
        let state = app.backend().state;

        assert_eq!(
            set_loadscreen_live_only_enabled(&app, || Ok(dir.path().to_owned()), true),
            Err("Die Ladebildschirm-Ansicht im Live-Tab muss zuerst aktiviert werden.".to_owned())
        );
        assert!(!settings::load(dir.path()).loadscreen_live_only);

        set_loadscreen_live_enabled(&app, || Ok(dir.path().to_owned()), true).unwrap();
        set_loadscreen_live_only_enabled(&app, || Ok(dir.path().to_owned()), true).unwrap();
        assert!(loadscreen_live_only_enabled(state));
        assert!(settings::load(dir.path()).loadscreen_live_only);

        set_loadscreen_live_enabled(&app, || Ok(dir.path().to_owned()), false).unwrap();
        assert!(!loadscreen_live_enabled(state));
        assert!(!loadscreen_live_only_enabled(state));
        let saved = settings::load(dir.path());
        assert!(!saved.loadscreen_live && !saved.loadscreen_live_only);
    }

    #[tokio::test]
    async fn the_loadscreen_switch_is_persisted_and_read_from_runtime_state() {
        let dir = tempfile::tempdir().unwrap();
        let (app, _) = handle(FakeWindow::default());

        set_loadscreen_enabled(&app, || Ok(dir.path().to_owned()), false).unwrap();

        assert!(!loadscreen_enabled(app.backend().state));
        assert!(!settings::load(dir.path()).loadscreen);
    }
}
