// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod augment_catalog;
mod augment_overlay;
mod augment_picks;
mod augment_provider;
mod data_dragon;
mod draft_intel;
mod event_tap;
mod game_config;
mod game_context;
mod game_watcher;
mod hold_keys;
mod jungle_route;
mod jungle_tracker;
mod lcu_client;
mod live_client;
mod loadscreen_manager;
mod local_http;
mod lock_ext;
mod lolalytics_direct;
mod match_history;
mod mayhem;
mod mobalytics_direct;
mod native_overlay_bridge;
mod overlay_host;
mod overlay_window;
mod pick_advisor;
mod profile_parser;
mod recommendations;
mod relic_tracker;
mod riot_api;
mod season_archive;
mod settings;
mod state;
mod static_data_cmd;
mod storage;
mod updates;
mod win_overlay;

use lock_ext::LockExt;
use std::sync::Mutex;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Listener, Manager, State, WindowEvent,
};

/// Single sink for relic snapshots (commands, live hook, worker). Callers pass a
/// cloned snapshot. No lock is held here.
pub(crate) fn publish_relic_snapshot(
    app: &AppHandle,
    snapshot: &relic_tracker::RelicTimersSnapshot,
) {
    let _ = app.emit(relic_tracker::EVENT, snapshot);
}

/// Lifecycle resets the relic tracker receives from its integrations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RelicReset {
    /// The game ended (terminal gameflow phase). Moves the tracker to waiting/off.
    GameEnd,
    /// Live evidence is current but invalid. Moves the tracker to unavailable with this reason.
    Invalidate(&'static str),
}

/// A reset with no bound session has nothing to clear, so it is skipped. Idle
/// polls (no game, clock at 0 on the loading screen) return the same invalid
/// evidence every second. Without this check, each poll would bump the revision
/// and generation and emit an identical `relic-timers` event. A tracker already at
/// `waiting|off` without a session (for example after a confirmed game end) must
/// not be turned into `unavailable` by later transport errors.
fn relic_reset_settled(snapshot: &relic_tracker::RelicTimersSnapshot, reset: RelicReset) -> bool {
    use relic_tracker::RelicStatus;
    snapshot.session_key.is_none()
        && (matches!(snapshot.status, RelicStatus::Off | RelicStatus::Waiting)
            || matches!(reset, RelicReset::Invalidate(reason)
                if snapshot.status == RelicStatus::Unavailable
                    && snapshot.reason.as_deref() == Some(reason)))
}

/// Runs a lifecycle reset. The snapshot is published only after the tracker lock
/// is released (`on_game_end` and `invalidate` return a clone).
pub(crate) fn reset_relic_tracker(app: &AppHandle, reset: RelicReset) {
    let tracker = app.state::<relic_tracker::RelicTracker>();
    if relic_reset_settled(&relic_tracker::get_snapshot(&tracker), reset) {
        return;
    }
    let snapshot = match reset {
        RelicReset::GameEnd => relic_tracker::on_game_end(&tracker),
        RelicReset::Invalidate(reason) => relic_tracker::invalidate(&tracker, reason),
    };
    publish_relic_snapshot(app, &snapshot);
}

/// Only a terminal gameflow event that still matches the current
/// `AppState.runtime.gameflow` ends the relic session. The LCU source stores the
/// state before it emits. A delayed or replayed old terminal event, arriving after
/// a new gameflow became active, must not clear the new session.
fn confirmed_terminal_gameflow(
    payload: &serde_json::Value,
    current: Option<&serde_json::Value>,
) -> bool {
    let phase = payload["phase"].as_str();
    matches!(
        phase,
        Some("PreEndOfGame" | "EndOfGame" | "TerminatedInError")
    ) && current.and_then(|current| current["phase"].as_str()) == phase
}

/// Loads the jungle and relic configs after SQLite initialization. Each load is
/// independent, so a jungle failure does not skip the relic load. Returns only a
/// relic snapshot that was actually loaded, for publishing.
fn load_tracker_configs(
    jungle: impl FnOnce() -> Result<(), String>,
    relic: impl FnOnce() -> Result<relic_tracker::RelicTimersSnapshot, String>,
) -> Option<relic_tracker::RelicTimersSnapshot> {
    if let Err(error) = jungle() {
        tracing::warn!("Jungle Tracker Einstellungen: {error}");
    }
    relic()
        .map_err(|error| tracing::warn!("Relikt-Tracker Einstellungen: {error}"))
        .ok()
}

#[tauri::command]
fn get_relic_timers_snapshot(
    tracker: State<relic_tracker::RelicTracker>,
) -> relic_tracker::RelicTimersSnapshot {
    relic_tracker::get_snapshot(&tracker)
}

/// Persists the opt-in and publishes only a successful snapshot. A storage error
/// leaves the runtime and the UI opt-in unchanged.
#[tauri::command]
fn set_relic_tracker_enabled(
    app: AppHandle,
    enabled: bool,
) -> Result<relic_tracker::RelicTimersSnapshot, String> {
    let snapshot = relic_tracker::set_enabled(&app, enabled)?;
    publish_relic_snapshot(&app, &snapshot);
    Ok(snapshot)
}

