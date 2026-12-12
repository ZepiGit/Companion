//! The single timer source for the timeline and the minimap, ported from the
//! pure functions of `ui/minimap-timers.js` (`timerRowsData`, `targets`,
//! `clockText`).
//!
//! Dragon, baron and death rows come from the live events. Inhibitors
//! (`inhibitors`) and heal relics (`relics`) are separate layers; here they
//! only exist as calibration targets. The controller (observe, frame, manual
//! starts, the 1200 ms freshness gate) and the view keep clocks and DOM and
//! belong to the integration tickets.

use super::{lenient, lenient_list, map_matches};
use crate::minimap::Point;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) const SR_QUEUES: [f64; 6] = [400.0, 420.0, 430.0, 440.0, 490.0, 700.0];
pub(crate) const BRIDGE_QUEUES: [f64; 4] = [450.0, 720.0, 2400.0, 3270.0];
const DRAGON_TYPES: [&str; 6] = ["Fire", "Water", "Air", "Earth", "Hextech", "Chemtech"];
/// Respawn after a dragon kill, an Elder kill and a Baron kill.
const DRAGON_RESPAWN_S: f64 = 300.0;
const ELDER_RESPAWN_S: f64 = 360.0;
const BARON_RESPAWN_S: f64 = 360.0;
/// The default map skin spans 14850 x 14850 world units.
const WORLD_SIZE: f64 = 14850.0;

/// `clockText(seconds)`: `m:ss` after one ceil, clamped at 0.
pub fn clock_text(seconds: f64) -> String {
    let s = seconds.ceil().max(0.0);
    format!("{}:{:02}", (s / 60.0).floor(), (s % 60.0) as i64)
}

/// The `live` fields the pure functions read.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimerLive {
    #[serde(default, deserialize_with = "lenient")]
    pub game_time: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub map_id: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub map_number: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub game_mode: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub queue_id: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub map_terrain: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub timer_history_complete: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub team: Option<String>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub events: Option<Vec<Option<TimerEvent>>>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub players: Option<Vec<Option<TimerPlayer>>>,
}

impl TimerLive {
    /// Only the map fields of `live`, all that [`targets`] reads. The events
    /// and the players are left out: copying them is most of what reading a
    /// whole [`TimerLive`] costs, and the targets do not depend on them.
    pub fn map_fields(live: &Value) -> Self {
        let map = MapFields::deserialize(live).unwrap_or_default();
        Self {
            map_id: map.map_id,
            map_number: map.map_number,
            game_mode: map.game_mode,
            ..Self::default()
        }
    }
}

/// The fields of [`TimerLive`] that decide the map, read the same lenient way.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct MapFields {
    #[serde(default, deserialize_with = "lenient")]
    map_id: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    map_number: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    game_mode: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimerEvent {
    /// The event id: a number or a string, or absent. Only used to tell
    /// duplicates of one drake apart.
    #[serde(default)]
    pub id: Option<Value>,
    #[serde(default, deserialize_with = "lenient")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub time: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub dragon: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub killer_team: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimerPlayer {
    #[serde(default, deserialize_with = "lenient")]
    pub champion: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub team: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub respawn: Option<f64>,
}

/// A timeline row. The three shapes of the JS output are serialised as the JS
/// objects (`kind` stays on the variants that have it), except that an
/// objective row names its label by i18n key (`labelKey`) where the JS put a
/// German word (`lbl`).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum TimerRow {
    Objective(ObjectiveRow),
    Separator(SeparatorRow),
    Death(DeathRow),
}

/// A dragon or baron countdown. `cls` is "soon" at 30 s and below.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveRow {
    pub key: &'static str,
    pub anchor_key: &'static str,
    pub source: &'static str,
    pub cls: &'static str,
    pub ico: &'static str,
    /// The objective's name as an i18n key; the view translates it.
    pub label_key: &'static str,
    pub val: String,
    pub rem: f64,
    pub kind: &'static str,
    pub marker_kind: &'static str,
    pub expires_at_game_time: f64,
}

