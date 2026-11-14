//! Epic-objective availability facts for the jungler estimator.
//!
//! Port of the objective subset of Scoutr's `coach_core.derived_state`
//! (`derive_objective_states`, `_dragon_state`, `_herald_state`, `_grubs_state`,
//! `_repeatable_state`, `ObjectiveTimings`) as the engine feeds it into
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

pub const STATUS_ALIVE: &str = "alive";
pub const STATUS_DEAD: &str = "dead";
pub const STATUS_NOT_SPAWNED: &str = "not_spawned";
pub const STATUS_GONE: &str = "gone";

/// Spawn/respawn rules in seconds (`ObjectiveTimings` defaults).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectiveTimings {
    pub baron_first_spawn_s: f64,
    pub baron_respawn_s: f64,
    pub dragon_first_spawn_s: f64,
    pub dragon_respawn_s: f64,
    pub elder_respawn_s: f64,
    pub herald_spawn_s: f64,
    pub herald_despawn_s: f64,
    pub grubs_spawn_s: f64,
    pub grubs_despawn_s: f64,
    pub grubs_count: usize,
}

impl Default for ObjectiveTimings {
    fn default() -> Self {
        Self {
            baron_first_spawn_s: 1200.0,
            baron_respawn_s: 360.0,
            dragon_first_spawn_s: 300.0,
            dragon_respawn_s: 300.0,
            elder_respawn_s: 360.0,
            herald_spawn_s: 900.0,
            herald_despawn_s: 1185.0,
            grubs_spawn_s: 480.0,
            grubs_despawn_s: 885.0,
            grubs_count: 3,
        }
    }
}

/// The four objectives the estimator attracts the jungler towards.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ObjectiveFacts {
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

/// Latest kill time; on equal times the first event wins (strict `>`).
fn latest_kill(events: &[Value], game_time: f64, name: &str) -> Option<f64> {
    let mut latest: Option<f64> = None;
    for (_, when) in kills(events, game_time, name) {
        if latest.is_none_or(|current| when > current) {
            latest = Some(when);
        }
    }
    latest
}

fn repeatable(
    events: Option<&[Value]>,
    game_time: f64,
    name: &str,
    first_spawn_s: f64,
    respawn_s: f64,
) -> ObjectiveFact {
    if game_time < first_spawn_s {
        return fact(STATUS_NOT_SPAWNED, Some(first_spawn_s - game_time));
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

fn dragon(events: Option<&[Value]>, game_time: f64, timings: &ObjectiveTimings) -> ObjectiveFact {
    if game_time < timings.dragon_first_spawn_s {
        return fact(
            STATUS_NOT_SPAWNED,
            Some(timings.dragon_first_spawn_s - game_time),
        );
    }
    let Some(events) = events else {
        return ObjectiveFact::default();
    };
    let mut last_kill: Option<f64> = None;
    let mut last_was_elder = false;
    for (event, when) in kills(events, game_time, "DragonKill") {
        if last_kill.is_none_or(|current| when > current) {
            last_kill = Some(when);
            last_was_elder = event.get("DragonType").and_then(Value::as_str) == Some("Elder");
        }
    }
    match last_kill {
        Some(last_kill) => {
            let respawn_s = if last_was_elder {
                timings.elder_respawn_s
            } else {
                timings.dragon_respawn_s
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

fn herald(events: Option<&[Value]>, game_time: f64, timings: &ObjectiveTimings) -> ObjectiveFact {
    if game_time < timings.herald_spawn_s {
        return fact(STATUS_NOT_SPAWNED, Some(timings.herald_spawn_s - game_time));
    }
    if game_time >= timings.herald_despawn_s {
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

fn grubs(events: Option<&[Value]>, game_time: f64, timings: &ObjectiveTimings) -> ObjectiveFact {
    if game_time < timings.grubs_spawn_s {
        return fact(STATUS_NOT_SPAWNED, Some(timings.grubs_spawn_s - game_time));
    }
    if game_time >= timings.grubs_despawn_s {
        return fact(STATUS_GONE, None);
    }
    let Some(events) = events else {
        return ObjectiveFact::default();
    };
    if kills(events, game_time, "HordeKill").count() >= timings.grubs_count {
        fact(STATUS_GONE, None)
    } else {
        fact(STATUS_ALIVE, None)
    }
}

/// Derives the four objective facts from a Live Client `allgamedata` document
/// (`events.Events`) at `game_time`. Everything unknown stays
/// `ObjectiveFact::default()`; a non-finite or negative clock yields all
/// unknown.
pub fn derive(all_game_data: &Value, game_time: f64) -> ObjectiveFacts {
    derive_with(all_game_data, game_time, &ObjectiveTimings::default())
}

/// [`derive`] with explicit timings.
pub fn derive_with(
    all_game_data: &Value,
    game_time: f64,
    timings: &ObjectiveTimings,
) -> ObjectiveFacts {
    if !game_time.is_finite() || game_time < 0.0 {
        return ObjectiveFacts::default();
    }
    let events = all_game_data
        .get("events")
        .and_then(|events| events.get("Events"))
        .and_then(Value::as_array)
        .map(Vec::as_slice);
    ObjectiveFacts {
        dragon: dragon(events, game_time, timings),
        baron: repeatable(
            events,
            game_time,
            "BaronKill",
            timings.baron_first_spawn_s,
            timings.baron_respawn_s,
        ),
        herald: herald(events, game_time, timings),
        grubs: grubs(events, game_time, timings),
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
