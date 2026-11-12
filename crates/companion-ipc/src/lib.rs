//! Typed IPC contract between the backend process and the UI.
//!
//! Everything the two sides share lives here: the event names the backend
//! emits (`events`), the command names it registers (`commands`), typed
//! payloads for what the overlay and main windows read (`payloads`), the
//! runtime-neutral `Backend` seam (`backend`), and the overlay wire protocol
//! (`protocol`): messages, JSON-lines codec and the client/server sessions
//! over any byte transport. The crate does no I/O of its own — the pipe
//! backend arrives with ticket 23 — and compiles unchanged for native and
//! `wasm32-unknown-unknown`; only `protocol::session` is native-only.

#![forbid(unsafe_code)]

pub mod backend;
pub mod commands;
pub mod events;
pub mod payloads;
pub mod protocol;

// The wire vocabulary at the crate root: UI tickets and backends reach the
// names, envelope, payloads and argument structs without module paths.
pub use commands::JungleRouteSide;
pub use commands::{
    CommandName, GetAugmentSelectionSnapshotArgs, GetJungleRouteArgs, GetJungleTrackerSnapshotArgs,
    GetOverlayControlArgs, GetRelicTimersSnapshotArgs, PublishNativeOverlayMinimapArgs,
    ReplayRuntimeSnapshotArgs, SetJungleTrackerConfigArgs, SetOverlayMoveModeArgs,
    StorageInitializeArgs, StorageRemoveArgs, StorageSetArgs,
};
pub use events::{AppEvent, EventName};
pub use payloads::{
    ActiveLiveSnapshot, AppStorageChangedPayload, GameflowPayload, GlobalKeyPayload, LivePayload,
    LocalePayload, MoveModePayload, OverlayControlPayload, StatusPayload, SummonerPayload,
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