/// The line between the objective rows and the death rows.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SeparatorRow {
    pub key: &'static str,
    pub sep: bool,
}

/// A respawn countdown. `cls` is "ally" or "enemy" relative to the own team,
/// or "" when the live payload carries no team.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DeathRow {
    pub key: String,
    pub cls: &'static str,
    pub ico: &'static str,
    pub lbl: String,
    pub val: String,
    pub rem: f64,
    pub kind: &'static str,
}

fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|n| n.is_finite())
}

/// The latest event of one name: the first of equal times wins, a strictly
/// later time replaces.
fn latest<'a>(events: &[&'a TimerEvent], name: &str, now: f64) -> Option<&'a TimerEvent> {
    let mut best: Option<&TimerEvent> = None;
    for &event in events {
        let Some(time) = finite(event.time).filter(|t| *t >= 0.0 && *t <= now) else {
            continue;
        };
        if event.name.as_deref() != Some(name) {
            continue;
        }
        if best.is_none_or(|b| time > b.time.unwrap_or(f64::NEG_INFINITY)) {
            best = Some(event);
        }
    }
    best
}

/// How the dragon history identifies one drake: its id when it has one, else
/// time, type and killer. Ids of different JSON types never collide.
fn drake_identity(event: &TimerEvent) -> String {
    match &event.id {
        Some(id) => format!("id:{id}"),
        None => format!(
            "key:{:?}:{:?}:{:?}",
            event.time.map(f64::to_bits),
            event.dragon,
            event.killer_team
        ),
    }
}

/// The drake history of the payload: one `DragonKill` per drake identity.
struct Drakes<'a> {
    /// The drakes whose identity names one drake only.
    unambiguous: Vec<&'a TimerEvent>,
    /// No identity carries two different drakes.
    coherent: bool,
}

