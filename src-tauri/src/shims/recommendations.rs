//! Re-export of the provider fetchers, moved to `companion-backend`. The path
//! stays so the watcher, the updater and `main.rs` keep their imports; the
//! Tauri commands live in `commands.rs`.
pub use companion_backend::recommendations::*;
