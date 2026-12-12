//! Epic-objective availability facts for the jungler estimator.
//!
//! Port of the objective subset of Scoutr's `coach_core.derived_state`
//! (`derive_objective_states`, `_dragon_state`, `_herald_state`, `_grubs_state`,
//! `_repeatable_state`) as the engine feeds it into
//! `JunglerFacts`: from the Live Client `allgamedata` event list and the game
//! clock it yields, per objective, `{status, respawn_in}` where
//! `status` is `alive | dead | not_spawned | gone`.
//!
//! * `respawn_in` is `Some` exactly for `dead` and `not_spawned` (seconds until
//!   the objective is takeable) and `None` for `alive` / `gone`.
//! * A status is `None` ("unknown") only when the information needed to decide
//!   it is genuinely absent: a non-finite/negative clock, or no `events.Events`
//!   array for a state that depends on kills. Pre-spawn and despawned states
//!   depend on the clock alone and stay known without events.
//!
//! Patch-sensitive: the timings below must be re-verified on a major patch.

use crate::jungle_estimator::ObjectiveFact;
use serde::Serialize;
use serde_json::Value;

pub(crate) const STATUS_ALIVE: &str = "alive";
pub(crate) const STATUS_DEAD: &str = "dead";
pub(crate) const STATUS_NOT_SPAWNED: &str = "not_spawned";
pub(crate) const STATUS_GONE: &str = "gone";

// Spawn/respawn rules in seconds.
const BARON_FIRST_SPAWN_S: f64 = 1200.0;
const BARON_RESPAWN_S: f64 = 360.0;
const DRAGON_FIRST_SPAWN_S: f64 = 300.0;
const DRAGON_RESPAWN_S: f64 = 300.0;
const ELDER_RESPAWN_S: f64 = 360.0;
const HERALD_SPAWN_S: f64 = 900.0;
const HERALD_DESPAWN_S: f64 = 1185.0;
const GRUBS_SPAWN_S: f64 = 480.0;
const GRUBS_DESPAWN_S: f64 = 885.0;
const GRUBS_COUNT: usize = 3;

/// The four objectives the estimator attracts the jungler towards.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct ObjectiveFacts {
    pub dragon: ObjectiveFact,
    pub baron: ObjectiveFact,
    pub herald: ObjectiveFact,
    pub grubs: ObjectiveFact,
}

fn fact(status: &str, respawn_in: Option<f64>) -> ObjectiveFact {
    ObjectiveFact {
        status: Some(status.to_owned()),
        respawn_in,
    }
}

/// Events with the given `EventName` that already happened at `game_time`
/// (`EventTime <= game_time`). A missing `EventTime` counts as `0.0` like the
/// original; a non-numeric one is skipped.
fn kills<'a>(
    events: &'a [Value],
    game_time: f64,
    name: &'a str,
) -> impl Iterator<Item = (&'a Value, f64)> + 'a {
    events.iter().filter_map(move |event| {
        if event.get("EventName").and_then(Value::as_str) != Some(name) {
            return None;
        }
        let when = match event.get("EventTime") {
            None => 0.0,
            Some(value) => value.as_f64().filter(|when| !when.is_nan())?,
        };
        if when > game_time {
            return None;
        }
        Some((event, when))
    })
}

/// Latest kill event and time; on equal times the first event wins (strict `>`).
fn latest_kill_event<'a>(
    events: &'a [Value],
    game_time: f64,
    name: &'a str,
) -> Option<(&'a Value, f64)> {
    let mut latest: Option<(&Value, f64)> = None;
    for (event, when) in kills(events, game_time, name) {
        if latest.is_none_or(|(_, current)| when > current) {
            latest = Some((event, when));
        }
    }
    latest
}

/// Latest kill time; on equal times the first event wins (strict `>`).
fn latest_kill(events: &[Value], game_time: f64, name: &str) -> Option<f64> {
    latest_kill_event(events, game_time, name).map(|(_, when)| when)
}

fn pre_spawn(game_time: f64, first_spawn_s: f64) -> Option<ObjectiveFact> {
    (game_time < first_spawn_s).then(|| fact(STATUS_NOT_SPAWNED, Some(first_spawn_s - game_time)))
}

