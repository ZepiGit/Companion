//! Tauri command wrappers for the logic in `companion-backend`.
//!
//! `companion-backend` must not depend on Tauri, so each command lives there
//! as a plain function over a `Backend` view or the backend `Handle`. The
//! wrappers below keep the command names, arguments and return types the
//! webviews call; they only assemble the view or fetch the handle from the
//! managed states and pass it on. Registered in `main.rs` (`generate_handler!`).

use crate::host;
use companion_backend::augment_overlay::{self, AugmentOverlay};
use companion_backend::augment_provider::{self, AugmentTierCache};
use companion_backend::backend::Backend;
use companion_backend::data_dragon::ChampMap;
use companion_backend::draft_intel::{self, DraftIntel};
use companion_backend::events::EventBus;
use companion_backend::fetch::ReqwestFetch;
use companion_backend::game_watcher;
use companion_backend::hold_keys;
use companion_backend::image_cache;
use companion_backend::jungle_route::{
    self, JungleRouteCache, JungleRouteResponse, JungleRouteSide,
};
use companion_backend::jungle_tracker::{self, JungleTracker};
use companion_backend::match_history;
use companion_backend::mayhem::{self, MayhemTiers};
use companion_backend::native_overlay_bridge::{self, MinimapFrame, NativeOverlayBridge};
use companion_backend::overlay_windows::NativeWindows;
use companion_backend::pick_advisor;
use companion_backend::recommendations::{self, RecCache};
use companion_backend::relic_tracker::RelicTracker;
use companion_backend::riot_api;
use companion_backend::settings::Settings;
use companion_backend::state::AppState;
use companion_backend::static_data;
use companion_backend::storage::{
    parse_settings_export, redacted_snapshot, Storage, EXPORT_VERSION,
};
use companion_backend::updates;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager, State, WebviewWindow};

/// The backend handle over the managed states. Every state is registered
/// before the first command runs (builder chain and setup hook), so the
/// lookups cannot panic at runtime.
pub(crate) fn backend(app: &AppHandle) -> Backend<'_> {
    Backend {
        state: app.state::<AppState>().inner(),
        settings: app.state::<Settings>().inner(),
        storage: app.state::<Storage>().inner(),
        events: app.state::<EventBus>().inner(),
        champions: app.state::<ChampMap>().inner(),
        rec_cache: app.state::<RecCache>().inner(),
        mayhem_tiers: app.state::<MayhemTiers>().inner(),
        augment_tiers: app.state::<AugmentTierCache>().inner(),
        jungle_route: app.state::<JungleRouteCache>().inner(),
        jungle_tracker: app.state::<JungleTracker>().inner(),
        relic_tracker: app.state::<RelicTracker>().inner(),
        native_windows: app.state::<NativeWindows>().inner(),
        augment_overlay: app.state::<AugmentOverlay>().inner(),
        native_overlay: app.state::<NativeOverlayBridge>().inner(),
    }
}

/// Automatic selection by patch, completeness, real context and sample size.
#[tauri::command]
pub async fn fetch_recommendations(
    app: AppHandle,
    slug: String,
    champion_id: i64,
    position: String,
    tier: Option<String>,
    region: Option<String>,
    mode_variant: Option<String>,
) -> Result<Value, String> {
    recommendations::fetch_recommendations(
        &backend(&app),
        slug,
        champion_id,
        position,
        tier,
        region,
        mode_variant,
    )
    .await
}

/// Recent pro matches on a champion (probuildstats.com).
#[tauri::command]
pub async fn fetch_probuilds(
    app: AppHandle,
    slug: String,
    champion_id: i64,
) -> Result<Value, String> {
    recommendations::fetch_probuilds(&backend(&app), slug, champion_id).await
}

/// Duo synergies and hard counters.
#[tauri::command]
pub async fn fetch_synergies(
    app: AppHandle,
    slug: String,
    position: String,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    recommendations::fetch_synergies(&backend(&app), slug, position, tier, region).await
}

/// Historical champion metrics for the Trends subtab of the Champions tab.
#[tauri::command]
pub async fn fetch_champion_trends(
    app: AppHandle,
    slug: String,
    position: String,
    tier: Option<String>,
    region: Option<String>,
    champion_id: Option<i64>,
) -> Result<Value, String> {
    recommendations::fetch_champion_trends(
        &backend(&app),
        slug,
        position,
        tier,
        region,
        champion_id,
    )
    .await
}

