//! Static Data Dragon and CommunityDragon catalogs.
//!
//! Versions, the locale fallback and the disk cache follow `LolData.load` and
//! `LolData.loadMeta` (`ui/shared.js:331` and `:482`). Versioned files are
//! never fetched twice: a patch asset does not change, so the cache file is
//! the document. The optional CommunityDragon evidence is the exception: only
//! a usable document is kept, and an unusable or failed one is asked for again
//! a minute later, like `loadItemEvidence` (`ui/shared.js:261-285`). The item
//! table itself is built by `companion_core::items`; this module only fetches
//! and remembers.
//!
//! Each load also says what `LolData` knows next to the table: the patch that
//! loaded, the newest patch of the manifest it asked, whether the manifest
//! recheck failed, whether the evidence was complete, and, when it fails, the
//! manifest it asked and the server's wait ([`ItemDbLoad`],
//! [`StaticMetaLoad`], [`LoadFailure`]; the reply shapes are
//! `companion_ipc::payloads::catalog`).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context;
use companion_core::item_status::{
    FailureReport, ItemReport, ManifestNews, REVALIDATE_BACKOFF_MS, VERSION_TTL_MS,
};
use companion_core::items::ItemDb;
use companion_ipc::payloads::catalog::{ItemDbPayload, ManifestStatus, StaticLoadFailure};
use companion_ipc::payloads::Field;
use serde::Serialize;
use serde_json::Value;

use crate::fetch::{self, Fetch, FetchError};
use crate::lock_ext::LockExt;

const VERSIONS_URL: &str = "https://ddragon.leagueoflegends.com/api/versions.json";

/// How long a fetched manifest is believed. `ui/shared.js:159`
/// (VERSION_TTL_MS): the manifest changes with the patches, so it is
/// re-checked after six hours, not on every load.
const VERSIONS_TTL: Duration = Duration::from_millis(VERSION_TTL_MS);
/// Wait after a failed check before a second attempt. `ui/shared.js:160`
/// (REVALIDATE_BACKOFF_MS): an outage must not turn into a request per call.
const VERSIONS_ERROR_BACKOFF: Duration = Duration::from_millis(REVALIDATE_BACKOFF_MS);

/// Patch folders the caches keep: the active patch and its predecessor, the
/// same pair the evidence checks below remember.
const KEPT_PATCHES: usize = 2;

const VERSIONS_UNAVAILABLE: &str = "Data-Dragon-Version nicht verfügbar";

/// Champion, rune and summoner-spell catalogs for one patch and locale.
///
/// JSON keys are the numeric ids as strings, the way a `Value` object keeps
/// them and the way the later UI reads `champs[id]`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaticMeta {
    pub version: String,
    pub champions: Value,
    pub runes: Value,
    pub spells: Value,
    /// The runesReforged document as the CDN sent it (tree → slots → runes),
    /// the `LolData.runeTrees` of the old UI. The flat `runes` index loses the
    /// slots and their order, which the rune boards need. Added next to the
    /// existing fields: the old UI loads the document itself and ignores this
    /// one.
    #[serde(default)]
    pub rune_trees: Value,
}

/// `LolData.mapLocale`: German, Spanish and Korean keep their file, everything
/// else (including `en_GB` and an empty string) is `en_US`.
pub fn map_locale(locale: &str) -> &'static str {
    let locale = locale.to_ascii_lowercase();
    if locale.starts_with("de") {
        return "de_DE";
    }
    if locale.starts_with("es") {
        return "es_ES";
    }
    if locale.starts_with("ko") {
        return "ko_KR";
    }
    "en_US"
}

/// Item database for `locale`. `cache_dir` is the data folder; files land in
/// `cache/static/<version>/<locale>/`. `clock` is read at the manifest check
/// and again when a check completes; production passes `Instant::now`.
/// Test-only: production answers through [`item_db_answer`].
#[cfg(any(test, feature = "test-support"))]
pub async fn item_db<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
) -> anyhow::Result<ItemDb>
where
    C: Fn() -> Instant + Send + Sync,
{
    item_db_load(fetch, cache_dir, locale, clock)
        .await
        .map(|load| load.db)
        .map_err(|failure| failure.error)
}

/// Champion, rune and spell meta for `locale`. All three come from the same
/// patch: a partial catalog is not installed (`ui/shared.js:593`). The clock
/// behaves as in [`item_db`]. Test-only: production answers through
/// [`static_meta_answer`].
#[cfg(any(test, feature = "test-support"))]
pub async fn static_meta<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
) -> anyhow::Result<StaticMeta>
where
    C: Fn() -> Instant + Send + Sync,
{
    static_meta_load(fetch, cache_dir, locale, clock)
        .await
        .map(|load| load.meta)
        .map_err(|failure| failure.error)
}

/// A loaded item table and what `LolData` knows about it next to the table.
#[derive(Debug, Clone)]
pub struct ItemDbLoad {
    pub db: ItemDb,
    /// The patch that loaded, the manifest it asked, the evidence, and the
    /// server's wait for the newest patch when the table is its predecessor's.
    pub report: ItemReport,
    /// Why the newest patch did not load, when the table is its
    /// predecessor's (`itemStatus.error` of a fallback).
    pub fallback_error: Option<String>,
}

/// A loaded meta catalog and what `LolData` knows about it next to it.
#[derive(Debug, Clone)]
pub struct StaticMetaLoad {
    pub meta: StaticMeta,
    /// The manifest the load asked; `meta.version` is the patch that loaded.
    pub manifest: ManifestNews,
    /// Why the newest patch did not load, when `meta` is its predecessor's.
    pub fallback_error: Option<String>,
    /// The server's wait for the newest patch, when `meta` is its
    /// predecessor's.
    pub retry_after_ms: Option<u64>,
}

/// A load that served nothing, and what is known anyway: the manifest the
/// load asked (its patch is unknown when the manifest itself failed) and the
/// server's wait.
#[derive(Debug)]
pub struct LoadFailure {
    pub error: anyhow::Error,
    pub report: FailureReport,
}

/// The one construction of a [`LoadFailure`]: the error, the manifest news
/// the load can tell (or `None`), and the server's wait.
fn load_failure(
    error: anyhow::Error,
    manifest: Option<ManifestNews>,
    retry_after_ms: Option<u64>,
) -> LoadFailure {
    LoadFailure {
        error,
        report: FailureReport {
            manifest,
            retry_after_ms,
        },
    }
}

/// [`item_db`] with what the load knows besides the table. A failure of the
/// newest patch falls back to its direct predecessor (`ui/shared.js:354`); the
/// report then names both patches, so the caller marks the table `stale` and
/// asks again after the backoff. Test-only: production loads through
/// [`item_db_load_with`].
#[cfg(any(test, feature = "test-support"))]
pub async fn item_db_load<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
) -> Result<ItemDbLoad, LoadFailure>
where
    C: Fn() -> Instant + Send + Sync,
{
    item_db_load_with(fetch, cache_dir, locale, clock, true, None).await
}

/// [`item_db_load`] that tries the predecessor only with `allow_fallback`
/// and loads the patch `version` when the caller names it. The JS tries the
/// predecessor on a cold start alone (`!this.itemVersion`,
/// ui/shared.js:354-355): a caller that holds a table asks without, and a
/// failure of the newest patch is then its answer at once, with no
/// predecessor work in front of it. A caller that asked the manifest first
/// (`get_data_dragon_version`, like `load` awaits `loadVersion()`) names the
/// patch its key holds, and the load is of that patch, whatever the manifest
/// says by the time the call runs; the answer names it as the manifest's.
pub async fn item_db_load_with<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
    allow_fallback: bool,
    patch: Option<LoadPatch<'_>>,
) -> Result<ItemDbLoad, LoadFailure>
where
    C: Fn() -> Instant + Send + Sync,
{
    let locale = map_locale(locale);
    let plan = plan_of(fetch, &clock, patch).await?;
    let manifest = &plan;
    let (version, previous) = (plan.version.as_str(), plan.previous.as_deref());
    let current = match load_items(fetch, cache_dir, version, version, locale, &clock).await {
        Ok(loaded) => {
            return Ok(ItemDbLoad {
                report: ItemReport {
                    version: Some(version.to_owned()),
                    manifest: Some(manifest.news(&clock)),
                    evidence_complete: loaded.evidence_complete,
                    retry_after_ms: None,
                    evidence_recheck_after_ms: Some(remaining_ms(
                        Some(loaded.evidence_until),
                        clock(),
                    )),
                },
                db: loaded.db,
                fallback_error: None,
            })
        }
        Err(current) => current,
    };
    let retry_after_ms = retry_after_ms_of(&current);
    let Some(previous) = previous.filter(|_| allow_fallback) else {
        return Err(manifest.failure(current, retry_after_ms, &clock));
    };
    match load_items(fetch, cache_dir, previous, version, locale, &clock).await {
        Ok(loaded) => Ok(ItemDbLoad {
            report: ItemReport {
                version: Some(previous.to_owned()),
                manifest: Some(manifest.news(&clock)),
                evidence_complete: loaded.evidence_complete,
                retry_after_ms,
                evidence_recheck_after_ms: Some(remaining_ms(Some(loaded.evidence_until), clock())),
            },
            db: loaded.db,
            fallback_error: Some(format!("{current:#}")),
        }),
        Err(error) => Err(manifest.failure(error.context(current), retry_after_ms, &clock)),
    }
}