impl<'a> Drakes<'a> {
    fn of(events: &[&'a TimerEvent]) -> Self {
        // Per identity the drake seen last, and whether an earlier one under
        // the same identity differed from the one after it.
        let mut unique: BTreeMap<String, (&TimerEvent, bool)> = BTreeMap::new();
        for &event in events
            .iter()
            .filter(|e| e.name.as_deref() == Some("DragonKill"))
        {
            unique
                .entry(drake_identity(event))
                .and_modify(|(old, clash)| {
                    *clash |= old.time != event.time
                        || old.dragon != event.dragon
                        || old.killer_team != event.killer_team;
                    *old = event;
                })
                .or_insert((event, false));
        }
        let coherent = unique.values().all(|(_, clash)| !clash);
        Self {
            unambiguous: unique
                .into_values()
                .filter(|(_, clash)| !clash)
                .map(|(event, _)| event)
                .collect(),
            coherent,
        }
    }

    /// The history is complete: the backend vouches for it, it is coherent
    /// and every drake in it is proven.
    fn complete(&self, live: &TimerLive, now: f64) -> bool {
        self.coherent
            && live.timer_history_complete == Some(true)
            && self.unambiguous.iter().all(|e| proven_drake(e, now))
    }

    /// One team holds four proven elemental drakes (soul point): the next
    /// dragon is the Elder. A missing event can only lower the count, so this
    /// holds even when the history is incomplete.
    fn soul_point(&self, now: f64) -> bool {
        ["ORDER", "CHAOS"].iter().any(|team| {
            self.unambiguous
                .iter()
                .filter(|e| proven_drake(e, now) && e.killer_team.as_deref() == Some(*team))
                .count()
                >= 4
        })
    }
}

/// A drake the history can name: inside the game clock, killed by a known
/// team, of a known elemental type. The Elder never counts towards a soul.
fn proven_drake(event: &TimerEvent, now: f64) -> bool {
    finite(event.time).is_some_and(|t| t >= 0.0 && t <= now)
        && event
            .killer_team
            .as_deref()
            .is_some_and(|t| matches!(t, "ORDER" | "CHAOS"))
        && event
            .dragon
            .as_deref()
            .is_some_and(|d| DRAGON_TYPES.contains(&d))
}

/// Whether the dragon after the latest kill is the Elder: after an Elder, or
/// once a team holds its soul. The strict minimap answers only on a complete
/// history and is `None` otherwise: no row rather than a guessed duration.
/// The timeline counts the drakes it can see, which never claims a soul that
/// did not happen and spares it the 5:00 timer of a dragon that comes at 6:00.
fn next_is_elder(
    live: &TimerLive,
    events: &[&TimerEvent],
    latest: &TimerEvent,
    strict_minimap: bool,
    now: f64,
) -> Option<bool> {
    if latest.dragon.as_deref() == Some("Elder") {
        return Some(true);
    }
    let drakes = Drakes::of(events);
    if strict_minimap && !drakes.complete(live, now) {
        return None;
    }
    Some(drakes.soul_point(now))
}

/// `MinimapTimers.timerRowsData(live, strictMinimap)`. Strict mode (the
/// minimap) only answers on a verified map terrain, a known queue and a
/// provable drake history; the timeline passes `false`.
pub fn timer_rows_data(live: &TimerLive, strict_minimap: bool) -> Vec<TimerRow> {
    let Some(now) = finite(live.game_time).filter(|t| *t >= 0.0) else {
        return Vec::new();
    };
    let queue = live.queue_id;
    let sr = live.map_id == Some(11.0)
        && live.game_mode.as_deref() == Some("CLASSIC")
        && queue.is_some_and(|q| SR_QUEUES.contains(&q));
    let bridge = live.map_id == Some(12.0)
        && matches!(live.game_mode.as_deref(), Some("ARAM" | "KIWI"))
        && queue.is_some_and(|q| BRIDGE_QUEUES.contains(&q));
    if strict_minimap && (live.map_terrain.as_deref() != Some("Default") || (!sr && !bridge)) {
        return Vec::new();
    }

    let events: Vec<&TimerEvent> = live.events.iter().flatten().flatten().collect();
    let mut rows = Vec::new();
    let objective = |event: &TimerEvent,
                     duration: f64,
                     ico: &'static str,
                     label_key: &'static str,
                     key: &'static str,
                     anchor_key: &'static str,
                     marker_kind: &'static str| {
        let time = event.time.expect("latest events carry a finite time");
        let rem = time + duration - now;
        (rem > 0.0).then(|| {
            TimerRow::Objective(ObjectiveRow {
                key,
                anchor_key,
                source: "live",
                cls: if rem <= 30.0 { "soon" } else { "" },
                ico,
                label_key,
                val: clock_text(rem),
                rem,
                kind: "obj",
                marker_kind,
                expires_at_game_time: time + duration,
            })
        })
    };

    if let Some(dragon) = latest(&events, "DragonKill", now) {
        if let Some(elder) = next_is_elder(live, &events, dragon, strict_minimap, now) {
            let (duration, label_key) = if elder {
                (ELDER_RESPAWN_S, "minimap.elder")
            } else {
                (DRAGON_RESPAWN_S, "minimap.dragon")
            };
            rows.extend(objective(
                dragon,
                duration,
                "🐉",
                label_key,
                "obj:Dragon",
                "dragon-pit",
                "dragon",
            ));
        }
    }
    if let Some(baron) = latest(&events, "BaronKill", now) {
        rows.extend(objective(
            baron,
            BARON_RESPAWN_S,
            "👑",
            "minimap.baron",
            "obj:Baron",
            "baron-pit",
            "baron",
        ));
    }

