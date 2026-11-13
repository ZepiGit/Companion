//! Re-export of the SQLite persistence, moved to `companion-backend` (ticket
//! 40), plus the five Tauri command wrappers. The commands stay here because
//! `companion-backend` must not depend on Tauri. Every storage change —
//! backend-owned (`set_owned`) or from these commands — is mirrored through
//! the event bus (one ordered path, see `Storage::set_and_publish`); the bus
//! forwarder in `main.rs` delivers `app-storage-changed` to the webviews in
//! commit order.

pub use companion_backend::storage::*;

use companion_backend::events::EventBus;
use serde_json::Value;
use std::collections::BTreeMap;
use tauri::State;

/// Tauri command: waits for the background initialization and runs the legacy
/// import. The wait loop lives here because the initialization runs in a
/// blocking task started by `main.rs`.
#[tauri::command]
pub async fn storage_initialize(
    state: State<'_, Storage>,
    legacy_entries: BTreeMap<String, String>,
    legacy_read_succeeded: bool,
) -> Result<BTreeMap<String, String>, String> {
    // Wait for storage initialization, which runs on a background thread from main.rs.
    // Some antivirus software can block SQLite file creation for several seconds, so
    // wait up to 60 seconds (1200 * 50 ms).
    for i in 0..1200 {
        if state.is_initialized() {
            break;
        }
        if let Some(err) = state.init_error() {
            return Err(err);
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if i == 1199 {
            return Err(
                "SQLite-Speicher Time-out (wurde nach 60s nicht initialisiert)".to_string(),
            );
        }
    }
    state.import_legacy(&legacy_entries, legacy_read_succeeded)
}

/// Tauri command: writes a key on behalf of a window. The mirror goes through
/// the event bus, the same ordered path `set_owned` uses; `source_id` says
/// which window wrote, exactly as before.
#[tauri::command]
pub fn storage_set(
    bus: State<'_, EventBus>,
    state: State<'_, Storage>,
    key: String,
    value: String,
    source_id: String,
) -> Result<(), String> {
    state.set_and_publish(&bus, &key, &value, &source_id)
}

/// Tauri command: removes a key on behalf of a window, mirror as in
/// `storage_set`.
#[tauri::command]
pub fn storage_remove(
    bus: State<'_, EventBus>,
    state: State<'_, Storage>,
    key: String,
    source_id: String,
) -> Result<(), String> {
    state.remove_and_publish(&bus, &key, &source_id)
}

/// Tauri command: exports all settings (the `app_state` table) as JSON text, except
/// the secrets (SECRET_STORAGE_KEYS). The export is a shareable backup, and the Riot
/// key stays local on purpose. `app_state` is the backing store for every AppStorage
/// key, so there is no second settings store. Match and rank tables are left out on
/// purpose. They hold data, not settings.
#[tauri::command]
pub fn export_settings(state: State<'_, Storage>) -> Result<String, String> {
    let keys = state.with_connection(redacted_snapshot)?;
    let payload = serde_json::json!({
        "version": EXPORT_VERSION,
        "exportedAt": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        "keys": keys,
    });
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

/// Tauri command: restores settings from export JSON. `mode` is "merge" (overwrite only
/// the imported keys) or "replace" (empty the table, then import). Both run in ONE
/// transaction. Open windows are not changed. The next app start reads the new values.
#[tauri::command]
pub fn import_settings(
    state: State<'_, Storage>,
    json_str: String,
    mode: String,
) -> Result<Value, String> {
    let entries = parse_settings_export(&json_str)?;
    let replace = match mode.as_str() {
        "replace" => true,
        "merge" => false,
        other => return Err(format!("Import: unbekannter Modus '{other}'")),
    };
    let imported = state.import_entries(&entries, replace)?;
    Ok(serde_json::json!({ "imported": imported, "mode": mode }))
}
