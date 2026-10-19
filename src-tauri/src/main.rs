// Konsole im Release-Build unterdrücken
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod augment_catalog;
mod augment_overlay;
mod augment_picks;
mod augment_provider;
mod data_dragon;
mod draft_intel;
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
mod meta;
mod mobalytics_direct;
mod native_overlay_bridge;
mod overlay_window;
mod pick_advisor;
mod profile_parser;
mod recommendations;
mod relic_tracker;
mod riot_api;
mod season_archive;
mod settings;
mod state;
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

/// Einziger Sink für Relic-Snapshots (Commands, Livehook, Worker). Aufrufer
/// übergeben einen bereits geklonten Snapshot; hier wird nie ein Lock gehalten.
pub(crate) fn publish_relic_snapshot(
    app: &AppHandle,
    snapshot: &relic_tracker::RelicTimersSnapshot,
) {
    let _ = app.emit(relic_tracker::EVENT, snapshot);
}

/// Lebenszyklus-Rücksetzungen, die Integratoren am Relic-Tracker auslösen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RelicReset {
    /// Bestätigtes Spielende (terminale Gameflowphase) → waiting/off.
    GameEnd,
    /// Aktuelle, aber ungültige Live-Evidenz → unavailable mit Ursache.
    Invalidate(&'static str),
}

/// Ein Reset ohne gebundene Sitzung, der nichts zu entwerten hat, ist
/// überflüssig. Warum: Leerlaufpolls (kein Spiel, Uhr 0 im Ladebildschirm)
/// liefern jede Sekunde dieselbe ungültige Evidenz; ohne diese Prüfung würde
/// jeder Poll Revision und Generation hochzählen und ein inhaltsgleiches
/// `relic-timers`-Event senden. Bereits `waiting|off` ohne Sitzung (z. B. nach
/// bestätigtem Spielende) wird von späteren Transportfehlern nicht zu
/// `unavailable` umgedeutet.
fn relic_reset_settled(snapshot: &relic_tracker::RelicTimersSnapshot, reset: RelicReset) -> bool {
    use relic_tracker::RelicStatus;
    snapshot.session_key.is_none()
        && (matches!(snapshot.status, RelicStatus::Off | RelicStatus::Waiting)
            || matches!(reset, RelicReset::Invalidate(reason)
                if snapshot.status == RelicStatus::Unavailable
                    && snapshot.reason.as_deref() == Some(reason)))
}

/// Führt einen Lebenszyklus-Reset aus und publiziert ihn erst nach Freigabe
/// des Trackerlocks (`on_game_end`/`invalidate` geben einen Klon zurück).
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

/// Nur ein terminales Gameflowereignis, das noch dem aktuellen
/// `AppState.runtime.gameflow` entspricht, beendet die Relic-Sitzung. Warum:
/// Die LCU-Quelle speichert vor dem Emit; ein verzögertes oder per Replay
/// wiederholtes altes Terminalereignis nach einem neuen aktiven Gameflow darf
/// die neue Sitzung nicht löschen.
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

/// Jungle- und Relic-Konfiguration nach erfolgreicher SQLite-Initialisierung
/// unabhängig laden: ein Junglefehler darf den Relicload nicht überspringen.
/// Liefert nur einen tatsächlich geladenen Relic-Snapshot zum Publizieren.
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

/// Persistiert den Opt-in über T2.5 und publiziert nur einen erfolgreichen
/// Snapshot; ein Speicherfehler lässt Runtime und UI-Opt-in unverändert.
#[tauri::command]
fn set_relic_tracker_enabled(
    app: AppHandle,
    enabled: bool,
) -> Result<relic_tracker::RelicTimersSnapshot, String> {
    let snapshot = relic_tracker::set_enabled(&app, enabled)?;
    publish_relic_snapshot(&app, &snapshot);
    Ok(snapshot)
}

/// Statische eigene Jungle-Route (T3.1-Provider, T3.5-Verdrahtung). Nur
/// Champion/Seite, keine Spiel- oder Trackerquelle: Der Request läuft aus Rust
/// über den geteilten HTTP-Client, das Frontend ist einziger Aufrufer. Der
/// Prozesscache überlebt Partien; die gewählte Route bleibt frontend-sessiongebunden.
/// Tauri 2 verlangt für async Commands mit `State<'_>`-Parameter einen
/// `Result`-Rückgabetyp (E0277). Der Provider ist aber unfehlbar (Fehler enden
/// als `unavailable`), deshalb wird der verwaltete Cache über das eigene
/// `AppHandle` gelesen und die Antwort unverändert ohne Fehlerkanal geliefert.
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