/// Returns the static jungle route for a champion and side. The only inputs are
/// the champion and side. There is no game or tracker source. The request runs in
/// Rust through the shared HTTP client, and the frontend is the only caller. The
/// process cache survives across games. The chosen route stays bound to the
/// frontend session. Tauri 2 requires async commands with a `State<'_>` parameter
/// to return a `Result` (E0277). The provider cannot fail, since errors become
/// `unavailable`. So the managed cache is read through the owned `AppHandle`, and
/// the response is returned without an error channel.
#[tauri::command]
async fn get_jungle_route(
    app: AppHandle,
    champion_key: String,
    side: jungle_route::JungleRouteSide,
) -> jungle_route::JungleRouteResponse {
    app.state::<jungle_route::JungleRouteCache>()
        .fetch_route(recommendations::http(), &champion_key, side)
        .await
}

/// Drag mode. Shows the overlay and makes it interactive (captures clicks instead
/// of passing them through). Restores click-through when it ends. Panel positions
/// live in the frontend, which persists them. The backend stores no overlay window
/// position. The window is a full-screen canvas. This command only toggles
/// visibility, click-through, and the move-mode event.
#[tauri::command]
fn set_overlay_move_mode(app: AppHandle, enable: bool) {
    let state = app.state::<state::AppState>();
    let enable = state.set_overlay_move(enable);
    if enable {
        overlay_window::show_overlay(&app);
        overlay_window::set_overlay_interactive(&app);
        let _ = app.emit("move-mode", serde_json::json!({ "on": true }));
    } else {
        overlay_window::set_overlay_interactive(&app);
        let _ = app.emit("move-mode", serde_json::json!({ "on": false }));
        if !state
            .overlay_preview
            .load(std::sync::atomic::Ordering::Acquire)
            && !(game_watcher::in_game(&state) && win_overlay::league_game_is_foreground())
        {
            overlay_window::hide_overlay(&app);
        }
    }
}

/// Shows or hides the overlay for positioning when no game is running.
#[tauri::command]
fn preview_overlay(app: AppHandle, show: bool) {
    let state = app.state::<state::AppState>();
    let show = state.set_overlay_preview(show);
    if show {
        overlay_window::show_overlay(&app);
    } else if !state
        .overlay_move_mode
        .load(std::sync::atomic::Ordering::Acquire)
        && !(game_watcher::in_game(&state) && win_overlay::league_game_is_foreground())
    {
        overlay_window::hide_overlay(&app);
    }
}

#[tauri::command]
fn get_overlay_control(app_state: State<state::AppState>) -> state::OverlayControl {
    app_state.overlay_snapshot()
}

/// Persists the master switch first. The relic tracker is invalidated only after
/// the save succeeds, and still inside the serialized change. A save error leaves
/// the runtime and tracker unchanged. The master switch never rewrites the relic
/// opt-in. The returned snapshot is published after the settings lock is released.
fn persist_overlay_control(
    app_state: &state::AppState,
    relic: &relic_tracker::RelicTracker,
    persisted: &mut settings::OverlayPos,
    enabled: bool,
    save: impl FnOnce(settings::OverlayPos) -> Result<(), String>,
) -> Result<
    (
        state::OverlayControl,
        Option<relic_tracker::RelicTimersSnapshot>,
    ),
    String,
