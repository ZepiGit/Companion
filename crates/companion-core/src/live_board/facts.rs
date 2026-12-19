use serde_json::Value;

use super::DamageShare;
use crate::context::{canonical_role, mode_with_map};
use crate::items::ItemDb;
use crate::overlay::item_diff::inventory_value;

/// The two observed damage channels used by live recommendations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Channel {
    #[default]
    Physical,
    Magic,
}

/// Aggregated structured statistics attached to a complete five-player side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KitCounts {
    pub heal: u8,
    pub heal_top: bool,
    pub frontline: u8,
    pub engage: u8,
    pub poke: u8,
}

/// Facts for one side of the game. `None` means the payload did not prove the
/// corresponding fact; it is never a claim that the count is zero.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SideFacts {
    pub damage: Option<DamageShare>,
    pub dominant: Option<Channel>,
    pub true_heavy: bool,
    pub kit: Option<KitCounts>,
    pub source_patch: Option<String>,
    pub stale: Option<bool>,
    pub frontline: Option<u8>,
    pub class_dominant: Option<Channel>,
}

/// Team facts in own-side, opposing-side order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TeamFacts {
    pub roster_ok: bool,
    pub sides: [SideFacts; 2],
}

const DOMINANT_SHARE: f64 = 0.60;
const HEAL_MIN: f64 = 12_000.0;
const HEAL_TOP: f64 = 25_000.0;
const FRONTLINE_MIN: f64 = 70_000.0;
const ENGAGE_CC_MIN: f64 = 40.0;
const POKE_RATIO_MIN: f64 = 1.5;
const MIN_GAMES: f64 = 500.0;

/// Returns the opponent paired with the local player on Summoner's Rift.
/// Pairing is deliberately strict: ambiguous or non-Rift rosters are unknown.
pub fn role_opponent(live: &Value) -> Option<&Value> {
    if mode_with_map(
        live["queueId"].as_i64(),
        live["gameMode"].as_str().unwrap_or_default(),
        live["mapId"].as_i64(),
    ) != "RIFT"
    {
        return None;
    }
    let players = live["players"].as_array()?;
    let own_team = live["team"]
        .as_str()
        .filter(|team| matches!(*team, "ORDER" | "CHAOS"))?;
    let me = players
        .iter()
        .filter(|player| player["isMe"] == Value::Bool(true) && player["team"] == own_team)
        .collect::<Vec<_>>();
    let role = me
        .first()
        .and_then(|player| player["position"].as_str())
        .and_then(canonical_role)?;
    if me.len() != 1 {
        return None;
    }
    let enemy = players
        .iter()
        .filter(|player| {
            player["team"] != own_team
                && player["team"]
                    .as_str()
                    .is_some_and(|team| matches!(team, "ORDER" | "CHAOS"))
                && player["position"].as_str().and_then(canonical_role) == Some(role)
        })
        .collect::<Vec<_>>();
    // A slice pattern, not `then_some(enemy[0])`: the argument of `then_some`
    // is evaluated first, so a lane without an opponent indexed an empty Vec.
    match enemy.as_slice() {
        [opponent] => Some(*opponent),
        _ => None,
    }
}

/// The local player's current gold, subject to the additive validity contract.
pub fn gold(live: &Value) -> Option<f64> {
    let value = live["gold"]
        .as_f64()
        .filter(|value| value.is_finite() && *value >= 0.0)?;
    match live.get("validity") {
        None => Some(value),
        Some(validity) => (validity["gold"] == Value::Bool(true)).then_some(value),
    }
}

/// Whether the local inventory is explicitly present and parseable as an array.
pub fn inventory_known(live: &Value) -> bool {
    let Some(players) = live["players"].as_array() else {
        return false;
    };
    let me = players
        .iter()
        .filter(|player| player["isMe"] == Value::Bool(true))
        .collect::<Vec<_>>();
    me.len() == 1 && me[0]["items"].is_array()
}

