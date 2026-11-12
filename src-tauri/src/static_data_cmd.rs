//! Tauri commands for the static catalogs and the image cache.
//!
//! The loader lives in `companion-backend`. These three functions only resolve
//! the data directory, pick the locale and turn the result into the JSON the
//! UI receives. `overlay_host.rs` (ticket 24) does not exist yet, so the
//! commands are registered here and in `main.rs` only.

use std::path::PathBuf;
use std::sync::OnceLock;

use companion_backend::fetch::ReqwestFetch;
use companion_backend::image_cache;
use companion_backend::static_data;
use serde_json::Value;
use tauri::{AppHandle, Manager};

fn http() -> &'static ReqwestFetch {
    static HTTP: OnceLock<ReqwestFetch> = OnceLock::new();
    HTTP.get_or_init(|| ReqwestFetch::new().expect("reqwest client"))
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// `uiLang_v1` when storage has it, otherwise `en_US`. An explicit command
/// argument wins, so a caller can ask for a locale the UI is not showing.
fn locale_of(app: &AppHandle, requested: Option<String>) -> String {
    if let Some(locale) = requested.filter(|locale| !locale.is_empty()) {
        return locale;
    }
    let Ok(value) = app
        .state::<crate::storage::Storage>()
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT value FROM app_state WHERE key = 'uiLang_v1'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .map_err(|error| error.to_string())
        })
    else {
        return "en_US".to_owned();
    };
    let trimmed = value.trim().trim_matches('"');
    if trimmed.is_empty() {
        "en_US".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Item database for the locale. The JSON is the item table keyed by id, the
/// shape `LolData.items` has after `normalizeItemData`.
#[tauri::command]
pub async fn get_item_db(app: AppHandle, locale: Option<String>) -> Result<Value, String> {
    let dir = data_dir(&app)?;
    let locale = locale_of(&app, locale);
    let db = static_data::item_db(http(), &dir, &locale)
        .await
        .map_err(|error| error.to_string())?;
    serde_json::to_value(db.items()).map_err(|error| error.to_string())
}

/// Champion, rune and summoner-spell catalogs for the locale.
#[tauri::command]
pub async fn get_static_meta(app: AppHandle, locale: Option<String>) -> Result<Value, String> {
    let dir = data_dir(&app)?;
    let locale = locale_of(&app, locale);
    let meta = static_data::static_meta(http(), &dir, &locale)
        .await
        .map_err(|error| error.to_string())?;
    serde_json::to_value(meta).map_err(|error| error.to_string())
}

/// Image bytes for an allowlisted https URL, standard base64. A foreign host
/// or `http://` is an error and makes no request.
#[tauri::command]
pub async fn get_image(app: AppHandle, url: String) -> Result<String, String> {
    let dir = data_dir(&app)?;
    let bytes = image_cache::get(http(), &dir, &url)
        .await
        .map_err(|error| error.to_string())?;
    Ok(image_cache::encode_base64(&bytes))
}