> {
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
#[tauri::command]
fn set_overlay_control(
    app: AppHandle,
    settings_state: State<settings::Settings>,
    app_state: State<state::AppState>,
    enabled: bool,
) -> Result<state::OverlayControl, String> {
    let mut guard = settings_state.0.lock_recover();
    let (snapshot, relic) = persist_overlay_control(
        &app_state,
        &app.state::<relic_tracker::RelicTracker>(),
        &mut guard,
        enabled,
        |desired| settings::save(&config_dir(&app)?, desired),
    )?;
    // Invalidate while the change is still serialized. A quick off/on must not
    // end the previous session only after the new one has started.
    let selection = (!enabled)
        .then(|| app.state::<augment_overlay::AugmentOverlay>().stop())
        .flatten();
    let jungle = (!enabled).then(|| jungle_tracker::stop(&app));
    if !enabled {
        app.state::<native_overlay_bridge::NativeOverlayBridge>()
            .invalidate();
    }
    drop(guard);
    if let Some(jungle) = jungle {
        let _ = app.emit("jungle-tracker", jungle);
    }
    if let Some(relic) = relic {
        publish_relic_snapshot(&app, &relic);
    }
    let _ = app.emit("overlay-control", snapshot);
    if let Some(selection) = selection {
        let _ = app.emit("augment-selection", selection);
    }
    if !enabled {
        let _ = app.emit("move-mode", serde_json::json!({ "on": false }));
        overlay_window::set_overlay_interactive(&app);
        overlay_window::hide_overlay(&app);
    } else if app_state.in_game.load(std::sync::atomic::Ordering::Acquire) {
        overlay_window::show_overlay(&app);
    }
    sync_loading_settings(&app);
    Ok(snapshot)
}

/// Turns the loading-screen overlay on or off (persisted).
///
/// The runtime value lives in `AppState`. The `settings.json` file is only its
/// persisted form. Both are updated in one place here. Previously a retired static
/// sat next to `settings.loadscreen`, and the two were kept in sync by hand.
#[tauri::command]
fn set_loadscreen_enabled(
    app: AppHandle,
    settings_state: State<settings::Settings>,
    app_state: State<state::AppState>,
    enable: bool,
) -> Result<(), String> {
    let mut guard = settings_state.0.lock_recover();
    let mut desired = *guard;
    desired.loadscreen = enable;
    settings::save(&config_dir(&app)?, desired)?;
    *guard = desired;
    app_state
        .loadscreen_on
        .store(enable, std::sync::atomic::Ordering::Release);
    drop(guard);
    sync_loading_settings(&app);
    Ok(())
}

/// Reads the current loading-screen switch for the UI from runtime state, not from
/// the persisted form.
#[tauri::command]
fn get_loadscreen_enabled(app_state: State<state::AppState>) -> bool {
    app_state
        .loadscreen_on
        .load(std::sync::atomic::Ordering::Relaxed)
}

fn sync_loading_settings(app: &AppHandle) {
    let state = app.state::<state::AppState>();
    if !loadscreen_manager::enabled(&state) {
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

#[tauri::command]
fn get_loadscreen_live_enabled(app_state: State<state::AppState>) -> bool {
    app_state
        .loadscreen_live
        .load(std::sync::atomic::Ordering::Acquire)
}

#[tauri::command]
fn set_loadscreen_live_enabled(
    app: AppHandle,
    settings_state: State<settings::Settings>,
    app_state: State<state::AppState>,
    enable: bool,
) -> Result<(), String> {
    let mut guard = settings_state.0.lock_recover();
    let mut desired = *guard;
    desired.loadscreen_live = enable;
    if !enable {
        desired.loadscreen_live_only = false;
    }
    settings::save(&config_dir(&app)?, desired)?;
    *guard = desired;
    app_state.loadscreen_live_only.store(
        desired.loadscreen_live_only,
        std::sync::atomic::Ordering::Release,
    );
    app_state
        .loadscreen_live
        .store(enable, std::sync::atomic::Ordering::Release);
    drop(guard);
    sync_loading_settings(&app);
    Ok(())
}

#[tauri::command]
fn get_loadscreen_live_only_enabled(app_state: State<state::AppState>) -> bool {
    app_state
        .loadscreen_live
        .load(std::sync::atomic::Ordering::Acquire)
        && app_state
            .loadscreen_live_only
            .load(std::sync::atomic::Ordering::Acquire)
}

#[tauri::command]
fn set_loadscreen_live_only_enabled(
    app: AppHandle,
    settings_state: State<settings::Settings>,
    app_state: State<state::AppState>,
    enable: bool,
) -> Result<(), String> {
    let mut guard = settings_state.0.lock_recover();
    if enable
        && !app_state
            .loadscreen_live
            .load(std::sync::atomic::Ordering::Acquire)
    {
        return Err("Die Ladebildschirm-Ansicht im Live-Tab muss zuerst aktiviert werden.".into());
    }
    let mut desired = *guard;
    desired.loadscreen_live_only = enable;
    settings::save(&config_dir(&app)?, desired)?;
    *guard = desired;
    // Store under the same lock as persistence. Parallel settings commands must not
    // write back an older runtime value after the lock is released.
    app_state
        .loadscreen_live_only
        .store(enable, std::sync::atomic::Ordering::Release);
    drop(guard);
    sync_loading_settings(&app);
    Ok(())
}

/// Checks whether LoL's game.cfg can be found.
#[tauri::command]
fn check_game_config() -> Result<bool, String> {
    Ok(game_config::find_lol_config_path().is_ok())
}

/// Reads the current WindowMode setting (0=Fullscreen, 1=Windowed, 2=Borderless).
#[tauri::command]
fn get_game_window_mode() -> Result<u8, String> {
    let path = game_config::find_lol_config_path().map_err(|e| e.to_string())?;
    let config = game_config::parse_game_config(&path).map_err(|e| e.to_string())?;
    Ok(config.window_mode)
}

/// Sets LoL to borderless windowed mode (WindowMode=2). Returns Ok(true) if the
/// file changed, or Ok(false) if it was already borderless.
#[tauri::command]
async fn set_borderless_windowed() -> Result<bool, String> {
    game_config::set_borderless_windowed()
        .await
        .map_err(|e| e.to_string())
}

/// Restores the original game.cfg from the backup.
#[tauri::command]
fn restore_game_config() -> Result<(), String> {
    game_config::restore_original_config().map_err(|e| e.to_string())
}

/// Re-emits LCU states that may already have been emitted during the delayed SQLite
/// boot. Clone the snapshot under the runtime mutex, and call `app.emit` only after
/// the guard is dropped. Otherwise Tauri can request the same mutex again,
/// reentrantly, on the synchronous command path.
#[tauri::command]
fn replay_runtime_snapshot(
    app: AppHandle,
    app_state: State<state::AppState>,
) -> Result<(), String> {
    let snapshot = app_state.runtime.lock_recover().clone();
    if let Some(status) = snapshot.lcu_status {
        app.emit(
            "status",
            serde_json::json!({ "source": "lcu", "state": status }),
        )
        .map_err(|e| e.to_string())?;
    }
    for (event, payload) in [
        ("gameflow", snapshot.gameflow),
        ("locale", snapshot.locale),
        ("summoner", snapshot.summoner),
        ("champ-select", snapshot.champ_select),
    ] {
        if let Some(payload) = payload {
            app.emit(event, payload).map_err(|e| e.to_string())?;
        }
    }
    loadscreen_manager::replay_loading_screen(&app);
    Ok(())
}

/// The fifteen commands the overlay process may call (`contract.md` section 3).
const OVERLAY_COMMANDS: [&str; 15] = [
    "get_overlay_control",
    "set_overlay_move_mode",
    "publish_native_overlay_minimap",
    "get_jungle_route",
    "get_relic_timers_snapshot",
    "get_jungle_tracker_snapshot",
    "set_jungle_tracker_config",
    "get_augment_selection_snapshot",
    "storage_initialize",
    "storage_set",
    "storage_remove",
    "replay_runtime_snapshot",
    "get_item_db",
    "get_static_meta",
    "get_image",
];

/// Runs one overlay command against the managed state and returns its JSON.
///
/// A command outside the overlay's fifteen is refused. The functions called here
/// are the same ones the webview calls; only the `State` extraction differs,
/// because the pipe session has no Tauri invoke context. The body stays in this
/// module: the command functions are private, and the `tauri::command` macro
/// rejects a wider visibility.
async fn dispatch_overlay(
    app: &AppHandle,
    cmd: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    use overlay_host::{arg, COMMAND_REFUSED};
    use serde_json::{Map, Value};
    use tauri::Manager;

    if !OVERLAY_COMMANDS.contains(&cmd) {
        return Err(COMMAND_REFUSED.to_owned());
    }
    let args = match args {
        Value::Object(map) => map,
        Value::Null => Map::new(),
        _ => return Err("command arguments must be a JSON object".to_owned()),
    };
    match cmd {
        "get_overlay_control" => serde_json::to_value(get_overlay_control(app.state()))
            .map_err(|error| error.to_string()),
        "set_overlay_move_mode" => {
            set_overlay_move_mode(app.clone(), arg(&args, "enable")?);
            Ok(Value::Null)
        }
        "publish_native_overlay_minimap" => {
            let frame = arg(&args, "frame")?;
            // The command insists on being called from the anchor window. The
            // pipe session has no window, so the anchor stands in for it.
            let window = app
                .get_webview_window("overlay")
                .ok_or_else(|| "overlay anchor window is missing".to_owned())?;
            native_overlay_bridge::publish_native_overlay_minimap(
                window,
                app.clone(),
                app.state(),
                frame,
            )?;
            Ok(Value::Null)
        }
        "get_jungle_route" => {
            let champion_key = arg(&args, "championKey")?;
            let side = arg(&args, "side")?;
            let response = get_jungle_route(app.clone(), champion_key, side).await;
            serde_json::to_value(response).map_err(|error| error.to_string())
        }
        "get_relic_timers_snapshot" => serde_json::to_value(get_relic_timers_snapshot(app.state()))
            .map_err(|error| error.to_string()),
        "get_jungle_tracker_snapshot" => {
            serde_json::to_value(jungle_tracker::get_jungle_tracker_snapshot(app.state()))
                .map_err(|error| error.to_string())
        }
        "set_jungle_tracker_config" => {
            let config = arg(&args, "config")?;
            let snapshot = jungle_tracker::set_jungle_tracker_config(app.clone(), config)?;
            serde_json::to_value(snapshot).map_err(|error| error.to_string())
        }
        "get_augment_selection_snapshot" => {
            Ok(augment_overlay::get_augment_selection_snapshot(app.state()))
        }
        "storage_initialize" => {
            let legacy_entries = arg(&args, "legacyEntries")?;
            let legacy_read_succeeded = arg(&args, "legacyReadSucceeded")?;
            let snapshot =
                storage::storage_initialize(app.state(), legacy_entries, legacy_read_succeeded)
                    .await?;
            serde_json::to_value(snapshot).map_err(|error| error.to_string())
        }
        "storage_set" => {
            storage::storage_set(
                app.state::<companion_backend::events::EventBus>(),
                app.state(),
                arg(&args, "key")?,
                arg(&args, "value")?,
                arg(&args, "sourceId")?,
            )?;
            Ok(Value::Null)
        }
        "storage_remove" => {
            storage::storage_remove(
                app.state::<companion_backend::events::EventBus>(),
                app.state(),
                arg(&args, "key")?,
                arg(&args, "sourceId")?,
            )?;
            Ok(Value::Null)
        }
        "replay_runtime_snapshot" => {
            replay_runtime_snapshot(app.clone(), app.state())?;
            Ok(Value::Null)
        }
        "get_item_db" => {
            let locale = args
                .get("locale")
                .and_then(Value::as_str)
                .map(str::to_owned);
            Ok(static_data_cmd::get_item_db(app.clone(), locale).await?)
        }
        "get_static_meta" => {
            let locale = args
                .get("locale")
                .and_then(Value::as_str)
                .map(str::to_owned);
            Ok(static_data_cmd::get_static_meta(app.clone(), locale).await?)
        }
        "get_image" => {
            let url = arg(&args, "url")?;
            Ok(Value::String(
                static_data_cmd::get_image(app.clone(), url).await?,
            ))
        }
        _ => Err(COMMAND_REFUSED.to_owned()),
    }
}

/// The app config directory (`settings.json`, `state.sqlite3`). The moved
/// modules take the directory as a parameter (ticket 40); Tauri resolves it
/// from the bundle identifier.
fn config_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_config_dir()
        .map_err(|error| error.to_string())
}

/// Forwards every backend bus event through the event tap: the pipe is fed
/// from the bus (in bus order, exactly once) and the webviews receive the
/// event through `app.emit`. See `EventTap::forward_bus_event` for how the
/// tap's own listener keeps the re-emit from reaching the pipe twice without
/// dropping any foreign event delivered in the same window.
fn start_bus_forwarder(app: AppHandle) {
    // The receiver is created synchronously, BEFORE the task exists. The very
    // first storage write can run before the task is first scheduled, and a
    // publish without a subscriber is dropped by design — a receiver created
    // inside the task would open exactly that window (see the EventBus tests
    // `a_publish_*` in companion-backend).
    let tap = app.state::<event_tap::EventTap>().inner().clone();
    let mut receiver = app
        .state::<companion_backend::events::EventBus>()
        .inner()
        .subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(event) => tap.forward_bus_event(&app, event),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(count)) => {
                    tracing::warn!("Event-Bus hat {count} Events verworfen");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

const LOG_FILES: usize = 5;

fn log_file_writer(
    directory: &std::path::Path,
) -> Result<tracing_appender::rolling::RollingFileAppender, tracing_appender::rolling::InitError> {
    tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("companion")
        .filename_suffix("log")
        .max_log_files(LOG_FILES)
        .build(directory)
}

fn log_filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        tracing_subscriber::EnvFilter::new("off,lol_companion=info,lol_companion::game_config=warn")
    })
}