/// Tier list for a queue and role.
#[tauri::command]
pub async fn fetch_tier_list(
    app: AppHandle,
    queue: String,
    role: Option<String>,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    recommendations::fetch_tier_list(&backend(&app), queue, role, tier, region).await
}

/// Champion-specific ARAM Mayhem augment tiers.
#[tauri::command]
pub async fn fetch_mayhem_augments(
    app: AppHandle,
    slug: String,
    champion_id: i64,
) -> Result<Value, String> {
    recommendations::fetch_mayhem_augments(&backend(&app), slug, champion_id).await
}

/// Global Mayhem and Arena augment tiers; a cold-start caller waits for the
/// same refresh as the startup preload.
#[tauri::command]
pub async fn get_mayhem_tiers(app: AppHandle) -> Result<Value, String> {
    mayhem::get_mayhem_tiers(&backend(&app)).await
}

/// Per-champion augment tiers for a mode.
#[tauri::command]
pub async fn fetch_champion_augment_tiers(
    app: AppHandle,
    champion_id: i64,
    mode: String,
    mode_variant: Option<String>,
) -> Result<Value, String> {
    augment_provider::fetch_champion_augment_tiers(&backend(&app), champion_id, mode, mode_variant)
        .await
}

/// Returns the static jungle route for a champion and side. Tauri 2 requires
/// async commands with a `State<'_>` parameter to return a `Result` (E0277);
/// the provider cannot fail, so the managed cache is read through the owned
/// `AppHandle` and the response has no error channel.
#[tauri::command]
pub async fn get_jungle_route(
    app: AppHandle,
    champion_key: String,
    side: JungleRouteSide,
) -> JungleRouteResponse {
    jungle_route::get_jungle_route(&backend(&app), champion_key, side).await
}

/// Pulls match history from the LCU into the local database.
#[tauri::command]
pub async fn sync_match_history(app: AppHandle) -> Result<Value, String> {
    let backend = backend(&app);
    match_history::sync_match_history(&backend, &game_watcher::WatcherLcu(backend.state)).await
}

/// Reads filtered history from the database, newest first. `queue_id = None`
/// means all queues. Tauri camelCases the arguments, so the frontend calls
/// `invoke("get_match_history", { limit, offset, queueId })`.
#[tauri::command]
pub async fn get_match_history(
    app: AppHandle,
    limit: u32,
    offset: u32,
    queue_id: Option<u32>,
) -> Result<Value, String> {
    match_history::get_match_history(&backend(&app), limit, offset, queue_id).await
}

/// Participants of both teams for one game, from the database. `null` if
/// nothing is stored for that gameId.
#[tauri::command]
pub async fn get_match_details(app: AppHandle, game_id: i64) -> Result<Value, String> {
    match_history::get_match_details(&backend(&app), game_id).await
}

/// Profile aggregates over the stored history.
#[tauri::command]
pub async fn get_profile_stats(
    app: AppHandle,
    puuid: Option<String>,
    limit: u32,
) -> Result<Value, String> {
    match_history::get_profile_stats(&backend(&app), puuid, limit).await
}

/// Rank history for one queue, oldest first.
#[tauri::command]
pub async fn get_rank_history(
    app: AppHandle,
    puuid: String,
    queue: String,
    limit: u32,
) -> Result<Value, String> {
    match_history::get_rank_history(&backend(&app), puuid, queue, limit).await
}

/// Team traits and lane matchups from the loaded champion data.
#[tauri::command]
pub async fn get_draft_intel(
    app: AppHandle,
    my_champion_id: i64,
    ally_ids: Vec<i64>,
    enemy_ids: Vec<i64>,
) -> DraftIntel {
    draft_intel::get_draft_intel(&backend(&app), my_champion_id, ally_ids, enemy_ids).await
}

/// Top pick suggestions for the current champ select, before the player's own
/// pick.
#[tauri::command]
pub async fn get_pick_suggestions(
    app: AppHandle,
    enemy_ids: Vec<i64>,
    position: Option<String>,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    pick_advisor::get_pick_suggestions(&backend(&app), enemy_ids, position, tier, region).await
}

/// Match-V5 backfill from the Riot web API into the local database.
#[tauri::command]
pub async fn riot_backfill(
    app: AppHandle,
    region: String,
    count: Option<u32>,
) -> Result<Value, String> {
    riot_api::riot_backfill(&backend(&app), region, count).await
}