/// Drag-Modus: Overlay anzeigen und greifbar machen (Klicks fangen statt
/// durchreichen), Click-through beim Beenden wiederherstellen. Die Position der
/// einzelnen Panels lebt jetzt im Frontend (dort persistiert) — das Backend
/// speichert KEINE Overlay-Fensterposition mehr; das Fenster ist eine
/// bildschirmfüllende Leinwand. Hier wird nur Sichtbarkeit, Click-through und
/// das move-mode-Event geschaltet.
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

/// Overlay zum Positionieren ohne laufendes Spiel ein-/ausblenden.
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

/// Masteraus entwertet den Relic-Tracker erst nach erfolgreicher Persistenz,
/// aber noch innerhalb des serialisierten Wechsels. Ein Speicherfehler lässt
/// Runtime und Tracker unverändert; Masteran schreibt den Relic-Opt-in nie um.
/// Der zurückgegebene Snapshot wird erst nach Freigabe des Settingslocks publiziert.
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

/// Erst vollständig speichern, dann die einzige Laufzeitquelle fortschreiben.
/// Ein Schreibfehler lässt Fenster, Revision und Schalter unverändert.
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
        |desired| settings::save(&app, desired),
    )?;
    // Noch im serialisierten Wechsel entwerten: ein schnelles Aus/An darf
    // nicht erst nach dem neuen Start die vorherige Sitzung beenden.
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

/// Ladebildschirm-Overlay an/aus (persistent).
///
/// Der Laufzeitwert lebt in `AppState`, die Datei `settings.json` ist nur seine
/// Persistenzform. Beide werden hier an EINER Stelle fortgeschrieben — vorher
/// stand der abgelöste Static neben `settings.loadscreen`
/// und wurden von Hand synchron gehalten.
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
    settings::save(&app, desired)?;
    *guard = desired;
    app_state
        .loadscreen_on
        .store(enable, std::sync::atomic::Ordering::Release);
    drop(guard);
    sync_loading_settings(&app);
    Ok(())
}

/// Aktuellen Loadscreen-Schalter fürs UI lesen — aus dem Laufzeitzustand, nicht
/// aus der Persistenzform.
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
    settings::save(&app, desired)?;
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
    settings::save(&app, desired)?;
    *guard = desired;
    // Zusammen mit der Persistenz sperren: parallele Settings-Commands dürfen
    // nach Freigabe der Sperre keinen älteren Laufzeitwert zurückschreiben.
    app_state
        .loadscreen_live_only
        .store(enable, std::sync::atomic::Ordering::Release);
    drop(guard);
    sync_loading_settings(&app);
    Ok(())
}

/// Prüft ob die LoL game.cfg gefunden werden kann
#[tauri::command]
fn check_game_config() -> Result<bool, String> {
    Ok(game_config::find_lol_config_path().is_ok())
}

/// Liest die aktuelle WindowMode Einstellung (0=Fullscreen, 1=Windowed, 2=Borderless)
#[tauri::command]
fn get_game_window_mode() -> Result<u8, String> {
    let path = game_config::find_lol_config_path().map_err(|e| e.to_string())?;
    let config = game_config::parse_game_config(&path).map_err(|e| e.to_string())?;
    Ok(config.window_mode)
}

/// Setzt LoL auf Borderless Windowed Mode (WindowMode=2)
/// Gibt Ok(true) zurück wenn geändert, Ok(false) wenn bereits Borderless
#[tauri::command]
async fn set_borderless_windowed() -> Result<bool, String> {
    game_config::set_borderless_windowed()
        .await
        .map_err(|e| e.to_string())
}

/// Stellt die originale game.cfg vom Backup wieder her
#[tauri::command]
fn restore_game_config() -> Result<(), String> {
    game_config::restore_original_config().map_err(|e| e.to_string())
}