fn initialize_logging(app: &AppHandle) {
    use tracing_subscriber::fmt::writer::{BoxMakeWriter, MakeWriterExt};

    let directory = app.path().app_log_dir().ok();
    let handle = app.clone();
    // Slow disks or antivirus scans must not block GUI startup. A full log queue
    // drops lines instead of blocking the capture tick.
    let spawned = std::thread::Builder::new()
        .name("diagnostics-init".into())
        .spawn(move || {
            let file = directory
                .as_deref()
                .and_then(|path| log_file_writer(path).ok());
            let persistent = file.is_some();
            let mut guards = Vec::new();
            let writer = if let Some(file) = file {
                let (writer, guard) = tracing_appender::non_blocking::NonBlockingBuilder::default()
                    .buffered_lines_limit(2048)
                    .lossy(true)
                    .finish(file);
                guards.push(guard);
                if cfg!(debug_assertions) {
                    let (stdout, guard) = tracing_appender::non_blocking(std::io::stdout());
                    guards.push(guard);
                    BoxMakeWriter::new(writer.and(stdout))
                } else {
                    BoxMakeWriter::new(writer)
                }
            } else {
                let (stdout, guard) = tracing_appender::non_blocking(std::io::stdout());
                guards.push(guard);
                BoxMakeWriter::new(stdout)
            };
            if tracing_subscriber::fmt()
                .with_env_filter(log_filter())
                .with_ansi(false)
                .with_writer(writer)
                .try_init()
                .is_ok()
            {
                let _ = handle.manage(Mutex::new(guards));
                tracing::info!(persistent, "Companion-Diagnose gestartet");
                if !persistent {
                    tracing::warn!(
                        reason = "log_directory_unavailable",
                        "Diagnose verwendet stdout"
                    );
                }
            }
        });
    if spawned.is_err() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(log_filter())
            .try_init();
    }
}

