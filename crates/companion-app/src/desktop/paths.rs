//! Where the desktop shell keeps its files.
//!
//! Data lands where the Tauri app kept it (`companion_backend::paths`), so a
//! user who switches executables keeps settings and the SQLite store. The
//! recommendation cache and the Mayhem tiers stay in Tauri's cache directory
//! (`%LOCALAPPDATA%/dev.miche.lolcompanion` on Windows). The WebView2 profile
//! is a directory under the data root: the default would put it next to the
//! executable, which fails once the exe lives in a read-only location. A path
//! that cannot be created fails the start instead of falling back to
//! `%LOCALAPPDATA%/<exe name>`.

use std::path::PathBuf;

/// The persisted-data root. `COMPANION_DATA_DIR` overrides it, exactly as the
/// backend's path helpers do, so a test or a smoke run holds every file.
pub fn data_root() -> Result<PathBuf, String> {
    companion_backend::paths::data_dir()
}

/// Where the recommendation cache and the Mayhem tiers live.
///
/// Tauri reads them from `app_cache_dir()`, which on Windows is
/// `%LOCALAPPDATA%/dev.miche.lolcompanion` (`tauri` `path/desktop.rs`). The
/// data root stays `%APPDATA%`. `COMPANION_DATA_DIR` overrides both, so a
/// smoke run still holds every file under one directory.
pub fn cache_dir() -> Result<PathBuf, String> {
    if std::env::var_os("COMPANION_DATA_DIR").is_some() {
        return Ok(data_root()?.join("cache"));
    }
    if cfg!(windows) {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .map_err(|_| "LOCALAPPDATA ist nicht gesetzt".to_owned())?;
        return Ok(base.join("dev.miche.lolcompanion"));
    }
    Ok(data_root()?.join("cache"))
}

/// The WebView2 user-data directory: `<data root>/webview2`.
///
/// A path that cannot be created is an error. Dioxus otherwise falls back to
/// `%LOCALAPPDATA%/<exe name>`, which ignores `COMPANION_DATA_DIR`.
pub fn webview_data_dir() -> Result<PathBuf, String> {
    let root = data_root()?;
    let dir = root.join("webview2");
    if dir.exists() && !dir.is_dir() {
        return Err(format!("{} is not a directory", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    if !dir.is_dir() {
        return Err(format!("{} is not a directory", dir.display()));
    }
    Ok(dir)
}
