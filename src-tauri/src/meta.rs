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

/// Nur echte Champion-IDs in die CDN-URL interpolieren. Der Meraki-Endpunkt
/// nutzt die alphanumerische ID (z. B. "Aatrox"); die Whitelist verhindert
/// Pfad-/Query-/Fragment-Injektion über eine frei vom Frontend gelieferte ID.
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

    // Single-Flight: parallele Erst-Fetches desselben Champions koaleszieren
    // am Key-Lock, statt den Meraki-Endpunkt mehrfach zu treffen. Der
    // Champion-Stock ist endlich und die ID whitelist-geprüft — die Map
    // wächst also nicht unbeschränkt.
    static KEY_LOCKS: LazyLock<Mutex<HashMap<String, Arc<futures_util::lock::Mutex<()>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let key_lock = KEY_LOCKS
        .lock_recover()
        .entry(champion_id.clone())
        .or_default()
        .clone();
    let _guard = key_lock.lock().await;
    // Zweitprüfung: eine parallele Anfrage hat inzwischen gefüllt.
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

    // Derselbe Remote-HTTPS-Client wie Empfehlungen/Updates: Connection-Pool,
    // TLS-Sessions, UA und 12-s-Deadline werden wiederverwendet statt fuer
    // jeden Champion einen neuen Client aufzubauen.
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
