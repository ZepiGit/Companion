//! Filesystem locations for the persisted state.
//!
//! Under Tauri the shell resolves the directories itself and passes them into
//! `settings` and `storage`. These helpers exist for the standalone backend
//! (ticket 44) and for tests and smoke runs. On Windows they return exactly the
//! locations Tauri derives from the bundle identifier `dev.miche.lolcompanion`
//! (`%APPDATA%` for data, `%LOCALAPPDATA%\<id>\logs` for logs); on the other
//! targets they follow the XDG convention Tauri uses there.
//!
//! `COMPANION_DATA_DIR` overrides both: data lands directly under it and logs
//! in `<root>/logs`, so one directory holds every persisted file.

use std::path::PathBuf;

/// Bundle identifier of the Tauri app; the directory name under the OS base.
const APP_ID: &str = "dev.miche.lolcompanion";

/// Override for tests and smoke runs: both directories live under this root.
const OVERRIDE_ENV: &str = "COMPANION_DATA_DIR";

/// The app data directory (`settings.json`, `state.sqlite3`, disk caches).
/// Created on demand, like the `app_config_dir` callers in the Tauri shell.
pub fn data_dir() -> Result<PathBuf, String> {
    if let Ok(root) = std::env::var(OVERRIDE_ENV) {
        return ensure(PathBuf::from(root));
    }
    let base = base_dir("APPDATA", "XDG_CONFIG_HOME", ".config")?;
    ensure(base.join(APP_ID))
}

/// The log directory. Created on demand, like `app_log_dir` callers.
pub fn log_dir() -> Result<PathBuf, String> {
    if let Ok(root) = std::env::var(OVERRIDE_ENV) {
        return ensure(PathBuf::from(root).join("logs"));
    }
    let base = base_dir("LOCALAPPDATA", "XDG_DATA_HOME", ".local/share")?;
    ensure(base.join(APP_ID).join("logs"))
}

/// Windows `%APPDATA%` / `%LOCALAPPDATA%`; on the other targets the XDG base
/// (`$XDG_*_HOME` or its `$HOME` default), matching Tauri's directories there.
fn base_dir(windows_var: &str, xdg_var: &str, xdg_default: &str) -> Result<PathBuf, String> {
    if cfg!(windows) {
        return std::env::var(windows_var)
            .map(PathBuf::from)
            .map_err(|_| format!("{windows_var} ist nicht gesetzt"));
    }
    // An empty XDG variable means the default, per XDG base directory spec.
    if let Ok(dir) = std::env::var(xdg_var) {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir));
        }
    }
    std::env::var("HOME")
        .map(|home| PathBuf::from(home).join(xdg_default))
        .map_err(|_| "HOME ist nicht gesetzt".to_string())
}

fn ensure(path: PathBuf) -> Result<PathBuf, String> {
    std::fs::create_dir_all(&path).map_err(|error| error.to_string())?;
    Ok(path)
}
