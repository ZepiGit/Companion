//! Payloads of the collection commands: `get_collection` (the account's skins,
//! profile icons, ward skins and emotes, with the full skin catalog on request)
//! and `get_collection_asset` (an image of the CommunityDragon CDN as a data
//! URI), and their arguments. The shapes follow the producers in
//! `crates/companion-backend/src/game_watcher.rs`; `tests/collection_roundtrip.rs`
//! pins them against fixtures the producers' own tests write
//! (`tests/fixtures/profile/collection*.json`).
//!
//! The typed form of the answer lives in `companion-core`
//! (`profile_collection::data`): the page model reads it too, and the core
//! crate cannot depend on this one. It is re-exported here so the wire
//! vocabulary stays in one place. The producer leaves out what it does not
//! know and never writes `null`, so a payload read and written again keeps its
//! keys. `get_collection` is not one of the six `Option<T>` commands
//! (DECISIONS D-27): without a client it answers `{}`, never `null`, and it
//! has no error path — a section it cannot read is simply left out.
//! `get_collection_asset` answers `Result<String, String>`: a data URI, or an
//! error text for a URL that is not on the CDN or that fails to load.

use serde::{Deserialize, Serialize};

pub use companion_core::profile_collection::data::{
    Collection, InventoryEntry, InventoryItem, SkinEntry,
};

/// Arguments of `get_collection`. The old UI always names both keys, with an
/// explicit `null` for "the own account" and for "owned items only", so the
/// fields are written even when they are empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetCollectionArgs {
    pub puuid: Option<String>,
    /// `true` asks for the full skin catalog next to the owned items.
    pub catalog: Option<bool>,
}

/// Arguments of `get_collection_asset`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetCollectionAssetArgs {
    /// An `https://cdn.communitydragon.org/…` URL; the backend refuses any
    /// other host before it makes a request.
    pub url: String,
}