/// V5 timeline of a match for the gold curve view.
#[tauri::command]
pub async fn get_match_v5_timeline(app: AppHandle, game_id: i64) -> Result<Option<Value>, String> {
    riot_api::get_match_v5_timeline(&backend(&app), game_id).await
}

/// Full summoner profile for the profile view; `null` while the client is not
/// connected. The current rank is logged as a snapshot.
#[tauri::command]
pub async fn get_profile(app: AppHandle) -> Option<Value> {
    game_watcher::get_profile(&backend(&app)).await
}

/// Detail data for one match from the LCU.
#[tauri::command]
pub async fn get_match_detail(app: AppHandle, game_id: i64) -> Option<Value> {
    game_watcher::get_match_detail(&backend(&app), game_id).await
}

/// Item and skill timeline of a match from the LCU.
#[tauri::command]
pub async fn get_match_timeline(app: AppHandle, game_id: i64) -> Option<Value> {
    game_watcher::get_match_timeline(&backend(&app), game_id).await
}

/// Searches another summoner by Riot ID or name.
#[tauri::command]
pub async fn search_summoner(app: AppHandle, query: String) -> Option<Value> {
    game_watcher::search_summoner(&backend(&app), query).await
}

/// Profile of another summoner by puuid.
#[tauri::command]
pub async fn get_profile_for(app: AppHandle, puuid: String) -> Option<Value> {
    game_watcher::get_profile_for(&backend(&app), puuid).await
}

/// Writes one rune page to the League client; only ever runs on the user's
/// explicit import.
#[tauri::command]
pub async fn import_runes(
    app: AppHandle,
    name: String,
    primary_style: i64,
    sub_style: i64,
    perks: Vec<i64>,
) -> Result<(), String> {
    game_watcher::import_runes(&backend(&app), name, primary_style, sub_style, perks).await
}

/// Writes the summoner spells to the League client; only ever runs on the
/// user's explicit import.
#[tauri::command]
pub async fn import_spells(app: AppHandle, spell1: i64, spell2: i64) -> Result<(), String> {
    game_watcher::import_spells(&backend(&app), spell1, spell2).await
}

/// Season ranks for the profile: current rank, previous season end and the
/// earlier seasons.
#[tauri::command]
pub async fn get_season_ranks(app: AppHandle, puuid: Option<String>) -> Value {
    game_watcher::get_season_ranks(&backend(&app), puuid).await
}

/// The account's collection: skins, icons, ward skins and emotes.
#[tauri::command]
pub async fn get_collection(app: AppHandle, puuid: Option<String>, catalog: Option<bool>) -> Value {
    game_watcher::get_collection(&backend(&app), puuid, catalog).await
}

/// Loads a collection image from the CDragon CDN as a data URI.
#[tauri::command]
pub async fn get_collection_asset(app: AppHandle, url: String) -> Result<String, String> {
    game_watcher::get_collection_asset(&backend(&app), url).await
}

/// Replaces the keys the hold-key poller watches.
#[tauri::command]
pub fn set_monitored_keys(state: State<'_, AppState>, keys: Vec<String>) {
    hold_keys::set_monitored_keys(&state, keys);
}

/// Minimap timers from the overlay window for the native overlay bridge.
#[tauri::command]
pub fn publish_native_overlay_minimap(
    window: WebviewWindow,
    app: AppHandle,
    bridge: State<'_, NativeOverlayBridge>,
    frame: MinimapFrame,
) -> Result<(), String> {
    native_overlay_bridge::publish_native_overlay_minimap(
        window.label(),
        &host::handle(&app),
        &bridge,
        frame,
    )
}

#[tauri::command]
pub fn get_augment_selection_snapshot(overlay: State<'_, AugmentOverlay>) -> Value {
    augment_overlay::get_augment_selection_snapshot(&overlay)
}

/// Mirrors the frontend "Augments" switch. Nothing is captured without it.
#[tauri::command]
pub fn set_augment_overlay_enabled(
    app: AppHandle,
    overlay: State<'_, AugmentOverlay>,
    enabled: bool,
) {
    augment_overlay::set_augment_overlay_enabled(&host::handle(&app), &overlay, enabled);
}