fn repeatable(
    events: Option<&[Value]>,
    game_time: f64,
    name: &str,
    first_spawn_s: f64,
    respawn_s: f64,
) -> ObjectiveFact {
    if let Some(not_spawned) = pre_spawn(game_time, first_spawn_s) {
        return not_spawned;
    }
    let Some(events) = events else {
        return ObjectiveFact::default();
    };
    match latest_kill(events, game_time, name) {
        Some(last_kill) if game_time < last_kill + respawn_s => {
            fact(STATUS_DEAD, Some(last_kill + respawn_s - game_time))
        }
        _ => fact(STATUS_ALIVE, None),
    }
}

/// The elemental drakes; the Elder never counts towards a soul.
const DRAGON_TYPES: [&str; 6] = ["Fire", "Water", "Air", "Earth", "Hextech", "Chemtech"];

/// The team of a killer name, only when exactly one player carries it.
fn killer_team<'a>(players: &'a [Value], name: &str) -> Option<&'a str> {
    if name.is_empty() {
        return None;
    }
    for field in ["riotId", "riotIdGameName", "summonerName"] {
        let mut found = players.iter().filter(|p| p[field].as_str() == Some(name));
        if let Some(player) = found.next() {
            if found.next().is_some() {
                return None;
            }
            return player["team"]
                .as_str()
                .filter(|team| matches!(*team, "ORDER" | "CHAOS"));
        }
    }
    None
}

/// One team holds four elemental drakes (soul point), so the next dragon is
/// the Elder. Like the overlay's timers, each drake counts once by its
/// `EventID`, and a drake whose type or killer team is unknown never counts:
/// a missing event can only lower the count, never claim a soul.
fn soul_point(players: &[Value], events: &[Value], game_time: f64) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    let mut per_team = [0usize; 2];
    for (event, when) in kills(events, game_time, "DragonKill") {
        if when < 0.0 {
            continue;
        }
        let Some(kind) = event.get("DragonType").and_then(Value::as_str) else {
            continue;
        };
        if !DRAGON_TYPES.contains(&kind) {
            continue;
        }
        let Some(team) = killer_team(players, event["KillerName"].as_str().unwrap_or("")) else {
            continue;
        };
        let identity = match event.get("EventID").and_then(Value::as_u64) {
            Some(id) => format!("id:{id}"),
            None => format!("key:{}:{kind}:{team}", when.to_bits()),
        };
        if !seen.insert(identity) {
            continue;
        }
        per_team[usize::from(team == "CHAOS")] += 1;
    }
    per_team.iter().any(|count| *count >= 4)
}

fn dragon(players: &[Value], events: Option<&[Value]>, game_time: f64) -> ObjectiveFact {
    if let Some(not_spawned) = pre_spawn(game_time, DRAGON_FIRST_SPAWN_S) {
        return not_spawned;
    }
    let Some(events) = events else {
        return ObjectiveFact::default();
    };
    let last_kill = latest_kill_event(events, game_time, "DragonKill").map(|(event, when)| {
        (
            when,
            event.get("DragonType").and_then(Value::as_str) == Some("Elder"),
        )
    });
    match last_kill {
        Some((last_kill, last_was_elder)) => {
            let respawn_s = if last_was_elder || soul_point(players, events, game_time) {
                ELDER_RESPAWN_S
            } else {
                DRAGON_RESPAWN_S
            };
            if game_time < last_kill + respawn_s {
                fact(STATUS_DEAD, Some(last_kill + respawn_s - game_time))
            } else {
                fact(STATUS_ALIVE, None)
            }
        }
        None => fact(STATUS_ALIVE, None),
    }
}

fn herald(events: Option<&[Value]>, game_time: f64) -> ObjectiveFact {
    if let Some(not_spawned) = pre_spawn(game_time, HERALD_SPAWN_S) {
        return not_spawned;
    }
    if game_time >= HERALD_DESPAWN_S {
        return fact(STATUS_GONE, None);
    }
    let Some(events) = events else {
        return ObjectiveFact::default();
    };
    if latest_kill(events, game_time, "HeraldKill").is_some() {
        fact(STATUS_GONE, None)
    } else {
        fact(STATUS_ALIVE, None)
    }
}

