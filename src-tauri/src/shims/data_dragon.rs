//! Re-export of the Data Dragon champion map, moved to `companion-backend`.
//! `load` keeps its `AppHandle` signature because the watcher spawns it; the
//! logic takes the backend handle.
pub use companion_backend::data_dragon::*;

use companion_backend::backend::Backend;
use tauri::AppHandle;

/// Loads the champion map into `map` and reports progress through the event
/// bus. `map` is the managed `ChampMap` the watcher hands in.
pub async fn load(map: ChampMap, app: AppHandle) {
    let backend = Backend {
        champions: &map,
        ..crate::commands::backend(&app)
    };
    companion_backend::data_dragon::load(&backend).await
}