/// Liefert die während des verzögerten SQLite-Boots eventuell bereits
/// emittierten LCU-Zustände erneut aus. Snapshot unter dem Runtime-Mutex
/// klonen, `app.emit` erst nach dem Drop — sonst kann Tauri auf dem
/// synchronen Command-Pfad denselben Mutex reentrant nachfordern.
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
    // Defender/Datenträger dürfen die GUI-Initialisierung nicht aufhalten.
    // Auch volle Logqueues verwerfen Zeilen statt einen Capture-Tick zu sperren.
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
        .manage(settings::Settings(Mutex::new(Default::default())))
        .manage(storage::Storage::default())
        .manage(state::AppState::default())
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
            native_overlay_bridge::get_native_overlay_status,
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
            match_history::record_rank_snapshot,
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
            meta::fetch_champion_meta
        ])
        .setup(|app| {
            initialize_logging(app.handle());
            let config_dir = app.path().app_config_dir()?;

            // Storage init ins Tokio-Blocking-Feld auslagern, da Antivirenprogramme
            // wie Windows Defender den ersten Dateizugriff synchron blockieren
            // und dadurch die Haupt-Tauri-Eventloop einfrieren können (Keine Rückmeldung).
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
                } else if let Some(relic) = load_tracker_configs(
                    || jungle_tracker::load_config(&app_handle),
                    || relic_tracker::load_config(&app_handle),
                ) {
                    // Nur der tatsächlich geladene Opt-in-Stand; der Worker
                    // startet erst im gültigen Livepfad, nie im Setup.
                    publish_relic_snapshot(&app_handle, &relic);
                }
            });

            // Bestätigtes Gameflowende beendet die Relic-Sitzung. Der Payload
            // wird gegen den aktuellen Runtime-Stand geprüft (Lock nur kurz,
            // Publish danach), damit verspätete Terminalereignisse nach einem
            // neuen aktiven Gameflow keine neue Sitzung löschen.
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

            let mut loaded = settings::load(app.handle());
            if loaded.loadscreen_live_only && !loaded.loadscreen_live {
                loaded.loadscreen_live_only = false;
                settings::save(app.handle(), loaded).map_err(std::io::Error::other)?;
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

            // Empfehlungs-Cache + Mayhem-Augment-Tiers von Platte laden
            if let Ok(dir) = app.path().app_cache_dir() {
                let _ = std::fs::create_dir_all(&dir);
                app.state::<recommendations::RecCache>()
                    .init_persistence(dir.join("rec_cache.json"));
                app.state::<mayhem::MayhemTiers>()
                    .init(dir.join("mayhem_tiers.json"));
            }
            // Die Match-Historie braucht hier keine eigene Initialisierung: sie
            // liegt als Migration v2 in derselben state.sqlite3 und wird vom
            // storage_initialize-Lauf oben mit angelegt.

            // Augment-Tiers beim Start einmalig vorladen (Cache/live)
            tauri::async_runtime::spawn(mayhem::preload(app.handle().clone()));

            let handle = app.handle().clone();
            // Champion-Map als managed State teilen: der Watcher füllt sie beim
            // Start (Data Dragon), der get_draft_intel-Command liest sie read-only.
            let champs = app.state::<data_dragon::ChampMap>().inner().clone();
            tauri::async_runtime::spawn(crate::game_watcher::run(handle, champs));

            // Globaler, rein lesender Tastenstatus für Overlay-Hold und optionale
            // Companion-Itemziel-Hotkeys. Eigener Thread, einmalig gestartet;
            // idlet, bis das Frontend per set_monitored_keys Tasten anmeldet.
            hold_keys::spawn_poll(app.handle().clone());

            // Augment-Tiers über den Auswahlkarten: eigener Thread, der erst in
            // einer Arena-/Mayhem-Partie mit eingeschalteten Augments aufnimmt.
            augment_overlay::spawn_observer(app.handle().clone());
            native_overlay_bridge::start(app.handle().clone());

            // Overlay-Fenster hart gegen Fokus-Diebstahl/Alt-Tab machen + auf
            // Vordergrundwechsel zum LoL-Spielfenster reagieren (ereignisbasiertes
            // Reassert statt reinem Polling). Muss auf demselben Thread laufen,
            // der später die Tauri-Event-Loop pumpt (hier: setup()-Callback).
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
        // Schließen des Hauptfensters (X) beendet die App vollständig — kein
        // Weiterlaufen im Tray/Hintergrund (Watcher + Overlays werden mit
        // beendet). app.exit(0) räumt alle Fenster und Tasks ab.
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

        // Masteran entwertet nicht und schreibt den Relic-Opt-in nicht um.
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
            // Verspätetes Terminalereignis nach neuem aktivem Gameflow.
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
        // Default off: weder Spielende noch Entwertung ändern etwas.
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
        // Eine gebundene Sitzung wird immer zurückgesetzt.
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
        // Die echten T2.5-Resets erzeugen genau die als erledigt erkannten Zustände.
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

    /// Mindestgröße des Hauptfensters — muss mit `minWidth`/`minHeight` des
    /// "main"-Fensters in `tauri.conf.json` übereinstimmen (Test
    /// `config_minimum_matches_the_clamp_floor`). Seit b314a48 gilt die
    /// 3:2-Basis 1080×720 (Zweitbildschirm-Szenario); die alten Portrait-
    /// Werte 360×640 waren hier stehen geblieben.
    const MAIN_MIN_WIDTH: u32 = 1080;
    const MAIN_MIN_HEIGHT: u32 = 720;

    /// Kleinste verbreitete Desktop-Auflösung, an der sich das Fenster messen
    /// muss, abzüglich einer Taskleiste in Standardhöhe.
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

    /// Start- und Mindestgröße des Hauptfensters müssen auf einen
    /// 1080p-Desktop passen; ein zu hohes Fenster wäre ohne Scroll-Zwänge nicht
    /// benutzbar. Maximieren bleibt davon unberührt erlaubt.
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
