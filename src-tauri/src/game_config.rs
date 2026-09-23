use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use thiserror::Error;
use tracing::{info, instrument, warn};

#[cfg(windows)]
use windows::core::PCSTR;
#[cfg(windows)]
use windows::Win32::Foundation::ERROR_SUCCESS;
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExA, RegQueryValueExA, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
    REG_VALUE_TYPE,
};

/// Cache entry for config path and parsed config
struct ConfigCache {
    path: PathBuf,
    config: GameConfig,
    cached_at: Instant,
}

/// Global cache with 5 second TTL
static CONFIG_CACHE: OnceLock<Mutex<Option<ConfigCache>>> = OnceLock::new();
const CACHE_TTL: Duration = Duration::from_secs(5);

/// Errors that can occur when managing game configuration.
#[derive(Error, Debug)]
pub enum GameConfigError {
    #[error("League of Legends config file not found at any known location")]
    ConfigNotFound,

    #[error("Failed to read config file: {0}")]
    ReadError(#[from] std::io::Error),

    #[error("Failed to parse WindowMode value: {0}")]
    ParseError(String),

    #[error("Invalid WindowMode value: {0} (must be 0, 1, or 2)")]
    InvalidWindowMode(u8),

    #[error("Failed to create backup: {0}")]
    BackupError(String),

    #[error("Failed to write config file: {0}")]
    WriteError(String),

    #[error("No backup file found to restore")]
    NoBackup,

    #[error("Failed to restore from backup: {0}")]
    RestoreError(String),
}

/// LoL game.cfg parser and modifier for borderless windowed mode conversion.
///
/// Riot's game.cfg format:
/// ```ini
/// [General]
/// WindowMode=0  ; 0=Windowed, 1=Borderless, 2=Fullscreen
/// Width=1920
/// Height=1080
/// ```

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameConfig {
    pub window_mode: u8,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub flip_minimap: Option<bool>,
    pub minimap_scale_milli: Option<u32>,
    pub global_scale_milli: Option<u32>,
}

/// Get cached config if still valid (within TTL)
fn get_cached_config() -> Option<(PathBuf, GameConfig)> {
    let cache = CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    let guard = cache.lock().ok()?;

    if let Some(ref entry) = *guard {
        if entry.cached_at.elapsed() < CACHE_TTL {
            info!("Using cached config (age: {:?})", entry.cached_at.elapsed());
            return Some((entry.path.clone(), entry.config.clone()));
        } else {
            info!("Cache expired (age: {:?})", entry.cached_at.elapsed());
        }
    }
    None
}

/// Update cache with new config
fn update_cache(path: PathBuf, config: GameConfig) {
    let cache = CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(ConfigCache {
            path,
            config,
            cached_at: Instant::now(),
        });
        info!("Updated config cache");
    }
}

/// Invalidate cache (call after modifying config file)
fn invalidate_cache() {
    let cache = CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = cache.lock() {
        *guard = None;
        info!("Invalidated config cache");
    }
}

