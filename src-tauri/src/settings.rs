//! Re-export of the persisted settings, moved to `companion-backend` (ticket
//! 40). `load`/`save` take the config directory as a parameter now; the Tauri
//! shell resolves it with `app.path().app_config_dir()` and passes it in.
pub use companion_backend::settings::*;
