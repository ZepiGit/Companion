//! The backend aggregate: the managed states plus the event bus.
//!
//! The Tauri shell builds it in the setup hook and registers the parts with
//! `manage()` one by one, exactly as before; the later standalone backend
//! (ticket 44) owns the whole struct.

use crate::events::EventBus;
use crate::settings::Settings;
use crate::state::AppState;
use crate::storage::Storage;

/// Holds every managed state in one place. Each part keeps its own locks and
/// semantics (see the module docs); the aggregate only groups them.
pub struct Backend {
    /// Runtime state, managed as `State<'_, AppState>`.
    pub state: AppState,
    /// Persisted overlay settings, managed as `State<'_, Settings>`.
    pub settings: Settings,
    /// SQLite persistence, managed as `State<'_, Storage>`.
    pub storage: Storage,
    /// Event bus for backend-owned events; the shell forwards these to the
    /// webviews.
    pub events: EventBus,
}

impl Default for Backend {
    fn default() -> Self {
        Self {
            state: AppState::default(),
            settings: Settings(std::sync::Mutex::new(Default::default())),
            storage: Storage::default(),
            events: EventBus::default(),
        }
    }
}
