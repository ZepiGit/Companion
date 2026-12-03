//! Persisted app settings, stored as JSON in the app config directory.
//! Kept flat on purpose: new fields get serde defaults so older files still load.
//!
//! The directory is a parameter: the app shell resolves it through
//! `app.path().app_config_dir()`, a standalone backend uses `paths::data_dir()`.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayPos {
    /// Legacy overlay position in physical px. Not written or read anymore: the
    /// overlay is now a full-screen canvas and the panels keep their own
    /// positions in the frontend. The fields stay so that older settings.json
    /// files still deserialize.
    pub x_px: i32,
    pub y_px: i32,
    /// Master switch for the native overlay. A missing field defaults to on.
    pub overlays_enabled: bool,
    /// Show the loading-screen overlay (summoner stats).
    pub loadscreen: bool,
    /// Show the same stats in the Live tab, independent of the overlay.
    pub loadscreen_live: bool,
    /// Show the loading screen only in the Live tab. The native overlay window
    /// stays hidden even when `loadscreen` is on. Requires `loadscreen_live`:
    /// `set_loadscreen_live_enabled(false)` clears this flag too, so the backend
    /// enforces the dependency and not only the UI.
    pub loadscreen_live_only: bool,
}

impl Default for OverlayPos {
    fn default() -> Self {
        Self {
            x_px: -1,
            y_px: 8,
            overlays_enabled: true,
            loadscreen: true,
            loadscreen_live: false,
            loadscreen_live_only: false,
        }
    }
}

pub struct Settings(pub Mutex<OverlayPos>);

fn config_path(config_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(config_dir).map_err(|e| e.to_string())?;
    Ok(config_dir.join("settings.json"))
}

/// Replaces `path` with `contents` through a synced temp file and a rename, so a
/// crash or a lock in the middle leaves either the old file or the new one,
/// never a truncated one. Also used for League's `game.cfg`.
pub(crate) fn atomic_write(path: &Path, contents: &[u8]) -> Result<(), String> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Ungueltiger Dateiname")?;
    let temporary = path.with_file_name(format!(".{file_name}.tmp-{}-{nonce}", std::process::id()));

    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| e.to_string())?;
        file.write_all(contents).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&temporary, path).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

pub fn load(config_dir: &Path) -> OverlayPos {
    config_path(config_dir)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(config_dir: &Path, pos: OverlayPos) -> Result<(), String> {
    let path = config_path(config_dir)?;
    let json = serde_json::to_vec_pretty(&pos).map_err(|e| e.to_string())?;
    atomic_write(&path, &json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_settings_enable_master_and_disabled_master_survives_restart() {
        let old: OverlayPos = serde_json::from_str(r#"{"loadscreen":false}"#).unwrap();
        assert!(old.overlays_enabled);
        assert!(!old.loadscreen);
        let saved = OverlayPos {
            overlays_enabled: false,
            ..old
        };
        let loaded: OverlayPos =
            serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        assert!(!loaded.overlays_enabled);
        assert!(!loaded.loadscreen);
    }

    #[test]
    fn atomic_write_replaces_complete_file() {
        let dir = std::env::temp_dir().join(format!(
            "lolcompanion-settings-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, b"old").unwrap();

        atomic_write(&path, b"new settings").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new settings");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
