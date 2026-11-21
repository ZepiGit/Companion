//! Payload of `get_static_meta`: the patch and the catalogs of one locale.
//! The shape follows `StaticMeta` of
//! `crates/companion-backend/src/static_data.rs` and the preview mock
//! (`tools/preview/mock-bootstrap.js`); `tests/static_meta.rs` pins it
//! against the answer of the real parser.
//!
//! `runeTrees` is the runesReforged document as the CDN sent it, next to the
//! flat `runes` index that document is flattened into. A backend from before
//! the trees leaves the key out, and the key stays out when such an answer is
//! written again; an explicit `null` stays `null`. The three catalogs stay
//! the JSON tables the producers write: the UI reads their rows through the
//! entry types of `companion_core::assets_url`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::catalog::ManifestStatus;
use super::Field;

pub use companion_core::rune_trees::{RuneOption, RuneSlot, RuneTree};

/// The answer of `get_static_meta`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaticMetaPayload {
    pub version: String,
    /// Champion id → row.
    pub champions: Value,
    /// Rune and tree id → icon, name and tree.
    pub runes: Value,
    /// Summoner spell id → image and name.
    pub spells: Value,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub rune_trees: Field<Vec<RuneTree>>,
    /// The manifest the load asked, present when the caller asked
    /// `withStatus` (see [`super::catalog`]).
    #[serde(flatten)]
    pub manifest: ManifestStatus,
    /// Why the newest patch did not load, when `version` is its
    /// predecessor's.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub fallback_error: Field<String>,
    /// The server's `Retry-After` for the newest patch, in ms after the reply.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub retry_after_ms: Field<u64>,
}