    let mut dead: Vec<(&TimerPlayer, f64)> = live
        .players
        .iter()
        .flatten()
        .flatten()
        .filter_map(|p| finite(p.respawn).filter(|r| *r > 0.0).map(|r| (p, r)))
        .collect();
    // Stable, so equal respawn times keep the roster order.
    dead.sort_by(|a, b| b.1.total_cmp(&a.1));
    if !dead.is_empty() && !rows.is_empty() {
        rows.push(TimerRow::Separator(SeparatorRow {
            key: "sep",
            sep: true,
        }));
    }
    let own_team = live.team.as_deref().filter(|t| !t.is_empty());
    for (player, respawn) in dead {
        // The normalised live payload always carries strings here; an absent
        // one prints like the JS template literal does.
        let team = player.team.as_deref();
        let champion = player.champion.as_deref();
        rows.push(TimerRow::Death(DeathRow {
            key: format!(
                "dead:{}:{}",
                team.unwrap_or("undefined"),
                champion.unwrap_or("undefined")
            ),
            cls: match own_team {
                Some(own) if team == Some(own) => "ally",
                Some(_) => "enemy",
                None => "",
            },
            ico: "💀",
            lbl: champion
                .filter(|c| !c.is_empty())
                .unwrap_or("?")
                .to_string(),
            val: clock_text(respawn),
            rem: respawn,
            kind: "death",
        }));
    }
    rows
}

/// A calibration target. `point` is `None` for targets that only exist to be
/// calibrated; `manual` marks jungle camps the user may start by hand.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub id: String,
    pub kind: &'static str,
    pub label_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manual: Option<bool>,
    /// Absent for pits and relics, `null` for the neutral river camps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<Option<&'static str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lane: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<u8>,
    pub point: Option<Point>,
}

