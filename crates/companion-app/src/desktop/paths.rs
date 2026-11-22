//! Where the desktop shell keeps its files.
//!
//! Data lands where the Tauri app kept it (`companion_backend::paths`), so a
//! user who switches executables keeps settings, the SQLite store and the
//! caches. The WebView2 profile is a directory under that same root: the
//! default would put it next to the executable, which fails once the exe lives
//! in a read-only location.

use std::path::PathBuf;

/// The persisted-data root. `COMPANION_DATA_DIR` overrides it, exactly as the
/// backend's path helpers do, so a test or a smoke run holds every file.
pub fn data_root() -> Result<PathBuf, String> {
    companion_backend::paths::data_dir()
}

/// The WebView2 user-data directory: `<data root>/webview2`.
pub fn webview_data_dir() -> Result<PathBuf, String> {
    let root = data_root()?;
    let dir = root.join("webview2");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    Ok(dir)
}
