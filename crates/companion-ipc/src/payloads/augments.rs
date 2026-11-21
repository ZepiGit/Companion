//! `augment-picks`: the augments the end-of-game stats name per player
//! (`augment_picks::picks_from_eog` of the backend, the English names
//! attached by `augment_picks::with_catalog_names`). The live board's Mayhem
//! card reads the picks of the local player of the game it observed.
//!
//! `names` is absent when the augment catalog could not be read, and an id
//! the catalog does not know keeps a `null` in its place; both forms must
//! survive a roundtrip.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::Field;

/// One player of the end-of-game stats with at least one augment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AugmentPicksPlayer {
    /// Riot id game name, or the summoner name; `""` when the stats name none.
    pub name: String,
    pub champion: String,
    pub champion_id: i64,
    /// Only an explicit `isLocalPlayer: true` of the stats marks the player.
    pub local: bool,
    /// The picked augment ids, zero slots dropped.
    pub ids: Vec<i64>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub names: Field<Vec<Option<String>>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The `augment-picks` event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AugmentPicksPayload {
    /// `"mayhem"` or `"arena"`: the layout the stats came in.
    pub mode: String,
    /// The game the stats belong to; `0` when the stats carry none.
    pub game_id: i64,
    pub players: Vec<AugmentPicksPlayer>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
