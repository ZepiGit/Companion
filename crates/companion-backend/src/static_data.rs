//! Static Data Dragon and CommunityDragon catalogs.
//!
//! Versions, the locale fallback and the disk cache follow `LolData.load` and
//! `LolData.loadMeta` (`ui/shared.js:331` and `:482`). Versioned files are
//! never fetched twice: a patch asset does not change, so the cache file is
//! the document. The item table itself is built by `companion_core::items`;
//! this module only fetches and remembers.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context;
use companion_core::items::ItemDb;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fetch::{self, Fetch, FetchError};

const VERSIONS_URL: &str = "https://ddragon.leagueoflegends.com/api/versions.json";

/// How long a fetched manifest is believed. `ui/shared.js:159`
/// (VERSION_TTL_MS): the manifest changes with the patches, so it is
/// re-checked after six hours, not on every load.
const VERSIONS_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// Wait after a failed check before a second attempt. `ui/shared.js:160`
/// (REVALIDATE_BACKOFF_MS): an outage must not turn into a request per call.
const VERSIONS_ERROR_BACKOFF: Duration = Duration::from_secs(60);

const VERSIONS_UNAVAILABLE: &str = "Data-Dragon-Version nicht verfuegbar";

/// Champion, rune and summoner-spell catalogs for one patch and locale.
///
/// JSON keys are the numeric ids as strings, the way a `Value` object keeps
/// them and the way the later UI reads `champs[id]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
pub async fn item_db<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
) -> anyhow::Result<ItemDb>
where
    C: Fn() -> Instant + Send + Sync,
{
    let locale = map_locale(locale);
    let versions = load_versions(fetch, clock).await?;
    let (version, previous) = candidates(&versions)?;
    match load_items(fetch, cache_dir, version, locale).await {
        Ok(db) => Ok(db),
        Err(current) => {
            let Some(previous) = previous else {
                return Err(current);
            };
            load_items(fetch, cache_dir, previous, locale)
                .await
                .context(current)
        }
    }
}