/// [`static_meta`] with what the load knows besides the catalog. Test-only:
/// production loads through [`static_meta_load_with`].
#[cfg(any(test, feature = "test-support"))]
pub async fn static_meta_load<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
) -> Result<StaticMetaLoad, LoadFailure>
where
    C: Fn() -> Instant + Send + Sync,
{
    static_meta_load_with(fetch, cache_dir, locale, clock, true, None).await
}

/// [`static_meta_load`] that tries the predecessor only with
/// `allow_fallback` (`!this.metaVersion`, ui/shared.js:500-501) and loads the
/// patch `version` when the caller names it, like [`item_db_load_with`].
pub async fn static_meta_load_with<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
    allow_fallback: bool,
    patch: Option<LoadPatch<'_>>,
) -> Result<StaticMetaLoad, LoadFailure>
where
    C: Fn() -> Instant + Send + Sync,
{
    let locale = map_locale(locale);
    let plan = plan_of(fetch, &clock, patch).await?;
    let manifest = &plan;
    let (version, previous) = (plan.version.as_str(), plan.previous.as_deref());
    let current = match load_meta(fetch, cache_dir, version, locale).await {
        Ok(meta) => {
            return Ok(StaticMetaLoad {
                meta,
                manifest: manifest.news(&clock),
                fallback_error: None,
                retry_after_ms: None,
            })
        }
        Err(current) => current,
    };
    let retry_after_ms = retry_after_ms_of(&current);
    let Some(previous) = previous.filter(|_| allow_fallback) else {
        return Err(manifest.failure(current, retry_after_ms, &clock));
    };
    match load_meta(fetch, cache_dir, previous, locale).await {
        Ok(meta) => Ok(StaticMetaLoad {
            meta,
            manifest: manifest.news(&clock),
            fallback_error: Some(format!("{current:#}")),
            retry_after_ms,
        }),
        Err(error) => Err(manifest.failure(error.context(current), retry_after_ms, &clock)),
    }
}

/// The shared answer scaffold of the catalog commands: with status the
/// caller's reply envelope (or the JSON error text), without it the plain
/// table or the plain error text.
fn answer_of<T>(
    load: Result<T, LoadFailure>,
    with_status: bool,
    reply: impl FnOnce(&T) -> Value,
    plain: impl FnOnce(T) -> Result<Value, String>,
) -> Result<Value, String> {
    match (load, with_status) {
        (Ok(load), true) => Ok(reply(&load)),
        (Ok(load), false) => plain(load),
        (Err(failure), true) => Err(failure_text(&failure)),
        (Err(failure), false) => Err(failure.error.to_string()),
    }
}

/// The answer of the `get_item_db` command. Without `with_status` it is what
/// it always was, the item table keyed by id or the plain error text; with it,
/// the envelope of [`item_db_reply`] or the JSON error of [`failure_text`].
/// `allow_fallback` (the `allowFallback` argument, `true` when absent) lets a
/// failure of the newest patch fall back to its predecessor; `version` (the
/// `version` argument) is the patch to load, the manifest's newest when
/// absent.
pub async fn item_db_answer<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
    with_status: bool,
    allow_fallback: bool,
    patch: Option<LoadPatch<'_>>,
) -> Result<Value, String>
where
    C: Fn() -> Instant + Send + Sync,
{
    answer_of(
        item_db_load_with(fetch, cache_dir, locale, clock, allow_fallback, patch).await,
        with_status,
        item_db_reply,
        |load| serde_json::to_value(load.db.items()).map_err(|error| error.to_string()),
    )
}

/// The answer of the `get_static_meta` command, with or without the status
/// like [`item_db_answer`].
pub async fn static_meta_answer<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
    with_status: bool,
    allow_fallback: bool,
    patch: Option<LoadPatch<'_>>,
) -> Result<Value, String>
where
    C: Fn() -> Instant + Send + Sync,
{
    answer_of(
        static_meta_load_with(fetch, cache_dir, locale, clock, allow_fallback, patch).await,
        with_status,
        static_meta_reply,
        |load| serde_json::to_value(load.meta).map_err(|error| error.to_string()),
    )
}

/// The `get_item_db` answer for a caller that asked `withStatus`.
pub fn item_db_reply(load: &ItemDbLoad) -> Value {
    let payload = ItemDbPayload {
        items: serde_json::to_value(load.db.items()).unwrap_or(Value::Null),
        version: field_of(load.report.version.clone()),
        manifest: load
            .report
            .manifest
            .as_ref()
            .map(ManifestStatus::of)
            .unwrap_or_default(),
        evidence_complete: Field::Value(load.report.evidence_complete),
        evidence_recheck_after_ms: field_of(load.report.evidence_recheck_after_ms),
        fallback_error: field_of(load.fallback_error.clone()),
        retry_after_ms: field_of(load.report.retry_after_ms),
    };
    serde_json::to_value(payload).unwrap_or(Value::Null)
}

/// The `get_static_meta` answer for a caller that asked `withStatus`: the
/// meta object with the manifest fields added.
pub fn static_meta_reply(load: &StaticMetaLoad) -> Value {
    let mut reply = serde_json::to_value(&load.meta).unwrap_or(Value::Null);
    if let Some(object) = reply.as_object_mut() {
        if let Ok(Value::Object(manifest)) =
            serde_json::to_value(ManifestStatus::of(&load.manifest))
        {
            object.extend(manifest);
        }
        if let Some(error) = &load.fallback_error {
            object.insert("fallbackError".to_owned(), Value::from(error.as_str()));
        }
        if let Some(wait) = load.retry_after_ms {
            object.insert("retryAfterMs".to_owned(), Value::from(wait));
        }
    }
    reply
}

/// The error text of a failed load for a caller that asked `withStatus`: a
/// JSON object whose `error` is the text a caller without it gets.
pub fn failure_text(failure: &LoadFailure) -> String {
    StaticLoadFailure {
        error: failure.error.to_string(),
        manifest: failure
            .report
            .manifest
            .as_ref()
            .map(ManifestStatus::of)
            .unwrap_or_default(),
        retry_after_ms: field_of(failure.report.retry_after_ms),
    }
    .to_error_text()
}

fn field_of<T>(value: Option<T>) -> Field<T> {
    value.map_or(Field::Absent, Field::Value)
}

/// The wait a `Retry-After` in the chain of `error` asks for, in ms from now.
fn retry_after_ms_of(error: &anyhow::Error) -> Option<u64> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<FetchError>())
        .and_then(FetchError::retry_at)
        .map(ms_until)
}

/// Whole milliseconds, rounded up: a wait is never cut short.
fn ceil_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros().div_ceil(1000)).unwrap_or(u64::MAX)
}

/// Whole milliseconds from now until `at`, rounded up.
fn ms_until(at: SystemTime) -> u64 {
    ceil_ms(
        at.duration_since(SystemTime::now())
            .unwrap_or(Duration::ZERO),
    )
}

/// The patch a reader decided to load after its manifest step
/// (`version + ":" + locale`), and the predecessor its manifest named for a
/// cold load (`candidates = previous ? [version, previous] : [version]`,
/// ui/shared.js:355-356, 501-502): the load works with exactly these,
/// whatever the host's manifest says by the time it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadPatch<'a> {
    pub version: &'a str,
    pub fallback: Option<&'a str>,
}

