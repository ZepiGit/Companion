//! Data Dragon: static Riot data from the official CDN. No API key needed.
//! On startup it loads the champion list of the latest patch and provides
//! championId -> ChampInfo (name, tags, info values). It retries when the
//! network is unavailable. Champion names follow the UI language (uiLang_v1
//! from storage, silent fallback to de_DE), so ko and es users do not see
//! German names in an otherwise localized UI.

use crate::backend::Backend;
use crate::lock_ext::RwLockExt;
use crate::storage::Storage;
use companion_ipc::events::EventName;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// Data Dragon fields per champion that the UI and the draft heuristic need.
/// `tags` are Riot's class labels (e.g. ["Fighter","Tank"]). The `info_*` values
/// are Riot's rough 0-10 ratings. All of it comes from the same champion.json.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChampInfo {
    pub name: String,
    /// Data Dragon ID ("Ahri", "MonkeyKing"). Base slug for the provider
    /// endpoints, such as the pick advisor's per-candidate synergies.
    pub slug: String,
    pub tags: Vec<String>,
    pub info_attack: u8,
    pub info_defense: u8,
    pub info_magic: u8,
}

pub type ChampMap = Arc<RwLock<HashMap<i64, ChampInfo>>>;

pub async fn load(backend: &Backend<'_>) {
    loop {
        // No expect() here: the task must never panic. A panic during client
        // build (in practice only TLS backend init) would kill the loader without
        // emitting any status event. The error takes the same 15 s retry path as
        // a fetch error.
        let http = match reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
        {
            Ok(http) => http,
            Err(e) => {
                let _ = backend.events.publish(
                    EventName::Status,
                    serde_json::json!({ "source": "ddragon", "state": format!("Laden fehlgeschlagen ({e}), Retry in 15s") }),
                );
                tokio::time::sleep(Duration::from_secs(15)).await;
                continue;
            }
        };
        // Read the locale on every attempt. The loader starts in parallel with the
        // frontend boot that initializes storage, so the first attempt often falls
        // back silently and only a later retry sees uiLang_v1. After the first
        // success the names are fixed, and a language change applies on next start.
        let locale = ddragon_locale(&ui_locale(backend.storage));
        match fetch_champions(&http, locale).await {
            Ok(champs) => {
                let count = champs.len();
                *backend.champions.write_recover() = champs;
                let _ = backend.events.publish(
                    EventName::Status,
                    serde_json::json!({ "source": "ddragon", "state": format!("{count} Champions geladen") }),
                );
                return;
            }
            Err(e) => {
                let _ = backend.events.publish(
                    EventName::Status,
                    serde_json::json!({ "source": "ddragon", "state": format!("Laden fehlgeschlagen ({e}), Retry in 15s") }),
                );
                tokio::time::sleep(Duration::from_secs(15)).await;
            }
        }
    }
}

/// Reads the UI language synchronously from storage (uiLang_v1: "en"|"de"|"es"|"ko").
/// Returns an empty string on failure, and ddragon_locale then falls back to de_DE.
/// This must never block the champion load, so it fails silently.
fn ui_locale(storage: &Storage) -> String {
    let Ok(value) = storage.with_connection(|connection| {
        connection
            .query_row(
                "SELECT value FROM app_state WHERE key = 'uiLang_v1'",
                [],
                |row| row.get::<_, String>(0),
            )
            .map_err(|e| e.to_string())
    }) else {
        return String::new();
    };
    // The renderer stores the raw value ("de"). Trimming and stripping quotes
    // also handles values that were accidentally JSON-stringified.
    value.trim().trim_matches('"').to_string()
}

/// Maps a UI language code to a Data Dragon locale. Only the four languages the
/// UI supports (ui/i18n.js) have a mapping. Anything else (empty, unknown, the
/// fr easter egg) falls back silently to de_DE. A champion name in another
/// language is better than no name.
fn ddragon_locale(app_locale: &str) -> &'static str {
    match app_locale {
        "en" => "en_US",
        "es" => "es_ES",
        "ko" => "ko_KR",
        // "de" and all unknown values
        _ => "de_DE",
    }
}

/// Returns the first (latest) patch version from versions.json. It is a pure
/// function so the edge cases are testable offline. An empty array, null, and an
/// empty string are not versions. An empty string would otherwise produce a
/// request to /cdn//data/....
fn pick_version(versions: &Value) -> Option<&str> {
    versions
        .get(0)
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
}

