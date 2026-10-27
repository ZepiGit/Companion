use crate::lock_ext::LockExt;
use reqwest::header::ACCEPT;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use tauri::command;

fn get_meta_cache() -> &'static Mutex<HashMap<String, Value>> {
    static CACHE: LazyLock<Mutex<HashMap<String, Value>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    &CACHE
}

/// Only plain champion IDs may reach the CDN URL. The Meraki endpoint uses
/// alphanumeric IDs such as "Aatrox". The allowlist blocks path, query, and
/// fragment injection through an ID supplied by the frontend.
fn valid_champion_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[command]
pub async fn fetch_champion_meta(champion_id: String) -> Result<Value, String> {
    if !valid_champion_id(&champion_id) {
        return Err("Ungueltige Champion-ID".into());
    }
    {
        let cache = get_meta_cache().lock_recover();
        if let Some(data) = cache.get(&champion_id) {
            return Ok(data.clone());
        }
    }

    // Single-flight: concurrent first fetches for the same champion merge on the
    // key lock instead of hitting the Meraki endpoint several times. The champion
    // roster is finite and the ID is allowlisted, so the map cannot grow without bound.
    static KEY_LOCKS: LazyLock<Mutex<HashMap<String, Arc<futures_util::lock::Mutex<()>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let key_lock = KEY_LOCKS
        .lock_recover()
        .entry(champion_id.clone())
        .or_default()
        .clone();
    let _guard = key_lock.lock().await;
    // Second check: a parallel request may have filled the cache while we waited.
    {
        let cache = get_meta_cache().lock_recover();
        if let Some(data) = cache.get(&champion_id) {
            return Ok(data.clone());
        }
    }

    let url = format!(
        "https://cdn.merakianalytics.com/riot/lol/resources/latest/en-US/champions/{}.json",
        champion_id
    );

    // Uses the same remote HTTPS client as recommendations and updates. The
    // connection pool, TLS sessions, user agent, and 12-second deadline are reused
    // instead of building a new client per champion.
    let res = crate::recommendations::http()
        .get(&url)
        .header(ACCEPT, "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| format!("Failed to fetch meta data: {e}"))?;

    let json: Value = res.json().await.map_err(|e| e.to_string())?;

    {
        let mut cache = get_meta_cache().lock_recover();
        cache.insert(champion_id.clone(), json.clone());
    }

    Ok(json)
}
