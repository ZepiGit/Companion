//! Re-export of the runtime state, moved to `companion-backend` (ticket 40).
//! `src-tauri` keeps the module path so callers and `generate_handler!` stay
//! unchanged; the crate itself builds without Tauri and tests natively.
pub use companion_backend::state::*;
