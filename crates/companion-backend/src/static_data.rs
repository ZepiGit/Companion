//! Static Data Dragon and CommunityDragon catalogs.
//!
//! Versions, the locale fallback and the disk cache follow `LolData.load` and
//! `LolData.loadMeta` (`ui/shared.js:331` and `:482`). Versioned files are
//! never fetched twice: a patch asset does not change, so the cache file is
//! the document. The item table itself is built by `companion_core::items`;
//! this module only fetches and remembers.

use std::path::{Path, PathBuf};

use anyhow::Context;
use companion_core::items::ItemDb;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fetch::{self, Fetch, FetchError};

const VERSIONS_URL: &str = "https://ddragon.leagueoflegends.com/api/versions.json";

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
/// `cache/static/<version>/<locale>/`.
pub async fn item_db<F: Fetch>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
) -> anyhow::Result<ItemDb> {
    let locale = map_locale(locale);
    let versions = load_versions(fetch).await?;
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
/// patch: a partial catalog is not installed (`ui/shared.js:593`).
pub async fn static_meta<F: Fetch>(
    fetch: &F,
    cache_dir: &Path,
    locale: &str,
) -> anyhow::Result<StaticMeta> {
    let locale = map_locale(locale);
    let versions = load_versions(fetch).await?;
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

async fn load_versions<F: Fetch>(fetch: &F) -> anyhow::Result<Vec<String>> {
    // The manifest changes, so it is not a versioned cache file. It is still
    // remembered for the process: a second load of an immutable patch must not
    // touch the network again (ui/shared.js VERSION_TTL, collapsed to the
    // process here because the disk cache already pins the assets).
    if let Some(cached) = versions_cache().lock().expect("versions cache").clone() {
        return Ok(cached);
    }
    let value = fetch::get_json(fetch, VERSIONS_URL).await?;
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
    *versions_cache().lock().expect("versions cache") = Some(versions.clone());
    Ok(versions)
}

fn versions_cache() -> &'static std::sync::Mutex<Option<Vec<String>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Vec<String>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

/// Drops the remembered manifest. Tests call this between cases; production
/// never does, because a process restart is the revalidation.
pub fn clear_version_cache() {
    *versions_cache().lock().expect("versions cache") = None;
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