impl<'a> LoadPatch<'a> {
    /// The patch of the `version` argument with the `fallbackVersion` one;
    /// `None` without `version` (a fallback alone names nothing).
    pub fn of(version: Option<&'a str>, fallback: Option<&'a str>) -> Option<Self> {
        version.map(|version| Self { version, fallback })
    }
}

/// What a load works with: the manifest as the host knows it, the patch to
/// load and its predecessor (`this.versions?.find(candidate => candidate !==
/// version)`, ui/shared.js:355, 501).
struct Plan {
    manifest: Option<ManifestView>,
    version: String,
    previous: Option<String>,
}

impl Plan {
    /// What the load tells about the manifest: the patch it loads as the
    /// manifest's, with the host's own state of the list.
    fn news<C: Fn() -> Instant>(&self, clock: &C) -> ManifestNews {
        let (stale, recheck_after_ms) = match &self.manifest {
            Some(view) => (view.stale, Some(remaining_ms(view.next_check, clock()))),
            None => (false, None),
        };
        ManifestNews {
            version: Some(self.version.clone()),
            stale,
            recheck_after_ms,
            previous: None,
        }
    }

    fn failure<C: Fn() -> Instant>(
        &self,
        error: anyhow::Error,
        retry_after_ms: Option<u64>,
        clock: &C,
    ) -> LoadFailure {
        load_failure(error, Some(self.news(clock)), retry_after_ms)
    }
}

/// The patch a load loads and its predecessor. A reader that names its patch
/// ([`LoadPatch`]) decided both after its own manifest step: the load takes
/// them as they are and does not ask the manifest again; what it tells about
/// the manifest is the host's list as it stands, without a fetch. Without a
/// named patch (older readers, the old JS UI) the manifest's newest and its
/// predecessor, after the manifest step of the load itself.
async fn plan_of<F: Fetch, C>(
    fetch: &F,
    clock: &C,
    patch: Option<LoadPatch<'_>>,
) -> Result<Plan, LoadFailure>
where
    C: Fn() -> Instant + Send + Sync,
{
    if let Some(patch) = patch {
        // The patch becomes a folder of the disk cache and a segment of the
        // Data Dragon URL, read before any request: only a patch number may get
        // there, like the fallback below. The request names no manifest patch,
        // so the failure tells none.
        if !is_patch(patch.version) {
            return Err(load_failure(
                anyhow::anyhow!("keine gültige Patch-Version angefragt"),
                None,
                None,
            ));
        }
        return Ok(Plan {
            manifest: versions_cache().known(),
            version: patch.version.to_owned(),
            previous: patch
                .fallback
                .filter(|fallback| *fallback != patch.version && is_patch(fallback))
                .map(str::to_owned),
        });
    }
    match versions_cache().manifest(fetch, clock).await {
        Ok(view) => {
            let (version, previous) = match candidates(&view.versions) {
                Ok((version, previous)) => (version.to_owned(), previous.map(str::to_owned)),
                Err(error) => return Err(view.failure(error, None, clock)),
            };
            Ok(Plan {
                manifest: Some(view),
                version,
                previous,
            })
        }
        Err(failed) => Err(failed.into_load_failure()),
    }
}

/// The answer of the `get_data_dragon_version` command (`loadVersion()`):
/// the newest patch of the manifest, whether it is the stale list of a failed
/// recheck, and when the host checks it again; without any list a JSON error
/// like the catalog commands', with `manifestVersion: null`.
pub async fn manifest_answer<F: Fetch, C>(fetch: &F, clock: C) -> Result<Value, String>
where
    C: Fn() -> Instant + Send + Sync,
{
    match versions_cache().manifest(fetch, &clock).await {
        Ok(view) => {
            let news = ManifestNews {
                previous: candidates(&view.versions)
                    .ok()
                    .and_then(|(_, previous)| previous.map(str::to_owned)),
                ..view.news(&clock)
            };
            serde_json::to_value(ManifestStatus::of(&news)).map_err(|error| error.to_string())
        }
        Err(failed) => Err(failure_text(&failed.into_load_failure())),
    }
}

/// Latest version, and the direct predecessor only when the manifest lists
/// one. Cold start tries at most that one predecessor (`ui/shared.js:354`).
fn candidates(versions: &[String]) -> anyhow::Result<(&str, Option<&str>)> {
    let version = versions
        .first()
        .map(String::as_str)
        .filter(|version| is_patch(version))
        .context("Data Dragon lieferte keine gueltige Patch-Version")?;
    let previous = versions
        .iter()
        .map(String::as_str)
        .find(|candidate| *candidate != version && is_patch(candidate));
    Ok((version, previous))
}