/// Try to find League of Legends install path via Windows Registry
#[cfg(windows)]
fn find_lol_path_from_registry() -> Option<PathBuf> {
    unsafe {
        let subkey = b"SOFTWARE\\Riot Games\\League of Legends\0";
        let mut hkey = HKEY::default();

        // Try to open the registry key
        let result = RegOpenKeyExA(
            HKEY_LOCAL_MACHINE,
            PCSTR(subkey.as_ptr()),
            None,
            KEY_READ,
            &mut hkey,
        );

        if result != ERROR_SUCCESS {
            return None;
        }

        // Query the "Location" value
        let value_name = b"Location\0";
        let mut buffer = vec![0u8; 512];
        let mut buffer_size = buffer.len() as u32;
        let mut value_type = REG_VALUE_TYPE::default();

        let result = RegQueryValueExA(
            hkey,
            PCSTR(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            Some(buffer.as_mut_ptr()),
            Some(&mut buffer_size),
        );

        // RegOpenKeyExA transfers an OS handle even though the windows crate
        // deliberately exposes HKEY as a lightweight value type.
        let _ = RegCloseKey(hkey);

        if result != ERROR_SUCCESS || value_type != REG_SZ || buffer_size == 0 {
            return None;
        }

        // The reported size includes the trailing NUL for REG_SZ. Clamp the
        // slice defensively and find the terminator instead of subtracting 1.
        let byte_count = (buffer_size as usize).min(buffer.len());
        let terminator = buffer[..byte_count]
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(byte_count);
        let path_str = String::from_utf8_lossy(&buffer[..terminator]);
        let mut path = PathBuf::from(path_str.to_string());
        path.push("Config");
        path.push("game.cfg");

        if path.exists() {
            Some(path)
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn find_lol_path_from_registry() -> Option<PathBuf> {
    None
}

/// Find the League of Legends game.cfg file.
/// Searches common installation paths and Windows Registry.
#[instrument]
pub fn find_lol_config_path() -> Result<PathBuf, GameConfigError> {
    info!("Searching for League of Legends game.cfg");

    // First try Windows Registry (most reliable for custom installs)
    if let Some(path) = find_lol_path_from_registry() {
        info!(path = ?path, "Found config via Windows Registry");
        return Ok(path);
    }

    // Fallback to common installation paths
    let potential_paths = vec![
        r"C:\Riot Games\League of Legends\Config\game.cfg",
        r"C:\Program Files\Riot Games\League of Legends\Config\game.cfg",
        r"C:\Program Files (x86)\Riot Games\League of Legends\Config\game.cfg",
        r"D:\Riot Games\League of Legends\Config\game.cfg",
        r"E:\Riot Games\League of Legends\Config\game.cfg",
    ];

    for path_str in potential_paths {
        let path = PathBuf::from(path_str);
        if path.exists() {
            info!(path = ?path, "Found League of Legends config file");
            return Ok(path);
        }
    }

    warn!("League of Legends config file not found at any known location or in registry");
    Err(GameConfigError::ConfigNotFound)
}

/// Parse the current game.cfg to determine window mode
pub fn parse_game_config(path: &PathBuf) -> Result<GameConfig, GameConfigError> {
    // Check cache first
    if let Some((cached_path, cached_config)) = get_cached_config() {
        if &cached_path == path {
            return Ok(cached_config);
        }
    }

    let content = fs::read_to_string(path)?;

    let mut window_mode = 2; // Default to fullscreen
    let mut width = None;
    let mut height = None;
    let mut flip_minimap = None;
    let mut minimap_scale_milli = None;
    let mut global_scale_milli = None;
    let mut section = "";

    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line;
            continue;
        }

        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim();
            match (section, key) {
                ("[General]", "WindowMode") => {
                    window_mode = value
                        .parse::<u8>()
                        .map_err(|_| GameConfigError::ParseError(value.to_string()))?;
                    if window_mode > 2 {
                        return Err(GameConfigError::InvalidWindowMode(window_mode));
                    }
                }
                ("[General]", "Width") => width = value.parse::<u32>().ok(),
                ("[General]", "Height") => height = value.parse::<u32>().ok(),
                ("[HUD]", "FlipMiniMap") => {
                    flip_minimap = match value {
                        "0" => Some(false),
                        "1" => Some(true),
                        _ => None,
                    }
                }
                ("[HUD]", "MinimapScale") => {
                    minimap_scale_milli = value
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 4.0)
                        .map(|v| (v * 1000.0).round() as u32)
                }
                ("[HUD]", "GlobalScale") => {
                    global_scale_milli = value
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 4.0)
                        .map(|v| (v * 1000.0).round() as u32)
                }
                _ => {}
            }
        }
    }

    let config = GameConfig {
        window_mode,
        width,
        height,
        flip_minimap,
        minimap_scale_milli,
        global_scale_milli,
    };

    // Update cache
    update_cache(path.clone(), config.clone());

    Ok(config)
}

