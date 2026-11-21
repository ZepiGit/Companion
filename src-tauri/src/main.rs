// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod event_tap;
mod host;
mod overlay_host;
mod state;

use companion_backend::{
    augment_overlay, augment_provider, data_dragon, hold_keys, jungle_tracker,
    native_overlay_bridge, overlay_windows, recommendations, relic_tracker, shell_commands,
    startup, storage,
};
use companion_ipc::protocol::WindowTarget;
use companion_ipc::EventName;
use companion_win::win_overlay;
use serde_json::value::RawValue;
use std::sync::Mutex;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Listener, Manager, State, WindowEvent,
};

/// Hands the events of the shared overlay commands (`shell_commands`) to the
/// windows through `app.emit`, as these commands always did.
fn emit_to_windows(app: &AppHandle) -> impl Fn(EventName, &RawValue) + '_ {
    move |name, payload| {
        let _ = app.emit(name.as_str(), payload);
    }
}

#[tauri::command]
fn get_relic_timers_snapshot(
    tracker: State<relic_tracker::RelicTracker>,
) -> relic_tracker::RelicTimersSnapshot {
    relic_tracker::get_snapshot(&tracker)
}

#[tauri::command]
fn set_relic_tracker_enabled(
    app: AppHandle,
    enabled: bool,
) -> Result<relic_tracker::RelicTimersSnapshot, String> {
    shell_commands::set_relic_tracker_enabled(&host::handle(&app), enabled)
}

#[tauri::command]
fn set_overlay_move_mode(app: AppHandle, enable: bool) {
    shell_commands::set_overlay_move_mode(&host::handle(&app), &emit_to_windows(&app), enable);
}

#[tauri::command]
fn preview_overlay(app: AppHandle, show: bool) {
    shell_commands::preview_overlay(&host::handle(&app), show);
}

#[tauri::command]
fn get_overlay_control(app_state: State<state::AppState>) -> state::OverlayControl {
    app_state.overlay_snapshot()
}

#[tauri::command]
fn set_overlay_control(app: AppHandle, enabled: bool) -> Result<state::OverlayControl, String> {
    shell_commands::set_overlay_control(
        &host::handle(&app),
        &emit_to_windows(&app),
        || config_dir(&app),
        enabled,
    )
}

#[tauri::command]
fn set_loadscreen_enabled(app: AppHandle, enable: bool) -> Result<(), String> {
    shell_commands::set_loadscreen_enabled(&host::handle(&app), || config_dir(&app), enable)
}

#[tauri::command]
fn get_loadscreen_enabled(app_state: State<state::AppState>) -> bool {
    shell_commands::loadscreen_enabled(&app_state)
}

#[tauri::command]
fn get_loadscreen_live_enabled(app_state: State<state::AppState>) -> bool {
    shell_commands::loadscreen_live_enabled(&app_state)
}

#[tauri::command]
fn set_loadscreen_live_enabled(app: AppHandle, enable: bool) -> Result<(), String> {
    shell_commands::set_loadscreen_live_enabled(&host::handle(&app), || config_dir(&app), enable)
}

#[tauri::command]
fn get_loadscreen_live_only_enabled(app_state: State<state::AppState>) -> bool {
    shell_commands::loadscreen_live_only_enabled(&app_state)
}

#[tauri::command]
fn set_loadscreen_live_only_enabled(app: AppHandle, enable: bool) -> Result<(), String> {
    shell_commands::set_loadscreen_live_only_enabled(
        &host::handle(&app),
        || config_dir(&app),
        enable,
    )
}

/// Checks whether LoL's game.cfg can be found.
#[tauri::command]
fn check_game_config() -> Result<bool, String> {
    shell_commands::check_game_config()
}

/// Reads the current WindowMode setting (0=Fullscreen, 1=Windowed, 2=Borderless).
#[tauri::command]
fn get_game_window_mode() -> Result<u8, String> {
    shell_commands::get_game_window_mode()
}

/// Sets LoL to borderless windowed mode (WindowMode=2). Returns Ok(true) if the
/// file changed, or Ok(false) if it was already borderless.
#[tauri::command]
async fn set_borderless_windowed() -> Result<bool, String> {
    shell_commands::set_borderless_windowed().await
}

/// Restores the original game.cfg from the backup.
#[tauri::command]
fn restore_game_config() -> Result<(), String> {
    shell_commands::restore_game_config()
}

