//! Item value comparison, ported from `ItemDiff.compute` in `ui/item-diff.js`.
//!
//! Sums the carried item value per team (live items x normalised Data Dragon
//! total gold) and pairs the five players of each team. Unknown prices stay
//! unknown: a player value is `None`, never a guessed zero, and a team total
//! with an unknown player is incomplete. There is no API price fallback
//! (DECISIONS D-04, D-66).

pub mod view;

use super::{lenient, lenient_list, raw_list};
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(any(test, feature = "test-support"))]
use std::collections::BTreeMap;

/// Slots 0..=5 are items, slot 6 is the trinket.
pub const SLOT_COUNT: usize = 7;
pub const TRINKET_SLOT: usize = 6;
pub const TEAM_SIZE: usize = 5;

/// Four fixed value rules of the Blitz branch (blitz_league.dll): ids
/// 2419/2421/2424 add 0, id 2423 adds 650. They apply whether or not the item
/// catalog knows the id. The 500-value override is intentionally not
/// reconstructed.
fn flat_value(id: f64) -> Option<f64> {
    match id as i64 {
        2419 | 2421 | 2424 if id.fract() == 0.0 => Some(0.0),
        2423 if id.fract() == 0.0 => Some(650.0),
        _ => None,
    }
}

/// One catalog entry: only `gold` is read. It must already be the normalised
/// Data Dragon `gold.total` (see `normalizeItemData`); the raw
/// `{ total: n }` form, a negative price or a non-number reads as unknown.
#[cfg(any(test, feature = "test-support"))]
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(from = "Value")]
pub struct CatalogEntry {
    gold: Option<f64>,
}

#[cfg(any(test, feature = "test-support"))]
impl From<Value> for CatalogEntry {
    fn from(value: Value) -> Self {
        Self {
            gold: value.get("gold").and_then(Value::as_f64),
        }
    }
}

/// `LolData.items`: the normalised item catalog keyed by the decimal item id.
#[cfg(any(test, feature = "test-support"))]
pub type ItemCatalog = BTreeMap<String, CatalogEntry>;

/// Where the catalog gold of an item id comes from: `None` for an id the
/// catalog does not know or whose price is no number.
pub type CatalogGold<'a> = &'a dyn Fn(f64) -> Option<f64>;

/// Gold per item piece, or `None` when unknown. Only the four fixed constants
/// or the catalog gold count.
fn unit_value(id: f64, catalog_gold: CatalogGold<'_>) -> Option<f64> {
    if let Some(flat) = flat_value(id) {
        return Some(flat);
    }
    catalog_gold(id).filter(|gold| gold.is_finite() && *gold >= 0.0)
}

/// The `live` fields the comparison reads.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ItemDiffLive {
    #[serde(default, deserialize_with = "lenient")]
    pub in_game: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub team: Option<String>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub players: Option<Vec<Option<ItemDiffPlayer>>>,
}

/// One roster row. `items` entries stay raw: the JS validates them one by one
/// and one malformed entry makes the whole inventory unknown.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ItemDiffPlayer {
    #[serde(default, deserialize_with = "lenient")]
    pub key: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub champion: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub champion_key: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub team: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub is_me: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub kills: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub deaths: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub assists: Option<f64>,
    #[serde(default, deserialize_with = "raw_list")]
    pub items: Option<Vec<Value>>,
}

/// A carried item stack in its slot.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub id: f64,
    pub count: f64,
    pub slot: usize,
}