/// Complete own/enemy inventory values for ARAM and Mayhem.
pub fn team_values(live: &Value, db: &ItemDb) -> Option<(f64, f64)> {
    let mode = mode_with_map(
        live["queueId"].as_i64(),
        live["gameMode"].as_str().unwrap_or_default(),
        live["mapId"].as_i64(),
    );
    if !matches!(mode, "ARAM" | "MAYHEM") {
        return None;
    }
    let own = live["team"]
        .as_str()
        .filter(|team| matches!(*team, "ORDER" | "CHAOS"))?;
    let other = if own == "ORDER" { "CHAOS" } else { "ORDER" };
    let players = live["players"].as_array()?;
    let mut keys = std::collections::BTreeSet::new();
    let mut totals = [0.0; 2];
    let mut counts = [0usize; 2];
    for player in players {
        let key = player["key"].as_str().filter(|key| !key.is_empty())?;
        if !keys.insert(key) {
            return None;
        }
        let index = if player["team"] == own {
            0
        } else if player["team"] == other {
            1
        } else {
            continue;
        };
        totals[index] += inventory_value(&player["items"], db)?;
        counts[index] += 1;
    }
    (counts == [5, 5]).then_some((totals[0], totals[1]))
}

/// Item value delta using the same inventory pricing as the item-diff panel.
pub fn item_delta(live: &Value, db: &ItemDb) -> Option<f64> {
    let mode = mode_with_map(
        live["queueId"].as_i64(),
        live["gameMode"].as_str().unwrap_or_default(),
        live["mapId"].as_i64(),
    );
    match mode {
        "ARAM" | "MAYHEM" => team_values(live, db).map(|(own, enemy)| own - enemy),
        "RIFT" => {
            let me = live["players"]
                .as_array()?
                .iter()
                .find(|player| player["isMe"] == Value::Bool(true))?;
            let opponent = role_opponent(live)?;
            Some(inventory_value(&me["items"], db)? - inventory_value(&opponent["items"], db)?)
        }
        _ => None,
    }
}

pub fn team_facts(live: &Value) -> TeamFacts {
    let Some(players) = live["players"].as_array() else {
        return TeamFacts::default();
    };
    let Some(own) = live["team"]
        .as_str()
        .filter(|team| matches!(*team, "ORDER" | "CHAOS"))
    else {
        return TeamFacts::default();
    };
    let other = if own == "ORDER" { "CHAOS" } else { "ORDER" };
    let mut keys = std::collections::BTreeSet::new();
    let mut own_me = 0;
    let mut counts = [0usize; 2];
    for player in players {
        let Some(key) = player["key"].as_str().filter(|key| !key.is_empty()) else {
            return TeamFacts::default();
        };
        if !keys.insert(key) {
            return TeamFacts::default();
        }
        let Some(team) = player["team"].as_str() else {
            return TeamFacts::default();
        };
        let index = if team == own {
            0
        } else if team == other {
            1
        } else {
            return TeamFacts::default();
        };
        counts[index] += 1;
        if index == 0 && player["isMe"] == Value::Bool(true) {
            own_me += 1;
        }
    }
    let roster_ok = counts == [5, 5] && own_me == 1;
    if !roster_ok {
        return TeamFacts {
            roster_ok,
            ..TeamFacts::default()
        };
    }
    TeamFacts {
        roster_ok,
        sides: [
            side_facts(players, own, live),
            side_facts(players, other, live),
        ],
    }
}

fn side_facts(players: &[Value], side: &str, live: &Value) -> SideFacts {
    let side_players: Vec<&Value> = players
        .iter()
        .filter(|player| player["team"] == side)
        .collect();
    let damage = damage_profile(&side_players);
    let (dominant, true_heavy) = damage
        .as_ref()
        .filter(|damage| damage.available == [true; 3])
        .map_or((None, false), |damage| {
            // Percentages are for display only. Recompute the decision from
            // raw values below, avoiding a rounded 59.9% becoming 60%.
            let raw = raw_damage(&side_players, damage.estimated);
            let (dominant, true_heavy) = match raw {
                Some((sums, [true, true, true])) => {
                    let total = sums.iter().sum::<f64>();
                    if total <= 0.0 || !total.is_finite() {
                        (None, false)
                    } else {
                        let dominant = if sums[0] / total >= DOMINANT_SHARE {
                            Some(Channel::Physical)
                        } else if sums[1] / total >= DOMINANT_SHARE {
                            Some(Channel::Magic)
                        } else {
                            None
                        };
                        (dominant, sums[2] / total >= 0.25)
                    }
                }
                _ => (None, false),
            };
            (dominant, true_heavy)
        });
    let (source_patch, stale) = source_patch(&side_players, live["gamePatch"].as_str());
    let kit = kit_counts(&side_players);
    let (frontline, class_dominant) = class_facts(&side_players);
    SideFacts {
        damage,
        dominant,
        true_heavy,
        kit,
        source_patch,
        stale,
        frontline,
        class_dominant,
    }
}

