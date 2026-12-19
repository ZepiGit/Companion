//! The in-process backend: [`companion_ipc::backend::Backend`] implemented
//! directly on the backend modules, in the same process and without a pipe.
//!
//! `invoke` has two steps. [`command_args::bind`] turns the JSON arguments into
//! a [`Call`] (same keys, same error texts, no effect); `run` then executes it.
//! `run` matches the `Call`, which
//! carries the very structs the binding filled, so what a command accepts and
//! what it runs on cannot drift apart. Neither match has a wildcard: a command
//! added to `companion-ipc` does not compile until it is wired.
//!
//! A shell with its own windows builds its own [`Host`] around
//! [`StandaloneParts`]; [`InProcBackend::headless`] is the host without any
//! window, and the tests use it.

use crate::augment_provider::{self, AugmentTierCache};
use crate::backend::{Backend as BackendView, BackendParts};
use crate::command_args::{self, BoundCall, Call};
use crate::data_dragon::ChampMap;
use crate::draft_intel;
use crate::fetch::ReqwestFetch;
use crate::game_config;
use crate::game_watcher;
use crate::host::Handle;
#[cfg(any(test, feature = "test-support"))]
use crate::host::{Host, LoadingTarget, LoadingTargetProbe, LoadscreenWindow, RectPx};
use crate::image_cache;
use crate::jungle_route::{self, JungleRouteCache};
use crate::jungle_tracker::{self, JungleTracker};
use crate::match_history;
use crate::mayhem::{self, MayhemTiers};
use crate::overlay_windows::NativeWindows;
#[cfg(any(test, feature = "test-support"))]
use crate::overlay_windows::OverlayWindows;
use crate::pick_advisor;
use crate::recommendations::{self, RecCache};
use crate::relic_tracker::{self, RelicTracker};
use crate::riot_api;
use crate::shell_commands;
use crate::static_data;
use crate::storage::{parse_settings_export, redacted_snapshot, EXPORT_VERSION};
use crate::updates;
use companion_core::settings_model::ImportMode;
use companion_ipc::backend::Backend;
#[cfg(any(test, feature = "test-support"))]
use companion_ipc::protocol::WindowTarget;
#[cfg(test)]
use companion_ipc::EventName;
use companion_ipc::{AppEvent, CommandName};
use futures_util::Stream;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use tokio::sync::mpsc;

/// Every state the backend owns when no shell manages it. A shell with its
/// own windows builds the same states one by one; this is the owned form.
#[derive(Default)]
pub struct StandaloneParts {
    pub core: BackendParts,
    pub(crate) champions: ChampMap,
    pub(crate) rec_cache: RecCache,
    pub(crate) mayhem_tiers: MayhemTiers,
    pub(crate) augment_tiers: AugmentTierCache,
    pub(crate) jungle_route: JungleRouteCache,
    pub(crate) jungle_tracker: JungleTracker,
    pub(crate) relic_tracker: RelicTracker,
    pub(crate) native_windows: NativeWindows,
    #[cfg(windows)]
    pub(crate) augment_overlay: crate::augment_overlay::AugmentOverlay,
    #[cfg(windows)]
    pub(crate) native_overlay: crate::native_overlay_bridge::NativeOverlayBridge,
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
/// process's windows (`NativeWindows`) are the only ones left. Test-only: the
/// headless host below exists for tests, not for production.
#[cfg(any(test, feature = "test-support"))]
struct NoWindow;

#[cfg(any(test, feature = "test-support"))]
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

#[cfg(any(test, feature = "test-support"))]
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
/// on the blocking pool, since no thread owns windows. Test-only surface.
#[cfg(any(test, feature = "test-support"))]
struct HeadlessHost {
    parts: StandaloneParts,
    cache_dir: PathBuf,
    runtime: tokio::runtime::Handle,
    window: NoWindow,
}

#[cfg(any(test, feature = "test-support"))]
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