#[tauri::command]
pub fn get_jungle_tracker_snapshot(tracker: State<'_, JungleTracker>) -> jungle_tracker::Snapshot {
    jungle_tracker::get_jungle_tracker_snapshot(&tracker)
}

#[tauri::command]
pub fn set_jungle_tracker_config(
    app: AppHandle,
    config: jungle_tracker::Config,
) -> Result<jungle_tracker::Snapshot, String> {
    jungle_tracker::set_jungle_tracker_config(host::handle(&app), config)
}

/// Returns only a proposal. Saving it remains an explicit user confirmation
/// through the existing minimap-calibration editor/storage path.
#[tauri::command]
pub async fn detect_jungle_tracker_calibration(
    app: AppHandle,
) -> Result<jungle_tracker::CalibrationProposal, String> {
    jungle_tracker::detect_jungle_tracker_calibration(host::handle(&app)).await
}

/// Compares the latest GitHub release with this build's version.
#[tauri::command]
pub async fn check_update() -> Option<Value> {
    updates::check_update(env!("CARGO_PKG_VERSION")).await
}

#[tauri::command]
pub fn open_release(url: String) -> Result<(), String> {
    updates::open_release(url)
}

/// Tauri command: waits for the background initialization and runs the legacy
/// import. The wait loop lives here because the initialization runs in a
/// blocking task started by `main.rs`.
#[tauri::command]
pub async fn storage_initialize(
    state: State<'_, Storage>,
    legacy_entries: BTreeMap<String, String>,
    legacy_read_succeeded: bool,
) -> Result<BTreeMap<String, String>, String> {
    // Wait for storage initialization, which runs on a background thread from main.rs.
    // Some antivirus software can block SQLite file creation for several seconds, so
    // wait up to 60 seconds (1200 * 50 ms).
    for i in 0..1200 {
        if state.is_initialized() {
            break;
        }
        if let Some(err) = state.init_error() {
            return Err(err);
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if i == 1199 {
            return Err(
                "SQLite-Speicher Time-out (wurde nach 60s nicht initialisiert)".to_string(),
            );
        }
    }
    state.import_legacy(&legacy_entries, legacy_read_succeeded)
}

/// Tauri command: writes a key on behalf of a window. The mirror goes through
/// the event bus, the same ordered path `set_owned` uses; `source_id` says
/// which window wrote, exactly as before.
#[tauri::command]
pub fn storage_set(
    bus: State<'_, EventBus>,
    state: State<'_, Storage>,
    key: String,
    value: String,
    source_id: String,
) -> Result<(), String> {
    state.set_and_publish(&bus, &key, &value, &source_id)
}

/// Tauri command: removes a key on behalf of a window, mirror as in
/// `storage_set`.
#[tauri::command]
pub fn storage_remove(
    bus: State<'_, EventBus>,
    state: State<'_, Storage>,
    key: String,
    source_id: String,
) -> Result<(), String> {
    state.remove_and_publish(&bus, &key, &source_id)
}

/// Tauri command: exports all settings (the `app_state` table) as JSON text, except
/// the secrets (SECRET_STORAGE_KEYS). The export is a shareable backup, and the Riot
/// key stays local on purpose. `app_state` is the backing store for every AppStorage
/// key, so there is no second settings store. Match and rank tables are left out on
/// purpose. They hold data, not settings.
#[tauri::command]
pub fn export_settings(state: State<'_, Storage>) -> Result<String, String> {
    let keys = state.with_connection(redacted_snapshot)?;
    let payload = serde_json::json!({
        "version": EXPORT_VERSION,
        "exportedAt": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        "keys": keys,
    });
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

/// Tauri command: restores settings from export JSON. `mode` is "merge" (overwrite only
/// the imported keys) or "replace" (empty the table, then import). Both run in ONE
/// transaction. Open windows are not changed. The next app start reads the new values.
#[tauri::command]
pub fn import_settings(
    state: State<'_, Storage>,
    json_str: String,
    mode: String,
) -> Result<Value, String> {
    let entries = parse_settings_export(&json_str)?;
    let replace = match mode.as_str() {
        "replace" => true,
        "merge" => false,
        other => return Err(format!("Import: unbekannter Modus '{other}'")),
    };
    let imported = state.import_entries(&entries, replace)?;
    Ok(serde_json::json!({ "imported": imported, "mode": mode }))
}

fn http() -> &'static ReqwestFetch {
    static HTTP: OnceLock<ReqwestFetch> = OnceLock::new();
    HTTP.get_or_init(|| ReqwestFetch::new().expect("reqwest client"))
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// One storage value as a plain string, trimmed of JSON quotes. `None` when
/// the key is absent or empty. Same read path as `ui_locale` in
/// `data_dragon.rs`: storage with a pooled connection, failing silently.
fn stored_locale(app: &AppHandle, key: &str) -> Option<String> {
    let value = app
        .state::<Storage>()
        .with_connection(|connection| {
            connection
                .query_row("SELECT value FROM app_state WHERE key = ?1", [key], |row| {
                    row.get::<_, String>(0)
                })
                .map_err(|error| error.to_string())
        })
        .ok()?;
    let trimmed = value.trim().trim_matches('"');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// The locale the catalogs load with. An explicit command argument wins. The
/// storage path reads the client locale `locale_v1` (what the `locale` event
/// stored, for example `de_DE`) first, then the UI language `uiLang_v1`
/// (`en`, `de`, ...), and `en_US` when storage has neither. That is a
/// deliberate variant of the JS `requestedLocale` (`ui/shared.js:250-252`),
/// which falls back to `navigator.language`: there is no navigator on this
/// side of the webview. Every value is normalized by
/// `static_data::map_locale`, the same mapping the `locale` event goes through.
fn locale_of(app: &AppHandle, requested: Option<String>) -> String {
    if let Some(locale) = requested.filter(|locale| !locale.is_empty()) {
        return locale;
    }
    if let Some(locale) = stored_locale(app, "locale_v1") {
        return locale;
    }
    stored_locale(app, "uiLang_v1").unwrap_or_else(|| "en_US".to_owned())
}

/// Item database for the locale. The JSON is the item table keyed by id, the
/// shape `LolData.items` has after `normalizeItemData`. With `withStatus` the
/// table travels in an envelope with the load status, and a failure's text is
/// a JSON object (`companion_ipc::payloads::catalog`); without it the answer
/// is unchanged. `allowFallback: false` (a caller that holds a table) keeps a
/// failure of the newest patch from falling back to its predecessor.
#[tauri::command]
pub async fn get_item_db(
    app: AppHandle,
    locale: Option<String>,
    with_status: Option<bool>,
    allow_fallback: Option<bool>,
    version: Option<String>,
    fallback_version: Option<String>,
) -> Result<Value, String> {
    let dir = data_dir(&app)?;
    let locale = locale_of(&app, locale);
    static_data::item_db_answer(
        http(),
        &dir,
        &locale,
        std::time::Instant::now,
        with_status == Some(true),
        allow_fallback != Some(false),
        static_data::LoadPatch::of(version.as_deref(), fallback_version.as_deref()),
    )
    .await
}

/// Champion, rune and summoner-spell catalogs for the locale; `withStatus`
/// adds the load status as in [`get_item_db`].
#[tauri::command]
pub async fn get_static_meta(
    app: AppHandle,
    locale: Option<String>,
    with_status: Option<bool>,
    allow_fallback: Option<bool>,
    version: Option<String>,
    fallback_version: Option<String>,
) -> Result<Value, String> {
    let dir = data_dir(&app)?;
    let locale = locale_of(&app, locale);
    static_data::static_meta_answer(
        http(),
        &dir,
        &locale,
        std::time::Instant::now,
        with_status == Some(true),
        allow_fallback != Some(false),
        static_data::LoadPatch::of(version.as_deref(), fallback_version.as_deref()),
    )
    .await
}

/// `LolData.loadVersion()`: the newest patch of the Data Dragon manifest, its
/// state and when it is checked again (`companion_ipc::payloads::catalog`).
/// App and overlay ask it before a catalog load and name the patch to load
/// (`version`), as `load` and `loadMeta` await it before they build their
/// key.
#[tauri::command]
pub async fn get_data_dragon_version() -> Result<Value, String> {
    static_data::manifest_answer(http(), std::time::Instant::now).await
}

/// Image bytes for an allowlisted https URL, standard base64. A foreign host
/// or `http://` is an error and makes no request.
#[tauri::command]
pub async fn get_image(app: AppHandle, url: String) -> Result<String, String> {
    let dir = data_dir(&app)?;
    let bytes = image_cache::get(http(), &dir, &url)
        .await
        .map_err(|error| error.to_string())?;
    Ok(image_cache::encode_base64(&bytes))
}