fn is_patch(version: &str) -> bool {
    let mut parts = version.split('.');
    let three = [parts.next(), parts.next(), parts.next()];
    parts.next().is_none()
        && three.iter().all(|part| {
            part.is_some_and(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn versions_cache() -> &'static VersionsCache {
    static CACHE: std::sync::OnceLock<VersionsCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(VersionsCache::new)
}

/// The remembered manifest and when to believe it again. `LolData.loadVersion`
/// (`ui/shared.js:216`): a success re-arms the window with [`VERSIONS_TTL`], a
/// failure with [`VERSIONS_ERROR_BACKOFF`], and a known manifest keeps serving
/// while the window is closed, so a failed recheck degrades to the last list.
#[derive(Default)]
struct ManifestState {
    versions: Option<Vec<String>>,
    next_check: Option<Instant>,
    last_error: Option<String>,
    /// The last check failed while a list was known (`versionStatus.state ===
    /// "stale"`); a success clears it.
    stale: bool,
    /// The `Retry-After` of the last failure, if it carried one.
    retry_at: Option<SystemTime>,
}

impl ManifestState {
    /// The remembered list as a [`ManifestView`], `None` while none is known.
    fn view(&self) -> Option<ManifestView> {
        self.versions.as_ref().map(|versions| ManifestView {
            versions: versions.clone(),
            stale: self.stale,
            next_check: self.next_check,
        })
    }
}

/// The manifest a load works with: the list, whether it is the stale one of a
/// failed recheck, and when the window opens again.
#[derive(Debug, Clone)]
pub(crate) struct ManifestView {
    pub versions: Vec<String>,
    pub stale: bool,
    next_check: Option<Instant>,
}

impl ManifestView {
    /// What the load tells its caller about the manifest, at the time `clock`
    /// reads now.
    fn news<C: Fn() -> Instant>(&self, clock: &C) -> ManifestNews {
        ManifestNews {
            version: self.versions.first().cloned(),
            stale: self.stale,
            recheck_after_ms: Some(remaining_ms(self.next_check, clock())),
            previous: None,
        }
    }

    fn failure<C: Fn() -> Instant>(
        &self,
        error: anyhow::Error,
        retry_after_ms: Option<u64>,
        clock: &C,
    ) -> LoadFailure {
        load_failure(error, Some(self.news(clock)), retry_after_ms)
    }
}

/// A manifest check that failed with no list known.
#[derive(Debug)]
pub(crate) struct ManifestFailure {
    pub error: anyhow::Error,
    /// The server's `Retry-After`, in ms from now.
    pub retry_after_ms: Option<u64>,
    /// When the window opens again, in ms from now.
    pub recheck_after_ms: u64,
}

impl ManifestFailure {
    fn into_load_failure(self) -> LoadFailure {
        load_failure(
            self.error,
            Some(ManifestNews {
                version: None,
                stale: false,
                recheck_after_ms: Some(self.recheck_after_ms),
                previous: None,
            }),
            self.retry_after_ms,
        )
    }
}

fn remaining_ms(next_check: Option<Instant>, now: Instant) -> u64 {
    next_check.map_or(0, |next| ceil_ms(next.saturating_duration_since(now)))
}

/// The versions manifest with the re-check window of [`ManifestState`]. Time
/// is injected as a clock into [`VersionsCache::versions`], so the TTL and the
/// error backoff are testable without a wall clock, the way
/// `fetch::get_with_retry` injects its sleep.
#[derive(Default)]
pub struct VersionsCache {
    state: std::sync::Mutex<ManifestState>,
    /// Serializes manifest fetches. Concurrent cold or expired callers wait
    /// here and re-read the state the winner stored, the way `loadVersion`
    /// hands every caller the same in-flight promise (`ui/shared.js:217`).
    in_flight: tokio::sync::Mutex<()>,
}

impl VersionsCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The patch list for `clock`'s present: served from memory while the
    /// re-check window is closed, otherwise fetched once — concurrent callers
    /// share that one request. A success arms the window with
    /// [`VERSIONS_TTL`] from the moment the request completed, a failure with
    /// the later of [`VERSIONS_ERROR_BACKOFF`] and the server's `Retry-After`
    /// (`ui/shared.js:229` and `:237`). A known manifest keeps serving while
    /// the window is closed (`ui/shared.js:241`). Test-only: production reads
    /// the manifest through [`manifest`](Self::manifest).
    #[cfg(any(test, feature = "test-support"))]
    pub async fn versions<F: Fetch, C>(&self, fetch: &F, clock: C) -> anyhow::Result<Vec<String>>
    where
        C: Fn() -> Instant + Send + Sync,
    {
        self.manifest(fetch, &clock)
            .await
            .map(|manifest| manifest.versions)
            .map_err(|failure| failure.error)
    }

    /// [`versions`](Self::versions) with whether the list is the stale one
    /// of a failed recheck and when the window opens again, or, without any
    /// list, the failure with the server's wait.
    pub(crate) async fn manifest<F: Fetch, C>(
        &self,
        fetch: &F,
        clock: &C,
    ) -> Result<ManifestView, ManifestFailure>
    where
        C: Fn() -> Instant + Send + Sync,
    {
        if let Some(cached) = self.serve(clock())? {
            return Ok(cached);
        }
        // Held across the fetch on purpose: this is the in-flight merge. A
        // tokio mutex, so the future stays Send for the Tauri commands.
        let _in_flight = self.in_flight.lock().await;
        // The winner may have armed the window while we waited for it.
        if let Some(cached) = self.serve(clock())? {
            return Ok(cached);
        }
        let fetched = fetch::get_json(fetch, VERSIONS_URL).await;
        // Backoff and TTL start when the request ended, not when it began:
        // the JS handlers read Date.now() at completion too.
        let completed = clock();
        let mut state = self.state.lock_recover();
        match fetched {
            Ok(value) => match parse_versions(value) {
                Ok(versions) => {
                    state.versions = Some(versions);
                    state.next_check = Some(completed + VERSIONS_TTL);
                    state.last_error = None;
                    state.stale = false;
                    state.retry_at = None;
                    serve_stale_or_error(&state, completed)
                }
                Err(error) => {
                    arm_failure(&mut state, completed, None, error);
                    serve_stale_or_error(&state, completed)
                }
            },
            Err(error) => {
                let retry_at = error.retry_at();
                arm_failure(&mut state, completed, retry_at, error.into());
                serve_stale_or_error(&state, completed)
            }
        }
    }

    /// The manifest as it stands, whatever the window says, without a fetch;
    /// `None` while no list is known.
    fn known(&self) -> Option<ManifestView> {
        self.state.lock_recover().view()
    }

    /// The manifest while the window is closed; `Ok(None)` re-opens it. With
    /// no manifest at all, the recorded error is raised again.
    fn serve(&self, now: Instant) -> Result<Option<ManifestView>, ManifestFailure> {
        let state = self.state.lock_recover();
        match state.next_check {
            Some(next) if now < next => serve_stale_or_error(&state, now).map(Some),
            _ => Ok(None),
        }
    }
}

/// Arms the failure window with the later of the flat backoff and the wait a
/// server's `Retry-After` asked for, from the moment the request ended — the
/// JS catch reads `Date.now()` and takes the maximum (`ui/shared.js:237`). A
/// known list stays and turns stale (`ui/shared.js:238`).
fn arm_failure(
    state: &mut ManifestState,
    completed: Instant,
    retry_at: Option<SystemTime>,
    error: anyhow::Error,
) {
    let retry_wait = retry_at
        .and_then(|at| at.duration_since(SystemTime::now()).ok())
        .unwrap_or(Duration::ZERO);
    state.next_check = Some(completed + VERSIONS_ERROR_BACKOFF.max(retry_wait));
    state.last_error = Some(error.to_string());
    state.stale = state.versions.is_some();
    state.retry_at = retry_at;
}

/// A failed check still serves the last manifest; without one the error wins,
/// with the wait its server asked for. `fetch.rs` records `Retry-After` only
/// on 429 and 503; every other failure has no say in the window.
fn serve_stale_or_error(
    state: &ManifestState,
    now: Instant,
) -> Result<ManifestView, ManifestFailure> {
    match state.view() {
        Some(view) => Ok(view),
        None => Err(ManifestFailure {
            error: anyhow::anyhow!(state
                .last_error
                .clone()
                .unwrap_or_else(|| VERSIONS_UNAVAILABLE.to_owned())),
            retry_after_ms: state.retry_at.map(ms_until),
            recheck_after_ms: remaining_ms(state.next_check, now),
        }),
    }
}

/// The patch strings of a versions.json, in manifest order.
fn parse_versions(value: Value) -> anyhow::Result<Vec<String>> {
    let versions: Vec<String> = value
        .as_array()
        .context("versions.json ist kein Array")?
        .iter()
        .filter_map(|entry| entry.as_str().map(str::to_owned))
        .filter(|entry| is_patch(entry))
        .collect();
    if versions.is_empty() {
        anyhow::bail!("Data Dragon lieferte keine gueltige Patch-Version");
    }
    Ok(versions)
}

/// champion.json of the newest patch in `locale`, the champion map of
/// `data_dragon`. The patch comes from the shared manifest, so one versions
/// request serves this loader and the catalogs, and the document is kept with
/// the patch's other files: after the first start of a patch it comes from
/// disk.
pub(crate) async fn champion_list<F: Fetch>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
) -> anyhow::Result<Value> {
    let manifest = versions_cache()
        .manifest(fetch, &Instant::now)
        .await
        .map_err(|failure| failure.error)?;
    let version = manifest
        .versions
        .first()
        .context("keine Patch-Version gefunden")?;
    champion_list_at(fetch, cache_dir, version, locale).await
}

/// [`champion_list`] of a known patch: from disk when this patch and locale
/// were loaded before, otherwise fetched once and kept.
async fn champion_list_at<F: Fetch>(
    fetch: &F,
    cache_dir: &Path,
    version: &str,
    locale: &str,
) -> anyhow::Result<Value> {
    let dir = cache_root(cache_dir).join(version).join(locale);
    read_json(
        fetch,
        &dir.join("champion.json"),
        &format!("https://ddragon.leagueoflegends.com/cdn/{version}/data/{locale}/champion.json"),
    )
    .await
}

/// Drops the remembered manifest. Tests call this between cases; production
/// never does, because a process restart is the revalidation.
#[cfg(any(test, feature = "test-support"))]
pub fn clear_version_cache() {
    *versions_cache().state.lock_recover() = ManifestState::default();
}

/// An item table as [`load_items`] built it.
struct LoadedItems {
    db: ItemDb,
    /// Both parts of its evidence were usable.
    evidence_complete: bool,
    /// When the check of its patch's evidence ends.
    evidence_until: Instant,
}

/// The item table of `version`, the newest patch of the manifest being
/// `latest`, with the state of its evidence.
async fn load_items<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    version: &str,
    latest: &str,
    locale: &str,
    clock: &C,
) -> anyhow::Result<LoadedItems>
where
    C: Fn() -> Instant + Send + Sync,
{
    let dir = cache_root(cache_dir).join(version).join(locale);
    let item_url =
        format!("https://ddragon.leagueoflegends.com/cdn/{version}/data/{locale}/item.json");
    let data = read_json(fetch, &dir.join("item.json"), &item_url).await?;

    let patch = patch_of(version);
    let plugin_url = format!(
        "https://raw.communitydragon.org/{patch}/plugins/rcp-be-lol-game-data/global/default/v1/items.json"
    );
    let catalog_url = format!("https://raw.communitydragon.org/{patch}/game/items.cdtb.bin.json");
    // Evidence is optional: a missing, failed or unusable part leaves its slot
    // empty, the item table still builds, and a missing catalog is not
    // counter-evidence (shared.js:306).
    let (plugin, catalog, evidence_until) = evidence(
        fetch,
        &patch,
        [
            (&dir.join("items-plugin.json"), plugin_url.as_str()),
            (&dir.join("items-catalog.json"), catalog_url.as_str()),
        ],
        clock,
    )
    .await;
    let complete = plugin.is_some() && catalog.is_some();
    let evidence = evidence_doc(&patch, &plugin_url, &catalog_url, plugin, catalog);

    let db = ItemDb::from_data_dragon(&data, Some(&evidence), version, locale)
        .map_err(|error| anyhow::anyhow!(error))
        .with_context(|| format!("item.json {version} {locale}"))?;
    // The newest two patches stay cached; older folders are re-fetchable. The
    // scan and the recursive deletes run on the blocking pool, as the image
    // cache's prune does; awaited, so the folder is trimmed when the load
    // returns, as before. A failed task only skips this prune.
    let prune_dir = cache_dir.to_owned();
    let _ = tokio::task::spawn_blocking(move || prune_static_cache(&prune_dir, KEPT_PATCHES)).await;
    // `from_data_dragon` leaves the version fields empty; the loader is what
    // knows which patch was requested and which one actually loaded.
    Ok(LoadedItems {
        db: db.with_versions(Some(latest.to_owned()), Some(version.to_owned())),
        evidence_complete: complete,
        evidence_until,
    })
}