fn main() {
    tauri::Builder::default()
        .manage(recommendations::RecCache::default())
        .manage(mayhem::MayhemTiers::default())
        .manage(augment_provider::AugmentTierCache::default())
        .manage(augment_overlay::AugmentOverlay::default())
        .manage(jungle_tracker::JungleTracker::default())
        .manage(jungle_route::JungleRouteCache::default())
        .manage(relic_tracker::RelicTracker::default())
        .manage(native_overlay_bridge::NativeOverlayBridge::default())
        .manage::<data_dragon::ChampMap>(Default::default())
        .invoke_handler(tauri::generate_handler![
            get_overlay_control,
            native_overlay_bridge::publish_native_overlay_minimap,
            set_overlay_control,
            set_overlay_move_mode,
            hold_keys::set_monitored_keys,
            preview_overlay,
            set_loadscreen_enabled,
            get_loadscreen_enabled,
            set_loadscreen_live_enabled,
            get_loadscreen_live_enabled,
            get_loadscreen_live_only_enabled,
            set_loadscreen_live_only_enabled,
            check_game_config,
            get_game_window_mode,
            set_borderless_windowed,
            restore_game_config,
            replay_runtime_snapshot,
            augment_provider::fetch_champion_augment_tiers,
            augment_overlay::get_augment_selection_snapshot,
            augment_overlay::set_augment_overlay_enabled,
            jungle_tracker::get_jungle_tracker_snapshot,
            jungle_tracker::set_jungle_tracker_config,
            jungle_tracker::detect_jungle_tracker_calibration,
            get_jungle_route,
            get_relic_timers_snapshot,
            set_relic_tracker_enabled,
            game_watcher::get_profile,
            game_watcher::get_match_detail,
            game_watcher::get_match_timeline,
            game_watcher::search_summoner,
            game_watcher::get_profile_for,
            game_watcher::import_runes,
            game_watcher::import_spells,
            game_watcher::get_season_ranks,
            game_watcher::get_collection,
            game_watcher::get_collection_asset,
            match_history::sync_match_history,
            match_history::get_match_history,
            match_history::get_match_details,
            match_history::get_profile_stats,
            match_history::get_rank_history,
            recommendations::fetch_recommendations,
            recommendations::fetch_synergies,
            recommendations::fetch_champion_trends,
            recommendations::fetch_tier_list,
            recommendations::fetch_probuilds,
            recommendations::fetch_mayhem_augments,
            draft_intel::get_draft_intel,
            pick_advisor::get_pick_suggestions,
            mayhem::get_mayhem_tiers,
            riot_api::riot_backfill,
            riot_api::get_match_v5_timeline,
            updates::check_update,
            updates::open_release,
            storage::storage_initialize,
            storage::storage_set,
            storage::storage_remove,
            storage::export_settings,
            storage::import_settings,
            static_data_cmd::get_item_db,
            static_data_cmd::get_static_meta,
            static_data_cmd::get_image
        ])
        .setup(|app| {
            initialize_logging(app.handle());
            // First, so that no event emitted by the tasks below is missed.
            let tap = event_tap::EventTap::new();
            event_tap::start(app.handle(), &tap);
            app.manage(tap);
            // The backend aggregate is built without Tauri; its parts stay
            // managed individually, exactly as before (ticket 40). The
            // forwarder starts before anything can publish on the bus.
            let backend = companion_backend::backend::Backend::default();
            app.manage(backend.state);
            app.manage(backend.settings);
            app.manage(backend.storage);
            app.manage(backend.events);
            start_bus_forwarder(app.handle().clone());
            // Stays idle unless the renderer switch is `native`. The webview
            // path is unchanged when it is not.
            overlay_host::start(app.handle());
            let config_dir = app.path().app_config_dir()?;

            // Run storage init on the blocking pool. Antivirus scanners such as
            // Windows Defender can block the first file access synchronously and
            // freeze the main Tauri event loop.
            let db_path = config_dir.join("state.sqlite3");
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = app_handle.state::<storage::Storage>().initialize(&db_path) {
                    let _ = app_handle.emit(
                        "status",
                        serde_json::json!({
                            "source": "storage",
                            "state": format!("init_failed: {e}")
                        }),
                    );
                } else {
                    if let Some(relic) = load_tracker_configs(
                        || jungle_tracker::load_config(&app_handle),
                        || relic_tracker::load_config(&app_handle),
                    ) {
                        // Publish only the opt-in state that was actually loaded. The
                        // worker starts on a valid live path, never during setup.
                        publish_relic_snapshot(&app_handle, &relic);
                    }
                    // The renderer key is readable only now. No task starts
                    // unless it says native, and the environment variable wins.
                    overlay_host::start_from_storage(&app_handle);
                }
            });

            // A confirmed game end closes the relic session. The payload is checked
            // against the current runtime state. The lock is held only briefly, and
            // publishing happens afterwards. A late terminal event after a new
            // gameflow started must not clear the new session.
            let gameflow_app = app.handle().clone();
            app.listen("gameflow", move |event| {
                let Ok(payload) = serde_json::from_str::<serde_json::Value>(event.payload()) else {
                    return;
                };
                let confirmed = {
                    let state = gameflow_app.state::<state::AppState>();
                    let runtime = state.runtime.lock_recover();
                    confirmed_terminal_gameflow(&payload, runtime.gameflow.as_ref())
                };
                if confirmed {
                    reset_relic_tracker(&gameflow_app, RelicReset::GameEnd);
                }
            });

            let mut loaded = settings::load(&config_dir);
            if loaded.loadscreen_live_only && !loaded.loadscreen_live {
                loaded.loadscreen_live_only = false;
                settings::save(&config_dir, loaded).map_err(std::io::Error::other)?;
            }
            *app.state::<settings::Settings>().0.lock_recover() = loaded;
            app.state::<state::AppState>()
                .overlay_control
                .lock_recover()
                .enabled = loaded.overlays_enabled;
            app.state::<state::AppState>()
                .loadscreen_on
                .store(loaded.loadscreen, std::sync::atomic::Ordering::Relaxed);
            app.state::<state::AppState>()
                .loadscreen_live
                .store(loaded.loadscreen_live, std::sync::atomic::Ordering::Relaxed);
            app.state::<state::AppState>().loadscreen_live_only.store(
                loaded.loadscreen_live_only,
                std::sync::atomic::Ordering::Relaxed,
            );

            // Load the recommendation cache and Mayhem augment tiers from disk.
            if let Ok(dir) = app.path().app_cache_dir() {
                let _ = std::fs::create_dir_all(&dir);
                app.state::<recommendations::RecCache>()
                    .init_persistence(dir.join("rec_cache.json"));
                app.state::<mayhem::MayhemTiers>()
                    .init(dir.join("mayhem_tiers.json"));
            }
            // Match history needs no setup here. Its tables are migration v2 in the
            // same state.sqlite3, created by the storage_initialize run above.
            // Preload augment tiers once at startup (cache, then live).
            tauri::async_runtime::spawn(mayhem::preload(app.handle().clone()));

            let handle = app.handle().clone();
            // Share the champion map as managed state. The watcher fills it from
            // Data Dragon at startup, and the get_draft_intel command reads it.
            let champs = app.state::<data_dragon::ChampMap>().inner().clone();
            tauri::async_runtime::spawn(crate::game_watcher::run(handle, champs));

            // Global, read-only key state for overlay hold and optional item-target
            // hotkeys. Runs on its own thread, started once. It stays idle until the
            // frontend registers keys through set_monitored_keys.
            hold_keys::spawn_poll(app.handle().clone());

            // Augment tiers on the selection cards. A dedicated thread records only
            // during an Arena or Mayhem game with augments enabled.
            augment_overlay::spawn_observer(app.handle().clone());
            native_overlay_bridge::start(app.handle().clone());

            // Harden the overlay windows against focus stealing and Alt-Tab, and
            // react to the League game window coming to the foreground. The
            // reassert is event-driven rather than polled. It must run on the thread
            // that pumps the Tauri event loop, which is the setup() callback here.
            if let Some(w) = app.get_webview_window("overlay") {
                win_overlay::harden_overlay_window(&w);
            }
            if let Some(w) = app.get_webview_window("loadscreen") {
                win_overlay::harden_overlay_window(&w);
            }
            win_overlay::install_foreground_hook(app.handle().clone());

            let show = MenuItem::with_id(app, "show", "Anzeigen", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Beenden", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;

            TrayIconBuilder::with_id("main-tray")
                .icon(app.default_window_icon().expect("App-Icon fehlt").clone())
                .tooltip("LoL Companion")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;

            Ok(())
        })
        // Closing the main window (X) quits the app. It does not keep running in
        // the tray. The watcher and overlays stop with it. app.exit(0) tears down
        // all windows and tasks.
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { .. } = event {
                    window.app_handle().exit(0);
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten der Tauri-App");
}

