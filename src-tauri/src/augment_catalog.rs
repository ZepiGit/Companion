//! Öffentlicher Augment-Katalog (CommunityDragon `cherry-augments.json`) je
//! Client-Sprache. Einmal pro Sprache und Laufzeit geladen; Arena und Mayhem
//! teilen die Datei und werden über die ID getrennt (`augment_vision`).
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