/// A plugin list is usable with at least one row (`pluginValid`,
/// ui/shared.js:270).
fn plugin_usable(value: &Value) -> bool {
    value.as_array().is_some_and(|rows| !rows.is_empty())
}

/// A catalog is usable when it is an object with at least one `ItemData` row
/// (`catalogValid`, ui/shared.js:271).
fn catalog_usable(value: &Value) -> bool {
    value.as_object().is_some_and(|rows| {
        rows.values()
            .any(|row| row.get("__type").and_then(Value::as_str) == Some("ItemData"))
    })
}

/// How long a check of the evidence of one patch stands: the usable parts it
/// found and until when no load asks again (`_itemEvidence`, ui/shared.js:263).
struct EvidenceCheck {
    patch: String,
    until: Instant,
    plugin: Option<Value>,
    catalog: Option<Value>,
}

/// The checks of the newest two patches, like the JS keeps the active and the
/// newest snapshot (ui/shared.js:283).
fn evidence_checks() -> &'static std::sync::Mutex<VecDeque<EvidenceCheck>> {
    static CHECKS: std::sync::OnceLock<std::sync::Mutex<VecDeque<EvidenceCheck>>> =
        std::sync::OnceLock::new();
    CHECKS.get_or_init(Default::default)
}

/// Drops the remembered evidence checks. Tests call this between cases.
#[cfg(any(test, feature = "test-support"))]
pub fn clear_evidence_cache() {
    evidence_checks().lock_recover().clear();
}

/// The two parts of the optional evidence of `patch`, each `None` when it is
/// not usable, and when the check of that patch ends. A usable part is kept on
/// disk (`files`: the path and url of the plugin list, then of the catalog)
/// and never fetched again. A part that is missing, failed or unusable is
/// fetched once more only after the window of the last check: a minute when
/// that check left a part unusable, six hours when both were usable
/// (ui/shared.js:265, 277). The check is one per patch, whatever the language
/// (`_itemEvidence`), so a load inside its window ends with it
/// (`revalidateAt: entry.until`). Each fetch is one attempt (`attempts: 1`),
/// and a part that answers unusable is not written down, so an earlier
/// unusable copy on disk never counts.
async fn evidence<F: Fetch, C>(
    fetch: &F,
    patch: &str,
    files: [(&Path, &str); 2],
    clock: &C,
) -> (Option<Value>, Option<Value>, Instant)
where
    C: Fn() -> Instant + Send + Sync,
{
    let [(plugin_path, plugin_url), (catalog_path, catalog_url)] = files;
    let (plugin_copy, catalog_copy) = futures_util::join!(
        read_reduced(plugin_path, project_plugin),
        read_reduced(catalog_path, project_catalog)
    );
    let mut plugin = plugin_copy.filter(plugin_usable);
    let mut catalog = catalog_copy.filter(catalog_usable);
    // A usable disk copy is already the document there.
    let on_disk = [plugin.is_some(), catalog.is_some()];
    let window_end = {
        let checks = evidence_checks().lock_recover();
        let check = checks.iter().find(|check| check.patch == patch);
        if let Some(check) = check {
            plugin = plugin.or_else(|| check.plugin.clone());
            catalog = catalog.or_else(|| check.catalog.clone());
        }
        check
            .map(|check| check.until)
            .filter(|until| clock() < *until)
    };
    // Whatever was usable once is the document; write down what only the
    // check remembered (another locale fetched it), over a missing or unusable
    // copy alike.
    for ((path, part), stored) in [(plugin_path, &plugin), (catalog_path, &catalog)]
        .into_iter()
        .zip(on_disk)
    {
        if let Some(part) = part.as_ref().filter(|_| !stored) {
            // Best effort: the part is in memory either way, and a failed copy
            // only means the next start fetches it again.
            let failed = match write_cached_async(path, part.clone()).await {
                Ok((_, written)) => written.err(),
                Err(error) => Some(error),
            };
            if let Some(error) = failed {
                tracing::warn!(?path, %error, "evidence copy not stored");
            }
        }
    }
    if let Some(until) = window_end {
        return (plugin, catalog, until);
    }
    if plugin.is_none() {
        plugin = fetch_usable(
            fetch,
            plugin_url,
            plugin_path,
            plugin_usable,
            project_plugin,
        )
        .await;
    }
    if catalog.is_none() {
        catalog = fetch_usable(
            fetch,
            catalog_url,
            catalog_path,
            catalog_usable,
            project_catalog,
        )
        .await;
    }
    let window = if plugin.is_some() && catalog.is_some() {
        VERSIONS_TTL
    } else {
        VERSIONS_ERROR_BACKOFF
    };
    let until = clock() + window;
    let mut checks = evidence_checks().lock_recover();
    checks.retain(|check| check.patch != patch);
    checks.push_back(EvidenceCheck {
        patch: patch.to_owned(),
        until,
        plugin: plugin.clone(),
        catalog: catalog.clone(),
    });
    while checks.len() > KEPT_PATCHES {
        checks.pop_front();
    }
    (plugin, catalog, until)
}

/// One attempt at an optional document: kept on disk (best effort, a failed
/// write is logged), reduced to what the item table reads, when it is usable;
/// `None` when it failed or is not usable.
async fn fetch_usable<F: Fetch>(
    fetch: &F,
    url: &str,
    path: &Path,
    usable: fn(&Value) -> bool,
    project: fn(Value) -> Value,
) -> Option<Value> {
    let bytes = fetch::get_with_retry(fetch, url, 1, tokio::time::sleep)
        .await
        .ok()?;
    let value = project(serde_json::from_slice(&bytes).ok()?);
    if !usable(&value) {
        return None;
    }
    let (value, written) = write_cached_async(path, value).await.ok()?;
    // The document is usable either way; a failed write only means it lives in
    // memory for this process and the next start fetches it again.
    if let Err(error) = written {
        tracing::warn!(?path, %error, "optional static document not stored");
    }
    Some(value)
}

/// The catalog fields `ItemDb::from_data_dragon` reads from an `ItemData` row.
const CATALOG_FIELDS: [&str; 4] = ["__type", "itemID", "epicness", "mRequiredLevel"];

/// The plugin fields `ItemDb::from_data_dragon` reads from a row.
const PLUGIN_FIELDS: [&str; 6] = [
    "id",
    "iconPath",
    "specialRecipe",
    "inStore",
    "requiredChampion",
    "requiredAlly",
];

/// The item catalog reduced to the `ItemData` rows and the fields the item
/// table reads (`CATALOG_FIELDS` and `mItemDataAvailability.mInStore`). The
/// full document runs to 16 MB; this is what stays on disk and in memory, so
/// a start parses a few hundred KB. A row of another type never verifies an
/// item, so dropping it changes no decision, and `catalog_usable` answers the
/// same for both forms.
fn project_catalog(value: Value) -> Value {
    let Value::Object(rows) = value else {
        return value;
    };
    let kept = rows
        .into_iter()
        .filter(|(_, row)| row.get("__type").and_then(Value::as_str) == Some("ItemData"))
        .map(|(key, row)| {
            let mut fields = serde_json::Map::new();
            for field in CATALOG_FIELDS {
                if let Some(value) = row.get(field) {
                    fields.insert(field.to_owned(), value.clone());
                }
            }
            if let Some(in_store) = row.pointer("/mItemDataAvailability/mInStore") {
                fields.insert(
                    "mItemDataAvailability".to_owned(),
                    serde_json::json!({ "mInStore": in_store }),
                );
            }
            (key, Value::Object(fields))
        })
        .collect();
    Value::Object(kept)
}