/// Champion, rune and spell meta for `locale`. All three come from the same
/// patch: a partial catalog is not installed (`ui/shared.js:593`). The clock
/// behaves as in [`item_db`].
pub async fn static_meta<F: Fetch, C>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
    clock: C,
) -> anyhow::Result<StaticMeta>
where
    C: Fn() -> Instant + Send + Sync,
{
    let locale = map_locale(locale);
    let versions = load_versions(fetch, clock).await?;
    let (version, previous) = candidates(&versions)?;
    match load_meta(fetch, cache_dir, version, locale).await {
        Ok(meta) => Ok(meta),
        Err(current) => {
            let Some(previous) = previous else {
                return Err(current);
            };
            load_meta(fetch, cache_dir, previous, locale)
                .await
                .context(current)
        }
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

async fn load_versions<F: Fetch, C>(fetch: &F, clock: C) -> anyhow::Result<Vec<String>>
where
    C: Fn() -> Instant + Send + Sync,
{
    versions_cache().versions(fetch, clock).await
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
    /// the window is closed (`ui/shared.js:241`).
    pub async fn versions<F: Fetch, C>(&self, fetch: &F, clock: C) -> anyhow::Result<Vec<String>>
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
        let mut state = self.state.lock().expect("versions state");
        match fetched {
            Ok(value) => match parse_versions(value) {
                Ok(versions) => {
                    state.versions = Some(versions.clone());
                    state.next_check = Some(completed + VERSIONS_TTL);
                    state.last_error = None;
                    Ok(versions)
                }
                Err(error) => {
                    arm_failure(&mut state, completed, Duration::ZERO, error);
                    serve_stale_or_error(&state)
                }
            },
            Err(error) => {
                let wait = retry_wait(&error);
                arm_failure(&mut state, completed, wait, error.into());
                serve_stale_or_error(&state)
            }
        }
    }

    /// The manifest while the window is closed; `Ok(None)` re-opens it. With
    /// no manifest at all, the recorded error is raised again.
    fn serve(&self, now: Instant) -> anyhow::Result<Option<Vec<String>>> {
        let state = self.state.lock().expect("versions state");
        match state.next_check {
            Some(next) if now < next => match &state.versions {
                Some(versions) => Ok(Some(versions.clone())),
                None => Err(anyhow::anyhow!(state
                    .last_error
                    .clone()
                    .unwrap_or_else(|| VERSIONS_UNAVAILABLE.to_owned()))),
            },
            _ => Ok(None),
        }
    }
}

/// Arms the failure window with the later of the flat backoff and the wait a
/// server's `Retry-After` asked for, from the moment the request ended — the
/// JS catch reads `Date.now()` and takes the maximum (`ui/shared.js:237`).
fn arm_failure(
    state: &mut ManifestState,
    completed: Instant,
    retry_wait: Duration,
    error: anyhow::Error,
) {
    state.next_check = Some(completed + VERSIONS_ERROR_BACKOFF.max(retry_wait));
    state.last_error = Some(error.to_string());
}

/// The wait a `Retry-After` asks for, from now. `fetch.rs` records the header
/// only on 429 and 503; every other failure has no say in the window.
fn retry_wait(error: &FetchError) -> Duration {
    let at = match error {
        FetchError::Status {
            retry_after: Some(at),
            ..
        } => *at,
        _ => return Duration::ZERO,
    };
    at.duration_since(SystemTime::now())
        .unwrap_or(Duration::ZERO)
}

/// A failed check still serves the last manifest; without one the error wins.
fn serve_stale_or_error(state: &ManifestState) -> anyhow::Result<Vec<String>> {
    match &state.versions {
        Some(versions) => Ok(versions.clone()),
        None => Err(anyhow::anyhow!(state
            .last_error
            .clone()
            .unwrap_or_else(|| VERSIONS_UNAVAILABLE.to_owned()))),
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

/// Drops the remembered manifest. Tests call this between cases; production
/// never does, because a process restart is the revalidation.
pub fn clear_version_cache() {
    *versions_cache().state.lock().expect("versions state") = ManifestState::default();
}

async fn load_items<F: Fetch>(
    fetch: &F,
    cache_dir: &Path,
    version: &str,
    locale: &str,
) -> anyhow::Result<ItemDb> {
    let dir = cache_root(cache_dir).join(version).join(locale);
    let item_url =
        format!("https://ddragon.leagueoflegends.com/cdn/{version}/data/{locale}/item.json");
    let data = read_json(fetch, &dir.join("item.json"), &item_url).await?;

    let patch = patch_of(version);
    let plugin_url = format!(
        "https://raw.communitydragon.org/{patch}/plugins/rcp-be-lol-game-data/global/default/v1/items.json"
    );
    let catalog_url = format!("https://raw.communitydragon.org/{patch}/game/items.cdtb.bin.json");
    // Evidence is optional. A 404 leaves the slot empty; the item table still
    // builds, and a missing catalog is not counter-evidence (shared.js:306).
    let plugin = read_json_optional(fetch, &dir.join("items-plugin.json"), &plugin_url).await?;
    let catalog = read_json_optional(fetch, &dir.join("items-catalog.json"), &catalog_url).await?;
    let evidence = evidence_doc(
        &patch,
        &plugin_url,
        &catalog_url,
        plugin.as_ref(),
        catalog.as_ref(),
    );

    let db = ItemDb::from_data_dragon(&data, Some(&evidence), version, locale)
        .map_err(|error| anyhow::anyhow!(error))
        .with_context(|| format!("item.json {version} {locale}"))?;
    // `from_data_dragon` leaves the version fields empty; the loader is what
    // knows which patch was requested and which one actually loaded.
    Ok(db.with_versions(Some(version.to_owned()), Some(version.to_owned())))
}

fn evidence_doc(
    patch: &str,
    plugin_url: &str,
    catalog_url: &str,
    plugin: Option<&Value>,
    catalog: Option<&Value>,
) -> Value {
    serde_json::json!({
        "patch": patch,
        "urls": [plugin_url, catalog_url],
        "plugin": plugin.cloned().unwrap_or(Value::Array(Vec::new())),
        "catalog": catalog.cloned().unwrap_or(Value::Object(Default::default())),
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
    let champs = read_json(
        fetch,
        &dir.join("championFull.json"),
        &format!("{base}/championFull.json"),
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

/// The shape `LolData.loadMeta` installs: numeric id -> champion/rune/spell.
fn parse_meta(
    version: &str,
    champs_doc: Value,
    runes_doc: Value,
    spells_doc: Value,
) -> anyhow::Result<StaticMeta> {
    if champs_doc
        .get("version")
        .and_then(Value::as_str)
        .is_some_and(|v| v != version)
    {
        anyhow::bail!("champs: Assetversion stimmt nicht überein");
    }
    if spells_doc
        .get("version")
        .and_then(Value::as_str)
        .is_some_and(|v| v != version)
    {
        anyhow::bail!("spells: Assetversion stimmt nicht überein");
    }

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

/// Versioned file: read the disk copy, fetch only when it is absent.
async fn read_json<F: Fetch>(fetch: &F, path: &Path, url: &str) -> anyhow::Result<Value> {
    if let Some(cached) = read_cached(path) {
        return Ok(cached);
    }
    let value = fetch::get_json(fetch, url)
        .await
        .with_context(|| url.to_owned())?;
    write_cached(path, &value)?;
    Ok(value)
}

/// Like [`read_json`], but a 404 is an empty slot rather than an error. The
/// CommunityDragon catalogs are optional evidence.
async fn read_json_optional<F: Fetch>(
    fetch: &F,
    path: &Path,
    url: &str,
) -> anyhow::Result<Option<Value>> {
    if let Some(cached) = read_cached(path) {
        return Ok(Some(cached));
    }
    match fetch::get_json(fetch, url).await {
        Ok(value) => {
            write_cached(path, &value)?;
            Ok(Some(value))
        }
        Err(FetchError::Status { status: 404, .. }) => Ok(None),
        Err(error) => Err(error).with_context(|| url.to_owned()),
    }
}

fn read_cached(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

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