fn damage_profile(players: &[&Value]) -> Option<DamageShare> {
    for estimated in [false, true] {
        let Some((sums, available)) = raw_damage(players, estimated) else {
            continue;
        };
        let total = sums
            .iter()
            .zip(available)
            .filter_map(|(sum, available)| available.then_some(sum))
            .sum::<f64>();
        if total <= 0.0 || !total.is_finite() {
            continue;
        }
        let exact = sums.map(|value| value / total * 100.0);
        let mut percentages = [0u8; 3];
        let mut remainder = 100usize;
        for ((out, value), available) in percentages.iter_mut().zip(exact).zip(available) {
            if available {
                *out = value.floor().clamp(0.0, 100.0) as u8;
                remainder = remainder.saturating_sub(usize::from(*out));
            }
        }
        let mut order = [0usize, 1, 2];
        order.sort_unstable_by(|a, b| {
            (sums[*b] / total)
                .fract()
                .total_cmp(&(sums[*a] / total).fract())
        });
        for index in order
            .into_iter()
            .filter(|index| available[*index])
            .take(remainder)
        {
            percentages[index] = percentages[index].saturating_add(1);
        }
        return Some(DamageShare {
            percentages,
            available,
            estimated,
        });
    }
    None
}

fn raw_damage(players: &[&Value], estimated: bool) -> Option<([f64; 3], [bool; 3])> {
    let key = if estimated {
        "damageEstimate"
    } else {
        "damageToChampions"
    };
    let mut sums = [0.0; 3];
    let mut available = [true; 3];
    for player in players {
        let damage = &player[key];
        for ((sum, available), field) in sums
            .iter_mut()
            .zip(available.iter_mut())
            .zip(["physical", "magic", "true"])
        {
            let Some(value) = damage[field]
                .as_f64()
                .filter(|value| value.is_finite() && *value >= 0.0)
            else {
                *available = false;
                continue;
            };
            if *available {
                *sum += value;
            }
        }
    }
    Some((sums, available))
}

fn source_patch(players: &[&Value], game_patch: Option<&str>) -> (Option<String>, Option<bool>) {
    let first = players.first().and_then(|player| {
        player["damageEstimate"]["sourcePatch"]
            .as_str()
            .filter(|patch| !patch.is_empty())
    });
    let Some(first) = first else {
        return (None, None);
    };
    if players
        .iter()
        .any(|player| player["damageEstimate"]["sourcePatch"].as_str() != Some(first))
    {
        return (None, None);
    }
    let stale = game_patch.map(|patch| patch_family(patch) != patch_family(first));
    (Some(first.to_owned()), stale)
}

fn patch_family(patch: &str) -> (&str, Option<&str>) {
    let mut parts = patch.split('.');
    (parts.next().unwrap_or_default(), parts.next())
}

