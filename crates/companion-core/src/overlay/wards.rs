//! Control ward usage counter for the player's own team, ported from
//! `WardCounter.update` in `ui/ward-counter.js`.
//!
//! Honest semantics: what is counted is inventory decreases of the control
//! ward (id 2055) between two polls, not proof of placement. Sales can count;
//! a purchase plus a use between two polls with the same net inventory stays
//! uncounted. The 2055 decreases and the support exclusion follow OP.GG 3.1.4;
//! the session reset, unknown inventories and complete player keys are part of
//! the Companion contract.
//!
//! The JS `update(state, live)` is pure and carries its state across ticks;
//! here it is `update(state, &tick) -> state`. An unusable tick returns the
//! state unchanged (nothing is cloned or mutated in place). Observation is
//! separate from visibility: the caller feeds every matching live event.

use super::{js_integer, js_safe_integer, lenient, lenient_list, raw_list};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const CONTROL_WARD_ID: f64 = 2055.0;
/// The eight support items of the OP.GG list. 3868 is deliberately not
/// included.
pub const SUPPORT_ITEM_IDS: [f64; 8] = [
    3865.0, 3866.0, 3867.0, 3869.0, 3870.0, 3871.0, 3876.0, 3877.0,
];
const MAX_SLOT: f64 = 6.0;

/// One tracked player of the own team. The identity is `key`; `used` only
/// grows and never resets inside a session.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WardPlayer {
    pub key: String,
    pub champion: String,
    pub champion_key: Option<String>,
    /// The last known control ward count; `None` until a known inventory.
    pub previous_count: Option<u64>,
    pub used: u64,
    /// Sticky until the session resets: selling the support item does not
    /// re-enable tracking.
    pub trackable: bool,
    pub inventory_known: bool,
}

/// The counter state: players by key, and the visible roster order. Missing
/// players stay in `players` and drop out only of `order`.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WardState {
    pub session_key: Option<String>,
    pub team: Option<String>,
    pub players: BTreeMap<String, WardPlayer>,
    pub order: Vec<String>,
}

/// The `live` fields the counter reads.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct WardTick {
    #[serde(default, deserialize_with = "lenient")]
    pub in_game: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub session_key: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub team: Option<String>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub players: Option<Vec<Option<WardRow>>>,
}

/// One roster row. `items` entries stay raw: a contract violation in any
/// entry discards the whole inventory.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct WardRow {
    #[serde(default, deserialize_with = "lenient")]
    pub key: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub team: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub champion: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub champion_key: Option<String>,
    #[serde(default, deserialize_with = "raw_list")]
    pub items: Option<Vec<Value>>,
}

struct Inventory {
    control_wards: u64,
    has_support: bool,
}

/// Control ward count: the sum of `count` over all 2055 entries. `None` means
/// the inventory is unknown (not an array, or a broken contract). On a
/// contract violation the whole inventory is discarded rather than counted in
/// part.
fn read_inventory(items: Option<&Vec<Value>>) -> Option<Inventory> {
    let items = items?;
    let mut slots = BTreeSet::new();
    let mut control_wards: u64 = 0;
    let mut has_support = false;
    for item in items {
        let item = item.as_object()?;
        let id = js_integer(item.get("id")?)?;
        if id <= 0.0 {
            return None;
        }
        let count = js_safe_integer(item.get("count")?)?;
        let slot = js_integer(item.get("slot")?)?;
        if !(0.0..=MAX_SLOT).contains(&slot) || !slots.insert(slot as u8) {
            return None;
        }
        if id == CONTROL_WARD_ID {
            control_wards = control_wards.saturating_add(count);
        }
        // Any support id counts, regardless of its count (membership test).
        if SUPPORT_ITEM_IDS.contains(&id) {
            has_support = true;
        }
    }
    Some(Inventory {
        control_wards,
        has_support,
    })
}

fn fold_player(previous: Option<&WardPlayer>, key: &str, row: &WardRow) -> WardPlayer {
    let mut player = previous.cloned().unwrap_or_else(|| WardPlayer {
        key: key.to_string(),
        champion: String::new(),
        champion_key: None,
        previous_count: None,
        used: 0,
        trackable: true,
        inventory_known: false,
    });
    // Metadata comes from the current valid roster; identity stays the key.
    if let Some(champion) = &row.champion {
        player.champion = champion.clone();
    }
    player.champion_key = row.champion_key.clone().filter(|k| !k.is_empty());

    let Some(inventory) = read_inventory(row.items.as_ref()) else {
        // Unknown is not a sale: the previous count, the counter and the
        // exclusion stay.
        player.inventory_known = false;
        return player;
    };
    if let Some(previous_count) = player.previous_count {
        player.used = player
            .used
            .saturating_add(previous_count.saturating_sub(inventory.control_wards));
    }
    player.previous_count = Some(inventory.control_wards);
    player.inventory_known = true;
    player.trackable = player.trackable && !inventory.has_support;
    player
}

impl WardTick {
    /// A tick is usable in game, with a session key, an own team and a roster.
    fn usable(&self) -> Option<(&str, &str, &Vec<Option<WardRow>>)> {
        if self.in_game != Some(true) {
            return None;
        }
        let session_key = self.session_key.as_deref().filter(|k| !k.is_empty())?;
        let team = self
            .team
            .as_deref()
            .filter(|t| matches!(*t, "ORDER" | "CHAOS"))?;
        Some((session_key, team, self.players.as_ref()?))
    }
}

/// `WardCounter.update(state, live)`.
pub fn update(state: WardState, tick: &WardTick) -> WardState {
    let Some((session_key, team, roster)) = tick.usable() else {
        return state;
    };

    // New game: discard everything first, then baseline the new roster.
    let base = if state.session_key.as_deref() != Some(session_key) {
        WardState {
            session_key: Some(session_key.to_string()),
            team: Some(team.to_string()),
            players: BTreeMap::new(),
            order: Vec::new(),
        }
    } else if state.team.as_deref() != Some(team) {
        // A team change within the same session is ambiguous, so nothing is
        // reattached.
        return state;
    } else {
        state
    };

    let mut rows: Vec<(&str, &WardRow)> = Vec::new();
    let mut seen = BTreeSet::new();
    for row in roster.iter().flatten() {
        if row.team.as_deref() != Some(team) {
            continue;
        }
        // A missing or duplicate own key invalidates the whole roster tick.
        match row.key.as_deref() {
            Some(key) if !key.is_empty() && seen.insert(key) => rows.push((key, row)),
            _ => return base,
        }
    }

    let mut players = base.players.clone();
    let mut order = Vec::with_capacity(rows.len());
    for (key, row) in rows {
        let folded = fold_player(players.get(key), key, row);
        players.insert(key.to_string(), folded);
        order.push(key.to_string());
    }
    WardState {
        session_key: base.session_key,
        team: base.team,
        players,
        order,
    }
}