/// A player of the model. `value` is `None` when the inventory or one of its
/// prices is unknown; `slots` keeps the known stacks even then.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerModel {
    pub key: String,
    pub champion: String,
    pub champion_key: Option<String>,
    pub is_me: bool,
    pub kills: f64,
    pub deaths: f64,
    pub assists: f64,
    pub value: Option<f64>,
    pub slots: [Option<Slot>; SLOT_COUNT],
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TeamTotals {
    pub team: String,
    pub known_value: f64,
    /// Five players, every inventory known. Fewer than five stays incomplete.
    pub complete: bool,
    pub kills: f64,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Leader {
    Left,
    Right,
    Equal,
}

/// One paired row: both cells stay `None` past the end of a short team.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Row {
    pub index: usize,
    pub left: Option<PlayerModel>,
    pub right: Option<PlayerModel>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ItemDiffModel {
    pub left: TeamTotals,
    pub right: TeamTotals,
    /// Left minus right; `None` unless both teams are complete.
    pub delta: Option<f64>,
    pub leader: Option<Leader>,
    pub rows: Vec<Row>,
}

/// The stacks of one inventory and its value. A non-array inventory is
/// unknown, never a complete zero; an empty array is known to be empty. A
/// malformed entry (missing field, invalid or duplicate slot) makes the whole
/// inventory unknown instead of guessing a price or slot. Id 0 (empty source
/// slot) and count 0 add nothing and take no slot.
pub(crate) fn inventory_slots(raw: &[Value]) -> Option<[Option<Slot>; SLOT_COUNT]> {
    let mut slots: [Option<Slot>; SLOT_COUNT] = [None; SLOT_COUNT];
    for entry in raw {
        let entry = entry.as_object()?;
        let (id, count, slot) = (entry.get("id"), entry.get("count"), entry.get("slot"));
        if id.and_then(Value::as_f64) == Some(0.0) {
            continue;
        }
        let integer = |value: Option<&Value>| value.and_then(super::js_integer);
        let (id, count, slot) = (integer(id)?, integer(count)?, integer(slot)?);
        if id < 0.0 || count < 0.0 || slot < 0.0 || slot >= SLOT_COUNT as f64 {
            return None;
        }
        if count == 0.0 {
            continue;
        }
        let slot = slot as usize;
        if slots[slot].is_some() {
            return None;
        }
        slots[slot] = Some(Slot { id, count, slot });
    }
    Some(slots)
}

fn inventory(
    raw: Option<&[Value]>,
    catalog_gold: CatalogGold<'_>,
) -> (Option<f64>, [Option<Slot>; SLOT_COUNT]) {
    let Some(slots) = raw.and_then(inventory_slots) else {
        return (None, [None; SLOT_COUNT]);
    };
    let mut value = 0.0;
    for slot in slots.iter().flatten() {
        let part = unit_value(slot.id, catalog_gold).map(|unit| unit * slot.count);
        match part {
            Some(part) if part.is_finite() => value += part,
            _ => return (None, slots),
        }
    }
    (value.is_finite().then_some(value), slots)
}

/// Prices one raw `players[i].items` inventory with the shared item database.
/// A missing/non-array inventory or an unknown slot price is unknown, never 0.
pub(crate) fn db_gold(db: &crate::items::ItemDb, id: f64) -> Option<f64> {
    let id = (id.is_finite() && id.fract() == 0.0 && (0.0..9.0e15).contains(&id))
        .then_some(id as i64)?;
    Some(db.item(id)?.gold as f64)
}

pub fn inventory_value(raw: &Value, db: &crate::items::ItemDb) -> Option<f64> {
    let items = raw.as_array()?;
    let (value, _) = inventory(Some(items), &|id| db_gold(db, id));
    value
}

fn player_model(player: &ItemDiffPlayer, catalog_gold: CatalogGold<'_>) -> PlayerModel {
    let (value, slots) = inventory(player.items.as_deref(), catalog_gold);
    // A count that is not a finite number reads as 0, like the JS `count()`.
    let count = |n: Option<f64>| n.filter(|n| n.is_finite()).unwrap_or(0.0);
    PlayerModel {
        key: player.key.clone().unwrap_or_default(),
        champion: player.champion.clone().unwrap_or_default(),
        champion_key: player.champion_key.clone(),
        is_me: player.is_me == Some(true),
        kills: count(player.kills),
        deaths: count(player.deaths),
        assists: count(player.assists),
        value,
        slots,
    }
}

fn team_totals(team: &str, players: &[PlayerModel]) -> TeamTotals {
    let mut known_value = 0.0;
    let mut known = 0;
    let mut kills = 0.0;
    for player in players {
        kills += player.kills;
        if let Some(value) = player.value {
            known_value += value;
            known += 1;
        }
    }
    TeamTotals {
        team: team.to_string(),
        known_value,
        complete: players.len() == TEAM_SIZE && known == TEAM_SIZE,
        kills,
    }
}

/// `ItemDiff.compute(live, items)`. Value and index pairing follow OP.GG. The
/// own team is always on the left and input order within each team is kept
/// (no sort by role, name or gold). The opponent is exactly the other team;
/// foreign team codes are ignored. `None` for no game, an unknown own team, a
/// missing half or more than five players on a side (fail closed, so totals
/// and rows never disagree).
#[cfg(any(test, feature = "test-support"))]
pub fn compute(live: &ItemDiffLive, items: Option<&ItemCatalog>) -> Option<ItemDiffModel> {
    compute_priced(live, &|id| items?.get(&format!("{id}"))?.gold)
}

/// [`compute`] for a catalog that is not an [`ItemCatalog`] map, such as the
/// overlay's item table, which reads its prices where they already are.
pub fn compute_priced(live: &ItemDiffLive, catalog_gold: CatalogGold<'_>) -> Option<ItemDiffModel> {
    if live.in_game != Some(true) {
        return None;
    }
    let own = live
        .team
        .as_deref()
        .filter(|t| matches!(*t, "ORDER" | "CHAOS"))?;
    let players = live.players.as_ref()?;
    let other = if own == "ORDER" { "CHAOS" } else { "ORDER" };
    let mut left = Vec::new();
    let mut right = Vec::new();
    for player in players.iter().flatten() {
        match player.team.as_deref() {
            Some(team) if team == own => left.push(player_model(player, catalog_gold)),
            Some(team) if team == other => right.push(player_model(player, catalog_gold)),
            _ => {}
        }
    }
    if left.is_empty() || right.is_empty() || left.len() > TEAM_SIZE || right.len() > TEAM_SIZE {
        return None;
    }
    let l = team_totals(own, &left);
    let r = team_totals(other, &right);
    let delta = (l.complete && r.complete).then_some(l.known_value - r.known_value);
    let leader = delta.map(|delta| {
        if delta > 0.0 {
            Leader::Left
        } else if delta < 0.0 {
            Leader::Right
        } else {
            Leader::Equal
        }
    });
    let rows = (0..TEAM_SIZE)
        .map(|index| Row {
            index,
            left: left.get(index).cloned(),
            right: right.get(index).cloned(),
        })
        .collect();
    Some(ItemDiffModel {
        left: l,
        right: r,
        delta,
        leader,
        rows,
    })
}
