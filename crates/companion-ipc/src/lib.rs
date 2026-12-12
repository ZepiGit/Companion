//! Typed IPC contract between the backend process and the UI.
//!
//! Everything the two sides share lives here: the event names the backend
//! emits (`events`), the command names it registers (`commands`), typed
//! payloads for what the overlay and main windows read (`payloads`), the
//! runtime-neutral `Backend` seam (`backend`), and the overlay wire protocol
//! (`protocol`): messages, JSON-lines codec and the client/server sessions
//! over any byte transport. On Windows that transport is the user-bound named
//! pipe in `pipe`; every other target has no pipe and no Win32 calls.
//!
//! The crate compiles for native and `wasm32-unknown-unknown`. `protocol::session`
//! is native-only, `pipe` is Windows-only, and the `forbid(unsafe_code)` lint
//! stops at `pipe`, which has to call the SID and pipe-security APIs.

#![cfg_attr(not(windows), forbid(unsafe_code))]

pub mod backend;
pub mod commands;
pub mod events;
pub mod payloads;
#[cfg(windows)]
pub mod pipe;
pub mod protocol;

// The wire vocabulary at the crate root: UI code and backends reach the
// names, envelope and payloads they read without module paths. The argument
// structs stay under `commands` / their payload module, where their callers
// already name them.
pub use commands::{CommandName, JungleRouteSide, STORAGE_CONFLICT_PREFIX};
pub use events::{AppEvent, EventName};
pub use payloads::{
    AppStorageChangedPayload, Field, GameflowPayload, GlobalKeyPayload, LivePayload,
    LoadingChampKda, LoadingLifecycle, LoadingPlayer, LoadingPresentation, LoadingReason,
    LoadingRecentResult, LoadingScreenSnapshot, LocalePayload, MayhemAugment,
    MayhemChampionAugmentsPayload, MayhemTiersEventPayload, MayhemTiersPayload, MoveModePayload,
    OverlayControlPayload, StatusPayload, SummonerPayload, TierEntry, TierListPayload,
};
// The patch-notes commands (feature 06).
pub use payloads::patch::{
    GetPatchNotesArgs, OpenPatchNotesArgs, PatchNotesPayload, PatchNotesUnavailable,
};
// The collection commands (profile tab).
pub use payloads::augments::AugmentPicksPayload;
pub use payloads::collection::{
    Collection, GetCollectionArgs, GetCollectionAssetArgs, InventoryEntry,
};
// The match history commands (profile tab).
pub use payloads::history::{
    GameIdArgs, GetMatchHistoryArgs, HistoryRow, MatchDetail, RiotBackfillArgs, SyncAnswer,
    Timeline, V5Timeline,
};
// The champion select (`champ-select`, `get_draft_intel`, `get_pick_suggestions`).
pub use payloads::draft::{ChampSelectSnapshot, DraftIntelPayload, PickSuggestionsPayload};
// The static catalogs (`get_static_meta`).
pub use payloads::meta::StaticMetaPayload;
// The profile commands (profile tab).
pub use payloads::profile::{
    ChampionPerformance, GetProfileForArgs, GetProfileStatsArgs, GetRankHistoryArgs,
    GetSeasonRanksArgs, ProfilePayload, ProfileStatsPayload, SearchHit, SearchSummonerArgs,
};

use std::fmt;

/// Error for a string that is not a known wire name (event or command).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownName(String);

impl fmt::Display for UnknownName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown IPC name: {:?}", self.0)
    }
}

impl std::error::Error for UnknownName {}