/// The plugin list with each row reduced to `PLUGIN_FIELDS`. Every row stays,
/// so `plugin_usable` answers the same for both forms.
fn project_plugin(value: Value) -> Value {
    let Value::Array(rows) = value else {
        return value;
    };
    let kept = rows
        .into_iter()
        .map(|row| match row {
            Value::Object(mut fields) => {
                fields.retain(|field, _| PLUGIN_FIELDS.contains(&field.as_str()));
                Value::Object(fields)
            }
            other => other,
        })
        .collect();
    Value::Array(kept)
}

/// The disk copy of a document, reduced by `project`. A copy an older build
/// stored in full is rewritten in the reduced form, so the next start reads
/// the small file.
async fn read_reduced(path: &Path, project: fn(Value) -> Value) -> Option<Value> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let bytes = std::fs::read(&path).ok()?;
        let value = project(serde_json::from_slice(&bytes).ok()?);
        if serde_json::to_vec(&value).is_ok_and(|reduced| reduced.len() < bytes.len()) {
            // The reduced value is the answer either way; a failed rewrite only
            // leaves the full copy for the next start to reduce again.
            if let Err(error) = write_cached(&path, &value) {
                tracing::warn!(?path, %error, "reduced copy not rewritten");
            }
        }
        Some(value)
    })
    .await
    .ok()
    .flatten()
}

/// The evidence document the item table reads. It takes the parts over rather
/// than copying them: the catalog runs to several MB.
fn evidence_doc(
    patch: &str,
    plugin_url: &str,
    catalog_url: &str,
    plugin: Option<Value>,
    catalog: Option<Value>,
) -> Value {
    serde_json::json!({
        "patch": patch,
        "urls": [plugin_url, catalog_url],
        "plugin": plugin.unwrap_or(Value::Array(Vec::new())),
        "catalog": catalog.unwrap_or(Value::Object(Default::default())),
    })
}

async fn load_meta<F: Fetch>(
    fetch: &F,
    cache_dir: &Path,
    version: &str,
    locale: &str,
) -> anyhow::Result<StaticMeta> {
    let dir = cache_root(cache_dir).join(version).join(locale);
    let base = format!("https://ddragon.leagueoflegends.com/cdn/{version}/data/{locale}");
    // All three are required. A failure of one fails the patch, so the caller
    // can fall back without mixing languages or versions.
    let champs = read_json_reduced(
        fetch,
        &dir.join("championFull.json"),
        &format!("{base}/championFull.json"),
        project_champions,
    )
    .await
    .context("championFull")?;
    let runes = read_json(
        fetch,
        &dir.join("runesReforged.json"),
        &format!("{base}/runesReforged.json"),
    )
    .await
    .context("runesReforged")?;
    let spells = read_json(
        fetch,
        &dir.join("summoner.json"),
        &format!("{base}/summoner.json"),
    )
    .await
    .context("summoner")?;
    parse_meta(version, champs, runes, spells)
}

/// One document's asset version against the patch being loaded; a document
/// without a version string passes, like the JS check it mirrors.
fn check_asset_version(doc: &Value, version: &str, name: &str) -> anyhow::Result<()> {
    if doc
        .get("version")
        .and_then(Value::as_str)
        .is_some_and(|v| v != version)
    {
        anyhow::bail!("{name}: Assetversion stimmt nicht überein");
    }
    Ok(())
}

/// The shape `LolData.loadMeta` installs: numeric id -> champion/rune/spell.
fn parse_meta(
    version: &str,
    champs_doc: Value,
    runes_doc: Value,
    spells_doc: Value,
) -> anyhow::Result<StaticMeta> {
    check_asset_version(&champs_doc, version, "champs")?;
    check_asset_version(&spells_doc, version, "spells")?;

    let mut champions = serde_json::Map::new();
    let table = champs_doc
        .get("data")
        .and_then(Value::as_object)
        .context("champs: data-Objekt fehlt")?;
    for champ in table.values() {
        let Some(id) = champ.get("key").and_then(Value::as_str) else {
            continue;
        };
        if id.parse::<i64>().is_err() || champ.get("id").and_then(Value::as_str).is_none() {
            continue;
        }
        let Some(name) = champ.get("name").and_then(Value::as_str) else {
            continue;
        };
        let mut abilities = serde_json::Map::new();
        if let Some(spells) = champ.get("spells").and_then(Value::as_array) {
            for (index, key) in ["Q", "W", "E", "R"].iter().enumerate() {
                if let Some(file) = spells
                    .get(index)
                    .and_then(|spell| spell.pointer("/image/full"))
                    .and_then(Value::as_str)
                    .filter(|file| !file.is_empty())
                {
                    abilities.insert((*key).to_owned(), Value::String(file.to_owned()));
                }
            }
        }
        champions.insert(
            id.to_owned(),
            serde_json::json!({
                "slug": champ["id"],
                "name": name,
                "title": champ.get("title").and_then(Value::as_str).unwrap_or(""),
                "blurb": champ.get("blurb").and_then(Value::as_str).unwrap_or(""),
                "tags": champ.get("tags").cloned().unwrap_or(Value::Array(Vec::new())),
                "info": champ.get("info").cloned().unwrap_or(Value::Null),
                "stats": champ.get("stats").cloned().unwrap_or(Value::Null),
                "abilities": abilities,
            }),
        );
    }
    if champions.is_empty() {
        anyhow::bail!("champs: leere Champion-Liste");
    }

    let trees = runes_doc.as_array().context("runes: leere Baum-Liste")?;
    if trees.is_empty() {
        anyhow::bail!("runes: leere Baum-Liste");
    }
    let mut runes = serde_json::Map::new();
    for tree in trees {
        let Some(id) = tree.get("id") else {
            continue;
        };
        let key = json_key(id);
        runes.insert(
            key,
            serde_json::json!({
                "icon": tree.get("icon").and_then(Value::as_str).unwrap_or(""),
                "name": tree.get("name").and_then(Value::as_str).unwrap_or(""),
            }),
        );
        let tree_id = tree.get("id").cloned().unwrap_or(Value::Null);
        for slot in tree
            .get("slots")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for rune in slot
                .get("runes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(rune_id) = rune.get("id") else {
                    continue;
                };
                runes.insert(
                    json_key(rune_id),
                    serde_json::json!({
                        "icon": rune.get("icon").and_then(Value::as_str).unwrap_or(""),
                        "name": rune.get("name").and_then(Value::as_str).unwrap_or(""),
                        "tree": tree_id,
                    }),
                );
            }
        }
    }
    // Removed runes stay in the local match history. Data Dragon still serves
    // the images; the index no longer lists them (ui/shared.js:473).
    for legacy in LEGACY_RUNES {
        runes.entry(legacy.id.to_owned()).or_insert_with(
            || serde_json::json!({ "icon": legacy.icon, "name": legacy.name, "tree": legacy.tree }),
        );
    }

    let mut spells = serde_json::Map::new();
    let spell_table = spells_doc
        .get("data")
        .and_then(Value::as_object)
        .context("spells: data-Objekt fehlt")?;
    for spell in spell_table.values() {
        let Some(id) = spell
            .get("key")
            .and_then(Value::as_str)
            .filter(|id| id.parse::<i64>().is_ok())
        else {
            continue;
        };
        let Some(img) = spell
            .pointer("/image/full")
            .and_then(Value::as_str)
            .filter(|img| !img.is_empty())
        else {
            continue;
        };
        spells.insert(
            id.to_owned(),
            serde_json::json!({
                "img": img,
                "name": spell.get("name").and_then(Value::as_str).unwrap_or(""),
            }),
        );
    }
    if spells.is_empty() {
        anyhow::bail!("spells: leere Zauberliste");
    }

    Ok(StaticMeta {
        version: version.to_owned(),
        champions: Value::Object(champions),
        runes: Value::Object(runes),
        spells: Value::Object(spells),
        rune_trees: runes_doc,
    })
}