/// One locator row: name, camp label, side, world x and z.
pub(crate) type Locator = (&'static str, &'static str, Option<&'static str>, f64, f64);

/// Riot's locators, published via CommunityDragon 16.20:
/// `/game/data/maps/shipping/map11/map11.bin.json`, MapLocatorArray
/// `{a250382e}`. The twelve camps come first; `jungle_route` reads their
/// positions from here too.
pub(crate) const SR_LOCATORS: [Locator; 14] = [
    (
        "OrderBlueBuff1",
        "blueBuff",
        Some("blue"),
        3821.488525,
        7901.054199,
    ),
    (
        "OrderWolves1",
        "wolves",
        Some("blue"),
        3780.627930,
        6443.983887,
    ),
    (
        "OrderVultures1",
        "raptors",
        Some("blue"),
        6706.678223,
        5521.043945,
    ),
    (
        "OrderRedBuff1",
        "redBuff",
        Some("blue"),
        7765.244141,
        4020.187012,
    ),
    (
        "OrderGolems1",
        "krugs",
        Some("blue"),
        8482.470703,
        2705.947998,
    ),
    (
        "OrderOwlBear",
        "gromp",
        Some("blue"),
        2110.627930,
        8450.984375,
    ),
    (
        "ChaosBlueBuff1",
        "blueBuff",
        Some("red"),
        11031.728516,
        6990.844238,
    ),
    (
        "ChaosWolves1",
        "wolves",
        Some("red"),
        11008.152344,
        8387.408203,
    ),
    (
        "ChaosVultures1",
        "raptors",
        Some("red"),
        7986.997070,
        9471.388672,
    ),
    (
        "ChaosRedBuff1",
        "redBuff",
        Some("red"),
        7101.869141,
        10900.546875,
    ),
    (
        "ChaosGolems1",
        "krugs",
        Some("red"),
        6317.092285,
        12146.458008,
    ),
    (
        "ChaosOwlBear",
        "gromp",
        Some("red"),
        12703.628906,
        6443.983887,
    ),
    ("DragonEelCamp", "riverCamp", None, 10500.0, 5170.0),
    ("BaronEelCamp", "riverCamp", None, 4400.0, 9600.0),
];

fn world_point(x: f64, z: f64) -> Point {
    Point {
        x: x / WORLD_SIZE,
        y: 1.0 - z / WORLD_SIZE,
    }
}

/// New inhibitor and relic targets need a numeric `mapNumber` equal to
/// `mapId`; `mapNumber` is the raw map approval.
fn map_number_matches(live: &TimerLive, map: f64) -> bool {
    map_matches(live.map_number, live.map_id, map)
}

fn target(id: &str, kind: &'static str, label_key: &str, point: Option<Point>) -> Target {
    Target {
        id: id.to_string(),
        kind,
        label_key: label_key.to_string(),
        manual: None,
        side: None,
        lane: None,
        index: None,
        point,
    }
}

/// `MinimapTimers.targets(live)`: what the calibration tool can place on this
/// map. Map12 targets exist only for point calibration; none can be started
/// manually, and heal relics come only from observed capture.
pub fn targets(live: &TimerLive) -> Vec<Target> {
    let mode = live.game_mode.as_deref();
    if live.map_id == Some(11.0) && matches!(mode, Some("CLASSIC" | "SWIFTPLAY")) {
        let mut out = vec![
            target(
                "dragon-pit",
                "dragon",
                "minimap.dragon",
                Some(world_point(9866.148438, 4414.014160)),
            ),
            target(
                "baron-pit",
                "baron",
                "minimap.baron",
                Some(world_point(5007.124023, 10471.446289)),
            ),
        ];
        if map_number_matches(live, 11.0) {
            for team in ["1", "2"] {
                for lane in ["L", "C", "R"] {
                    out.push(Target {
                        side: Some(Some(if team == "1" { "blue" } else { "red" })),
                        lane: Some(lane),
                        ..target(
                            &format!("inhib:T{team}:{lane}"),
                            "inhibitor",
                            "minimap.inhibitor",
                            None,
                        )
                    });
                }
            }
        }
        for (name, label, side, x, z) in SR_LOCATORS {
            out.push(Target {
                manual: Some(true),
                side: Some(side),
                ..target(
                    &format!("jungle:{name}"),
                    "jungle",
                    &format!("minimap.{label}"),
                    Some(world_point(x, z)),
                )
            });
        }
        return out;
    }
    if live.map_id == Some(12.0)
        && matches!(mode, Some("ARAM" | "KIWI"))
        && map_number_matches(live, 12.0)
    {
        let mut out = Vec::new();
        for team in ["1", "2"] {
            out.push(Target {
                side: Some(Some(if team == "1" { "blue" } else { "red" })),
                lane: Some("C"),
                ..target(
                    &format!("inhib:T{team}:C"),
                    "inhibitor",
                    "minimap.inhibitor",
                    None,
                )
            });
        }
        for index in 1..=4u8 {
            out.push(Target {
                index: Some(index),
                ..target(&format!("heal:{index}"), "heal", "minimap.heal", None)
            });
        }
        return out;
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn drake(id: i64, time: f64, team: &str) -> Value {
        json!({ "id": id, "name": "DragonKill", "time": time, "dragon": "Fire", "killerTeam": team })
    }

    /// A Rift game at 10:00 whose backend does not vouch for the drake history.
    fn rift(events: Vec<Value>) -> TimerLive {
        serde_json::from_value(json!({
            "gameTime": 600, "mapId": 11, "mapNumber": 11, "gameMode": "CLASSIC",
            "queueId": 420, "mapTerrain": "Default", "timerHistoryComplete": false,
            "events": events,
        }))
        .unwrap()
    }

    fn dragon(live: &TimerLive, strict: bool) -> Option<(&'static str, f64)> {
        timer_rows_data(live, strict)
            .into_iter()
            .find_map(|row| match row {
                TimerRow::Objective(row) if row.marker_kind == "dragon" => {
                    Some((row.label_key, row.rem))
                }
                _ => None,
            })
    }

    #[test]
    fn four_visible_drakes_of_one_team_put_the_elder_on_the_timeline() {
        // Missing events only lower the count: the soul is proven even though
        // the history is incomplete, and the Elder comes 6:00 after it.
        let live = rift(vec![
            drake(1, 50.0, "ORDER"),
            drake(2, 100.0, "CHAOS"),
            drake(3, 150.0, "ORDER"),
            drake(4, 250.0, "ORDER"),
            drake(5, 400.0, "ORDER"),
        ]);
        assert_eq!(dragon(&live, false), Some(("minimap.elder", 160.0)));
        // The strict minimap still answers only on a complete history.
        assert_eq!(dragon(&live, true), None);
    }

    #[test]
    fn drakes_shared_out_between_the_teams_keep_the_dragon_timer() {
        let live = rift(vec![
            drake(1, 50.0, "ORDER"),
            drake(2, 100.0, "CHAOS"),
            drake(3, 150.0, "ORDER"),
            drake(4, 250.0, "CHAOS"),
            drake(5, 400.0, "ORDER"),
        ]);
        assert_eq!(dragon(&live, false), Some(("minimap.dragon", 100.0)));
    }

    #[test]
    fn a_drake_reported_twice_counts_once_towards_the_soul() {
        // Two identities hold the same drake twice: three drakes, no soul.
        let live = rift(vec![
            drake(1, 50.0, "ORDER"),
            drake(2, 150.0, "ORDER"),
            drake(2, 150.0, "ORDER"),
            drake(3, 400.0, "ORDER"),
            drake(3, 400.0, "ORDER"),
        ]);
        assert_eq!(dragon(&live, false), Some(("minimap.dragon", 100.0)));
        // An identity that names two different drakes proves neither.
        let ambiguous = rift(vec![
            drake(1, 50.0, "ORDER"),
            drake(2, 100.0, "ORDER"),
            drake(3, 150.0, "ORDER"),
            drake(4, 300.0, "ORDER"),
            drake(4, 400.0, "ORDER"),
        ]);
        assert_eq!(dragon(&ambiguous, false), Some(("minimap.dragon", 100.0)));
    }

    #[test]
    fn a_drake_from_the_future_or_of_no_team_proves_nothing() {
        let live = rift(vec![
            drake(1, 50.0, "ORDER"),
            drake(2, 100.0, "ORDER"),
            json!({ "id": 3, "name": "DragonKill", "time": 150, "dragon": "Fire", "killerTeam": null }),
            drake(4, 400.0, "ORDER"),
            drake(5, 900.0, "ORDER"),
        ]);
        assert_eq!(dragon(&live, false), Some(("minimap.dragon", 100.0)));
    }

    #[test]
    fn the_objectives_carry_their_label_keys() {
        let mut live = rift(vec![drake(1, 400.0, "ORDER")]);
        let baron = json!({ "id": 9, "name": "BaronKill", "time": 500 });
        live.events
            .get_or_insert_with(Vec::new)
            .push(serde_json::from_value(baron).ok());
        let keys: Vec<&str> = timer_rows_data(&live, false)
            .into_iter()
            .filter_map(|row| match row {
                TimerRow::Objective(row) => Some(row.label_key),
                _ => None,
            })
            .collect();
        assert_eq!(keys, ["minimap.dragon", "minimap.baron"]);
        for key in keys.into_iter().chain(["minimap.elder"]) {
            assert!(crate::i18n::has_key(key), "{key} is in the catalogue");
        }
    }

    #[test]
    fn the_map_fields_alone_give_the_same_targets() {
        let live = json!({
            "mapId": 11, "mapNumber": 11, "gameMode": "CLASSIC",
            "events": [{ "name": "DragonKill", "time": 1 }], "players": [{ "champion": "Zed" }],
        });
        let full = TimerLive::deserialize(&live).unwrap();
        assert_eq!(targets(&TimerLive::map_fields(&live)), targets(&full));
        // A field of the wrong type is missing there as well.
        let odd = json!({ "mapId": "11", "mapNumber": 11, "gameMode": "CLASSIC" });
        assert!(targets(&TimerLive::map_fields(&odd)).is_empty());
        assert!(targets(&TimerLive::map_fields(&json!(null))).is_empty());
    }
}