    fn probe_loading_target(&self, _previous: Option<LoadingTarget>) -> LoadingTargetProbe {
        LoadingTargetProbe::Unknown
    }

    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
        let native = self.parts.backend().native_windows;
        if native.is_active() {
            OverlayWindows::primary_monitor(&native.overlay)
        } else {
            None
        }
    }

    fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String> {
        self.runtime.spawn_blocking(job);
        Ok(())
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
    /// The one long-lived patch-notes source (feature 06): its client
    /// carries the redirect policy and the total budget, and the disk
    /// cache beside it outlives single tab visits.
    patch_source: OnceLock<crate::patch_notes::ReqwestPatchSource>,
    patch_cache: OnceLock<crate::patch_notes::PatchCache>,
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
            patch_source: OnceLock::new(),
            patch_cache: OnceLock::new(),
        }
    }

    fn patch_cache(&self) -> &crate::patch_notes::PatchCache {
        self.patch_cache.get_or_init(|| {
            crate::patch_notes::PatchCache::in_data_dir().unwrap_or_else(|_| {
                crate::patch_notes::PatchCache::new(
                    self.config_dir.join("cache").join("patch-notes"),
                )
            })
        })
    }

    /// A backend that owns its states and has no windows (see [`HeadlessHost`]).
    /// Tasks run on `runtime`. Test-only: production builds its host through
    /// the shell (`new` over a desktop handle).
    #[cfg(any(test, feature = "test-support"))]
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

    pub(crate) fn config_dir(&self) -> &Path {
        &self.config_dir
    }
}

impl Backend for InProcBackend {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        let BoundCall(call) = command_args::bind(cmd, &args)?;
        self.run(call).await
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        EventStream {
            queue: self.handle.backend().events.subscribe_lossless(),
        }
    }
}

fn unit() -> Result<Value, String> {
    Ok(Value::Null)
}

