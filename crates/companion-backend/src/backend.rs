//! The backend handle the command logic works on, plus the owned parts the
//! shell builds at startup.
//!
//! Tauri keeps every managed state under its own type, and modules that have
//! not moved yet still look their state up per type (`State<'_, AppState>`).
//! `Backend` therefore borrows the parts instead of owning them: the shell
//! assembles one per call from the managed states, a standalone backend
//! assembles it from parts it owns. Command logic takes
//! `&Backend` and never learns where the parts live.

use crate::augment_provider::AugmentTierCache;
use crate::data_dragon::ChampMap;
use crate::events::EventBus;
use crate::jungle_route::JungleRouteCache;
use crate::jungle_tracker::JungleTracker;
use crate::mayhem::MayhemTiers;
use crate::overlay_windows::NativeWindows;
use crate::recommendations::RecCache;
use crate::relic_tracker::RelicTracker;
use crate::settings::Settings;
use crate::state::AppState;
use crate::storage::Storage;

/// Borrowed view over every state the command logic reads or writes. Each part
/// keeps its own locks and semantics (see the module docs); the view only
/// groups them. `Copy`, because it is nothing but references.
#[derive(Clone, Copy)]
pub struct Backend<'a> {
    /// Runtime state, managed as `State<'_, AppState>`.
    pub state: &'a AppState,
    /// Persisted overlay settings, managed as `State<'_, Settings>`.
    pub settings: &'a Settings,
    /// SQLite persistence, managed as `State<'_, Storage>`.
    pub storage: &'a Storage,
    /// Event bus for backend-owned events; the shell forwards these to the
    /// webviews.
    pub events: &'a EventBus,
    /// Champion id to name and tags, filled once from Data Dragon.
    pub champions: &'a ChampMap,
    /// Provider responses, persisted to the cache directory.
    pub rec_cache: &'a RecCache,
    /// Global Mayhem and Arena augment tier lists.
    pub mayhem_tiers: &'a MayhemTiers,
    /// Per-champion augment tiers.
    pub augment_tiers: &'a AugmentTierCache,
    /// Static jungle route dataset.
    pub jungle_route: &'a JungleRouteCache,
    /// Jungle tracker state and its observer guard.
    pub jungle_tracker: &'a JungleTracker,
    /// Relic tracker state and its observer guard.
    pub relic_tracker: &'a RelicTracker,
    /// The overlay process's windows and whether the window logic drives them.
    pub native_windows: &'a NativeWindows,
    /// Augment badge session; it captures the game window, so Windows only.
    #[cfg(windows)]
    pub augment_overlay: &'a crate::augment_overlay::AugmentOverlay,
    /// Snapshot channel to the native DX11 renderer; Windows only.
    #[cfg(windows)]
    pub native_overlay: &'a crate::native_overlay_bridge::NativeOverlayBridge,
}

/// The parts the shell builds in the setup hook and registers with `manage()`
/// one by one. The champion map and the provider
/// caches keep their own `manage()` calls in the builder chain.
pub struct BackendParts {
    pub state: AppState,
    pub settings: Settings,
    pub storage: Storage,
    pub events: EventBus,
}

impl Default for BackendParts {
    fn default() -> Self {
        Self {
            state: AppState::default(),
            settings: Settings(std::sync::Mutex::new(Default::default())),
            storage: Storage::default(),
            events: EventBus::default(),
        }
    }
}
