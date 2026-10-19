//! Explizite Modus-/Patchmetadaten für die Auswahl-OCR. Der ältere globale
//! CommunityDragon-Katalog dient weiterhin ausschließlich historischen Picks.
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use crate::lock_ext::LockExt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    pub id: i64,
    pub name: String,
}

pub type Catalog = Arc<Vec<CatalogEntry>>;

/// Modus und Patch stammen aus der tatsächlichen Statistikantwort; die ID-Höhe
/// ist keine Moduskennung (Arena führt inzwischen ebenfalls IDs über 1000).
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
    let mut names = HashMap::new();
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
        if names.insert(id, name.to_string()).is_some() {
            return None;
        }
    }
    (!names.is_empty()).then(|| {
        names
            .into_iter()
            .map(|(id, name)| CatalogEntry { id, name })
            .collect()
    })
}

/// Nur die ausdrücklich für diesen Modus/Patch publizierten Augments. Anvil-
/// Items und ein globaler Katalog mit geratenen ID-Grenzen gehören nicht dazu.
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
    // Ein dedizierter Async-Guard teilt identische Kaltstarts von Champion-,
    // Modus- und Observer-Abruf. Der CACHE-Lock bleibt über Netzwerk frei.
    static DOWNLOAD: LazyLock<tokio::sync::Mutex<()>> =
        LazyLock::new(|| tokio::sync::Mutex::new(()));
    let _download = DOWNLOAD.lock().await;
    if let Some(catalog) = CACHE.lock().await.get(&key) {
        return Some(catalog.clone());
    }
    let url = format!("https://utils.iesdev.com/static/json/lol/{path}/{patch}/augments_{locale}");
    let mut response = CLIENT
        .as_ref()?
        .get(&url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if response.url().as_str() != url
        || response
            .content_length()
            .is_some_and(|size| size > 4_000_000)
    {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len().saturating_add(chunk.len()) > 4_000_000 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    let body: Value = serde_json::from_slice(&bytes).ok()?;
    let catalog = Arc::new(parse_mode_metadata(&body)?);
    let mut cache = CACHE.lock().await;
    // Der allgemeine historische Katalog und wenige aktuelle Patch-/Sprach-
    // Kombinationen reichen; keine unbegrenzte Patchsammlung in der Laufzeit.
    if cache.len() >= 24 {
        cache.clear();
    }
    cache.insert(key, catalog.clone());
    Some(catalog)
}

/// CommunityDragon führt en_US als `default`, alle anderen Sprachen als
/// kleingeschriebenen Ordner (`de_de`). Unbekannte Formen fallen auf Englisch.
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
    reqwest::Client::builder()
        .user_agent(crate::recommendations::UA)
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()
});

static CACHE: LazyLock<tokio::sync::Mutex<HashMap<String, Catalog>>> =
    LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

/// Katalog der Client-Sprache; `None` = Englisch. Fehlschläge werden nicht
/// gecacht, der nächste Aufruf versucht es erneut.
pub async fn entries(locale: Option<&str>) -> Option<Catalog> {
    let folder = folder(locale);
    if let Some(catalog) = CACHE.lock().await.get(&folder) {
        return Some(catalog.clone());
    }
    // In-Flight je Ordner: derselbe Download parallel nur einmal; verschiedene
    // Locales serialisieren sich nicht mehr am CACHE-Mutex.
    static IN_FLIGHT: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let gate = IN_FLIGHT
        .lock_recover()
        .entry(folder.clone())
        .or_default()
        .clone();
    let _guard = gate.lock().await;
    if let Some(catalog) = CACHE.lock().await.get(&folder) {
        return Some(catalog.clone());
    }
    let url = format!(
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/{folder}/v1/cherry-augments.json"
    );
    // Download/parse OHNE gehaltenen CACHE-Lock — der würde alle anderen
    // Sprach-Lookups für die Dauer des Netz-Requests blockieren.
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
        let names = lol_companion::augment_vision::catalog_from_mode_metadata(
            entries.into_iter().map(|entry| (entry.id, entry.name)),
        );
        assert_eq!(
            lol_companion::augment_vision::match_card(&["Glass Cannon".into()], &names)
                .unwrap()
                .id,
            1325
        );
        assert!(
            lol_companion::augment_vision::match_card(&["Unverified Item".into()], &names)
                .is_none()
        );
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