fn grubs(events: Option<&[Value]>, game_time: f64) -> ObjectiveFact {
    if let Some(not_spawned) = pre_spawn(game_time, GRUBS_SPAWN_S) {
        return not_spawned;
    }
    if game_time >= GRUBS_DESPAWN_S {
        return fact(STATUS_GONE, None);
    }
    let Some(events) = events else {
        return ObjectiveFact::default();
    };
    if kills(events, game_time, "HordeKill").count() >= GRUBS_COUNT {
        fact(STATUS_GONE, None)
    } else {
        fact(STATUS_ALIVE, None)
    }
}

/// Derives the four objective facts from a Live Client `allgamedata` document
/// (`events.Events`) at `game_time`. Everything unknown stays
/// `ObjectiveFact::default()`; a non-finite or negative clock yields all
/// unknown.
pub(crate) fn derive(all_game_data: &Value, game_time: f64) -> ObjectiveFacts {
    if !game_time.is_finite() || game_time < 0.0 {
        return ObjectiveFacts::default();
    }
    let events = all_game_data
        .get("events")
        .and_then(|events| events.get("Events"))
        .and_then(Value::as_array)
        .map(Vec::as_slice);
    ObjectiveFacts {
        dragon: dragon(
            all_game_data
                .get("allPlayers")
                .and_then(Value::as_array)
                .map_or(&[], Vec::as_slice),
            events,
            game_time,
        ),
        baron: repeatable(
            events,
            game_time,
            "BaronKill",
            BARON_FIRST_SPAWN_S,
            BARON_RESPAWN_S,
        ),
        herald: herald(events, game_time),
        grubs: grubs(events, game_time),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn data(events: Value) -> Value {
        json!({ "events": { "Events": events } })
    }

    fn standard_events() -> Value {
        json!([
            {"EventName": "DragonKill", "EventTime": 610.0, "DragonType": "Fire"},
            {"EventName": "HordeKill", "EventTime": 500.0},
            {"EventName": "HordeKill", "EventTime": 505.0},
            {"EventName": "HeraldKill", "EventTime": 950.0},
            {"EventName": "DragonKill", "EventTime": 2000.0, "DragonType": "Elder"},
            {"EventName": "BaronKill", "EventTime": 1500.0},
            {"EventName": "HordeKill", "EventTime": 700.0}
        ])
    }

    fn status(fact: &ObjectiveFact) -> (&str, Option<f64>) {
        (fact.status.as_deref().unwrap_or("unknown"), fact.respawn_in)
    }

    #[test]
    fn pre_spawn_counts_down_to_each_first_spawn() {
        let facts = derive(&data(json!([])), 299.0);
        assert_eq!(status(&facts.dragon), ("not_spawned", Some(1.0)));
        assert_eq!(status(&facts.baron), ("not_spawned", Some(901.0)));
        assert_eq!(status(&facts.herald), ("not_spawned", Some(601.0)));
        assert_eq!(status(&facts.grubs), ("not_spawned", Some(181.0)));
    }

    #[test]
    fn dead_objectives_report_remaining_respawn() {
        let events = data(standard_events());
        let at_620 = derive(&events, 620.0);
        assert_eq!(status(&at_620.dragon), ("dead", Some(290.0)));
        let at_1600 = derive(&events, 1600.0);
        assert_eq!(status(&at_1600.baron), ("dead", Some(260.0)));
        // Elder dragons respawn after 360 s, regular ones after 300 s.
        let at_2100 = derive(&events, 2100.0);
        assert_eq!(status(&at_2100.dragon), ("dead", Some(260.0)));
        let respawned = derive(&events, 1860.0);
        assert_eq!(status(&respawned.baron), ("alive", None));
    }

    #[test]
    fn the_dragon_after_a_soul_respawns_like_the_elder() {
        // Four elemental drakes of one team: the next dragon is the Elder and
        // comes 6:00 after the soul drake, as on the overlay's timers.
        let players = json!([
            {"riotId": "Blue#1", "team": "ORDER"},
            {"riotId": "Red#1", "team": "CHAOS"}
        ]);
        let drake = |id: u64, time: f64, killer: &str| {
            json!({"EventName": "DragonKill", "EventID": id, "EventTime": time,
                   "DragonType": "Fire", "KillerName": killer})
        };
        let soul = json!({
            "allPlayers": players,
            "events": {"Events": [
                drake(1, 400.0, "Blue#1"), drake(2, 800.0, "Blue#1"),
                drake(3, 1200.0, "Blue#1"), drake(4, 1600.0, "Blue#1")
            ]}
        });
        assert_eq!(status(&derive(&soul, 1700.0).dragon), ("dead", Some(260.0)));
        assert_eq!(status(&derive(&soul, 1960.0).dragon), ("alive", None));
        // Four drakes split between the teams: no soul, a plain 5:00 respawn.
        let split = json!({
            "allPlayers": players,
            "events": {"Events": [
                drake(1, 400.0, "Blue#1"), drake(2, 800.0, "Red#1"),
                drake(3, 1200.0, "Blue#1"), drake(4, 1600.0, "Blue#1")
            ]}
        });
        assert_eq!(
            status(&derive(&split, 1700.0).dragon),
            ("dead", Some(200.0))
        );
        // The same drake reported twice counts once; an unknown killer never counts.
        let doubled = json!({
            "allPlayers": players,
            "events": {"Events": [
                drake(1, 400.0, "Blue#1"), drake(1, 400.0, "Blue#1"),
                drake(2, 800.0, "Blue#1"), drake(3, 1200.0, "Somebody"),
                drake(4, 1600.0, "Blue#1")
            ]}
        });
        assert_eq!(
            status(&derive(&doubled, 1700.0).dragon),
            ("dead", Some(200.0))
        );
    }

    #[test]
    fn herald_and_grubs_leave_the_map_by_kill_or_clock() {
        let events = data(standard_events());
        assert_eq!(status(&derive(&events, 920.0).herald), ("alive", None));
        assert_eq!(status(&derive(&events, 960.0).herald), ("gone", None));
        assert_eq!(
            status(&derive(&data(json!([])), 1185.0).herald),
            ("gone", None)
        );
        // Two HordeKill events by 600 s leave the pit alive; the third (700 s) clears it.
        assert_eq!(status(&derive(&events, 600.0).grubs), ("alive", None));
        assert_eq!(status(&derive(&events, 700.0).grubs), ("gone", None));
        assert_eq!(
            status(&derive(&data(json!([])), 885.0).grubs),
            ("gone", None)
        );
    }

    #[test]
    fn future_events_are_ignored() {
        let events = data(standard_events());
        let early = derive(&events, 605.0);
        assert_eq!(status(&early.dragon), ("alive", None));
        assert_eq!(status(&early.herald), ("not_spawned", Some(295.0)));
    }

    #[test]
    fn unknown_only_when_the_needed_information_is_absent() {
        // No events array: kill-dependent states are unknown, clock-only states stay known.
        let missing = derive(&json!({}), 700.0);
        assert_eq!(status(&missing.dragon), ("unknown", None));
        assert_eq!(status(&missing.baron), ("not_spawned", Some(500.0)));
        assert_eq!(status(&missing.grubs), ("unknown", None));
        assert_eq!(status(&derive(&json!({}), 885.0).grubs), ("gone", None));
        // An unusable clock leaves everything unknown.
        for clock in [f64::NAN, f64::INFINITY, -1.0] {
            assert_eq!(derive(&data(json!([])), clock), ObjectiveFacts::default());
        }
    }

    #[test]
    fn serializes_status_snake_case_with_null_respawn() {
        let value = serde_json::to_value(derive(&data(standard_events()), 300.0)).unwrap();
        assert_eq!(
            value["dragon"],
            json!({"status": "alive", "respawn_in": null})
        );
        assert_eq!(value["baron"]["status"], "not_spawned");
        assert_eq!(value["baron"]["respawn_in"], 900.0);
    }
}
