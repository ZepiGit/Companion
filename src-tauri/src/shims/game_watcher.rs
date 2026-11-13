//! Re-export of the game watcher, moved to `companion-backend`. Only what shell
//! modules that have not moved yet still call keeps this path.
pub use companion_backend::game_watcher::in_game;