fn json_of(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

/// The validated patch family of a patch-notes call (`"16.24"`); anything
/// else is refused before any fetch or browser open.
fn patch_family(family: &str) -> Result<companion_core::patch::PatchFamily, String> {
    companion_core::patch::PatchFamily::parse_family(family)
        .ok_or_else(|| format!("ungültige Patch-Familie '{family}' (erwartet z. B. \"16.24\")"))
}

/// The official locale of a patch-notes call, from the UI language code
/// (`"de"` → `de-de`, the `fr` easter egg → `en-us`).
fn patch_locale(lang: &str) -> Result<companion_core::patch::PatchLocale, String> {
    companion_core::patch::PatchLocale::from_ui_lang(lang)
        .ok_or_else(|| format!("unbekannte Sprache '{lang}'"))
}

/// The wire envelope of one patch-notes lookup: the validated release
/// (when there is one) rides inside, the unavailable reason beside it.
fn patch_payload(
    family: companion_core::patch::PatchFamily,
    locale: companion_core::patch::PatchLocale,
    outcome: &crate::patch_notes::PatchNotesOutcome,
) -> companion_ipc::PatchNotesPayload {
    use companion_ipc::PatchNotesUnavailable;
    companion_ipc::PatchNotesPayload {
        family: family.as_str(),
        display: outcome
            .release
            .as_ref()
            .map(|release| release.display.clone())
            .or_else(|| companion_core::patch::PatchLocale::candidate_display(family)),
        status: outcome.status,
        requested_locale: locale.as_str().to_owned(),
        language_fallback: outcome.language_fallback,
        unavailable: outcome.unavailable.map(|reason| match reason {
            crate::patch_notes::PatchUnavailable::UnsupportedSeason => {
                PatchNotesUnavailable::UnsupportedSeason
            }
            crate::patch_notes::PatchUnavailable::ArticleNotFound => {
                PatchNotesUnavailable::ArticleNotFound
            }
            crate::patch_notes::PatchUnavailable::FetchFailed => PatchNotesUnavailable::FetchFailed,
            crate::patch_notes::PatchUnavailable::InvalidResponse => {
                PatchNotesUnavailable::InvalidResponse
            }
        }),
        index_path: outcome.index_path.clone(),
        release: outcome.release.clone(),
    }
}

/// One storage-initialization check: `Ok(true)` when ready, `Ok(false)` while
/// still pending, `Err` with the initialization failure. The wait and its
/// final recheck after the timeout share this verdict, so storage that
/// becomes ready at the deadline is not reported as a timeout.
fn init_verdict(storage: &crate::storage::Storage) -> Result<bool, String> {
    if storage.is_initialized() {
        return Ok(true);
    }
    if let Some(err) = storage.init_error() {
        return Err(err);
    }
    Ok(false)
}

/// Waits until the background initialization (`startup`) has settled, for at
/// most `limit`. Woken by the storage itself, so a ready store answers at once
/// instead of at the next poll. The timeout text names the product limit (60 s).
async fn wait_for_storage(
    storage: &crate::storage::Storage,
    limit: std::time::Duration,
) -> Result<(), String> {
    let settled = async {
        loop {
            let notified = storage.settled().notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if init_verdict(storage)? {
                return Ok(());
            }
            notified.await;
        }
    };
    match tokio::time::timeout(limit, settled).await {
        Ok(verdict) => verdict,
        // Recheck once at the deadline: initialization may have completed
        // right at it.
        Err(_) if init_verdict(storage)? => Ok(()),
        Err(_) => Err("SQLite-Speicher Time-out (wurde nach 60s nicht initialisiert)".to_string()),
    }
}

impl InProcBackend {
    /// Runs one storage command on the blocking pool. A write waits on the
    /// storage mutex and on SQLite's 5 s busy timeout under a foreign file
    /// lock, and that wait must not hold the thread that polls this
    /// dispatcher, which is the UI thread for window commands. The app's write
    /// queue sends the next write only after this one answered, so writes keep
    /// the order they were issued in.
    async fn on_storage<T, F>(&self, job: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(BackendView<'_>) -> Result<T, String> + Send + 'static,
    {
        let handle = self.handle.clone();
        tokio::task::spawn_blocking(move || job(handle.backend()))
            .await
            .map_err(|error| error.to_string())?
    }

    async fn run(&self, call: Call) -> Result<Value, String> {
        let handle = &self.handle;
        let backend = handle.backend();
        let dir = self.config_dir.as_path();
        match call {
            // Overlay and window
            Call::GetOverlayControl => json_of(backend.state.overlay_snapshot()),
            Call::SetOverlayControl(a) => {
                json_of(shell_commands::set_overlay_control(handle, dir, a.enabled)?)
            }
            Call::SetOverlayMoveMode(a) => {
                shell_commands::set_overlay_move_mode(handle, a.enable);
                unit()
            }
            Call::PreviewOverlay(a) => {
                shell_commands::preview_overlay(handle, a.show);
                unit()
            }
            Call::SetMonitoredKeys(a) => {
                #[cfg(windows)]
                crate::hold_keys::set_monitored_keys(handle, a.keys);
                #[cfg(not(windows))]
                let _ = a;
                unit()
            }
            Call::PublishNativeOverlayMinimap(a) => {
                self.publish_native_overlay_minimap(a.frame)?;
                unit()
            }
            Call::SetLoadscreenEnabled(a) => {
                shell_commands::set_loadscreen_enabled(handle, dir, a.enable)?;
                unit()
            }
            Call::GetLoadscreenEnabled => {
                json_of(shell_commands::loadscreen_enabled(backend.state))
            }
            Call::SetLoadscreenLiveEnabled(a) => {
                shell_commands::set_loadscreen_live_enabled(handle, dir, a.enable)?;
                unit()
            }
            Call::GetLoadscreenLiveEnabled => {
                json_of(shell_commands::loadscreen_live_enabled(backend.state))
            }
            Call::GetLoadscreenLiveOnlyEnabled => {
                json_of(shell_commands::loadscreen_live_only_enabled(backend.state))
            }
            Call::SetLoadscreenLiveOnlyEnabled(a) => {
                shell_commands::set_loadscreen_live_only_enabled(handle, dir, a.enable)?;
                unit()
            }
            Call::ReplayRuntimeSnapshot => {
                crate::host::replay_runtime_snapshot(handle)?;
                unit()
            }
            // Game configuration (opt-in)
            // game.cfg is written only by these two user-triggered commands (D-01).
            // The lookup reads the registry and probes up to 50 install
            // folders, so both answers come from the blocking pool.
            Call::CheckGameConfig => json_of(
                tokio::task::spawn_blocking(|| game_config::find_lol_config_path().is_ok())
                    .await
                    .map_err(|e| e.to_string())?,
            ),
            Call::GetGameWindowMode => json_of(
                tokio::task::spawn_blocking(shell_commands::get_game_window_mode)
                    .await
                    .map_err(|e| e.to_string())??,
            ),
            Call::SetBorderlessWindowed => json_of(
                game_config::set_borderless_windowed()
                    .await
                    .map_err(|e| e.to_string())?,
            ),
            Call::RestoreGameConfig => {
                game_config::restore_original_config()
                    .await
                    .map_err(|e| e.to_string())?;
                unit()
            }
            Call::ImportRunes(a) => {
                game_watcher::import_runes(&backend, a.name, a.primary_style, a.sub_style, a.perks)
                    .await?;
                unit()
            }
            Call::ImportSpells(a) => {
                game_watcher::import_spells(&backend, a.spell1, a.spell2).await?;
                unit()
            }
            // Tracker
            Call::GetAugmentSelectionSnapshot => Ok(self.augment_selection_snapshot()),
            Call::SetAugmentOverlayEnabled(a) => {
                self.set_augment_overlay_enabled(a.enabled);
                unit()
            }
            Call::FetchChampionAugmentTiers(a) => {
                // `modeVariant` stays bound (a wrong type is still refused),
                // but the provider tiers do not depend on the variant.
                let _ = a.mode_variant;
                augment_provider::champion_tiers(&backend, a.champion_id, &a.mode).await
            }
            Call::GetJungleTrackerSnapshot => json_of(jungle_tracker::get_jungle_tracker_snapshot(
                backend.jungle_tracker,
            )),
            Call::SetJungleTrackerConfig(a) => json_of(jungle_tracker::set_jungle_tracker_config(
                handle.clone(),
                a.config,
            )?),
            Call::DetectJungleTrackerCalibration => {
                json_of(jungle_tracker::detect_jungle_tracker_calibration(handle.clone()).await?)
            }
            Call::GetJungleRoute(a) => {
                json_of(jungle_route::get_jungle_route(&backend, a.champion_key, a.side).await)
            }
            Call::GetRelicTimersSnapshot => {
                json_of(relic_tracker::get_snapshot(backend.relic_tracker))
            }
            Call::SetRelicTrackerEnabled(a) => json_of(shell_commands::set_relic_tracker_enabled(
                handle, a.enabled,
            )?),
            // Profile and history
            Call::GetProfile => Ok(game_watcher::get_profile(&backend).await),
            Call::GetMatchDetail(a) => {
                Ok(game_watcher::get_match_detail(&backend, a.game_id).await)
            }
            Call::GetMatchTimeline(a) => {
                Ok(game_watcher::get_match_timeline(&backend, a.game_id).await)
            }
            Call::SearchSummoner(a) => Ok(game_watcher::search_summoner(&backend, a.query).await),
            Call::GetProfileFor(a) => Ok(game_watcher::get_profile_for(&backend, a.puuid).await),
            Call::GetSeasonRanks(a) => Ok(game_watcher::get_season_ranks(&backend, a.puuid).await),
            Call::GetCollection(a) => {
                Ok(game_watcher::get_collection(&backend, a.puuid, a.catalog).await)
            }
            Call::GetCollectionAsset(a) => {
                json_of(game_watcher::get_collection_asset(a.url).await?)
            }
            Call::SyncMatchHistory => {
                match_history::sync(backend.storage, &game_watcher::WatcherLcu(backend.state)).await
            }
            Call::GetMatchHistory(a) => {
                match_history::get_match_history(&backend, a.limit, a.offset, a.queue_id).await
            }
            Call::GetMatchDetails(a) => match_history::get_match_details(&backend, a.game_id).await,
            Call::GetProfileStats(a) => {
                match_history::get_profile_stats(&backend, a.puuid, a.limit).await
            }
            Call::GetRankHistory(a) => {
                match_history::get_rank_history(&backend, a.puuid, a.queue, a.limit).await
            }
            Call::RiotBackfill(a) => riot_api::riot_backfill(&backend, a.region, a.count).await,
            Call::GetMatchV5Timeline(a) => {
                json_of(riot_api::get_match_v5_timeline(&backend, a.game_id).await?)
            }
            // Recommendations and draft
            Call::FetchRecommendations(a) => {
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
            Call::FetchSynergies(a) => {
                recommendations::fetch_synergies(&backend, a.slug, a.position, a.tier, a.region)
                    .await
            }
            Call::FetchChampionTrends(a) => {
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
            Call::FetchTierList(a) => {
                recommendations::fetch_tier_list(&backend, a.queue, a.role, a.tier, a.region).await
            }
            Call::FetchProbuilds(a) => {
                recommendations::fetch_probuilds(&backend, a.champion_id).await
            }
            Call::FetchMayhemAugments(a) => {
                recommendations::fetch_mayhem_augments(&backend, a.slug, a.champion_id).await
            }
            Call::GetMayhemTiers => mayhem::get_mayhem_tiers(&backend).await,
            Call::GetDraftIntel(a) => json_of(
                draft_intel::get_draft_intel(
                    &backend,
                    a.my_champion_id,
                    a.ally_ids,
                    a.enemy_ids,
                    a.candidate_ids,
                )
                .await,
            ),
            Call::GetPickSuggestions(a) => {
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
            Call::CheckUpdate => json_of(updates::check_update(&self.app_version).await),
            Call::OpenRelease(a) => {
                updates::open_release(a.url)?;
                unit()
            }
            Call::StorageInitialize(a) => json_of(
                self.storage_initialize(a.legacy_entries, a.legacy_read_succeeded)
                    .await?,
            ),
            Call::StorageSet(a) => {
                // The optional guard: absent for old writers (unguarded),
                // An absent or null inner value expects no entry yet.
                let expected = a.expected.map(|guard| guard.value);
                self.on_storage(move |backend| {
                    backend.storage.set_and_publish_expected(
                        backend.events,
                        &a.key,
                        &a.value,
                        &a.source_id,
                        expected,
                    )
                })
                .await?;
                unit()
            }
            Call::StorageRemove(a) => {
                self.on_storage(move |backend| {
                    backend
                        .storage
                        .remove_and_publish(backend.events, &a.key, &a.source_id)
                })
                .await?;
                unit()
            }
            Call::ExportSettings => {
                let keys = self
                    .on_storage(|backend| backend.storage.with_connection(redacted_snapshot))
                    .await?;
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
            Call::ImportSettings(a) => {
                let entries = parse_settings_export(&a.json_str)?;
                let replace = if a.mode == ImportMode::Replace.as_str() {
                    true
                } else if a.mode == ImportMode::Merge.as_str() {
                    false
                } else {
                    return Err(format!("Import: unbekannter Modus '{}'", a.mode));
                };
                let imported = self
                    .on_storage(move |backend| {
                        backend
                            .storage
                            .import_entries(backend.events, &entries, replace)
                    })
                    .await?;
                Ok(json!({ "imported": imported, "mode": a.mode }))
            }
            // Static catalogs
            Call::GetItemDb(a) => self.catalog_answer(a, true).await,
            Call::GetStaticMeta(a) => self.catalog_answer(a, false).await,
            Call::GetDataDragonVersion => {
                static_data::manifest_answer(http(), std::time::Instant::now).await
            }
            Call::GetPatchNotes(a) => {
                let family = patch_family(&a.family)?;
                let locale = patch_locale(&a.lang)?;
                let outcome = crate::patch_notes::get_patch_notes(
                    self.patch_source.get_or_init(|| {
                        crate::patch_notes::ReqwestPatchSource::new(
                            crate::patch_notes::DEFAULT_BUDGET,
                        )
                    }),
                    self.patch_cache(),
                    family,
                    locale,
                    crate::patch_notes::now_unix(),
                    crate::patch_notes::DEFAULT_BUDGET,
                )
                .await;
                json_of(patch_payload(family, locale, &outcome))
            }
            Call::OpenPatchNotes(a) => {
                self.open_patch_notes(&a.family, &a.lang, &a.target)?;
                unit()
            }
            Call::GetImage(a) => {
                let bytes = image_cache::get(http(), &self.data_dir()?, &a.url)
                    .await
                    .map_err(|error| error.to_string())?;
                json_of(image_cache::encode_base64(&bytes))
            }
        }
    }

    #[cfg(windows)]
    fn augment_selection_snapshot(&self) -> Value {
        serde_json::to_value(self.handle.backend().augment_overlay.snapshot_typed())
            .unwrap_or(Value::Null)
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

    /// The frame comes from the overlay process's session.
    #[cfg(windows)]
    fn publish_native_overlay_minimap(
        &self,
        frame: crate::command_args::MinimapFrame,
    ) -> Result<(), String> {
        crate::native_overlay_bridge::publish_native_overlay_minimap(
            &self.handle,
            self.handle.backend().native_overlay,
            frame,
        )
    }

    #[cfg(not(windows))]
    fn publish_native_overlay_minimap(
        &self,
        _frame: crate::command_args::MinimapFrame,
    ) -> Result<(), String> {
        Err("The native overlay bridge is available on Windows only.".to_owned())
    }

    /// Waits for the background initialization (`startup`) and runs the legacy
    /// import. Some antivirus software blocks the SQLite file creation for
    /// seconds, so it waits up to 60 seconds.
    async fn storage_initialize(
        &self,
        legacy_entries: std::collections::BTreeMap<String, String>,
        legacy_read_succeeded: bool,
    ) -> Result<std::collections::BTreeMap<String, String>, String> {
        let storage = self.handle.backend().storage;
        wait_for_storage(storage, std::time::Duration::from_secs(60)).await?;
        storage.import_legacy(&legacy_entries, legacy_read_succeeded)
    }

    /// The two catalog answers share their argument handling; only the
    /// loader differs.
    async fn catalog_answer(
        &self,
        a: command_args::CatalogArgs,
        item_db: bool,
    ) -> Result<Value, String> {
        let locale = self.locale_of(a.locale);
        let cache_dir = self.data_dir()?;
        let patch = static_data::LoadPatch::of(a.version.as_deref(), a.fallback_version.as_deref());
        let with_status = a.with_status == Some(true);
        let allow_fallback = a.allow_fallback != Some(false);
        if item_db {
            static_data::item_db_answer(
                http(),
                &cache_dir,
                &locale,
                std::time::Instant::now,
                with_status,
                allow_fallback,
                patch,
            )
            .await
        } else {
            static_data::static_meta_answer(
                http(),
                &cache_dir,
                &locale,
                std::time::Instant::now,
                with_status,
                allow_fallback,
                patch,
            )
            .await
        }
    }

    fn data_dir(&self) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.config_dir).map_err(|e| e.to_string())?;
        Ok(self.config_dir.clone())
    }

    /// `open_patch_notes`: rebuilds the official URL from the validated
    /// family/locale and opens it in the system browser. The article
    /// target additionally requires a validated cache entry for exactly
    /// this family/locale — only a path the fetch pipeline proved may
    /// open. No caller-supplied URL is ever opened.
    fn open_patch_notes(&self, family: &str, lang: &str, target: &str) -> Result<(), String> {
        let family = patch_family(family)?;
        let locale = patch_locale(lang)?;
        let target = match target {
            "index" => crate::patch_notes::PatchTarget::Index,
            "article" => crate::patch_notes::PatchTarget::Article,
            other => {
                return Err(format!(
                    "unbekanntes Patch-Ziel '{other}' (erwartet \"article\" oder \"index\")"
                ))
            }
        };
        if target == crate::patch_notes::PatchTarget::Article
            && self.patch_cache().load(family, locale).is_none()
        {
            return Err(
                "kein geprüfter Artikel für diese Patch-Familie und Sprache im Cache".to_owned(),
            );
        }
        let url = crate::patch_notes::browser_url(locale, family, target)
            .ok_or_else(|| "keine offizielle Patch-URL für diese Familie".to_owned())?;
        crate::patch_notes::open_official_url(&url)
    }

    /// One storage value as a plain string, trimmed of JSON quotes. `None` when
    /// the key is absent or empty.
    fn stored_locale(&self, key: &str) -> Option<String> {
        self.handle.backend().storage.read_app_state_string(key)
    }

    /// The locale the catalogs load with: an explicit argument wins, then the
    /// client locale `locale_v1`, then the UI language `uiLang_v1`, then
    /// `en_US`. There is no navigator on this side of the UI, so the JS
    /// fallback to `navigator.language` does not apply.
    fn locale_of(&self, requested: Option<String>) -> String {
        if let Some(locale) = requested.filter(|locale| !locale.is_empty()) {
            return locale;
        }
        self.stored_locale(companion_core::prefs::keys::LOCALE_V1)
            .or_else(|| self.stored_locale(companion_core::prefs::keys::UI_LANG_V1))
            .unwrap_or_else(|| "en_US".to_owned())
    }
}

fn http() -> &'static ReqwestFetch {
    static HTTP: OnceLock<ReqwestFetch> = OnceLock::new();
    HTTP.get_or_init(|| ReqwestFetch::new().expect("reqwest client"))
}

/// The event bus as a stream, over a lossless subscription (see
/// `EventBus::subscribe_lossless`): nothing a slow reader leaves unread is
/// dropped, and the order is the publish order of both paths.
struct EventStream {
    queue: mpsc::UnboundedReceiver<Arc<AppEvent>>,
}

impl Stream for EventStream {
    type Item = AppEvent;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<AppEvent>> {
        self.queue.poll_recv(cx).map(|event| {
            event.map(|event| {
                // Only this subscription holds the event unless another one
                // still has it queued; then the payload is copied.
                Arc::try_unwrap(event).unwrap_or_else(|shared| AppEvent {
                    name: shared.name,
                    payload: shared.payload.clone(),
                })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock_ext::LockExt;
    use companion_ipc::backend::Backend;
    use futures_util::StreamExt;
    use std::time::Duration;

    /// Ticket 78, gap 5: the replay loads the start state into whatever
    /// listens at that moment, so the shell asks for it only after the UI
    /// registered its listeners. The lossless queue has no history: a replay
    /// issued before the registration is gone for the later listener, and one
    /// issued after it arrives whole and in order.
    fn headless(name: &str) -> InProcBackend {
        let dir =
            std::env::temp_dir().join(format!("companion-inproc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        InProcBackend::headless(
            dir.clone(),
            dir,
            "0.0.0-test",
            tokio::runtime::Handle::current(),
        )
    }

    #[tokio::test]
    async fn other_commands_and_invalid_patch_requests_leave_the_patch_client_cold() {
        let backend = headless("patch-lazy");
        backend
            .invoke(CommandName::GetOverlayControl, json!({}))
            .await
            .unwrap();
        assert!(backend
            .invoke(
                CommandName::GetPatchNotes,
                json!({"family":"bad","lang":"de"})
            )
            .await
            .is_err());
        assert!(backend.patch_source.get().is_none());
        assert!(backend.patch_cache.get().is_none());
        assert!(std::ptr::eq(backend.patch_cache(), backend.patch_cache()));
        assert!(backend.patch_source.get().is_none());
    }

    /// The headless host has no game window to find and, before the native
    /// windows are handed over, no primary-monitor fallback either: the
    /// switches asked the shell window for both and got exactly this.
    #[tokio::test]
    async fn the_headless_host_probes_no_game_window_and_no_primary_monitor() {
        let backend = headless("probe-monitor");
        let handle = backend.handle();
        assert_eq!(
            handle.probe_loading_target(None),
            LoadingTargetProbe::Unknown
        );
        assert_eq!(handle.primary_monitor(), None);
    }

    /// The wait loop's verdict distinguishes pending, ready and failed, and
    /// the final recheck after the last sleep uses the same verdict: storage
    /// that becomes ready during the final sleep must not read as a timeout.
    #[test]
    fn storage_init_verdict_distinguishes_pending_ready_and_failed() {
        let storage = crate::storage::Storage::default();
        assert_eq!(init_verdict(&storage), Ok(false));
        storage.initialize_in_memory().unwrap();
        assert_eq!(init_verdict(&storage), Ok(true));

        let failed = crate::storage::Storage::default();
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("file");
        std::fs::write(&blocker, b"x").unwrap();
        assert!(failed.initialize(&blocker.join("state.sqlite3")).is_err());
        assert!(init_verdict(&failed).is_err());
    }

    #[tokio::test]
    async fn the_storage_wait_wakes_on_the_settle_and_keeps_its_timeout_text() {
        use std::time::{Duration, Instant};
        // Already ready: no wait at all.
        let ready = crate::storage::Storage::default();
        ready.initialize_in_memory().unwrap();
        assert_eq!(wait_for_storage(&ready, Duration::ZERO).await, Ok(()));

        // Settles while waited for: the waiter wakes without polling.
        let pending = crate::storage::Storage::default();
        let started = Instant::now();
        let (verdict, ()) =
            tokio::join!(wait_for_storage(&pending, Duration::from_secs(30)), async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                pending.initialize_in_memory().unwrap();
            });
        assert_eq!(verdict, Ok(()));
        assert!(started.elapsed() < Duration::from_secs(10));

        // A failed initialization passes its own error through.
        let failed = crate::storage::Storage::default();
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("file");
        std::fs::write(&blocker, b"x").unwrap();
        let (verdict, ()) =
            tokio::join!(wait_for_storage(&failed, Duration::from_secs(30)), async {
                let _ = failed.initialize(&blocker.join("state.sqlite3"));
            });
        assert_eq!(verdict, Err(failed.init_error().unwrap()));

        // Never settles: the unchanged timeout text.
        let never = crate::storage::Storage::default();
        assert_eq!(
            wait_for_storage(&never, Duration::from_millis(20)).await,
            Err("SQLite-Speicher Time-out (wurde nach 60s nicht initialisiert)".to_owned())
        );
    }

    fn store_start_state(app: &InProcBackend) {
        let state = app.handle().backend().state;
        let mut runtime = state.runtime.lock_recover();
        runtime.lcu_status = Some("connected".into());
        runtime.gameflow = Some(json!({ "phase": "Lobby" }));
        runtime.locale = Some(json!("en_US"));
        runtime.summoner = Some(json!({ "name": "Test" }));
        runtime.champ_select = Some(json!({ "active": false }));
    }

    #[tokio::test]
    async fn a_replay_before_the_listener_drops_the_start_state() {
        let backend = headless("replay-early");
        store_start_state(&backend);
        backend
            .invoke(CommandName::ReplayRuntimeSnapshot, json!({}))
            .await
            .expect("the replay runs");
        let mut late = Box::pin(backend.subscribe());
        assert!(
            tokio::time::timeout(Duration::from_millis(50), late.next())
                .await
                .is_err(),
            "nothing is kept for a listener that registers afterwards"
        );
    }

    #[tokio::test]
    async fn a_replay_after_the_listener_delivers_the_start_state_in_order() {
        let backend = headless("replay-late");
        store_start_state(&backend);
        let mut listener = Box::pin(backend.subscribe());
        backend
            .invoke(CommandName::ReplayRuntimeSnapshot, json!({}))
            .await
            .expect("the replay runs");
        let mut names = Vec::new();
        for _ in 0..6 {
            let event = tokio::time::timeout(Duration::from_secs(1), listener.next())
                .await
                .expect("the replay event arrives")
                .expect("the stream stays open");
            names.push(event.name);
        }
        assert_eq!(
            names,
            vec![
                EventName::Status,
                EventName::Gameflow,
                EventName::Locale,
                EventName::Summoner,
                EventName::ChampSelect,
                EventName::LoadingScreen,
            ]
        );
    }
}