/// Re-emits LCU states that may already have been emitted during the delayed SQLite
/// boot. The backend publishes them on the same direct path as the live runtime
/// events (see `companion_backend::host::replay_runtime_snapshot`), so a replay
/// never overtakes or is overtaken by an event of the watcher modules.
#[tauri::command]
fn replay_runtime_snapshot(app: AppHandle) -> Result<(), String> {
    companion_backend::host::replay_runtime_snapshot(&host::handle(&app))
}

/// The sixteen commands the overlay process may call (`contract.md` section 3).
const OVERLAY_COMMANDS: [&str; 16] = [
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
    "get_data_dragon_version",
];

/// Runs one overlay command against the managed state and returns its JSON.
///
/// A command outside the overlay's sixteen is refused. The functions called here
/// are the same ones the webview calls; only the `State` extraction differs,
/// because the pipe session has no Tauri invoke context. The body stays in this
/// module: the command functions are private, and the `tauri::command` macro
/// rejects a wider visibility.
async fn dispatch_overlay(
    app: &AppHandle,
    cmd: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    use companion_backend::command_args::catalog_args;
    use companion_ipc::CommandName;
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
            commands::publish_native_overlay_minimap(window, app.clone(), app.state(), frame)?;
            Ok(Value::Null)
        }
        "get_jungle_route" => {
            let champion_key = arg(&args, "championKey")?;
            let side = arg(&args, "side")?;
            let response = commands::get_jungle_route(app.clone(), champion_key, side).await;
            serde_json::to_value(response).map_err(|error| error.to_string())
        }
        "get_relic_timers_snapshot" => serde_json::to_value(get_relic_timers_snapshot(app.state()))
            .map_err(|error| error.to_string()),
        "get_jungle_tracker_snapshot" => {
            serde_json::to_value(commands::get_jungle_tracker_snapshot(app.state()))
                .map_err(|error| error.to_string())
        }
        "set_jungle_tracker_config" => {
            let config = arg(&args, "config")?;
            let snapshot = commands::set_jungle_tracker_config(app.clone(), config)?;
            serde_json::to_value(snapshot).map_err(|error| error.to_string())
        }
        "get_augment_selection_snapshot" => {
            Ok(commands::get_augment_selection_snapshot(app.state()))
        }
        "storage_initialize" => {
            let legacy_entries = arg(&args, "legacyEntries")?;
            let legacy_read_succeeded = arg(&args, "legacyReadSucceeded")?;
            let snapshot =
                commands::storage_initialize(app.state(), legacy_entries, legacy_read_succeeded)
                    .await?;
            serde_json::to_value(snapshot).map_err(|error| error.to_string())
        }
        "storage_set" => {
            commands::storage_set(
                app.state::<companion_backend::events::EventBus>(),
                app.state(),
                arg(&args, "key")?,
                arg(&args, "value")?,
                arg(&args, "sourceId")?,
            )?;
            Ok(Value::Null)
        }
        "storage_remove" => {
            commands::storage_remove(
                app.state::<companion_backend::events::EventBus>(),
                app.state(),
                arg(&args, "key")?,
                arg(&args, "sourceId")?,
            )?;
            Ok(Value::Null)
        }
        "replay_runtime_snapshot" => {
            replay_runtime_snapshot(app.clone())?;
            Ok(Value::Null)
        }
        // The catalog commands bind like their Tauri wrappers: a wrong type is
        // the same argument error, never a silently omitted parameter.
        "get_item_db" => {
            let call = catalog_args(CommandName::GetItemDb, &Value::Object(args))?;
            Ok(commands::get_item_db(
                app.clone(),
                call.locale,
                call.with_status,
                call.allow_fallback,
                call.version,
                call.fallback_version,
            )
            .await?)
        }
        "get_static_meta" => {
            let call = catalog_args(CommandName::GetStaticMeta, &Value::Object(args))?;
            Ok(commands::get_static_meta(
                app.clone(),
                call.locale,
                call.with_status,
                call.allow_fallback,
                call.version,
                call.fallback_version,
            )
            .await?)
        }
        "get_data_dragon_version" => Ok(commands::get_data_dragon_version().await?),
        "get_image" => {
            let url = arg(&args, "url")?;
            Ok(Value::String(commands::get_image(app.clone(), url).await?))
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
///
/// Two routes lead there. The runtime events of the watcher modules
/// (`publish_sync`) go through the bus sink: `forward_bus_event` runs inside the
/// publishing call, so the Rust listeners (`gameflow`) and the webview queue see
/// them in call order before the publisher continues, as the direct `app.emit`
/// of those modules did; a failed emit comes back as the result of the publish
/// (the replay command passes it on, the watchers discard it as before). The
/// queued events (`publish`, the storage changes)
/// keep the ordered forwarder task.
fn start_bus_forwarder(app: AppHandle) {
    let tap = app.state::<event_tap::EventTap>().inner().clone();
    let bus = app.state::<companion_backend::events::EventBus>();
    let sink_tap = tap.clone();
    let sink_app = app.clone();
    if let Err(error) = bus.set_sink(move |event| sink_tap.forward_bus_event(&sink_app, event)) {
        tracing::error!("Event-Senke nicht gesetzt: {error}");
    }
    let app_for_events = app.clone();
    // `block_on` enters the async runtime's context, so spawn_forwarder can
    // spawn its task from the setup hook. The subscription is taken inside
    // spawn_forwarder, synchronously — before that task is ever scheduled
    // (see its doc and the `a_forwarder_publish_to_before_its_first_scheduling`
    // oracle, which fails if the subscription moves back into the task).
    tauri::async_runtime::block_on(async {
        companion_backend::events::spawn_forwarder(bus.inner(), move |event| {
            let name = event.name;
            // Nobody waits for a queued event, so its failure is only logged.
            if let Err(error) = tap.forward_bus_event(&app_for_events, event) {
                tracing::warn!("Bus-Event {name} nicht weitergeleitet: {error}");
            }
        });
    });
}

/// Both normal exit paths (tray Quit, closing the main window) end here.
/// `app.exit(0)` ends the process without waiting for the blocking pool, where the
/// cache writes run, so the flush comes first. The app must still look closed at
/// once, so every window and the tray icon go away before the flush, and the
/// flush waits at most `startup::FLUSH_BOUND` (3 s). The order lives in
/// `startup::quit_sequence`, where a test pins it.
fn quit_after_flush(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        companion_backend::startup::quit_sequence(
            || hide_everything(&app),
            companion_backend::startup::flush_caches(&commands::backend(&app)),
            || app.exit(0),
        )
        .await;
    });
}

