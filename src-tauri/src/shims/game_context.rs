//! Re-export of the context helpers, moved to `companion-backend` because the
//! history and provider modules there need them. The path stays so the
//! watcher and loading-screen code keep their imports.
pub(crate) use companion_backend::game_context::*;
