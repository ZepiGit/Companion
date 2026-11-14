//! Roundtrip oracle for the payloads of the match history commands. Two kinds
//! of fixtures:
//!
//! - `tests/fixtures/history/*.json` are written the way the backend
//!   producers write them (`match_json`, `parse_profile_matches`,
//!   `parse_match_detail`, `participant_json`, `parse_match_timeline`,
//!   `parse_v5_timeline`, `sync` and `riot_backfill`): every unknown value is
//!   left out, never written as `null`. A typed payload read and written
//!   again must keep exactly those keys.
//! - the preview fixtures (recorded into `golden/profile_history.json` by
//!   `tools/oracle/cases/profile_history.mjs`) stand in for the same answers
//!   in the Live Suite. The mock writes an explicit `null` where the backend
//!   leaves a key out (`position: null` of an ARAM row), so these read
//!   without error and write back the same JSON minus the nulls.

#[allow(dead_code)]
mod common;

use common::{assert_json_close, repo_root};
use companion_ipc::{
    GameIdArgs, GetMatchHistoryArgs, HistoryRow, MatchDetail, RiotBackfillArgs, SyncAnswer,
    Timeline, V5Timeline,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;

fn fixture(name: &str) -> Value {
    let path = repo_root().join(format!(
        "crates/companion-ipc/tests/fixtures/history/{name}.json"
    ));
    serde_json::from_str(&fs::read_to_string(path).expect("the fixture exists"))
        .expect("the fixture parses")
}

/// One recorded preview fixture of `profile_history.json`.
fn preview(id: &str) -> Value {
    let path = repo_root().join("crates/companion-core/tests/golden/profile_history.json");
    let file: Value = serde_json::from_str(&fs::read_to_string(path).expect("the golden exists"))
        .expect("the golden parses");
    file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("fixture {id} is recorded"))["result"]
        .clone()
}

fn roundtrip<T: Serialize + DeserializeOwned + std::fmt::Debug>(payload: &Value) -> T {
    let typed: T = serde_json::from_value(payload.clone())
        .unwrap_or_else(|error| panic!("the payload reads: {error}: {payload}"));
    assert_json_close(&serde_json::to_value(&typed).expect("it writes"), payload);
    typed
}

fn without_nulls(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(_, item)| !item.is_null())
                .map(|(key, item)| (key.clone(), without_nulls(item)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_nulls).collect()),
        other => other.clone(),
    }
}

#[test]
fn the_stored_history_roundtrips_row_by_row() {
    let rows: Vec<HistoryRow> = roundtrip(&fixture("history_rows_db"));
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].game_id, Some(7_301_234_567));
    assert_eq!(rows[0].damage_dealt, Some(24_500.0));
    assert_eq!(rows[0].win, Some(true));
    assert_eq!(
        rows[2].placement,
        Some(3),
        "an Arena row keeps its placement"
    );
    assert_eq!(rows[3].damage_dealt, None, "a schema-v2 row has no damage");
    assert_eq!(rows[4].win, None, "a remake has no result");
    assert_eq!(
        rows[4].items,
        Some(vec![]),
        "an empty item list stays a list"
    );
}

#[test]
fn the_client_window_roundtrips() {
    let rows: Vec<HistoryRow> = roundtrip(&fixture("history_rows_live"));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].position.as_deref(), Some("ADC"));
    assert_eq!(rows[1].subteam_id, Some(2));
}

#[test]
fn a_match_detail_roundtrips_from_both_producers() {
    let lcu: MatchDetail = roundtrip(&fixture("match_detail"));
    let participants = lcu.participants.as_ref().expect("participants");
    assert_eq!(participants.len(), 7);
    assert_eq!(participants[3].puuid.as_deref(), Some("own-puuid"));
    assert_eq!(
        participants[2].name.as_deref(),
        Some("Blue Mid"),
        "a bare name stays bare"
    );
    let stored: MatchDetail = roundtrip(&fixture("match_details_db"));
    let stored_parts = stored.participants.as_ref().expect("participants");
    assert_eq!(stored_parts[0].profile_icon_id, Some(4568));
    assert_eq!(
        stored_parts[1].puuid, None,
        "a substitute key is never sent as a puuid"
    );
    assert_eq!(stored.duration_sec, Some(1100.0));
}

#[test]
fn the_timelines_roundtrip() {
    let timeline: Timeline = roundtrip(&fixture("timeline"));
    let skills = timeline.skills_of(1);
    assert_eq!(skills.len(), 5);
    assert_eq!(skills[4].slot, Some(4));
    assert!(
        timeline.skills_of(9).is_empty(),
        "an unknown player has no skills"
    );
    let v5: V5Timeline = roundtrip(&fixture("timeline_v5"));
    let own = v5.participant(4).expect("the own player");
    assert_eq!(own.gold.as_ref().map(Vec::len), Some(3));
    let kill = &own.events.as_ref().expect("events")[0];
    assert_eq!(kill.kind.as_deref(), Some("kill"));
    assert_eq!((kill.killer_id, kill.victim_id), (Some(4), Some(6)));
    assert_eq!(
        v5.participant(6).and_then(|p| p.events.clone()),
        Some(vec![])
    );
}

