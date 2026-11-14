//! The typed form of `get_collection`: the owned skins, the optional full
//! skin catalog and the three small inventories (profile icons, ward skins,
//! emotes). The shapes follow `get_collection` of the backend
//! (`game_watcher.rs`: `collect_skin_entries`, `catalog_from_meta`,
//! `enrich_inventory_ids`) and the preview mock that stands in for it.
//!
//! The backend answers `{}` while the client is not there, omits every
//! section it could not read, and omits the keys of an entry it has no value
//! for; it never writes `null`. The readers are as tolerant as the JS that
//! consumes the answer (`Array.isArray`, `typeof entry === "object"`): a
//! section of the wrong type reads as a section that was not there, an entry
//! that is no object reads as an empty one, and a payload read and written
//! again keeps the keys it had.
//!
//! One difference to the JS is deliberate: a number that arrives as a string
//! (`"103"`) reads as unknown here, where `Number("103")` would take it. No
//! producer writes ids that way.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::profile_history::data::{int, records, text};
use crate::profile_history::field::Field;

/// One skin of the inventory or of the catalog.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinEntry {
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub skin_id: Field<i64>,
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub champion_id: Field<i64>,
    /// The skin number of the champion; `skinId % 1000`.
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub num: Field<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub name: Field<String>,
    /// The collection's rarity class (`rare` … `mythic`), as the backend maps
    /// the CDragon token; an unknown token reads as `rare` where it is shown.
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub rarity: Field<String>,
    /// The measured number of chromas; omitted without a count.
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub chromas: Field<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl SkinEntry {
    /// The name when there is a non-empty one (`s.name ||`).
    pub fn display_name(&self) -> Option<&str> {
        self.name.as_str().filter(|name| !name.is_empty())
    }
}

/// An entry of the icon, ward or emote list: the object the backend writes
/// when the CDragon metadata is there, a bare id when it is not (older
/// fixtures, the offline path).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InventoryItem {
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub id: Field<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub name: Field<String>,
    /// The ward's CDragon description, used for grouping.
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub group: Field<String>,
    /// The CDragon image URL; omitted when the metadata has no path.
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub img: Field<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InventoryEntry {
    Id(i64),
    Item(InventoryItem),
}

impl Default for InventoryEntry {
    fn default() -> Self {
        Self::Item(InventoryItem::default())
    }
}

impl InventoryEntry {
    /// `typeof entry === "object" ? entry.id : entry`.
    pub fn id(&self) -> Option<i64> {
        match self {
            Self::Id(id) => Some(*id),
            Self::Item(item) => item.id.get(),
        }
    }

    /// The non-empty name of an enriched entry (`entry.name ||`).
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Id(_) => None,
            Self::Item(item) => item.name.as_str().filter(|name| !name.is_empty()),
        }
    }

    /// The non-empty group of an enriched entry.
    pub fn group(&self) -> Option<&str> {
        match self {
            Self::Id(_) => None,
            Self::Item(item) => item.group.as_str().filter(|group| !group.is_empty()),
        }
    }

    /// The non-empty image URL of an enriched entry.
    pub fn img(&self) -> Option<&str> {
        match self {
            Self::Id(_) => None,
            Self::Item(item) => item.img.as_str().filter(|img| !img.is_empty()),
        }
    }
}

impl Serialize for InventoryEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Id(id) => serializer.serialize_i64(*id),
            Self::Item(item) => item.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for InventoryEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        if let Some(id) = int::integer_of(&raw) {
            return Ok(Self::Id(id));
        }
        Ok(Self::Item(serde_json::from_value(raw).unwrap_or_default()))
    }
}

/// The answer of `get_collection`. `{}` is "no client, nothing to show".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    /// How many skins the catalog knows.
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub total_skins: Field<i64>,
    /// The owned skins, ordered by champion, then skin number.
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub skins: Field<Vec<SkinEntry>>,
    /// The full catalog; only on the `catalog: true` request.
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub catalog: Field<Vec<SkinEntry>>,
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub icons: Field<Vec<InventoryEntry>>,
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub wards: Field<Vec<InventoryEntry>>,
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub emotes: Field<Vec<InventoryEntry>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Collection {
    /// `!Object.keys(data).length`: the answer names nothing at all. A key of
    /// the wrong type counts as missing here (see the module doc).
    pub fn is_empty(&self) -> bool {
        self.total_skins.is_missing()
            && self.skins.is_missing()
            && self.catalog.is_missing()
            && self.icons.is_missing()
            && self.wards.is_missing()
            && self.emotes.is_missing()
            && self.extra.is_empty()
    }

    /// `Array.isArray(data?.skins) ? data.skins : []`.
    pub fn owned_skins(&self) -> &[SkinEntry] {
        self.skins.value().map_or(&[], Vec::as_slice)
    }

    pub fn icon_list(&self) -> &[InventoryEntry] {
        self.icons.value().map_or(&[], Vec::as_slice)
    }

    pub fn ward_list(&self) -> &[InventoryEntry] {
        self.wards.value().map_or(&[], Vec::as_slice)
    }

    pub fn emote_list(&self) -> &[InventoryEntry] {
        self.emotes.value().map_or(&[], Vec::as_slice)
    }
}
