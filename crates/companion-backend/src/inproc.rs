//! The in-process backend: [`companion_ipc::backend::Backend`] implemented
//! directly on the backend modules, without Tauri and without a pipe.
//!
//! `invoke` is one exhaustive `match` over [`CommandName`]. Each arm binds the
//! JSON arguments to its own struct, whose fields are camelCase on the wire:
//! Tauri renames Rust parameters (`champion_id`) to camelCase (`championId`) by
//! default, and `#[serde(rename_all = "camelCase")]` reproduces exactly that.
//! The match has no wildcard, so a command added to `companion-ipc` does not
//! compile here until it is wired.
//!
//! A shell with its own windows builds its own [`Host`] around
//! [`StandaloneParts`]; [`InProcBackend::headless`] is the host without any
//! window, which is also what a non-Windows build and the tests use.

use crate::augment_provider::{self, AugmentTierCache};
use crate::backend::{Backend as BackendView, BackendParts};
use crate::data_dragon::ChampMap;
use crate::draft_intel;
use crate::fetch::ReqwestFetch;
use crate::game_config;
use crate::game_watcher;
use crate::host::{Handle, Host, LoadingTarget, LoadingTargetProbe, LoadscreenWindow, RectPx};
use crate::image_cache;
use crate::jungle_route::{self, JungleRouteCache, JungleRouteSide};
use crate::jungle_tracker::{self, JungleTracker};
use crate::loadscreen_manager;
use crate::lock_ext::LockExt;
use crate::match_history;
use crate::mayhem::{self, MayhemTiers};
use crate::overlay_window;
use crate::overlay_windows::{NativeWindows, OverlayWindows};
use crate::pick_advisor;
use crate::recommendations::{self, RecCache};
use crate::relic_tracker::{self, RelicTimersSnapshot, RelicTracker};
use crate::riot_api;
use crate::settings::{self, OverlayPos};
use crate::state::{AppState, OverlayControl};
use crate::static_data;
use crate::storage::{parse_settings_export, redacted_snapshot, EXPORT_VERSION};
use crate::updates;
use companion_ipc::backend::Backend;
use companion_ipc::protocol::WindowTarget;
use companion_ipc::{
    AppEvent, CommandName, EventName, StorageInitializeArgs, StorageRemoveArgs, StorageSetArgs,
};
use futures_util::Stream;
use serde::de::{self, DeserializeOwned, Deserializer, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use tokio::sync::broadcast::{self, error::RecvError};

/// Every state the backend owns when no shell manages it. The shell builds the
/// same states one by one and registers them with Tauri; this is the owned form.
#[derive(Default)]
pub struct StandaloneParts {
    pub core: BackendParts,
    pub champions: ChampMap,
    pub rec_cache: RecCache,
    pub mayhem_tiers: MayhemTiers,
    pub augment_tiers: AugmentTierCache,
    pub jungle_route: JungleRouteCache,
    pub jungle_tracker: JungleTracker,
    pub relic_tracker: RelicTracker,
    pub native_windows: NativeWindows,
    #[cfg(windows)]
    pub augment_overlay: crate::augment_overlay::AugmentOverlay,
    #[cfg(windows)]
    pub native_overlay: crate::native_overlay_bridge::NativeOverlayBridge,
}

impl StandaloneParts {
    /// The borrowed view the command logic works on.
    pub fn backend(&self) -> BackendView<'_> {
        BackendView {
            state: &self.core.state,
            settings: &self.core.settings,
            storage: &self.core.storage,
            events: &self.core.events,
            champions: &self.champions,
            rec_cache: &self.rec_cache,
            mayhem_tiers: &self.mayhem_tiers,
            augment_tiers: &self.augment_tiers,
            jungle_route: &self.jungle_route,
            jungle_tracker: &self.jungle_tracker,
            relic_tracker: &self.relic_tracker,
            native_windows: &self.native_windows,
            #[cfg(windows)]
            augment_overlay: &self.augment_overlay,
            #[cfg(windows)]
            native_overlay: &self.native_overlay,
        }
    }
}

/// A shell window that does not exist: the headless host has no window of its
/// own, so the window logic finds nothing to show, hide or place. The overlay
/// process's windows (`NativeWindows`) are the only ones left.
struct NoWindow;

impl OverlayWindows for NoWindow {
    fn exists(&self) -> bool {
        false
    }
    fn is_visible(&self) -> Option<bool> {
        None
    }
    fn outer_position(&self) -> Option<(i32, i32)> {
        None
    }
    fn outer_size(&self) -> Option<(u32, u32)> {
        None
    }
    fn set_position(&self, _x: i32, _y: i32) {}
    fn set_size(&self, _width: u32, _height: u32) {}
    fn set_focusable(&self, _focusable: bool) {}
    fn set_ignore_cursor_events(&self, _ignore: bool) {}
    fn show(&self) {}
    fn hide(&self) {}
    fn reassert_topmost(&self) {}
    fn hwnd(&self, _target: WindowTarget) -> Option<isize> {
        None
    }
    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
        None
    }
}