/// Everything the user can see, except what the exit itself would take down:
/// the Tauri windows (main, overlay, loadscreen), the overlay process's windows
/// while the native renderer paints, and the tray icon.
fn hide_everything(app: &AppHandle) {
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
    companion_backend::startup::hide_overlays_for_exit(&host::handle(app));
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_visible(false);
    }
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

/// Filter used when `RUST_LOG` is unset. The backend crate needs its own
/// directive because its log targets are `companion_backend::…`.
fn default_log_filter() -> String {
    format!(
        "off,lol_companion=info,lol_companion::game_config=warn,{}",
        companion_backend::LOG_DIRECTIVE
    )
}

fn log_filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(default_log_filter()))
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
        .manage(companion_backend::mayhem::MayhemTiers::default())
        .manage(augment_provider::AugmentTierCache::default())
        .manage(augment_overlay::AugmentOverlay::default())
        .manage(jungle_tracker::JungleTracker::default())
        .manage(companion_backend::jungle_route::JungleRouteCache::default())
        .manage(relic_tracker::RelicTracker::default())
        .manage(native_overlay_bridge::NativeOverlayBridge::default())
        .manage(overlay_windows::NativeWindows::default())
        .manage::<data_dragon::ChampMap>(Default::default())
        .invoke_handler(tauri::generate_handler![
            get_overlay_control,
            commands::publish_native_overlay_minimap,
            set_overlay_control,
            set_overlay_move_mode,
            commands::set_monitored_keys,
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
            commands::fetch_champion_augment_tiers,
            commands::get_augment_selection_snapshot,
            commands::set_augment_overlay_enabled,
            commands::get_jungle_tracker_snapshot,
            commands::set_jungle_tracker_config,
            commands::detect_jungle_tracker_calibration,
            commands::get_jungle_route,
            get_relic_timers_snapshot,
            set_relic_tracker_enabled,
            commands::get_profile,
            commands::get_match_detail,
            commands::get_match_timeline,
            commands::search_summoner,
            commands::get_profile_for,
            commands::import_runes,
            commands::import_spells,
            commands::get_season_ranks,
            commands::get_collection,
            commands::get_collection_asset,
            commands::sync_match_history,
            commands::get_match_history,
            commands::get_match_details,
            commands::get_profile_stats,
            commands::get_rank_history,
            commands::fetch_recommendations,
            commands::fetch_synergies,
            commands::fetch_champion_trends,
            commands::fetch_tier_list,
            commands::fetch_probuilds,
            commands::fetch_mayhem_augments,
            commands::get_draft_intel,
            commands::get_pick_suggestions,
            commands::get_mayhem_tiers,
            commands::riot_backfill,
            commands::get_match_v5_timeline,
            commands::check_update,
            commands::open_release,
            commands::storage_initialize,
            commands::storage_set,
            commands::storage_remove,
            commands::export_settings,
            commands::import_settings,
            commands::get_item_db,
            commands::get_static_meta,
            commands::get_data_dragon_version,
            commands::get_image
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
            let backend = companion_backend::backend::BackendParts::default();
            app.manage(backend.state);
            app.manage(backend.settings);
            app.manage(backend.storage);
            app.manage(backend.events);
            // The moved watcher modules reach the shell through this handle.
            host::install(app.handle());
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
                    // The worker starts on a valid live path, never during setup.
                    startup::load_trackers(&host::handle(&app_handle));
                    // The renderer key is readable only now. No task starts
                    // unless it says native, and the environment variable wins.
                    overlay_host::start_from_storage(&app_handle);
                }
            });

            // A confirmed game end closes the relic session; `startup` holds
            // the rule, the in-process backend runs it from its bus sink.
            let gameflow_app = app.handle().clone();
            app.listen("gameflow", move |event| {
                startup::on_gameflow(&host::handle(&gameflow_app), event.payload());
            });

            startup::load_settings(&host::handle(app.handle()), &config_dir)
                .map_err(std::io::Error::other)?;

            // Load the recommendation cache and Mayhem augment tiers from disk.
            startup::init_caches(&host::handle(app.handle()));
            // Match history needs no setup here. Its tables are migration v2 in the
            // same state.sqlite3, created by the storage_initialize run above.
            // Preload augment tiers once at startup (cache, then live).
            let preload_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                companion_backend::mayhem::preload(&commands::backend(&preload_app)).await
            });

            let handle = host::handle(app.handle());
            // Share the champion map as managed state. The watcher fills it from
            // Data Dragon at startup, and the get_draft_intel command reads it.
            let champs = app.state::<data_dragon::ChampMap>().inner().clone();
            tauri::async_runtime::spawn(companion_backend::game_watcher::run(
                handle.clone(),
                champs,
            ));

            // Global, read-only key state for overlay hold and optional item-target
            // hotkeys. Runs on its own thread, started once. It stays idle until the
            // frontend registers keys through set_monitored_keys.
            hold_keys::spawn_poll(handle.clone());

            // Augment tiers on the selection cards. A dedicated thread records only
            // during an Arena or Mayhem game with augments enabled.
            augment_overlay::spawn_observer(handle.clone());
            native_overlay_bridge::start(handle.clone());

            // Harden the overlay windows against focus stealing and Alt-Tab, and
            // react to the League game window coming to the foreground. The
            // reassert is event-driven rather than polled. It must run on the thread
            // that pumps the Tauri event loop, which is the setup() callback here.
            let windows = handle.overlay_windows();
            win_overlay::harden_overlay_window(&*windows, WindowTarget::Overlay);
            win_overlay::harden_overlay_window(&*windows, WindowTarget::Loadscreen);
            win_overlay::install_foreground_hook(handle.clone());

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
                    "quit" => quit_after_flush(app),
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
        // all windows and tasks. The close is held back only so the process can flush
        // its caches first; `quit_after_flush` hides every window at once, so it
        // looks as closed as before.
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    quit_after_flush(window.app_handle());
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten der Tauri-App");
}

#[cfg(test)]
mod window_tests {
    #[test]
    fn default_log_filter_names_the_backend_crate() {
        let filter = super::default_log_filter();
        assert!(
            filter.contains(companion_backend::LOG_DIRECTIVE),
            "{filter}"
        );
        assert!(filter.contains("lol_companion=info"), "{filter}");
    }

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
