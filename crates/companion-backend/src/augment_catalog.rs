//! Explicit mode and patch metadata for the selection OCR. The older global
//! CommunityDragon catalog is still used only for historical picks.
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    pub id: i64,
    pub name: String,
    /// File stem of the large icon, only when the source names a plain `.png`
    /// file; anything that could leave the icon folder is dropped.
    pub icon: Option<String>,
    /// 0 silver, 1 gold, 2 prismatic; 0 when the source omits it.
    pub rarity: u64,
}

fn icon_stem(file: &str) -> Option<String> {
    let stem = file.strip_suffix(".png")?;
    (!stem.is_empty()
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then(|| stem.to_owned())
}

pub type Catalog = Arc<Vec<CatalogEntry>>;

/// The mode and patch come from the actual stats response. The ID value is not a
/// mode marker, because Arena now also uses IDs above 1000.
pub fn valid_patch(patch: &str) -> bool {
    let parts: Vec<_> = patch.split('.').collect();
    parts.len() == 2
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 3 && part.bytes().all(|byte| byte.is_ascii_digit())
        })
}

fn metadata_locale(locale: Option<&str>) -> String {
    let folder = folder(locale);
    if folder == "default" {
        "en_us".into()
    } else {
        folder
    }
}

pub(crate) fn parse_mode_metadata(body: &Value) -> Option<Vec<CatalogEntry>> {
    let entries = body.as_object()?;
    if entries.len() > 10_000 {
        return None;
    }
    let mut found = HashMap::new();
    for (key, entry) in entries {
        let id = key.parse::<i64>().ok()?;
        if !(1..=1_000_000).contains(&id) || entry["id"].as_i64() != Some(id) {
            return None;
        }
        let Some(name) = entry["displayName"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty() && name.len() <= 300)
        else {
            continue;
        };
        let parsed = CatalogEntry {
            id,
            name: name.to_string(),
            icon: entry["iconLarge"].as_str().and_then(icon_stem),
            rarity: entry["rarity"].as_u64().unwrap_or(0),
        };
        if found.insert(id, parsed).is_some() {
            return None;
        }
    }
    (!found.is_empty()).then(|| {
        let mut catalog: Vec<CatalogEntry> = found.into_values().collect();
        catalog.sort_by_key(|entry| entry.id);
        catalog
    })
}

/// Only augments published explicitly for this mode and patch. Anvil items and a
/// global catalog with guessed ID bounds are excluded.
pub async fn mode_entries(mode: &str, patch: &str, locale: Option<&str>) -> Option<Catalog> {
    let path = match mode {
        "arena" => "arena",
        "mayhem" => "mayham",
        _ => return None,
    };
    if !valid_patch(patch) {
        return None;
    }
    let locale = metadata_locale(locale);
    let key = format!("mode:{mode}:{patch}:{locale}");
    if let Some(catalog) = CACHE.lock().await.get(&key) {
        return Some(catalog.clone());
    }
    // A dedicated async guard shares identical cold starts of champion, mode and
    // observer fetches. The CACHE lock stays free during the network call.
    static DOWNLOAD: LazyLock<tokio::sync::Mutex<()>> =
        LazyLock::new(|| tokio::sync::Mutex::new(()));
    let _download = DOWNLOAD.lock().await;
    if let Some(catalog) = CACHE.lock().await.get(&key) {
        return Some(catalog.clone());
    }
    let url = format!("https://utils.iesdev.com/static/json/lol/{path}/{patch}/augments_{locale}");
    let response = CLIENT
        .as_ref()?
        .get(&url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if response.url().as_str() != url {
        return None;
    }
    let bytes = crate::http::read_bounded(response, 4_000_000).await.ok()?;
    let body: Value = serde_json::from_slice(&bytes).ok()?;
    let catalog = Arc::new(parse_mode_metadata(&body)?);
    let mut cache = CACHE.lock().await;
    // The general historical catalog and a few current patch/locale combinations
    // are enough. The runtime keeps no unbounded patch collection.
    if cache.len() >= 24 {
        cache.clear();
    }
    cache.insert(key, catalog.clone());
    Some(catalog)
}

/// CommunityDragon uses `default` for en_US and a lowercase folder for every
/// other language (`de_de`). Unknown forms fall back to English.
fn folder(locale: Option<&str>) -> String {
    match locale.map(str::trim) {
        Some(tag)
            if tag.len() == 5
                && tag.as_bytes()[2] == b'_'
                && tag.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_')
                && !tag.eq_ignore_ascii_case("en_us") =>
        {
            tag.to_ascii_lowercase()
        }
        _ => "default".into(),
    }
}

fn parse(body: &Value) -> Vec<CatalogEntry> {
    body.as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let id = entry.get("id").and_then(Value::as_i64)?;
            let name = entry.get("nameTRA").and_then(Value::as_str)?.trim();
            (id > 0 && !name.is_empty()).then(|| CatalogEntry {
                id,
                name: name.to_string(),
                icon: None,
                rarity: 0,
            })
        })
        .collect()
}

