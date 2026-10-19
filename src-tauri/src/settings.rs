//! Persistente App-Einstellungen (JSON im App-Config-Verzeichnis).
//! Aktuell nur die Overlay-Position; bewusst flach gehalten, damit
//! spätere Felder per serde-Default abwärtskompatibel bleiben.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayPos {
    /// Alte Overlay-Position (physische px). Seit das Overlay eine
    /// bildschirmfüllende Leinwand ist und die Panels ihre Position im Frontend
    /// halten, werden diese Felder NICHT mehr geschrieben oder gelesen — sie
    /// bleiben nur für die abwärtskompatible Deserialisierung alter
    /// settings.json erhalten (sonst schlüge serde bei Altbeständen fehl).
    pub x_px: i32,
    pub y_px: i32,
    /// Globaler nativer Overlay-Hauptschalter; fehlendes Feld bleibt an.
    pub overlays_enabled: bool,
    /// Ladebildschirm-Overlay (Beschwörer-Stats) anzeigen
    pub loadscreen: bool,
    /// Dieselben Statistiken unabhängig vom Overlay im Live-Tab anzeigen.
    pub loadscreen_live: bool,
    /// Ladebildschirm AUSSCHLIESSLICH im Live-Tab zeigen — das native
    /// Overlay-Fenster bleibt dann aus, auch wenn `loadscreen` an ist.
    /// Hängt an `loadscreen_live`: ohne die Live-Ansicht ergibt „nur dort"
    /// keinen Sinn, deshalb löscht `set_loadscreen_live_enabled(false)` dieses
    /// Feld mit (die Abhängigkeit wird im Backend erzwungen, nicht bloß im UI).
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

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("settings.json"))
}

fn atomic_write(path: &Path, contents: &[u8]) -> Result<(), String> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Ungueltiger Settings-Dateiname")?;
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

pub fn load(app: &AppHandle) -> OverlayPos {
    config_path(app)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, pos: OverlayPos) -> Result<(), String> {
    let path = config_path(app)?;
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
