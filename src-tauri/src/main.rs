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
mod overlay_window;
mod pick_advisor;
mod profile_parser;
mod recommendations;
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
    AppHandle, Emitter, Manager, State, WindowEvent,
};

/// Drag-Modus: Overlay anzeigen und greifbar machen (Klicks fangen statt
/// durchreichen), Click-through beim Beenden wiederherstellen. Die Position der
/// einzelnen Panels lebt jetzt im Frontend (dort persistiert) — das Backend
/// speichert KEINE Overlay-Fensterposition mehr; das Fenster ist eine
/// bildschirmfüllende Leinwand. Hier wird nur Sichtbarkeit, Click-through und
/// das move-mode-Event geschaltet.
#[tauri::command]
fn set_overlay_move_mode(app: AppHandle, enable: bool) {
    let state = app.state::<state::AppState>();
    state
        .overlay_move_mode
        .store(enable, std::sync::atomic::Ordering::Release);
    if enable {
        overlay_window::show_overlay(&app);
        overlay_window::set_overlay_interactive(&app, true);
        let _ = app.emit("move-mode", serde_json::json!({ "on": true }));
    } else {
        overlay_window::set_overlay_interactive(&app, false);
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
    state
        .overlay_preview
        .store(show, std::sync::atomic::Ordering::Release);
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

/// Liest die aktuelle WindowMode Einstellung (0=Windowed, 1=Borderless, 2=Fullscreen)
#[tauri::command]
fn get_game_window_mode() -> Result<u8, String> {
    let path = game_config::find_lol_config_path().map_err(|e| e.to_string())?;
    let config = game_config::parse_game_config(&path).map_err(|e| e.to_string())?;
    Ok(config.window_mode)
}

/// Setzt LoL auf Borderless Windowed Mode (WindowMode=1)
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

fn main() {
    // Initialize tracing subscriber for structured logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Starting LoL Companion");

    tauri::Builder::default()
        .manage(settings::Settings(Mutex::new(Default::default())))
        .manage(storage::Storage::default())
        .manage(state::AppState::default())
        .manage(recommendations::RecCache::default())
        .manage(mayhem::MayhemTiers::default())
        .manage(augment_provider::AugmentTierCache::default())
        .manage(augment_overlay::AugmentOverlay::default())
        .manage::<data_dragon::ChampMap>(Default::default())
        .invoke_handler(tauri::generate_handler![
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
                }
            });

            let mut loaded = settings::load(app.handle());
            if loaded.loadscreen_live_only && !loaded.loadscreen_live {
                loaded.loadscreen_live_only = false;
                settings::save(app.handle(), loaded).map_err(std::io::Error::other)?;
            }
            *app.state::<settings::Settings>().0.lock_recover() = loaded;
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