pub fn names_by_id(catalog: &[CatalogEntry]) -> HashMap<i64, String> {
    catalog
        .iter()
        .map(|entry| (entry.id, entry.name.clone()))
        .collect()
}

static CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    crate::http::external_with_redirect(Duration::from_secs(10), reqwest::redirect::Policy::none())
        .ok()
});

static CACHE: LazyLock<tokio::sync::Mutex<HashMap<String, Catalog>>> =
    LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

/// English catalog. Failures are not cached, so the next call retries.
pub async fn entries() -> Option<Catalog> {
    let folder = folder(None);
    if let Some(catalog) = CACHE.lock().await.get(&folder) {
        return Some(catalog.clone());
    }
    // One download at a time; a caller that waited here finds the catalog the
    // first one stored.
    static IN_FLIGHT: LazyLock<tokio::sync::Mutex<()>> =
        LazyLock::new(|| tokio::sync::Mutex::new(()));
    let _guard = IN_FLIGHT.lock().await;
    if let Some(catalog) = CACHE.lock().await.get(&folder) {
        return Some(catalog.clone());
    }
    let url = format!(
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/{folder}/v1/cherry-augments.json"
    );
    // Download and parse run without holding the CACHE lock, so a cached read
    // never waits for the request.
    let body: Value = CLIENT
        .as_ref()?
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    let parsed = parse(&body);
    if parsed.is_empty() {
        return None;
    }
    let catalog = Arc::new(parsed);
    CACHE.lock().await.insert(folder, catalog.clone());
    Some(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn explicit_arena_catalog_includes_verified_ids_above_one_thousand() {
        let fixtures: Value =
            serde_json::from_str(include_str!("fixtures/blitz-json-regressions.json")).unwrap();
        let entries = parse_mode_metadata(&fixtures["arenaMetadata"]).unwrap();
        assert_eq!(entries[0].id, 1325);
        assert_eq!(entries[0].name, "Glass Cannon");
        let names = crate::augment_vision::catalog_from_mode_metadata(
            entries.into_iter().map(|entry| (entry.id, entry.name)),
        );
        assert_eq!(
            crate::augment_vision::match_card(&["Glass Cannon".into()], &names)
                .unwrap()
                .id,
            1325
        );
        assert!(crate::augment_vision::match_card(&["Unverified Item".into()], &names).is_none());
        assert!(parse_mode_metadata(&json!({"1325":{"id":1326,"displayName":"Wrong"}})).is_none());
        assert!(parse_mode_metadata(
            &json!({"1":{"id":1,"displayName":"A"},"01":{"id":1,"displayName":"B"}})
        )
        .is_none());
    }

    #[test]
    fn locale_folders_follow_communitydragon_layout() {
        assert_eq!(folder(None), "default");
        assert_eq!(folder(Some("en_US")), "default");
        assert_eq!(folder(Some("de_DE")), "de_de");
        assert_eq!(folder(Some("../x")), "default");
    }

    #[test]
    fn catalog_reads_name_tra_and_skips_unnamed_entries() {
        let body = json!([
            {"id": 1152, "nameTRA": "Steel Your Heart", "augmentNameId": "ARAM_SteelYourHeart"},
            {"id": 41, "nameTRA": "Goliath"},
            {"id": 7, "nameTRA": ""},
            {"id": 0, "nameTRA": "Zero"}
        ]);
        let parsed = parse(&body);
        assert_eq!(parsed.len(), 2);
        assert_eq!(names_by_id(&parsed)[&1152], "Steel Your Heart");
    }
}