async fn fetch_champions(
    http: &reqwest::Client,
    locale: &str,
) -> anyhow::Result<HashMap<i64, ChampInfo>> {
    let versions: Value = http
        .get("https://ddragon.leagueoflegends.com/api/versions.json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let ver =
        pick_version(&versions).ok_or_else(|| anyhow::anyhow!("keine Patch-Version gefunden"))?;

    let data: Value = http
        .get(format!(
            "https://ddragon.leagueoflegends.com/cdn/{ver}/data/{locale}/champion.json"
        ))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    parse_champion_data(&data)
}

/// Builds the champion map from champion.json. It is a pure function that skips
/// entries without a numeric `key` and reads fields defensively through
/// parse_champ. An empty list is an error, not Ok. Otherwise the loader would
/// install an empty map as success and the UI would silently show no champion names.
fn parse_champion_data(data: &Value) -> anyhow::Result<HashMap<i64, ChampInfo>> {
    let mut map = HashMap::new();
    if let Some(obj) = data["data"].as_object() {
        for champ in obj.values() {
            // "key" is the numeric ID as a string. "name" is the display name.
            if let (Some(id), Some(name)) = (
                champ["key"].as_str().and_then(|k| k.parse::<i64>().ok()),
                champ["name"].as_str(),
            ) {
                map.insert(id, parse_champ(name, champ));
            }
        }
    }
    anyhow::ensure!(!map.is_empty(), "leere Champion-Liste");
    Ok(map)
}

/// Builds a ChampInfo from one champion.json entry. Missing `tags` or `info`
/// fall back to empty or 0. Values are never invented.
fn parse_champ(name: &str, champ: &Value) -> ChampInfo {
    let tags = champ["tags"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let info = &champ["info"];
    let read = |key: &str| info[key].as_u64().unwrap_or(0).min(10) as u8;
    ChampInfo {
        name: name.to_string(),
        slug: champ["id"].as_str().unwrap_or("").to_string(),
        tags,
        info_attack: read("attack"),
        info_defense: read("defense"),
        info_magic: read("magic"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Typical champion.json entry. The values are distinct, so a mismatch
    /// shows up in the asserts.
    fn champ_entry(key: &str, name: &str, id: &str) -> Value {
        serde_json::json!({
            "key": key,
            "name": name,
            "id": id,
            "tags": ["Fighter", "Tank"],
            "info": { "attack": 8, "defense": 4, "magic": 3 },
        })
    }

    #[test]
    fn happy_path_pinnt_slug_quelle_als_ddragon_id() {
        // name and id differ on purpose. The provider-endpoint slug (pick advisor)
        // is Riot's Data Dragon `id` ("MonkeyKing"), not the display name.
        let data = serde_json::json!({
            "data": { "Aatrox": champ_entry("266", "Aatrox", "MonkeyKing") }
        });
        let map = parse_champion_data(&data).unwrap();
        let champ = map.get(&266).expect("numerischer key 266 geparsed");
        assert_eq!(champ.name, "Aatrox");
        assert_eq!(champ.slug, "MonkeyKing");
        assert_eq!(champ.tags, ["Fighter", "Tank"]);
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (8, 4, 3)
        );
    }

    #[test]
    fn parse_champ_fehlende_felder_fallen_defensiv_zurueck() {
        // Without tags or info: an empty Vec and 0/0/0. Nothing is invented.
        let champ = parse_champ("Ahri", &serde_json::json!({ "id": "Ahri" }));
        assert!(champ.tags.is_empty());
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (0, 0, 0)
        );
    }

    #[test]
    fn parse_champ_klemmt_info_ueber_zehn() {
        // Data Dragon promises 0-10. Values above 10 are clamped.
        let champ = parse_champ(
            "Kayle",
            &serde_json::json!({ "id": "Kayle", "info": { "attack": 12, "defense": 10, "magic": 11 } }),
        );
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (10, 10, 10)
        );
    }

    #[test]
    fn parse_champ_ohne_id_liefert_leeren_slug() {
        let champ = parse_champ("Ohne", &serde_json::json!({ "name": "Ohne" }));
        assert_eq!(champ.slug, "");
    }

    #[test]
    fn pick_version_lehnt_leer_null_und_leerstring_ab() {
        assert_eq!(pick_version(&serde_json::json!([])), None);
        assert_eq!(pick_version(&serde_json::json!([null])), None);
        assert_eq!(pick_version(&serde_json::json!([""])), None);
        assert_eq!(
            pick_version(&serde_json::json!(["14.15.1", "14.14.1"])),
            Some("14.15.1")
        );
    }

    #[test]
    fn parse_champion_data_skippt_kaputte_keys_und_meldet_leer_als_fehler() {
        // A non-numeric key is skipped. The other entries still load.
        let data = serde_json::json!({
            "data": {
                "Broken": serde_json::json!({ "key": "abc", "name": "Defekt", "id": "Broken" }),
                "MonkeyKing": champ_entry("62", "Wukong", "MonkeyKing"),
            }
        });
        let map = parse_champion_data(&data).unwrap();
        assert_eq!(map.len(), 1);
        assert!(map.contains_key(&62));

        // An empty data section and a missing data section both return Err, not
        // Ok(0). Otherwise the loader would install an empty map as success.
        let err = parse_champion_data(&serde_json::json!({ "data": {} })).unwrap_err();
        assert!(err.to_string().contains("leere Champion-Liste"), "{err}");
        assert!(parse_champion_data(&serde_json::json!({})).is_err());
    }

    #[test]
    fn ddragon_locale_mappt_ui_sprachen_und_faellt_auf_de_zurueck() {
        assert_eq!(ddragon_locale("en"), "en_US");
        assert_eq!(ddragon_locale("de"), "de_DE");
        assert_eq!(ddragon_locale("es"), "es_ES");
        assert_eq!(ddragon_locale("ko"), "ko_KR");
        // Fallback: empty, unknown, and the fr easter egg.
        assert_eq!(ddragon_locale(""), "de_DE");
        assert_eq!(ddragon_locale("fr"), "de_DE");
        assert_eq!(ddragon_locale("klingonisch"), "de_DE");
    }
}