#[test]
fn the_answers_of_the_sync_commands_roundtrip() {
    let answers = fixture("sync_answers");
    for name in [
        "sync",
        "syncNothingNew",
        "backfill",
        "backfillNothing",
        "backfillStopped",
    ] {
        let answer: SyncAnswer = roundtrip(&answers[name]);
        assert!(answer.synced.is_some(), "{name}");
    }
    let stopped: SyncAnswer = roundtrip(&answers["backfillStopped"]);
    assert_eq!(stopped.error.as_deref(), Some("HTTP 429"));
    assert_eq!(stopped.stopped_at, Some(40));
}

#[test]
fn the_preview_fixtures_read_and_write_back_without_their_nulls() {
    let matches = preview("fixture-matches");
    assert!(
        matches
            .as_array()
            .expect("rows")
            .iter()
            .any(|row| row["position"].is_null()),
        "the mock writes an explicit null where the backend omits the key"
    );
    let rows: Vec<HistoryRow> = serde_json::from_value(matches.clone()).expect("the rows read");
    assert_eq!(rows.len(), 8);
    assert_json_close(
        &serde_json::to_value(&rows).expect("they write"),
        &without_nulls(&matches),
    );

    let detail: MatchDetail = serde_json::from_value(preview("fixture-detail")).expect("it reads");
    assert_json_close(
        &serde_json::to_value(&detail).expect("it writes"),
        &preview("fixture-detail"),
    );
    assert_eq!(detail.participants.as_ref().map(Vec::len), Some(10));

    // The mock tags its timeline with the game id it answers for; the backend
    // writes the participants only.
    let mut tagged = preview("fixture-timeline");
    assert_eq!(
        tagged.as_object_mut().expect("an object").remove("gameId"),
        Some(json!(9_000_001))
    );
    let timeline: Timeline = roundtrip(&tagged);
    assert_eq!(timeline.skills_of(2).len(), 12);
    let v5: V5Timeline = roundtrip(&preview("fixture-timeline-v5"));
    assert_eq!(
        v5.participant(4)
            .and_then(|p| p.gold.as_ref().map(Vec::len)),
        Some(8)
    );
}

#[test]
fn a_mistyped_row_still_reads_and_a_mistyped_timeline_point_reads_as_unknown() {
    let rows = HistoryRow::from_values(&[
        json!({ "gameId": 1, "kills": "many", "win": 1, "items": "x" }),
        json!(7),
        Value::Null,
    ]);
    assert_eq!(rows.len(), 3, "a bad entry is no reason to lose the list");
    let first = &rows[0];
    assert_eq!(
        (first.game_id, first.kills, first.win),
        (Some(1), None, None)
    );
    assert_eq!(first.items, None);
    let v5: V5Timeline = serde_json::from_value(json!({
        "participants": { "1": { "gold": [{ "t": "x", "g": 5 }, 3], "events": "none" } }
    }))
    .expect("it reads");
    let player = v5.participant(1).expect("the player");
    assert_eq!(player.gold.as_ref().map(Vec::len), Some(2));
    assert_eq!(player.events, None);
}

#[test]
fn the_arguments_match_the_calls_the_old_ui_makes() {
    // ui/main.js:1353 names `queueId` even for all queues, as an explicit
    // null; the recorded calls of the running JS are the oracle.
    let call = |id: &str, index: usize| preview(id)["calls"][index]["args"].clone();
    let all = serde_json::to_value(GetMatchHistoryArgs {
        limit: 100,
        offset: 0,
        queue_id: None,
    })
    .expect("args write");
    assert_eq!(all, call("fill-stored-wins-over-live", 0));
    let arena = serde_json::to_value(GetMatchHistoryArgs {
        limit: 100,
        offset: 0,
        queue_id: Some(1700),
    })
    .expect("args write");
    assert_eq!(arena, call("fill-queue-filter-sent-to-store", 0));
    assert_eq!(
        serde_json::to_value(RiotBackfillArgs {
            region: "EUW".into(),
            count: 100
        })
        .expect("args write"),
        call("backfill-done", 0)
    );
    assert_eq!(
        serde_json::to_value(GameIdArgs { game_id: 7 }).expect("args write"),
        json!({ "gameId": 7 })
    );
}

#[test]
fn no_argument_carries_the_riot_key() {
    // The key leaves the device towards the Riot API only, from the backend:
    // the UI knows whether one is set, never what it is.
    let args = serde_json::to_string(&RiotBackfillArgs {
        region: "EUW".into(),
        count: 100,
    })
    .expect("args write");
    assert!(!args.to_lowercase().contains("key"), "{args}");
    assert!(!args.contains("RGAPI"), "{args}");
}
