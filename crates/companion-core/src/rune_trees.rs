//! The runesReforged document as the meta catalog keeps it: tree → slots →
//! runes, in the order of the CDN file (`LolData.runeTrees` of ui/shared.js).
//! The flat rune index of the catalog (`RuneAsset`) names and draws a rune but
//! has lost the slots and their order, which a rune board needs: the old UI
//! reads `tree.slots[i].runes[j].id` for the full board of the match detail
//! (ui/profile-view.js `mdRuneBoardV2`) and for the rune pages of the
//! champion page (ui/main.js).
//!
//! Every member is a [`Field`]: a key the document does not have, an explicit
//! `null`, or a value, so a catalog read and written again keeps the key set
//! it had. The readers are as tolerant as the JS that consumes the document: a
//! member of the wrong type reads as a key that was not there, because the JS
//! compares ids with `===` and would never match it either.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::profile_history::data::{int, records, text};
use crate::profile_history::field::Field;

/// One selectable rune of a slot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuneOption {
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub id: Field<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub key: Field<String>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub icon: Field<String>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub name: Field<String>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub short_desc: Field<String>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub long_desc: Field<String>,
}

/// One row of a tree: the keystones come first, then the three rows of lesser
/// runes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RuneSlot {
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub runes: Field<Vec<RuneOption>>,
}

/// One rune tree (Precision, Domination, …).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RuneTree {
    #[serde(default, with = "int", skip_serializing_if = "Field::is_missing")]
    pub id: Field<i64>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub key: Field<String>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub icon: Field<String>,
    #[serde(default, with = "text", skip_serializing_if = "Field::is_missing")]
    pub name: Field<String>,
    #[serde(default, with = "records", skip_serializing_if = "Field::is_missing")]
    pub slots: Field<Vec<RuneSlot>>,
}

/// `id === wanted` of the JS, where `wanted` is a number or `null`: a missing
/// key is `undefined` and equals nothing, an explicit `null` equals `null`.
fn is_id(id: &Field<i64>, wanted: Option<i64>) -> bool {
    match id {
        Field::Value(id) => wanted == Some(*id),
        Field::Null => wanted.is_none(),
        Field::Missing => false,
    }
}

impl RuneOption {
    /// `opt.id === wanted`.
    pub fn is(&self, wanted: Option<i64>) -> bool {
        is_id(&self.id, wanted)
    }

    /// `ids.includes(opt.id)`: only a number can be in the list.
    pub fn is_in(&self, ids: &[i64]) -> bool {
        self.id.get().is_some_and(|id| ids.contains(&id))
    }
}

impl RuneSlot {
    /// `slot.runes || []`.
    pub fn runes(&self) -> &[RuneOption] {
        self.runes.as_deref().unwrap_or_default()
    }
}

impl RuneTree {
    /// `tree.id === wanted`.
    pub fn is(&self, wanted: Option<i64>) -> bool {
        is_id(&self.id, wanted)
    }

    /// `tree.slots || []`.
    pub fn slots(&self) -> &[RuneSlot] {
        self.slots.as_deref().unwrap_or_default()
    }
}

/// The trees of a `runeTrees` member: `None` unless it is a list, like the
/// JS `Array.isArray(LolData.runeTrees)`. An entry that is no object reads as
/// an empty tree.
pub fn parse_rune_trees(value: Option<&Value>) -> Option<Vec<RuneTree>> {
    let rows = value?.as_array()?;
    Some(
        rows.iter()
            .map(|row| serde::Deserialize::deserialize(row).unwrap_or_default())
            .collect(),
    )
}