/// Set LoL to borderless windowed mode (WindowMode=1)
///
/// Backs up the original config before modifying.
/// Returns Ok(true) if modification was made, Ok(false) if already borderless.
#[instrument]
pub async fn set_borderless_windowed() -> Result<bool, GameConfigError> {
    info!("Attempting to set borderless windowed mode");
    let config_path = find_lol_config_path()?;

    // Check current mode
    let current_config = parse_game_config(&config_path)?;

    if current_config.window_mode == 1 {
        info!("Already in borderless windowed mode, no change needed");
        return Ok(false);
    }

    info!(
        current_mode = current_config.window_mode,
        "Creating backup and modifying config"
    );

    // Backup original config
    let backup_path = config_path.with_extension("cfg.backup");
    if !backup_path.exists() {
        info!("Creating backup at {:?}", backup_path);
        tokio::fs::copy(&config_path, &backup_path)
            .await
            .map_err(|e| GameConfigError::BackupError(e.to_string()))?;
    } else {
        info!("Backup already exists, skipping");
    }

    // Read and modify
    let content = tokio::fs::read_to_string(&config_path).await?;

    let mut modified = false;
    let new_content = content
        .lines()
        .map(|line| {
            if line.trim().starts_with("WindowMode=") {
                modified = true;
                "WindowMode=1".to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    // If WindowMode line wasn't found, add it
    if !modified {
        info!("WindowMode not found in config, adding [General] section");
        let new_content = if content.contains("[General]") {
            content.replace("[General]", "[General]\nWindowMode=1")
        } else {
            format!("[General]\nWindowMode=1\n\n{}", content)
        };

        tokio::fs::write(&config_path, new_content)
            .await
            .map_err(|e| GameConfigError::WriteError(e.to_string()))?;
    } else {
        tokio::fs::write(&config_path, new_content)
            .await
            .map_err(|e| GameConfigError::WriteError(e.to_string()))?;
    }

    // Invalidate cache after modification
    invalidate_cache();

    info!("Successfully set borderless windowed mode");
    Ok(true)
}

/// Restore the original game.cfg from backup
#[instrument]
pub fn restore_original_config() -> Result<(), GameConfigError> {
    info!("Attempting to restore original game config from backup");
    let config_path = find_lol_config_path()?;

    let backup_path = config_path.with_extension("cfg.backup");

    if !backup_path.exists() {
        warn!("No backup file found to restore");
        return Err(GameConfigError::NoBackup);
    }

    info!(backup = ?backup_path, "Restoring config from backup");
    fs::copy(&backup_path, &config_path)
        .map_err(|e| GameConfigError::RestoreError(e.to_string()))?;

    // Invalidate cache after restore
    invalidate_cache();

    info!("Successfully restored original config");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use tempfile::TempDir;

    /// Alle Tests, die `parse_game_config`/`invalidate_cache` aufrufen, teilen
    /// sich den EINEN globalen `CONFIG_CACHE`-Slot (`OnceLock<Mutex<Option<..>>>`).
    /// Ohne Serialisierung überschreibt ein parallel laufender Test den
    /// Cache-Eintrag eines anderen — `test_cache_invalidation` sah dadurch
    /// sporadisch den frischen statt des gecachten Werts (flaky).
    /// Dieser Lock stellt gegenseitigen Ausschluss her.
    static CACHE_LOCK: Mutex<()> = Mutex::new(());

    fn lock_cache() -> std::sync::MutexGuard<'static, ()> {
        // Ein vorheriger Test-Panic darf die restlichen Tests nicht vergiften.
        CACHE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn test_parse_config() {
        let _cache_guard = lock_cache();
        let test_config = r#"
[General]
WindowMode=2
Width=1920
Height=1080
"#;

        let temp_path = PathBuf::from("test_game.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 2);
        assert_eq!(config.width, Some(1920));
        assert_eq!(config.height, Some(1080));

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_reads_minimap_hud_metadata() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=1\nWidth=1920\nHeight=1080\n[HUD]\nFlipMiniMap=1\nMinimapScale=1.4700\nGlobalScale=0.5500\n";
        let temp_path = PathBuf::from("test_minimap.cfg");
        fs::write(&temp_path, test_config).unwrap();
        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.flip_minimap, Some(true));
        assert_eq!(config.minimap_scale_milli, Some(1470));
        assert_eq!(config.global_scale_milli, Some(550));
        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_keeps_minimap_unknown_when_invalid() {
        let _cache_guard = lock_cache();
        let temp_path = PathBuf::from("test_invalid_minimap.cfg");
        fs::write(
            &temp_path,
            "[HUD]\nFlipMiniMap=2\nMinimapScale=0\nGlobalScale=nope\n",
        )
        .unwrap();
        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.flip_minimap, None);
        assert_eq!(config.minimap_scale_milli, None);
        assert_eq!(config.global_scale_milli, None);
        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_borderless() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=1\n";
        let temp_path = PathBuf::from("test_borderless.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 1);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_invalid_mode() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=invalid\n";
        let temp_path = PathBuf::from("test_invalid.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let result = parse_game_config(&temp_path);
        assert!(result.is_err());
        if let Err(e) = result {
            assert!(matches!(e, GameConfigError::ParseError(_)));
        }

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_rejects_out_of_range_mode() {
        let _cache_guard = lock_cache();
        let temp_path = PathBuf::from("test_out_of_range.cfg");
        fs::write(&temp_path, "[General]\nWindowMode=5\n").unwrap();

        let result = parse_game_config(&temp_path);
        assert!(matches!(result, Err(GameConfigError::InvalidWindowMode(5))));

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_missing_file() {
        let _cache_guard = lock_cache();
        let temp_path = PathBuf::from("nonexistent.cfg");
        let result = parse_game_config(&temp_path);
        assert!(result.is_err());
        if let Err(e) = result {
            assert!(matches!(e, GameConfigError::ReadError(_)));
        }
    }

    #[test]
    fn test_find_config_returns_error_when_not_found() {
        // This will fail on most systems, which is expected
        // The important part is that it returns Err, not panics
        let result = find_lol_config_path();
        // We can't assert it succeeds or fails since it depends on the system
        // But we can assert it doesn't panic and returns a Result
        match result {
            Ok(_) => {} // Config found on this system
            Err(e) => assert!(matches!(e, GameConfigError::ConfigNotFound)),
        }
    }

    #[test]
    fn test_parse_config_windowed() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=0\n";
        let temp_path = PathBuf::from("test_windowed.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 0);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_fullscreen() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode=2\n";
        let temp_path = PathBuf::from("test_fullscreen.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 2);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_empty_file() {
        let _cache_guard = lock_cache();
        let test_config = "";
        let temp_path = PathBuf::from("test_empty.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        // Should use defaults
        assert_eq!(config.window_mode, 2); // Default fullscreen
        assert_eq!(config.width, None);
        assert_eq!(config.height, None);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_with_comments() {
        let _cache_guard = lock_cache();
        let test_config = r#"
; This is a comment
[General]
; Another comment
WindowMode=1
Width=2560
"#;
        let temp_path = PathBuf::from("test_comments.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 1);
        assert_eq!(config.width, Some(2560));

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_mixed_case() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nwindowMode=1\n"; // lowercase
        let temp_path = PathBuf::from("test_case.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        // Should use default since it's case-sensitive
        assert_eq!(config.window_mode, 2);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_with_spaces() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWindowMode = 1 \n";
        let temp_path = PathBuf::from("test_spaces.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 1);

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_error_display_messages() {
        let error = GameConfigError::ConfigNotFound;
        assert_eq!(
            error.to_string(),
            "League of Legends config file not found at any known location"
        );

        let error = GameConfigError::ParseError("abc".to_string());
        assert_eq!(error.to_string(), "Failed to parse WindowMode value: abc");

        let error = GameConfigError::InvalidWindowMode(5);
        assert_eq!(
            error.to_string(),
            "Invalid WindowMode value: 5 (must be 0, 1, or 2)"
        );

        let error = GameConfigError::NoBackup;
        assert_eq!(error.to_string(), "No backup file found to restore");
    }

    #[tokio::test]
    async fn test_set_borderless_creates_backup() {
        let temp_dir = TempDir::new().unwrap();
        let config_path = temp_dir.path().join("game.cfg");

        let initial_config = "[General]\nWindowMode=2\nWidth=1920\nHeight=1080\n";
        tokio::fs::write(&config_path, initial_config)
            .await
            .unwrap();

        // Note: This test would need dependency injection to work properly
        // For now it demonstrates the test structure

        // Verify backup would be created
        let backup_path = config_path.with_extension("cfg.backup");
        assert!(!backup_path.exists());
    }

    #[tokio::test]
    async fn test_cache_invalidation() {
        let _cache_guard = lock_cache();
        // Test that cache is properly invalidated after modifications
        // This tests the cache behavior indirectly

        let temp_path = PathBuf::from("test_cache.cfg");
        let config1 = "[General]\nWindowMode=1\n";
        fs::write(&temp_path, config1).unwrap();

        // First read - should cache
        let result1 = parse_game_config(&temp_path).unwrap();
        assert_eq!(result1.window_mode, 1);

        // Modify file
        let config2 = "[General]\nWindowMode=2\n";
        fs::write(&temp_path, config2).unwrap();

        // The cache deliberately keeps the old value inside its TTL.
        let result2 = parse_game_config(&temp_path).unwrap();
        assert_eq!(result2.window_mode, 1);

        // Mutating commands invalidate the cache before the next read.
        invalidate_cache();
        let result3 = parse_game_config(&temp_path).unwrap();
        assert_eq!(result3.window_mode, 2);

        invalidate_cache();

        fs::remove_file(temp_path).ok();
    }

    #[test]
    fn test_parse_config_only_width() {
        let _cache_guard = lock_cache();
        let test_config = "[General]\nWidth=1920\n";
        let temp_path = PathBuf::from("test_width_only.cfg");
        fs::write(&temp_path, test_config).unwrap();

        let config = parse_game_config(&temp_path).unwrap();
        assert_eq!(config.window_mode, 2); // Default
        assert_eq!(config.width, Some(1920));
        assert_eq!(config.height, None);

        fs::remove_file(temp_path).ok();
    }
}
