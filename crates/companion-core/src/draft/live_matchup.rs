//! The pure part of `ui/live-matchup.js` (`LiveMatchup.resolve` and
//! `LiveMatchup.key`): the automatic live matchup derived from the `live`
//! event. The DOM banner of that file stays in the UI layer.
//!
//! `live` is the payload of the `live` event:
//! `{ inGame, champion, team, position, players: [{ champion, team, position }] }`.
//! In ARAM, Arena and custom games the players carry no `position`, so the
//! whole enemy team is the choice.

use crate::js_value::{js_string, truthy};
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use serde_json::Value;

/// How the opponents were derived; replaces the JS `hasLane` flag and the
/// role-string branching of `resolve` with an explicit state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneKind {
    /// No position data (ARAM, Arena, custom): the whole enemy team is offered.
    NoLane,
    /// A solo lane: at most one lane opponent.
    SoloLane,
    /// ADC or support: the own partner and the enemy bot duo.
    BotDuo,
}

impl LaneKind {
    /// The JS `hasLane` flag.
    pub fn has_lane(self) -> bool {
        self != Self::NoLane
    }
}

/// One champion of a matchup: the champion id and its role (`""` when the
/// role is unknown or not shown).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Slot {
    pub id: i64,
    pub role: String,
}

/// The resolved live matchup. Serialises to the JS shape
/// `{ ownId, role, hasLane, allies, opponents }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveMatch {
    pub own_id: i64,
    /// The own position as the live event spells it (`"ADC"`, `"BOTTOM"`, …), or `""`.
    pub role: String,
    pub kind: LaneKind,
    pub allies: Vec<Slot>,
    pub opponents: Vec<Slot>,
}

impl Serialize for LiveMatch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("LiveMatch", 5)?;
        state.serialize_field("ownId", &self.own_id)?;
        state.serialize_field("role", &self.role)?;
        state.serialize_field("hasLane", &self.kind.has_lane())?;
        state.serialize_field("allies", &self.allies)?;
        state.serialize_field("opponents", &self.opponents)?;
        state.end()
    }
}

/// `value[key]` when it is truthy in JS terms (the `pl && pl.team` pattern).
fn truthy_field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|v| truthy(v))
}

/// The own partner role in the bot lane; `None` outside it. The comparison is
/// on the raw spelling, as in the JS (the live event reports `ADC`/`SUPPORT`).
fn partner_role(role: &str) -> Option<&'static str> {
    match role {
        "ADC" | "BOTTOM" => Some("SUPPORT"),
        "SUPPORT" | "UTILITY" => Some("ADC"),
        _ => None,
    }
}

/// Bot-lane roles: ADC and support share the bottom lane and are a pair.
fn is_bot_role(role: &str) -> bool {
    matches!(role, "ADC" | "SUPPORT" | "BOTTOM" | "UTILITY")
}

/// ui/live-matchup.js:29 — finds the lane opponent (or the enemy bot duo)
/// from the live event. `resolve_champ_id` maps a champion name to its id
/// (`LolData.champId` in the UI); players it cannot resolve are skipped.
/// Returns `None` when no game is running or the own champion is unknown.
pub fn resolve(live: &Value, resolve_champ_id: &dyn Fn(&str) -> Option<i64>) -> Option<LiveMatch> {
    if !live.get("inGame").is_some_and(truthy) {
        return None;
    }
    let champion = truthy_field(live, "champion")?;
    let own_id = resolve_champ_id(&js_string(champion))?;

    let players: &[Value] = live
        .get("players")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    let my_team = live.get("team");
    let role = truthy_field(live, "position")
        .map(js_string)
        .unwrap_or_default();

    // Players by team; a player without a team is neither ally nor enemy.
    let enemies: Vec<&Value> = players
        .iter()
        .filter(|p| truthy_field(p, "team").is_some_and(|team| Some(team) != my_team))
        .collect();
    let allies: Vec<&Value> = players
        .iter()
        .filter(|p| truthy_field(p, "team").is_some_and(|team| Some(team) == my_team))
        .collect();
    let id_of = |player: &Value| {
        let name = truthy_field(player, "champion")?;
        resolve_champ_id(&js_string(name))
    };
    let position_of = |player: &Value| {
        truthy_field(player, "position")
            .map(js_string)
            .unwrap_or_default()
    };
    let slots = |players: &[&Value], role: &str| -> Vec<Slot> {
        players
            .iter()
            .filter_map(|p| id_of(p))
            .map(|id| Slot {
                id,
                role: role.to_owned(),
            })
            .collect()
    };

    if role.is_empty() {
        // No lane info: the enemy team is the choice, and the partner is unknown.
        let opponents = slots(&enemies, "");
        if opponents.is_empty() {
            return None;
        }
        return Some(LiveMatch {
            own_id,
            role: String::new(),
            kind: LaneKind::NoLane,
            allies: vec![Slot {
                id: own_id,
                role: String::new(),
            }],
            opponents,
        });
    }

    // Bot duo: the opponents are both enemy bot players, the own partner is
    // the ally in the matching bot position.
    if let Some(partner) = partner_role(&role) {
        let partner_id = allies
            .iter()
            .find(|p| p.get("position").and_then(Value::as_str) == Some(partner))
            .and_then(|p| id_of(p));
        let enemy_duo: Vec<&Value> = enemies
            .iter()
            .copied()
            .filter(|p| is_bot_role(&position_of(p)))
            .collect();
        let mut ally_slots = vec![Slot {
            id: own_id,
            role: role.clone(),
        }];
        if let Some(id) = partner_id {
            ally_slots.push(Slot {
                id,
                role: partner.to_owned(),
            });
        }
        return Some(LiveMatch {
            own_id,
            kind: LaneKind::BotDuo,
            allies: ally_slots,
            opponents: slots(&enemy_duo, ""),
            role,
        });
    }

    // Solo lane: the enemy player in the same position (strict spelling).
    let opponent = enemies
        .iter()
        .find(|p| p.get("position").and_then(Value::as_str) == Some(role.as_str()))
        .and_then(|p| id_of(p));
    Some(LiveMatch {
        own_id,
        kind: LaneKind::SoloLane,
        allies: vec![Slot {
            id: own_id,
            role: role.clone(),
        }],
        opponents: opponent
            .map(|id| Slot {
                id,
                role: role.clone(),
            })
            .into_iter()
            .collect(),
        role,
    })
}

/// ui/live-matchup.js:88 — the stable key for "still the same detected
/// match". It changes when the own pick or the enemy lineup changes, and not
/// with the order of allies or opponents. `None` for no match.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn key(matchup: Option<&LiveMatch>) -> Option<String> {
    let matchup = matchup?;
    let join = |slots: &[Slot]| {
        let mut ids: Vec<i64> = slots.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
    };
    Some(format!(
        "{}|{}|{}|{}",
        matchup.own_id,
        join(&matchup.allies),
        join(&matchup.opponents),
        if matchup.kind.has_lane() {
            "lane"
        } else {
            "team"
        },
    ))
}