#[cfg(test)]
mod window_tests {
    #[test]
    fn rotating_log_writer_initializes_temp_directory_and_bounds_retention() {
        use std::io::Write;
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        for day in 1..=8 {
            std::fs::write(logs.join(format!("companion.2000-01-{day:02}.log")), "old").unwrap();
        }
        let mut writer = super::log_file_writer(&logs).unwrap();
        writer.write_all(b"safe diagnostic marker\n").unwrap();
        writer.flush().unwrap();
        let files: Vec<_> = std::fs::read_dir(&logs)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert!(files.len() <= super::LOG_FILES);
        assert!(files.iter().any(|path| std::fs::read_to_string(path)
            .unwrap()
            .contains("safe diagnostic marker")));
        let blocked = temp.path().join("not-a-directory");
        std::fs::write(&blocked, "file").unwrap();
        assert!(super::log_file_writer(&blocked).is_err());
    }

    #[test]
    fn failed_master_persistence_keeps_runtime_revision_and_preview_unchanged() {
        let state = crate::state::AppState::default();
        let relic = crate::relic_tracker::RelicTracker::default();
        let mut persisted = crate::settings::OverlayPos::default();
        state.set_overlay_move(true);
        state.set_overlay_preview(true);
        let original = state.overlay_snapshot();
        let result = super::persist_overlay_control(&state, &relic, &mut persisted, false, |_| {
            Err("disk full".into())
        });
        assert_eq!(result, Err("disk full".into()));
        assert_eq!(state.overlay_snapshot(), original);
        assert!(persisted.overlays_enabled);
        assert!(state.overlay_interactive());
        assert!(state.overlay_visible(false));
        assert_eq!(
            super::persist_overlay_control(&state, &relic, &mut persisted, false, |_| Ok(()))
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
        use crate::relic_tracker::{generation, get_snapshot, RelicTracker};
        let state = crate::state::AppState::default();
        let relic = RelicTracker::default();
        let mut persisted = crate::settings::OverlayPos::default();
        let result = super::persist_overlay_control(&state, &relic, &mut persisted, false, |_| {
            Err("disk full".into())
        });
        assert!(result.is_err());
        assert_eq!(generation(&relic), 0);
        assert_eq!(get_snapshot(&relic).revision, 0);

        let (_, snapshot) =
            super::persist_overlay_control(&state, &relic, &mut persisted, false, |_| Ok(()))
                .unwrap();
        let snapshot = snapshot.expect("Masteraus liefert einen Relic-Snapshot");
        assert_eq!(snapshot.revision, 1);
        assert!(snapshot.session_key.is_none());
        assert_eq!(generation(&relic), 1);

        // The master switch does not invalidate and does not rewrite the relic opt-in.
        let (_, snapshot) =
            super::persist_overlay_control(&state, &relic, &mut persisted, true, |_| Ok(()))
                .unwrap();
        assert!(snapshot.is_none());
        assert_eq!(generation(&relic), 1);
        assert_eq!(get_snapshot(&relic).revision, 1);
    }

    #[test]
    fn w2_tracker_configs_load_independently() {
        let relic_loaded = std::cell::Cell::new(false);
        let loaded = super::load_tracker_configs(
            || Err("jungle kaputt".into()),
            || {
                relic_loaded.set(true);
                Ok(crate::relic_tracker::RelicTimersSnapshot::default())
            },
        );
        assert!(
            relic_loaded.get(),
            "Junglefehler überspringt Relicload nicht"
        );
        assert!(loaded.is_some());

        let jungle_loaded = std::cell::Cell::new(false);
        let loaded = super::load_tracker_configs(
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

    #[test]
    fn w2_terminal_gameflow_requires_current_phase() {
        use serde_json::json;
        for phase in ["PreEndOfGame", "EndOfGame", "TerminatedInError"] {
            let payload = json!({ "phase": phase });
            assert!(super::confirmed_terminal_gameflow(&payload, Some(&payload)));
            // A late terminal event after a new active gameflow.
            assert!(!super::confirmed_terminal_gameflow(
                &payload,
                Some(&json!({ "phase": "ChampSelect" }))
            ));
            assert!(!super::confirmed_terminal_gameflow(&payload, None));
        }
        for phase in ["InProgress", "Lobby", "ChampSelect", "WaitingForStats", ""] {
            let payload = json!({ "phase": phase });
            assert!(!super::confirmed_terminal_gameflow(
                &payload,
                Some(&payload)
            ));
        }
        let malformed = json!({ "phase": 3 });
        assert!(!super::confirmed_terminal_gameflow(
            &malformed,
            Some(&malformed)
        ));
    }

    #[test]
    fn w2_relic_reset_classification_skips_only_settled_states() {
        use super::{relic_reset_settled, RelicReset};
        use crate::relic_tracker::{invalidate, on_game_end, RelicStatus, RelicTracker};
        let mut snapshot = crate::relic_tracker::RelicTimersSnapshot::default();
        // Default off: neither a game end nor an invalidation changes anything.
        assert!(relic_reset_settled(&snapshot, RelicReset::GameEnd));
        assert!(relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("live_unavailable")
        ));
        snapshot.status = RelicStatus::Waiting;
        assert!(relic_reset_settled(&snapshot, RelicReset::GameEnd));
        assert!(relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("live_unavailable")
        ));
        snapshot.status = RelicStatus::NeedsCalibration;
        snapshot.reason = Some("missing_geometry".into());
        assert!(!relic_reset_settled(&snapshot, RelicReset::GameEnd));
        assert!(!relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("live_unavailable")
        ));
        snapshot.status = RelicStatus::Unavailable;
        snapshot.reason = Some("live_unavailable".into());
        assert!(relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("live_unavailable")
        ));
        assert!(!relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("invalid_live_clock")
        ));
        assert!(!relic_reset_settled(&snapshot, RelicReset::GameEnd));
        // A bound session is always reset.
        for status in [
            RelicStatus::Tracking,
            RelicStatus::Waiting,
            RelicStatus::Off,
        ] {
            snapshot.status = status;
            snapshot.session_key = Some("live:1".into());
            assert!(!relic_reset_settled(&snapshot, RelicReset::GameEnd));
            assert!(!relic_reset_settled(
                &snapshot,
                RelicReset::Invalidate("live_unavailable")
            ));
        }
        // The real reset paths produce exactly the states classified as settled.
        let tracker = RelicTracker::default();
        assert!(relic_reset_settled(
            &on_game_end(&tracker),
            RelicReset::GameEnd
        ));
        assert!(relic_reset_settled(
            &invalidate(&tracker, "invalid_live_clock"),
            RelicReset::Invalidate("invalid_live_clock")
        ));
    }

    const CONFIG: &str = include_str!("../tauri.conf.json");

    /// Minimum main-window size. Must match `minWidth`/`minHeight` of the "main"
    /// window in `tauri.conf.json` (checked by `config_minimum_matches_the_clamp_floor`).
    const MAIN_MIN_WIDTH: u32 = 1080;
    const MAIN_MIN_HEIGHT: u32 = 720;

    /// Reference desktop size the window must fit: the smallest common resolution,
    /// minus a standard-height taskbar.
    const REFERENCE_DESKTOP_HEIGHT: u32 = 1080;
    const REFERENCE_TASKBAR_HEIGHT: u32 = 48;
    const REFERENCE_DESKTOP_WIDTH: u32 = 1920;

    fn main_window_config() -> serde_json::Value {
        let config: serde_json::Value =
            serde_json::from_str(CONFIG).expect("tauri.conf.json ist gültiges JSON");
        config["app"]["windows"]
            .as_array()
            .expect("app.windows ist ein Array")
            .iter()
            .find(|window| window["label"] == "main")
            .cloned()
            .expect("Fenster \"main\" existiert")
    }

    fn dimension(window: &serde_json::Value, key: &str) -> u32 {
        window[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{key} ist eine Zahl")) as u32
    }

    #[test]
    fn config_minimum_matches_the_clamp_floor() {
        let window = main_window_config();
        assert_eq!(dimension(&window, "minWidth"), MAIN_MIN_WIDTH);
        assert_eq!(dimension(&window, "minHeight"), MAIN_MIN_HEIGHT);
    }

    /// The initial and minimum main-window sizes must fit a 1080p desktop. A window
    /// taller than that would be unusable, since there are no scroll fallbacks.
    /// Maximizing is still allowed.
    #[test]
    fn config_main_window_fits_a_1080p_desktop() {
        let window = main_window_config();
        let usable_height = REFERENCE_DESKTOP_HEIGHT - REFERENCE_TASKBAR_HEIGHT;
        for key in ["height", "minHeight"] {
            assert!(
                dimension(&window, key) <= usable_height,
                "{key}={} passt nicht in {usable_height}px nutzbare Höhe",
                dimension(&window, key)
            );
        }
        for key in ["width", "minWidth"] {
            assert!(dimension(&window, key) <= REFERENCE_DESKTOP_WIDTH);
        }
    }
}
