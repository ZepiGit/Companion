//! Tauri command wrappers for the logic in `companion-backend`.
//!
//! `companion-backend` must not depend on Tauri, so each command lives there
//! as a plain `async fn` over a `Backend` handle. The wrappers below keep the
//! command names, arguments and return types the webviews call; they only
//! assemble the handle from the managed states and pass it on. Registered in
//! `main.rs` (`generate_handler!`).

use companion_backend::augment_provider::{self, AugmentTierCache};
use companion_backend::backend::Backend;
use companion_backend::data_dragon::ChampMap;
use companion_backend::draft_intel::{self, DraftIntel};
use companion_backend::events::EventBus;
use companion_backend::game_watcher;
use companion_backend::jungle_route::{
    self, JungleRouteCache, JungleRouteResponse, JungleRouteSide,
};
use companion_backend::match_history;
use companion_backend::mayhem::{self, MayhemTiers};
use companion_backend::pick_advisor;
use companion_backend::recommendations::{self, RecCache};
use companion_backend::riot_api;
use companion_backend::settings::Settings;
use companion_backend::state::AppState;
use companion_backend::storage::Storage;
use serde_json::Value;
use tauri::{AppHandle, Manager};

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