/// `ui/shared.js:473`. Kept so a historic match still resolves an icon.
struct LegacyRune {
    id: &'static str,
    icon: &'static str,
    name: &'static str,
    tree: i64,
}

const LEGACY_RUNES: &[LegacyRune] = &[
    LegacyRune {
        id: "8120",
        icon: "perk-images/Styles/Domination/DarkHarvest/DarkHarvest.png",
        name: "Dark Harvest",
        tree: 8100,
    },
    LegacyRune {
        id: "8136",
        icon: "perk-images/Styles/Domination/HailOfBlades/HailOfBlades.png",
        name: "Hail of Blades",
        tree: 8100,
    },
    LegacyRune {
        id: "8123",
        icon: "perk-images/Styles/Domination/TasteOfBlood/GreenTerror_TasteOfBlood.png",
        name: "Taste of Blood",
        tree: 8100,
    },
    LegacyRune {
        id: "8138",
        icon: "perk-images/Styles/Domination/EyeballCollection/EyeballCollection.png",
        name: "Eyeball Collection",
        tree: 8100,
    },
    LegacyRune {
        id: "8142",
        icon: "perk-images/Styles/Domination/RelentlessHunter/RelentlessHunter.png",
        name: "Relentless Hunter",
        tree: 8100,
    },
    LegacyRune {
        id: "8146",
        icon: "perk-images/Styles/Domination/UltimateHunter/UltimateHunter.png",
        name: "Ultimate Hunter",
        tree: 8100,
    },
];

fn json_key(value: &Value) -> String {
    match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn patch_of(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

fn cache_root(cache_dir: &Path) -> PathBuf {
    cache_dir.join("cache").join("static")
}

/// Keeps the `keep` newest patch folders under `cache/static`. Older patches
/// are re-fetchable; without this the versioned cache grows with every patch
/// and `production never clears` becomes unbounded disk use. Best effort: a
/// failed scan or remove only costs a re-download later. Blocking.
fn prune_static_cache(cache_dir: &Path, keep: usize) {
    let root = cache_root(cache_dir);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    let mut dirs: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, path))
        })
        .collect();
    if dirs.len() <= keep {
        return;
    }
    dirs.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (_, path) in dirs.into_iter().skip(keep) {
        let _ = std::fs::remove_dir_all(path);
    }
}

/// Versioned file: read the disk copy, fetch only when it is absent.
async fn read_json<F: Fetch>(fetch: &F, path: &Path, url: &str) -> anyhow::Result<Value> {
    if let Some(cached) = read_cached(path).await {
        return Ok(cached);
    }
    let value = fetch::get_json(fetch, url)
        .await
        .with_context(|| url.to_owned())?;
    let (value, written) = write_cached_async(path, value).await?;
    written?;
    Ok(value)
}

/// Like [`read_json`], with the document reduced by `project` before it is
/// kept on disk, and a full copy on disk read reduced and rewritten.
async fn read_json_reduced<F: Fetch>(
    fetch: &F,
    path: &Path,
    url: &str,
    project: fn(Value) -> Value,
) -> anyhow::Result<Value> {
    if let Some(cached) = read_reduced(path, project).await {
        return Ok(cached);
    }
    let value = project(
        fetch::get_json(fetch, url)
            .await
            .with_context(|| url.to_owned())?,
    );
    let (value, written) = write_cached_async(path, value).await?;
    written?;
    Ok(value)
}

/// The champion fields `parse_meta` reads: the champion table keeps id, key,
/// name, title, blurb, tags, info, stats and the image file of each spell.
/// championFull.json carries lore, skins, tips and spell texts as well and
/// runs to 2 MB; the reduced copy is a tenth of that.
fn project_champions(value: Value) -> Value {
    let Value::Object(mut doc) = value else {
        return value;
    };
    if let Some(Value::Object(table)) = doc.get_mut("data") {
        for champ in table.values_mut() {
            let Value::Object(fields) = champ else {
                continue;
            };
            fields.retain(|field, _| {
                matches!(
                    field.as_str(),
                    "id" | "key"
                        | "name"
                        | "title"
                        | "blurb"
                        | "tags"
                        | "info"
                        | "stats"
                        | "spells"
                )
            });
            if let Some(Value::Array(spells)) = fields.get_mut("spells") {
                for spell in spells.iter_mut() {
                    let image = spell.pointer("/image/full").cloned();
                    *spell = match image {
                        Some(full) => serde_json::json!({ "image": { "full": full } }),
                        None => serde_json::json!({}),
                    };
                }
            }
        }
    }
    doc.retain(|field, _| matches!(field.as_str(), "version" | "data" | "type" | "format"));
    Value::Object(doc)
}

/// The disk copy of a document, `None` when it is absent or no JSON. Read and
/// parsed on the blocking pool: every catalog load reads these files, the item
/// catalog runs to several MB, and a parse that size must not hold up an async
/// worker.
async fn read_cached(path: &Path) -> Option<Value> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let bytes = std::fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    })
    .await
    .ok()
    .flatten()
}

/// [`write_cached`] on the blocking pool, the counterpart of [`read_cached`]:
/// serializing and writing a multi-MB catalog document must not hold up the
/// thread that polls the loader (a runtime worker for the overlay, the UI
/// thread for the window). The document moves to the task and comes back
/// with the outcome of the write, so it is not copied. The outer error is a
/// task that never ran (runtime shutdown); a panic is resumed on the caller.
async fn write_cached_async(
    path: &Path,
    value: Value,
) -> anyhow::Result<(Value, anyhow::Result<()>)> {
    let path = path.to_owned();
    let task = tokio::task::spawn_blocking(move || {
        let written = write_cached(&path, &value);
        (value, written)
    });
    match task.await {
        Ok(done) => Ok(done),
        Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        Err(error) => Err(error.into()),
    }
}