fn kit_counts(players: &[&Value]) -> Option<KitCounts> {
    let mut out = KitCounts::default();
    for player in players {
        let stats = &player["damageEstimate"];
        if !stats["games"]
            .as_f64()
            .is_some_and(|value| value.is_finite() && value >= MIN_GAMES)
        {
            return None;
        }
        let healed = stats["healed"]
            .as_f64()
            .filter(|value| value.is_finite() && *value >= 0.0)?;
        let taken = stats["damageTaken"]
            .as_f64()
            .filter(|value| value.is_finite() && *value >= 0.0)?;
        let mitigated = stats["selfMitigated"]
            .as_f64()
            .filter(|value| value.is_finite() && *value >= 0.0)?;
        let cc = stats["cc"]
            .as_f64()
            .filter(|value| value.is_finite() && *value >= 0.0)?;
        let dealt = stats["physical"]
            .as_f64()
            .and_then(|physical| {
                stats["magic"]
                    .as_f64()
                    .and_then(|magic| stats["true"].as_f64().map(|truth| physical + magic + truth))
            })
            .filter(|value| value.is_finite() && *value >= 0.0);
        if healed >= HEAL_MIN {
            out.heal = out.heal.saturating_add(1);
        }
        out.heal_top |= healed >= HEAL_TOP;
        let frontline = taken + mitigated >= FRONTLINE_MIN;
        if frontline {
            out.frontline = out.frontline.saturating_add(1);
        }
        if frontline && cc >= ENGAGE_CC_MIN {
            out.engage = out.engage.saturating_add(1);
        }
        if let Some(dealt) = dealt.filter(|_| taken > 0.0) {
            if dealt / taken >= POKE_RATIO_MIN {
                out.poke = out.poke.saturating_add(1);
            }
        }
    }
    Some(out)
}

fn class_facts(players: &[&Value]) -> (Option<u8>, Option<Channel>) {
    let mut frontline = 0u8;
    let mut physical = 0u8;
    let mut magic = 0u8;
    for player in players {
        let Some(traits) = player["traits"].as_object() else {
            return (None, None);
        };
        match traits["frontline"] {
            Value::Bool(true) => frontline = frontline.saturating_add(1),
            Value::Bool(false) => {}
            _ => return (None, None),
        }
        match traits["damage"].as_str() {
            Some("physical") => physical = physical.saturating_add(1),
            Some("magic") => magic = magic.saturating_add(1),
            _ => return (None, None),
        }
    }
    let dominant = if physical >= 4 {
        Some(Channel::Physical)
    } else if magic >= 4 {
        Some(Channel::Magic)
    } else {
        None
    };
    (Some(frontline), dominant)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn player(team: &str, key: &str, me: bool, physical: f64, magic: f64, truth: f64) -> Value {
        json!({
            "team": team, "key": key, "isMe": me,
            "damageToChampions": {"physical": physical, "magic": magic, "true": truth},
            "damageEstimate": {"physical": physical, "magic": magic, "true": truth,
                "games": 1000, "healed": 0, "damageTaken": 1000, "selfMitigated": 0, "cc": 0,
                "sourcePatch": "16.15.1"},
            "traits": {"frontline": false, "damage": "physical"}
        })
    }

    #[test]
    fn dominant_uses_exact_share_and_requires_complete_roster() {
        let mut players = Vec::new();
        for i in 0..5 {
            players.push(player("ORDER", &format!("a{i}"), i == 0, 599.0, 401.0, 0.0));
        }
        for i in 0..5 {
            players.push(player(
                "CHAOS",
                &format!("b{i}"),
                false,
                700.0,
                200.0,
                100.0,
            ));
        }
        let live = json!({"team":"ORDER", "gamePatch":"16.24.1", "players": players});
        let facts = team_facts(&live);
        assert_eq!(facts.sides[0].dominant, None);
        assert_eq!(facts.sides[1].dominant, Some(Channel::Physical));
        assert_eq!(facts.sides[0].stale, Some(true));
    }

    #[test]
    fn kit_requires_all_five_valid_estimates() {
        let mut players = Vec::new();
        for i in 0..5 {
            players.push(player("ORDER", &format!("a{i}"), i == 0, 100.0, 900.0, 0.0));
        }
        for i in 0..5 {
            players.push(player("CHAOS", &format!("b{i}"), false, 100.0, 900.0, 0.0));
        }
        players[3]["damageEstimate"]["games"] = json!(499);
        let live = json!({"team":"ORDER", "players": players});
        assert_eq!(team_facts(&live).sides[0].kit, None);
    }
}