impl LoadscreenWindow for NoWindow {
    fn probe_loading_target(&self, _previous: Option<LoadingTarget>) -> LoadingTargetProbe {
        LoadingTargetProbe::Unknown
    }
    fn exists(&self) -> bool {
        false
    }
    fn outer_position(&self) -> Option<(i32, i32)> {
        None
    }
    fn inner_size(&self) -> Option<(u32, u32)> {
        None
    }
    fn outer_size(&self) -> Option<(u32, u32)> {
        None
    }
    fn is_visible(&self) -> Option<bool> {
        None
    }
    fn set_position(&self, _x: i32, _y: i32) {}
    fn set_size(&self, _width: u32, _height: u32) {}
    fn set_ignore_cursor_events(&self, _ignore: bool) {}
    fn show(&self) -> Result<(), String> {
        Ok(())
    }
    fn hide(&self) {}
    fn reassert_topmost(&self) {}
    fn reassert_hardening(&self) {}
}

/// The host without windows and without the Win32 probes: every probe answers
/// "no game window", every window call does nothing. Its main-thread jobs run
/// on the blocking pool, since no thread owns windows.
struct HeadlessHost {
    parts: StandaloneParts,
    cache_dir: PathBuf,
    runtime: tokio::runtime::Handle,
    window: NoWindow,
}