/// Blocking: async callers go through [`write_cached_async`].
fn write_cached(path: &Path, value: &Value) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec(value)?;
    // A versioned asset is immutable, so a torn write must not become a hit.
    // Write beside the target and rename.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// Serves fixed documents and records every request; anything else is a 404.
    #[derive(Default)]
    struct Documents {
        files: HashMap<String, Vec<u8>>,
        hits: Mutex<Vec<String>>,
    }

    impl Fetch for Documents {
        async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
            self.hits.lock_recover().push(url.to_owned());
            self.files
                .get(url)
                .cloned()
                .ok_or_else(|| FetchError::Status {
                    status: 404,
                    url: url.to_owned(),
                    retry_after: None,
                })
        }
    }

    impl Documents {
        fn hits(&self) -> Vec<String> {
            self.hits.lock_recover().clone()
        }
    }

    /// The patch is the first well-formed entry; an empty list, `null` and an
    /// empty string are no patch (an empty one would request `/cdn//data/`).
    #[test]
    fn the_manifest_takes_the_first_well_formed_patch() {
        assert!(parse_versions(serde_json::json!([])).is_err());
        assert!(parse_versions(serde_json::json!([null])).is_err());
        assert!(parse_versions(serde_json::json!([""])).is_err());
        assert_eq!(
            parse_versions(serde_json::json!(["14.15.1", "14.14.1"])).unwrap()[0],
            "14.15.1"
        );
    }

    /// The champion list of a patch is fetched once per locale; the next
    /// start reads it from the patch folder without a request.
    #[tokio::test]
    async fn the_champion_list_is_fetched_once_per_patch_and_locale() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/champion.json";
        let doc = serde_json::json!({ "version": "16.24.1", "data": { "Ahri": { "key": "103", "id": "Ahri", "name": "Ahri" } } });
        let mut fetch = Documents::default();
        fetch
            .files
            .insert(url.to_owned(), serde_json::to_vec(&doc).unwrap());

        let first = champion_list_at(&fetch, dir.path(), "16.24.1", "en_US")
            .await
            .unwrap();
        let second = champion_list_at(&fetch, dir.path(), "16.24.1", "en_US")
            .await
            .unwrap();

        assert_eq!(first, doc);
        assert_eq!(second, doc, "the kept copy is the document");
        assert_eq!(fetch.hits(), [url], "the second load is served from disk");
        assert!(dir
            .path()
            .join("cache/static/16.24.1/en_US/champion.json")
            .is_file());
    }

    /// A load in another language reuses the evidence the check of its patch
    /// remembers and writes it into its own folder, also over an unusable copy
    /// an older build left there, so that folder holds the document from then on.
    #[tokio::test]
    async fn remembered_evidence_replaces_an_unusable_copy_of_another_locale() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../companion-core/tests/fixtures/items-16.18.1.json"
        ))
        .unwrap();
        let version = fixture["dataDragon"]["version"].as_str().unwrap();
        let patch = fixture["evidence"]["patch"].as_str().unwrap();
        let plugin_url = format!(
            "https://raw.communitydragon.org/{patch}/plugins/rcp-be-lol-game-data/global/default/v1/items.json"
        );
        let catalog_url =
            format!("https://raw.communitydragon.org/{patch}/game/items.cdtb.bin.json");
        let mut fetch = Documents::default();
        for locale in ["en_US", "de_DE"] {
            fetch.files.insert(
                format!(
                    "https://ddragon.leagueoflegends.com/cdn/{version}/data/{locale}/item.json"
                ),
                serde_json::to_vec(&fixture["dataDragon"]).unwrap(),
            );
        }
        fetch.files.insert(
            plugin_url.clone(),
            serde_json::to_vec(&fixture["evidence"]["plugin"]).unwrap(),
        );
        fetch.files.insert(
            catalog_url.clone(),
            serde_json::to_vec(&fixture["evidence"]["catalog"]).unwrap(),
        );
        let dir = tempfile::tempdir().unwrap();
        let named = LoadPatch::of(Some(version), None);
        let t0 = Instant::now();

        let english = item_db_load_with(&fetch, dir.path(), "en_US", move || t0, false, named)
            .await
            .unwrap_or_else(|failure| panic!("{}", failure.error));
        assert!(english.report.evidence_complete);

        let german = cache_root(dir.path()).join(version).join("de_DE");
        std::fs::create_dir_all(&german).unwrap();
        std::fs::write(german.join("items-plugin.json"), b"[]").unwrap();
        let later = t0 + Duration::from_secs(1);
        let load = item_db_load_with(&fetch, dir.path(), "de_DE", move || later, false, named)
            .await
            .unwrap_or_else(|failure| panic!("{}", failure.error));
        assert!(load.report.evidence_complete);
        let evidence_hits = fetch
            .hits()
            .iter()
            .filter(|url| **url == plugin_url || **url == catalog_url)
            .count();
        assert_eq!(evidence_hits, 2, "only the first language asked for it");
        let stored = |name: &str| -> Value {
            serde_json::from_slice(&std::fs::read(german.join(name)).unwrap()).unwrap()
        };
        assert_eq!(
            stored("items-plugin.json"),
            project_plugin(fixture["evidence"]["plugin"].clone())
        );
        assert_eq!(
            stored("items-catalog.json"),
            project_catalog(fixture["evidence"]["catalog"].clone())
        );
    }

    /// The reduced evidence builds the same item table as the full documents.
    #[test]
    fn the_reduced_evidence_builds_the_same_item_table() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../companion-core/tests/fixtures/items-16.18.1.json"
        ))
        .unwrap();
        let version = fixture["dataDragon"]["version"].as_str().unwrap();
        let full = fixture["evidence"].clone();
        let mut reduced = full.clone();
        reduced["plugin"] = project_plugin(full["plugin"].clone());
        reduced["catalog"] = project_catalog(full["catalog"].clone());
        assert!(plugin_usable(&reduced["plugin"]) && catalog_usable(&reduced["catalog"]));
        let of = |evidence: &Value| {
            ItemDb::from_data_dragon(&fixture["dataDragon"], Some(evidence), version, "en_US")
                .unwrap()
        };
        assert_eq!(of(&reduced), of(&full));
        let full_len = serde_json::to_vec(&full).unwrap().len();
        let reduced_len = serde_json::to_vec(&reduced).unwrap().len();
        assert!(reduced_len <= full_len, "{reduced_len} > {full_len}");
    }

    /// The reduced championFull builds the same static meta as the full one.
    #[test]
    fn the_reduced_champion_table_builds_the_same_meta() {
        let full = serde_json::json!({
            "type": "champion", "format": "full", "version": "16.24.1",
            "keys": { "103": "Ahri" },
            "data": {
                "Ahri": {
                    "id": "Ahri", "key": "103", "name": "Ahri", "title": "the Nine-Tailed Fox",
                    "blurb": "Innately connected", "lore": "A long text", "tags": ["Mage", "Assassin"],
                    "info": { "attack": 3, "defense": 4, "magic": 8, "difficulty": 5 },
                    "stats": { "hp": 590, "armor": 21 },
                    "skins": [{ "id": "103000", "num": 0, "name": "default" }],
                    "allytips": ["tip"], "enemytips": ["tip"], "partype": "Mana",
                    "passive": { "name": "Essence Theft", "image": { "full": "Ahri_P.png" } },
                    "spells": [
                        { "id": "AhriQ", "description": "x", "tooltip": "y", "image": { "full": "AhriQ.png", "w": 64 } },
                        { "id": "AhriW", "image": { "full": "AhriW.png" } },
                        { "id": "AhriE", "image": { "full": "" } },
                        { "id": "AhriR" }
                    ]
                },
                "Broken": { "id": "Broken", "key": "x", "name": "Broken" }
            }
        });
        let runes =
            serde_json::json!([{ "id": 8100, "icon": "d.png", "name": "Domination", "slots": [] }]);
        let spells = serde_json::json!({ "version": "16.24.1", "data": {
            "SummonerFlash": { "key": "4", "name": "Flash", "image": { "full": "SummonerFlash.png" } }
        }});
        let reduced = project_champions(full.clone());
        assert!(reduced.get("keys").is_none() && reduced["data"]["Ahri"].get("lore").is_none());
        assert_eq!(
            parse_meta("16.24.1", reduced, runes.clone(), spells.clone()).unwrap(),
            parse_meta("16.24.1", full, runes, spells).unwrap()
        );
    }

    /// A full catalog an older build stored is read in the reduced form and
    /// rewritten that way; a reduced copy is left as it is.
    #[tokio::test]
    async fn a_full_disk_copy_is_rewritten_reduced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("items-catalog.json");
        let full = serde_json::json!({
            "Items/1001": {
                "__type": "ItemData", "itemID": 1001, "epicness": 1, "mRequiredLevel": 0,
                "mItemDataAvailability": { "mInStore": true, "mHidden": false },
                "mDisplayName": "Boots", "mItemCalculations": { "a": [1, 2, 3] }
            },
            "Spells/Foo": { "__type": "SpellObject", "mScriptName": "Foo" }
        });
        std::fs::write(&path, serde_json::to_vec(&full).unwrap()).unwrap();
        let read = read_reduced(&path, project_catalog).await.unwrap();
        let expected = serde_json::json!({
            "Items/1001": {
                "__type": "ItemData", "itemID": 1001, "epicness": 1, "mRequiredLevel": 0,
                "mItemDataAvailability": { "mInStore": true }
            }
        });
        assert_eq!(read, expected);
        let on_disk: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(on_disk, expected, "the reduced form replaced the full copy");
    }

    /// The named patch is a folder of the disk cache and a segment of the URL. A
    /// value that is no patch number is refused before anything is read or
    /// requested, so `cache/static/../../outside` never reaches the file planted
    /// there.
    #[tokio::test]
    async fn a_named_patch_that_is_no_patch_number_reads_and_requests_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside").join("en_US");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(
            outside.join("item.json"),
            br#"{"data":{"1001":{"name":"Boots","gold":{"total":300}}}}"#,
        )
        .unwrap();
        let fetch = Documents::default();
        for version in ["../../outside", "16.18.1/../../../outside", "16.18", ""] {
            let named = LoadPatch::of(Some(version), None);
            let items =
                item_db_load_with(&fetch, dir.path(), "en_US", Instant::now, false, named).await;
            assert!(items.is_err(), "{version:?} loaded an item table");
            let meta =
                static_meta_load_with(&fetch, dir.path(), "en_US", Instant::now, false, named)
                    .await;
            assert!(meta.is_err(), "{version:?} loaded a meta catalog");
        }
        assert!(fetch.hits().is_empty(), "requested: {:?}", fetch.hits());
    }
}
