//! Re-export of the live client helpers, moved to `companion-backend`. The
//! jungle tracker resolves the active player and champion through them.
pub(crate) use companion_backend::live_client::{active_player, champion_id};