impl Host for HeadlessHost {
    fn backend(&self) -> BackendView<'_> {
        self.parts.backend()
    }

    fn shell_loadscreen_window(&self) -> &dyn LoadscreenWindow {
        &self.window
    }

    fn shell_overlay_window(&self) -> &dyn OverlayWindows {
        &self.window
    }

    fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String> {
        self.runtime.spawn_blocking(job);
        Ok(())
    }

    fn on_app_storage_changed_boxed(&self, handler: Box<dyn Fn(&str) + Send + Sync>) {
        // Subscribed before the task exists, like `spawn_forwarder`: a storage
        // write right after this call must not slip past the handler.
        let mut receiver = self.parts.core.events.subscribe();
        self.runtime.spawn(async move {
            loop {
                match receiver.recv().await {
                    Ok(event) if event.name == EventName::AppStorageChanged => {
                        handler(event.payload.get());
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }

    fn app_cache_dir(&self) -> Result<PathBuf, String> {
        Ok(self.cache_dir.clone())
    }

    fn reset_fullscreen_hint(&self) {}

    fn league_game_is_foreground(&self) -> bool {
        false
    }

    fn reassert_and_check(&self) -> bool {
        false
    }

    fn reassert_hardening(&self) {}

    fn league_game_pid(&self) -> Option<u32> {
        None
    }

    fn league_game_client_bounds(&self) -> Option<RectPx> {
        None
    }

    fn league_monitor_rect(&self) -> Option<RectPx> {
        None
    }
}

/// The backend as the UI of the same process sees it: commands by name, events
/// as a stream.
pub struct InProcBackend {
    handle: Handle,
    config_dir: PathBuf,
    app_version: String,
}

impl InProcBackend {
    /// A backend over an existing handle. `config_dir` holds `settings.json`,
    /// `state.sqlite3` and the static-data caches; `app_version` is what the
    /// update check compares the latest release with.
    pub fn new(handle: Handle, config_dir: PathBuf, app_version: impl Into<String>) -> Self {
        Self {
            handle,
            config_dir,
            app_version: app_version.into(),
        }
    }

    /// A backend that owns its states and has no windows (see [`HeadlessHost`]).
    /// Tasks run on `runtime`.
    pub fn headless(
        config_dir: PathBuf,
        cache_dir: PathBuf,
        app_version: impl Into<String>,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        let host = HeadlessHost {
            parts: StandaloneParts::default(),
            cache_dir,
            runtime: runtime.clone(),
            window: NoWindow,
        };
        Self::new(Handle::new(host, runtime), config_dir, app_version)
    }

    /// The handle the background tasks and the window logic work through.
    pub fn handle(&self) -> &Handle {
        &self.handle
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }
}

impl Backend for InProcBackend {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        let args = match args {
            Value::Object(_) => args,
            Value::Null => json!({}),
            _ => {
                return Err(format!(
                    "invalid args for command `{cmd}`: arguments must be a JSON object"
                ))
            }
        };
        self.dispatch(cmd, args).await
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        EventStream::new(self.handle.backend().events.subscribe())
    }
}

// The wire shape of every command's arguments. Optional parameters are
// `Option`, which accepts a missing key as well as `null`, as Tauri does.

#[derive(Deserialize)]
struct NoArgs {}

#[derive(Deserialize)]
struct EnabledArgs {
    enabled: bool,
}

#[derive(Deserialize)]
struct EnableArgs {
    enable: bool,
}

#[derive(Deserialize)]
struct ShowArgs {
    show: bool,
}

#[derive(Deserialize)]
struct KeysArgs {
    keys: Vec<String>,
}

#[cfg(windows)]
type MinimapFrame = crate::native_overlay_bridge::MinimapFrame;
/// The native overlay bridge exists on Windows only; the frame is not
/// interpreted elsewhere.
#[cfg(not(windows))]
type MinimapFrame = Value;

#[derive(Deserialize)]
struct FrameArgs {
    frame: MinimapFrame,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportRunesArgs {
    name: String,
    primary_style: i64,
    sub_style: i64,
    perks: Vec<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportSpellsArgs {
    spell1: i64,
    spell2: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FetchChampionAugmentTiersArgs {
    champion_id: i64,
    mode: String,
    mode_variant: Option<String>,
}

#[derive(Deserialize)]
struct JungleConfigArgs {
    config: jungle_tracker::Config,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JungleRouteArgs {
    champion_key: String,
    side: JungleRouteSide,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameIdArgs {
    game_id: i64,
}

#[derive(Deserialize)]
struct QueryArgs {
    query: String,
}

#[derive(Deserialize)]
struct PuuidArgs {
    puuid: String,
}

#[derive(Deserialize)]
struct OptionalPuuidArgs {
    puuid: Option<String>,
}

#[derive(Deserialize)]
struct CollectionArgs {
    puuid: Option<String>,
    catalog: Option<bool>,
}

#[derive(Deserialize)]
struct UrlArgs {
    url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MatchHistoryArgs {
    limit: u32,
    offset: u32,
    queue_id: Option<u32>,
}

#[derive(Deserialize)]
struct ProfileStatsArgs {
    puuid: Option<String>,
    limit: u32,
}

#[derive(Deserialize)]
struct RankHistoryArgs {
    puuid: String,
    queue: String,
    limit: u32,
}

#[derive(Deserialize)]
struct RiotBackfillArgs {
    region: String,
    count: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FetchRecommendationsArgs {
    slug: String,
    champion_id: i64,
    position: String,
    tier: Option<String>,
    region: Option<String>,
    mode_variant: Option<String>,
}

#[derive(Deserialize)]
struct FetchSynergiesArgs {
    slug: String,
    position: String,
    tier: Option<String>,
    region: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FetchChampionTrendsArgs {
    slug: String,
    position: String,
    tier: Option<String>,
    region: Option<String>,
    champion_id: Option<i64>,
}

#[derive(Deserialize)]
struct FetchTierListArgs {
    queue: String,
    role: Option<String>,
    tier: Option<String>,
    region: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SlugChampionArgs {
    slug: String,
    champion_id: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftIntelArgs {
    my_champion_id: i64,
    ally_ids: Vec<i64>,
    enemy_ids: Vec<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PickSuggestionsArgs {
    enemy_ids: Vec<i64>,
    position: Option<String>,
    tier: Option<String>,
    region: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportSettingsArgs {
    json_str: String,
    mode: String,
}

#[derive(Deserialize)]
struct LocaleArgs {
    locale: Option<String>,
}

/// Binds the JSON arguments of `cmd` to its argument struct. The message has
/// the shape Tauri gives for a refused argument (`invalid args ...`), so the UI
/// reads an argument error the same way in both backends.
fn bind<T: DeserializeOwned>(cmd: CommandName, args: Value) -> Result<T, String> {
    serde_json::from_value(args)
        .map_err(|error| format!("invalid args for command `{cmd}`: {error}"))
}

/// The unit result of a command, which Tauri serializes as `null`.
fn unit() -> Result<Value, String> {
    Ok(Value::Null)
}

fn json_of(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

impl InProcBackend {
    async fn dispatch(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        use CommandName as C;
        let handle = &self.handle;
        let backend = handle.backend();
        match cmd {
            // Overlay and window
            C::GetOverlayControl => json_of(backend.state.overlay_snapshot()),
            C::SetOverlayControl => {
                let EnabledArgs { enabled } = bind(cmd, args)?;
                json_of(self.set_overlay_control(enabled)?)
            }
            C::SetOverlayMoveMode => {
                let EnableArgs { enable } = bind(cmd, args)?;
                self.set_overlay_move_mode(enable);
                unit()
            }
            C::PreviewOverlay => {
                let ShowArgs { show } = bind(cmd, args)?;
                self.preview_overlay(show);
                unit()
            }
            C::SetMonitoredKeys => {
                let KeysArgs { keys } = bind(cmd, args)?;
                set_monitored_keys(backend.state, keys);
                unit()
            }
            C::PublishNativeOverlayMinimap => {
                let FrameArgs { frame } = bind(cmd, args)?;
                self.publish_native_overlay_minimap(frame)?;
                unit()
            }
            C::SetLoadscreenEnabled => {
                let EnableArgs { enable } = bind(cmd, args)?;
                self.set_loadscreen_enabled(enable)?;
                unit()
            }
            C::GetLoadscreenEnabled => json_of(backend.state.loadscreen_on.load(Ordering::Relaxed)),
            C::SetLoadscreenLiveEnabled => {
                let EnableArgs { enable } = bind(cmd, args)?;
                self.set_loadscreen_live_enabled(enable)?;
                unit()
            }
            C::GetLoadscreenLiveEnabled => {
                json_of(backend.state.loadscreen_live.load(Ordering::Acquire))
            }
            C::GetLoadscreenLiveOnlyEnabled => json_of(
                backend.state.loadscreen_live.load(Ordering::Acquire)
                    && backend.state.loadscreen_live_only.load(Ordering::Acquire),
            ),
            C::SetLoadscreenLiveOnlyEnabled => {
                let EnableArgs { enable } = bind(cmd, args)?;
                self.set_loadscreen_live_only_enabled(enable)?;
                unit()
            }
            C::ReplayRuntimeSnapshot => {
                crate::host::replay_runtime_snapshot(handle)?;
                unit()
            }
            // Game configuration (opt-in)
            C::CheckGameConfig => json_of(game_config::find_lol_config_path().is_ok()),
            C::GetGameWindowMode => {
                let path = game_config::find_lol_config_path().map_err(|e| e.to_string())?;
                let config = game_config::parse_game_config(&path).map_err(|e| e.to_string())?;
                json_of(config.window_mode)
            }
            C::SetBorderlessWindowed => json_of(
                game_config::set_borderless_windowed()
                    .await
                    .map_err(|e| e.to_string())?,
            ),
            C::RestoreGameConfig => {
                game_config::restore_original_config().map_err(|e| e.to_string())?;
                unit()
            }
            C::ImportRunes => {
                let a: ImportRunesArgs = bind(cmd, args)?;
                game_watcher::import_runes(&backend, a.name, a.primary_style, a.sub_style, a.perks)
                    .await?;
                unit()
            }
            C::ImportSpells => {
                let a: ImportSpellsArgs = bind(cmd, args)?;
                game_watcher::import_spells(&backend, a.spell1, a.spell2).await?;
                unit()
            }
            // Tracker
            C::GetAugmentSelectionSnapshot => Ok(self.augment_selection_snapshot()),
            C::SetAugmentOverlayEnabled => {
                let EnabledArgs { enabled } = bind(cmd, args)?;
                self.set_augment_overlay_enabled(enabled);
                unit()
            }
            C::FetchChampionAugmentTiers => {
                let a: FetchChampionAugmentTiersArgs = bind(cmd, args)?;
                augment_provider::fetch_champion_augment_tiers(
                    &backend,
                    a.champion_id,
                    a.mode,
                    a.mode_variant,
                )
                .await
            }
            C::GetJungleTrackerSnapshot => json_of(jungle_tracker::get_jungle_tracker_snapshot(
                backend.jungle_tracker,
            )),
            C::SetJungleTrackerConfig => {
                let JungleConfigArgs { config } = bind(cmd, args)?;
                json_of(jungle_tracker::set_jungle_tracker_config(
                    handle.clone(),
                    config,
                )?)
            }
            C::DetectJungleTrackerCalibration => {
                json_of(jungle_tracker::detect_jungle_tracker_calibration(handle.clone()).await?)
            }
            C::GetJungleRoute => {
                let JungleRouteArgs { champion_key, side } = bind(cmd, args)?;
                json_of(jungle_route::get_jungle_route(&backend, champion_key, side).await)
            }
            C::GetRelicTimersSnapshot => {
                json_of(relic_tracker::get_snapshot(backend.relic_tracker))
            }
            C::SetRelicTrackerEnabled => {
                let EnabledArgs { enabled } = bind(cmd, args)?;
                let snapshot = relic_tracker::set_enabled(handle, enabled)?;
                relic_tracker::publish_relic_snapshot(handle, &snapshot);
                json_of(snapshot)
            }
            // Profile and history
            C::GetProfile => json_of(game_watcher::get_profile(&backend).await),
            C::GetMatchDetail => {
                let GameIdArgs { game_id } = bind(cmd, args)?;
                json_of(game_watcher::get_match_detail(&backend, game_id).await)
            }
            C::GetMatchTimeline => {
                let GameIdArgs { game_id } = bind(cmd, args)?;
                json_of(game_watcher::get_match_timeline(&backend, game_id).await)
            }
            C::SearchSummoner => {
                let QueryArgs { query } = bind(cmd, args)?;
                json_of(game_watcher::search_summoner(&backend, query).await)
            }
            C::GetProfileFor => {
                let PuuidArgs { puuid } = bind(cmd, args)?;
                json_of(game_watcher::get_profile_for(&backend, puuid).await)
            }
            C::GetSeasonRanks => {
                let OptionalPuuidArgs { puuid } = bind(cmd, args)?;
                Ok(game_watcher::get_season_ranks(&backend, puuid).await)
            }
            C::GetCollection => {
                let CollectionArgs { puuid, catalog } = bind(cmd, args)?;
                Ok(game_watcher::get_collection(&backend, puuid, catalog).await)
            }
            C::GetCollectionAsset => {
                let UrlArgs { url } = bind(cmd, args)?;
                json_of(game_watcher::get_collection_asset(&backend, url).await?)
            }
            C::SyncMatchHistory => {
                match_history::sync_match_history(
                    &backend,
                    &game_watcher::WatcherLcu(backend.state),
                )
                .await
            }
            C::GetMatchHistory => {
                let a: MatchHistoryArgs = bind(cmd, args)?;
                match_history::get_match_history(&backend, a.limit, a.offset, a.queue_id).await
            }
            C::GetMatchDetails => {
                let GameIdArgs { game_id } = bind(cmd, args)?;
                match_history::get_match_details(&backend, game_id).await
            }
            C::GetProfileStats => {
                let ProfileStatsArgs { puuid, limit } = bind(cmd, args)?;
                match_history::get_profile_stats(&backend, puuid, limit).await
            }
            C::GetRankHistory => {
                let a: RankHistoryArgs = bind(cmd, args)?;
                match_history::get_rank_history(&backend, a.puuid, a.queue, a.limit).await
            }
            C::RiotBackfill => {
                let RiotBackfillArgs { region, count } = bind(cmd, args)?;
                riot_api::riot_backfill(&backend, region, count).await
            }
            C::GetMatchV5Timeline => {
                let GameIdArgs { game_id } = bind(cmd, args)?;
                json_of(riot_api::get_match_v5_timeline(&backend, game_id).await?)
            }
            // Recommendations and draft
            C::FetchRecommendations => {
                let a: FetchRecommendationsArgs = bind(cmd, args)?;
                recommendations::fetch_recommendations(
                    &backend,
                    a.slug,
                    a.champion_id,
                    a.position,
                    a.tier,
                    a.region,
                    a.mode_variant,
                )
                .await
            }
            C::FetchSynergies => {
                let a: FetchSynergiesArgs = bind(cmd, args)?;
                recommendations::fetch_synergies(&backend, a.slug, a.position, a.tier, a.region)
                    .await
            }
            C::FetchChampionTrends => {
                let a: FetchChampionTrendsArgs = bind(cmd, args)?;
                recommendations::fetch_champion_trends(
                    &backend,
                    a.slug,
                    a.position,
                    a.tier,
                    a.region,
                    a.champion_id,
                )
                .await
            }
            C::FetchTierList => {
                let a: FetchTierListArgs = bind(cmd, args)?;
                recommendations::fetch_tier_list(&backend, a.queue, a.role, a.tier, a.region).await
            }
            C::FetchProbuilds => {
                let SlugChampionArgs { slug, champion_id } = bind(cmd, args)?;
                recommendations::fetch_probuilds(&backend, slug, champion_id).await
            }
            C::FetchMayhemAugments => {
                let SlugChampionArgs { slug, champion_id } = bind(cmd, args)?;
                recommendations::fetch_mayhem_augments(&backend, slug, champion_id).await
            }
            C::GetMayhemTiers => mayhem::get_mayhem_tiers(&backend).await,
            C::GetDraftIntel => {
                let a: DraftIntelArgs = bind(cmd, args)?;
                json_of(
                    draft_intel::get_draft_intel(
                        &backend,
                        a.my_champion_id,
                        a.ally_ids,
                        a.enemy_ids,
                    )
                    .await,
                )
            }
            C::GetPickSuggestions => {
                let a: PickSuggestionsArgs = bind(cmd, args)?;
                pick_advisor::get_pick_suggestions(
                    &backend,
                    a.enemy_ids,
                    a.position,
                    a.tier,
                    a.region,
                )
                .await
            }
            // App, updates, storage
            C::CheckUpdate => json_of(updates::check_update(&self.app_version).await),
            C::OpenRelease => {
                let UrlArgs { url } = bind(cmd, args)?;
                updates::open_release(url)?;
                unit()
            }
            C::StorageInitialize => {
                let a: StorageInitializeArgs = bind(cmd, args)?;
                json_of(self.storage_initialize(a).await?)
            }
            C::StorageSet => {
                let a: StorageSetArgs = bind(cmd, args)?;
                backend
                    .storage
                    .set_and_publish(backend.events, &a.key, &a.value, &a.source_id)?;
                unit()
            }
            C::StorageRemove => {
                let a: StorageRemoveArgs = bind(cmd, args)?;
                backend
                    .storage
                    .remove_and_publish(backend.events, &a.key, &a.source_id)?;
                unit()
            }
            C::ExportSettings => {
                let keys = backend.storage.with_connection(redacted_snapshot)?;
                let payload = json!({
                    "version": EXPORT_VERSION,
                    "exportedAt": std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0),
                    "keys": keys,
                });
                json_of(serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?)
            }
            C::ImportSettings => {
                let ImportSettingsArgs { json_str, mode } = bind(cmd, args)?;
                let entries = parse_settings_export(&json_str)?;
                let replace = match mode.as_str() {
                    "replace" => true,
                    "merge" => false,
                    other => return Err(format!("Import: unbekannter Modus '{other}'")),
                };
                let imported = backend.storage.import_entries(&entries, replace)?;
                Ok(json!({ "imported": imported, "mode": mode }))
            }
            // Static catalogs
            C::GetItemDb => {
                let LocaleArgs { locale } = bind(cmd, args)?;
                let locale = self.locale_of(locale);
                let db = static_data::item_db(
                    http(),
                    &self.data_dir()?,
                    &locale,
                    std::time::Instant::now,
                )
                .await
                .map_err(|error| error.to_string())?;
                json_of(db.items())
            }
            C::GetStaticMeta => {
                let LocaleArgs { locale } = bind(cmd, args)?;
                let locale = self.locale_of(locale);
                let meta = static_data::static_meta(
                    http(),
                    &self.data_dir()?,
                    &locale,
                    std::time::Instant::now,
                )
                .await
                .map_err(|error| error.to_string())?;
                json_of(meta)
            }
            C::GetImage => {
                let UrlArgs { url } = bind(cmd, args)?;
                let bytes = image_cache::get(http(), &self.data_dir()?, &url)
                    .await
                    .map_err(|error| error.to_string())?;
                json_of(image_cache::encode_base64(&bytes))
            }
        }
    }

    /// Drag mode: shows the overlay and makes it interactive, restores
    /// click-through when it ends. The panels keep their own positions; this
    /// only toggles visibility, click-through and the move-mode event.
    fn set_overlay_move_mode(&self, enable: bool) {
        let handle = &self.handle;
        let state = handle.backend().state;
        let enable = state.set_overlay_move(enable);
        if enable {
            overlay_window::show_overlay(handle);
            overlay_window::set_overlay_interactive(handle);
            self.publish(EventName::MoveMode, json!({ "on": true }));
        } else {
            overlay_window::set_overlay_interactive(handle);
            self.publish(EventName::MoveMode, json!({ "on": false }));
            if !state.overlay_preview.load(Ordering::Acquire)
                && !(game_watcher::in_game(state) && handle.league_game_is_foreground())
            {
                overlay_window::hide_overlay(handle);
            }
        }
    }

    fn preview_overlay(&self, show: bool) {
        let handle = &self.handle;
        let state = handle.backend().state;
        let show = state.set_overlay_preview(show);
        if show {
            overlay_window::show_overlay(handle);
        } else if !state.overlay_move_mode.load(Ordering::Acquire)
            && !(game_watcher::in_game(state) && handle.league_game_is_foreground())
        {
            overlay_window::hide_overlay(handle);
        }
    }

    /// Save first, then update the single runtime source. A write error leaves
    /// the window, revision and switch unchanged.
    fn set_overlay_control(&self, enabled: bool) -> Result<OverlayControl, String> {
        let handle = &self.handle;
        let backend = handle.backend();
        let mut guard = backend.settings.0.lock_recover();
        let (snapshot, relic) = persist_overlay_control(
            backend.state,
            backend.relic_tracker,
            &mut guard,
            enabled,
            |desired| settings::save(&self.config_dir, desired),
        )?;
        // Invalidate while the change is still serialized. A quick off/on must
        // not end the previous session only after the new one has started.
        let selection = if enabled {
            None
        } else {
            self.stop_augment_overlay()
        };
        let jungle = (!enabled).then(|| jungle_tracker::stop(handle));
        if !enabled {
            handle.native_overlay_invalidate();
        }
        drop(guard);
        if let Some(jungle) = jungle {
            self.publish(EventName::JungleTracker, jungle);
        }
        if let Some(relic) = relic {
            relic_tracker::publish_relic_snapshot(handle, &relic);
        }
        self.publish(EventName::OverlayControl, snapshot);
        if let Some(selection) = selection {
            self.publish(EventName::AugmentSelection, selection);
        }
        if !enabled {
            self.publish(EventName::MoveMode, json!({ "on": false }));
            overlay_window::set_overlay_interactive(handle);
            overlay_window::hide_overlay(handle);
        } else if backend.state.in_game.load(Ordering::Acquire) {
            overlay_window::show_overlay(handle);
        }
        self.sync_loading_settings();
        Ok(snapshot)
    }

    /// Turns the loading-screen overlay on or off (persisted). The runtime
    /// value lives in `AppState`; `settings.json` is only its persisted form, so
    /// both are written here and nowhere else.
    fn set_loadscreen_enabled(&self, enable: bool) -> Result<(), String> {
        let backend = self.handle.backend();
        let mut guard = backend.settings.0.lock_recover();
        let mut desired = *guard;
        desired.loadscreen = enable;
        settings::save(&self.config_dir, desired)?;
        *guard = desired;
        backend.state.loadscreen_on.store(enable, Ordering::Release);
        drop(guard);
        self.sync_loading_settings();
        Ok(())
    }

    fn set_loadscreen_live_enabled(&self, enable: bool) -> Result<(), String> {
        let backend = self.handle.backend();
        let mut guard = backend.settings.0.lock_recover();
        let mut desired = *guard;
        desired.loadscreen_live = enable;
        if !enable {
            desired.loadscreen_live_only = false;
        }
        settings::save(&self.config_dir, desired)?;
        *guard = desired;
        backend
            .state
            .loadscreen_live_only
            .store(desired.loadscreen_live_only, Ordering::Release);
        backend
            .state
            .loadscreen_live
            .store(enable, Ordering::Release);
        drop(guard);
        self.sync_loading_settings();
        Ok(())
    }

    fn set_loadscreen_live_only_enabled(&self, enable: bool) -> Result<(), String> {
        let backend = self.handle.backend();
        let mut guard = backend.settings.0.lock_recover();
        if enable && !backend.state.loadscreen_live.load(Ordering::Acquire) {
            return Err(
                "Die Ladebildschirm-Ansicht im Live-Tab muss zuerst aktiviert werden.".into(),
            );
        }
        let mut desired = *guard;
        desired.loadscreen_live_only = enable;
        settings::save(&self.config_dir, desired)?;
        *guard = desired;
        // Stored under the same lock as the persistence: parallel settings
        // commands must not write back an older runtime value afterwards.
        backend
            .state
            .loadscreen_live_only
            .store(enable, Ordering::Release);
        drop(guard);
        self.sync_loading_settings();
        Ok(())
    }

    fn sync_loading_settings(&self) {
        let handle = &self.handle;
        let state = handle.backend().state;
        if !loadscreen_manager::enabled(state) {
            loadscreen_manager::finish_loading(handle);
        } else {
            let phase = state.gameflow_phase.lock_recover().clone();
            let lcu = state.current_lcu.lock_recover().clone();
            if matches!(phase.as_str(), "GameStart" | "InProgress") {
                if let Some(lcu) = lcu {
                    loadscreen_manager::start_loading(handle, &lcu);
                }
            }
        }
        loadscreen_manager::sync_window(handle);
        loadscreen_manager::replay_loading_screen(handle);
    }

    /// Runtime events of the commands go out the way the shell's direct
    /// `app.emit` did; nobody waits for them, so a delivery error is dropped.
    fn publish(&self, name: EventName, payload: impl Serialize) {
        let _ = self.handle.backend().events.publish_sync(name, payload);
    }

    #[cfg(windows)]
    fn stop_augment_overlay(&self) -> Option<Value> {
        self.handle.backend().augment_overlay.stop()
    }

    /// The augment badges capture the game window; there is no session to stop
    /// elsewhere.
    #[cfg(not(windows))]
    fn stop_augment_overlay(&self) -> Option<Value> {
        None
    }

    #[cfg(windows)]
    fn augment_selection_snapshot(&self) -> Value {
        crate::augment_overlay::get_augment_selection_snapshot(
            self.handle.backend().augment_overlay,
        )
    }

    /// Without the capture session the badges are idle, which is the snapshot
    /// a Windows build reports before any game.
    #[cfg(not(windows))]
    fn augment_selection_snapshot(&self) -> Value {
        let mut idle = crate::augment_selection::SelectionState::default();
        serde_json::to_value(idle.snapshot(0)).unwrap_or(Value::Null)
    }

    #[cfg(windows)]
    fn set_augment_overlay_enabled(&self, enabled: bool) {
        crate::augment_overlay::set_augment_overlay_enabled(
            &self.handle,
            self.handle.backend().augment_overlay,
            enabled,
        );
    }

    #[cfg(not(windows))]
    fn set_augment_overlay_enabled(&self, _enabled: bool) {}

    /// The frame comes from the overlay process's session; the bridge insists
    /// on the overlay window as its sender, which this session stands in for.
    #[cfg(windows)]
    fn publish_native_overlay_minimap(&self, frame: MinimapFrame) -> Result<(), String> {
        crate::native_overlay_bridge::publish_native_overlay_minimap(
            "overlay",
            &self.handle,
            self.handle.backend().native_overlay,
            frame,
        )
    }

    #[cfg(not(windows))]
    fn publish_native_overlay_minimap(&self, _frame: MinimapFrame) -> Result<(), String> {
        Err("The native overlay bridge is available on Windows only.".to_owned())
    }

    /// Waits for the background initialization (`startup`) and runs the legacy
    /// import. Some antivirus software blocks the SQLite file creation for
    /// seconds, so it waits up to 60 seconds (1200 * 50 ms).
    async fn storage_initialize(
        &self,
        args: StorageInitializeArgs,
    ) -> Result<std::collections::BTreeMap<String, String>, String> {
        let storage = self.handle.backend().storage;
        for i in 0..1200 {
            if storage.is_initialized() {
                break;
            }
            if let Some(err) = storage.init_error() {
                return Err(err);
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            if i == 1199 {
                return Err(
                    "SQLite-Speicher Time-out (wurde nach 60s nicht initialisiert)".to_string(),
                );
            }
        }
        storage.import_legacy(&args.legacy_entries, args.legacy_read_succeeded)
    }

    fn data_dir(&self) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.config_dir).map_err(|e| e.to_string())?;
        Ok(self.config_dir.clone())
    }

    /// One storage value as a plain string, trimmed of JSON quotes. `None` when
    /// the key is absent or empty.
    fn stored_locale(&self, key: &str) -> Option<String> {
        let value = self
            .handle
            .backend()
            .storage
            .with_connection(|connection| {
                connection
                    .query_row("SELECT value FROM app_state WHERE key = ?1", [key], |row| {
                        row.get::<_, String>(0)
                    })
                    .map_err(|error| error.to_string())
            })
            .ok()?;
        let trimmed = value.trim().trim_matches('"');
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    /// The locale the catalogs load with: an explicit argument wins, then the
    /// client locale `locale_v1`, then the UI language `uiLang_v1`, then
    /// `en_US`. There is no navigator on this side of the UI, so the JS
    /// fallback to `navigator.language` does not apply.
    fn locale_of(&self, requested: Option<String>) -> String {
        if let Some(locale) = requested.filter(|locale| !locale.is_empty()) {
            return locale;
        }
        self.stored_locale("locale_v1")
            .or_else(|| self.stored_locale("uiLang_v1"))
            .unwrap_or_else(|| "en_US".to_owned())
    }
}

fn http() -> &'static ReqwestFetch {
    static HTTP: OnceLock<ReqwestFetch> = OnceLock::new();
    HTTP.get_or_init(|| ReqwestFetch::new().expect("reqwest client"))
}

#[cfg(windows)]
fn set_monitored_keys(state: &AppState, keys: Vec<String>) {
    crate::hold_keys::set_monitored_keys(state, keys);
}

/// The hold-key poller reads the keyboard through Win32; elsewhere nothing
/// polls, so there is nothing to configure.
#[cfg(not(windows))]
fn set_monitored_keys(_state: &AppState, _keys: Vec<String>) {}

/// Persists the master switch first. The relic tracker is invalidated only
/// after the save succeeds, and still inside the serialized change. A save
/// error leaves the runtime and the tracker unchanged. The master switch never
/// rewrites the relic opt-in. The returned snapshot is published after the
/// settings lock is released.
fn persist_overlay_control(
    state: &AppState,
    relic: &RelicTracker,
    persisted: &mut OverlayPos,
    enabled: bool,
    save: impl FnOnce(OverlayPos) -> Result<(), String>,
) -> Result<(OverlayControl, Option<RelicTimersSnapshot>), String> {
    let mut desired = *persisted;
    desired.overlays_enabled = enabled;
    save(desired)?;
    *persisted = desired;
    let control = state.set_overlay_control(enabled);
    let relic = (!enabled).then(|| relic_tracker::invalidate(relic, "master_disabled"));
    Ok((control, relic))
}

/// Field names of the struct a command binds its arguments to, in the spelling
/// the wire uses (camelCase). The preview mock's argument names are checked
/// against this.
pub fn argument_names(cmd: CommandName) -> &'static [&'static str] {
    use CommandName as C;
    match cmd {
        C::GetOverlayControl
        | C::GetLoadscreenEnabled
        | C::GetLoadscreenLiveEnabled
        | C::GetLoadscreenLiveOnlyEnabled
        | C::ReplayRuntimeSnapshot
        | C::CheckGameConfig
        | C::GetGameWindowMode
        | C::SetBorderlessWindowed
        | C::RestoreGameConfig
        | C::GetAugmentSelectionSnapshot
        | C::GetJungleTrackerSnapshot
        | C::DetectJungleTrackerCalibration
        | C::GetRelicTimersSnapshot
        | C::GetProfile
        | C::SyncMatchHistory
        | C::GetMayhemTiers
        | C::CheckUpdate
        | C::ExportSettings => fields_of::<NoArgs>(),
        C::SetOverlayControl | C::SetAugmentOverlayEnabled | C::SetRelicTrackerEnabled => {
            fields_of::<EnabledArgs>()
        }
        C::SetOverlayMoveMode
        | C::SetLoadscreenEnabled
        | C::SetLoadscreenLiveEnabled
        | C::SetLoadscreenLiveOnlyEnabled => fields_of::<EnableArgs>(),
        C::PreviewOverlay => fields_of::<ShowArgs>(),
        C::SetMonitoredKeys => fields_of::<KeysArgs>(),
        C::PublishNativeOverlayMinimap => fields_of::<FrameArgs>(),
        C::ImportRunes => fields_of::<ImportRunesArgs>(),
        C::ImportSpells => fields_of::<ImportSpellsArgs>(),
        C::FetchChampionAugmentTiers => fields_of::<FetchChampionAugmentTiersArgs>(),
        C::SetJungleTrackerConfig => fields_of::<JungleConfigArgs>(),
        C::GetJungleRoute => fields_of::<JungleRouteArgs>(),
        C::GetMatchDetail | C::GetMatchTimeline | C::GetMatchDetails | C::GetMatchV5Timeline => {
            fields_of::<GameIdArgs>()
        }
        C::SearchSummoner => fields_of::<QueryArgs>(),
        C::GetProfileFor => fields_of::<PuuidArgs>(),
        C::GetSeasonRanks => fields_of::<OptionalPuuidArgs>(),
        C::GetCollection => fields_of::<CollectionArgs>(),
        C::GetCollectionAsset | C::OpenRelease | C::GetImage => fields_of::<UrlArgs>(),
        C::GetMatchHistory => fields_of::<MatchHistoryArgs>(),
        C::GetProfileStats => fields_of::<ProfileStatsArgs>(),
        C::GetRankHistory => fields_of::<RankHistoryArgs>(),
        C::RiotBackfill => fields_of::<RiotBackfillArgs>(),
        C::FetchRecommendations => fields_of::<FetchRecommendationsArgs>(),
        C::FetchSynergies => fields_of::<FetchSynergiesArgs>(),
        C::FetchChampionTrends => fields_of::<FetchChampionTrendsArgs>(),
        C::FetchTierList => fields_of::<FetchTierListArgs>(),
        C::FetchProbuilds | C::FetchMayhemAugments => fields_of::<SlugChampionArgs>(),
        C::GetDraftIntel => fields_of::<DraftIntelArgs>(),
        C::GetPickSuggestions => fields_of::<PickSuggestionsArgs>(),
        C::StorageInitialize => fields_of::<StorageInitializeArgs>(),
        C::StorageSet => fields_of::<StorageSetArgs>(),
        C::StorageRemove => fields_of::<StorageRemoveArgs>(),
        C::ImportSettings => fields_of::<ImportSettingsArgs>(),
        C::GetItemDb | C::GetStaticMeta => fields_of::<LocaleArgs>(),
    }
}

/// Reads the field list out of a derived `Deserialize`: the derive hands it to
/// `deserialize_struct`, which is all this deserializer looks at. The names are
/// therefore exactly the ones binding accepts, renames included.
fn fields_of<T: DeserializeOwned>() -> &'static [&'static str] {
    let mut fields: &'static [&'static str] = &[];
    let _ = T::deserialize(CaptureFields(&mut fields));
    fields
}

struct CaptureFields<'a>(&'a mut &'static [&'static str]);

impl<'de> Deserializer<'de> for CaptureFields<'_> {
    type Error = de::value::Error;

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, Self::Error> {
        *self.0 = fields;
        Err(de::Error::custom("fields captured"))
    }

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("not a struct"))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
        byte_buf option unit unit_struct newtype_struct seq tuple tuple_struct map enum
        identifier ignored_any
    }
}

/// The event bus as a stream. `broadcast::Receiver::recv` is an `async fn`, so
/// the stream keeps the pending receive as a boxed future that hands the
/// receiver back; no crate beyond the ones already linked is needed.
struct EventStream {
    next: PendingReceive,
}

type Receiver = broadcast::Receiver<Arc<AppEvent>>;
type PendingReceive =
    Pin<Box<dyn Future<Output = (Result<Arc<AppEvent>, RecvError>, Receiver)> + Send>>;

impl EventStream {
    fn new(receiver: Receiver) -> Self {
        Self {
            next: Self::receive(receiver),
        }
    }

    fn receive(mut receiver: Receiver) -> PendingReceive {
        Box::pin(async move {
            let event = receiver.recv().await;
            (event, receiver)
        })
    }
}

impl Stream for EventStream {
    type Item = AppEvent;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<AppEvent>> {
        loop {
            let (event, receiver) = match self.next.as_mut().poll(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(received) => received,
            };
            match event {
                Ok(event) => {
                    self.next = Self::receive(receiver);
                    // Only this stream holds the event unless another
                    // subscriber still reads it; then the payload is copied.
                    return Poll::Ready(Some(Arc::try_unwrap(event).unwrap_or_else(|shared| {
                        AppEvent {
                            name: shared.name,
                            payload: shared.payload.clone(),
                        }
                    })));
                }
                // A slow reader loses the oldest events, as with the other
                // consumers of the bus; the next receive continues after them.
                Err(RecvError::Lagged(count)) => {
                    tracing::warn!("Event-Strom hat {count} Events verworfen");
                    self.next = Self::receive(receiver);
                }
                Err(RecvError::Closed) => return Poll::Ready(None),
            }
        }
    }
}
