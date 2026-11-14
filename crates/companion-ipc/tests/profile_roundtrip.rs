//! Roundtrip oracle for the payloads of the profile commands: the preview
//! fixtures that stand in for the backend answers (recorded into
//! `companion-core/tests/golden/profile_payloads.json` by
//! `tools/oracle/cases/profile_payloads.mjs`) deserialize into the typed
//! shapes and serialize back to the same JSON — key sets, nulls and spellings
//! included.

// The scenario helpers of the shared module are not used by this oracle.
#[allow(dead_code)]
mod common;

use common::{assert_json_close, repo_root};
use companion_core::profile::LpPoint;
use companion_core::profile_overview::ranks::SeasonRank;
use companion_ipc::{
    GetProfileForArgs, GetProfileStatsArgs, GetRankHistoryArgs, GetSeasonRanksArgs, ProfilePayload,
    ProfileStatsPayload, SearchHit, SearchSummonerArgs, SummonerPayload,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;

/// One recorded fixture of `profile_payloads.json`.
fn fixture(id: &str) -> Value {
    let path = repo_root().join("crates/companion-core/tests/golden/profile_payloads.json");
    let text = fs::read_to_string(path)
        .expect("profile payload golden exists (node tools/oracle/run.mjs)");
    let file: Value = serde_json::from_str(&text).expect("golden file parses");
    file["cases"]
        .as_array()
        .expect("cases array")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("fixture {id} is recorded"))["result"]
        .clone()
}

fn roundtrip<T>(payload: &Value) -> T
where
    T: Serialize + DeserializeOwned + std::fmt::Debug,
{
    let typed: T = serde_json::from_value(payload.clone()).unwrap_or_else(|error| {
        panic!("payload deserializes into the typed shape: {error}: {payload}")
    });
    let back = serde_json::to_value(&typed).expect("typed payload serializes");
    assert_json_close(&back, payload);
    typed
}

#[test]
fn the_own_profile_fixture_roundtrips() {
    let profile: ProfilePayload = roundtrip(&fixture("own-profile"));
    assert_eq!(profile.puuid.as_deref(), Some("preview-own-puuid"));
    assert_eq!(profile.game_name.as_deref(), Some("Zeptarus"));
    let ranked = profile.ranked.as_ref().expect("ranked queues");
    assert_eq!(ranked.solo.as_ref().and_then(|entry| entry.lp), Some(73.0));
    assert_eq!(profile.mastery.as_ref().map(Vec::len), Some(5));
    assert_eq!(profile.match_values().len(), 8, "the rows stay raw JSON");
}

#[test]
fn the_profile_stats_fixture_roundtrips() {
    let stats: ProfileStatsPayload = roundtrip(&fixture("profile-stats"));
    assert_eq!(stats.recently_played_with.len(), 3);
    assert_eq!(stats.recently_played_with[0].profile_icon_id, Some(29));
    assert_eq!(
        stats.teammate_window.and_then(|window| window.games),
        Some(8)
    );
    assert_eq!(
        stats.champion_performance.len(),
        4,
        "pool rows pass through untouched"
    );
}

#[test]
fn a_teammate_with_unknown_results_keeps_its_explicit_null() {
    // The producer (`recently_played_with` in match_history.rs) writes
    // `"wins": null` when the shared games are not all decided
    // (`resultGames < games`) and omits every other field it does not have.
    // The two must stay apart on the way back: `null` is "unknown", a missing
    // key is "never reported".
    let payload = json!({
        "championPerformance": [],
        "recentlyPlayedWith": [
            { "name": "Nebula", "tagLine": "EUW", "profileIconId": 29, "puuid": "preview-nebula",
              "games": 5, "wins": null, "resultGames": 3, "lastPlayedAt": 1_750_000_000_000_i64 },
            { "name": "Anna", "games": 4, "wins": 3, "resultGames": 4 },
            { "name": "NoWinsKey", "games": 2, "resultGames": 2 },
        ],
        "teammateWindow": { "limit": 100, "games": 9 },
        "queueRecords": [{ "queueId": 420, "games": 6, "wins": null, "resultGames": 4 }],
        "recentByQueue": {},
    });
    let stats: ProfileStatsPayload = roundtrip(&payload);
    let [nebula, anna, no_key] = &stats.recently_played_with[..] else {
        panic!("three teammates");
    };
    assert_eq!(nebula.wins, Some(None), "null is a known unknown");
    assert_eq!(anna.wins, Some(Some(3.0)));
    assert_eq!(no_key.wins, None, "a missing key stays missing");
    let back = serde_json::to_value(&stats).expect("stats serialize");
    let rows = back["recentlyPlayedWith"].as_array().expect("rows");
    assert_eq!(rows[0].get("wins"), Some(&Value::Null));
    assert!(rows[2].get("wins").is_none());
}

#[test]
fn the_rank_history_fixture_roundtrips() {
    let series: Vec<LpPoint> = roundtrip(&fixture("rank-history-solo"));
    assert_eq!(series.len(), 10);
    assert_eq!(series[0].captured_at, Some(1_750_000_000));
}

#[test]
fn a_snapshot_without_a_tier_roundtrips_without_inventing_one() {
    // get_rank_history omits missing values (placement games have no tier).
    let series: Vec<LpPoint> = roundtrip(&json!([{ "lp": 12, "capturedAt": 5 }]));
    assert_eq!(series[0].tier, "");
}

#[test]
fn the_season_rank_fixture_roundtrips() {
    let rows: Vec<SeasonRank> = roundtrip(&fixture("season-ranks"));
    assert_eq!(rows.len(), 5);
    assert!(rows[0].current && rows[0].names_a_season());
    assert_eq!(rows[2].division.as_deref(), Some("I"));
}

#[test]
fn the_saved_profile_seed_roundtrips() {
    // The storage values the old UI wrote: the snapshots are JSON strings
    // inside the storage map and must survive a typed pass (cachedAt, the
    // identity and the raw match rows included).
    let seed = fixture("saved-profile-seed");
    let seed: BTreeMap<String, String> =
        serde_json::from_value(seed).expect("seed is a string map");
    for (key, raw) in &seed {
        if key.starts_with("profile_cache_v1_") {
            let value: Value = serde_json::from_str(raw).expect("snapshot is JSON");
            let typed: ProfilePayload = roundtrip(&value);
            assert!(typed.cached_at.is_some(), "{key} keeps its snapshot time");
            assert!(typed.puuid.is_some());
        }
    }
}

#[test]
fn the_mock_lobby_profile_has_no_identity_and_still_parses() {
    // mock-bootstrap.js get_profile_for: ranked and mastery only.
    let payload = json!({
        "ranked": { "solo": { "tier": "GOLD", "division": "II", "lp": 41, "wins": 66, "losses": 54 } },
        "mastery": [{ "championId": 412, "level": 7, "points": 312_450 }],
    });
    let profile: ProfilePayload = roundtrip(&payload);
    assert_eq!(profile.puuid, None);
}

#[test]
fn unknown_profile_fields_survive_a_typed_pass() {
    let payload = json!({ "puuid": "p", "futureField": { "a": [1, 2] }, "matches": [{ "gameId": 1, "items": [3153] }] });
    let profile: ProfilePayload = roundtrip(&payload);
    assert_eq!(profile.extra["futureField"], json!({ "a": [1, 2] }));
}

#[test]
fn a_malformed_queue_entry_is_an_unknown_rank_not_a_failed_profile() {
    let profile: ProfilePayload = serde_json::from_value(json!({
        "puuid": "p",
        "ranked": { "solo": "kaputt", "flex": { "tier": "GOLD", "wins": "many" } },
    }))
    .expect("the JS guards typeof per field");
    let ranked = profile.ranked.expect("ranked object");
    assert_eq!(ranked.solo, None);
    let flex = ranked.flex.expect("a readable queue stays");
    assert_eq!(flex.tier.as_deref(), Some("GOLD"));
    assert_eq!(flex.wins, None, "a wrong-typed number reads as unknown");
}

#[test]
fn a_disconnected_client_answers_null() {
    // D-27: the commands answer null for "client disconnected".
    let answer: Option<ProfilePayload> = serde_json::from_value(Value::Null).unwrap();
    assert!(answer.is_none());
    let miss: Option<SearchHit> = serde_json::from_value(Value::Null).unwrap();
    assert!(miss.is_none());
}

#[test]
fn the_search_hit_roundtrips() {
    let hit: SearchHit = roundtrip(&json!({
        "puuid": "p", "gameName": "Nebula", "tagLine": "EUW", "displayName": "Nebula",
        "profileIconId": 29, "summonerLevel": 156,
    }));
    assert_eq!(hit.puuid, "p");
    // A hit without a puuid parses and is rejected by the caller (`!hit.puuid`).
    let empty: SearchHit = serde_json::from_value(json!({ "gameName": "x" })).unwrap();
    assert_eq!(empty.puuid, "");
}

#[test]
fn the_summoner_event_feeds_the_account_helpers() {
    let event: SummonerPayload = serde_json::from_value(json!({
        "puuid": "p", "gameName": "Zeptarus", "tagLine": "EUW", "level": 215, "profileIconId": 4568,
    }))
    .unwrap();
    let identity = event.identity();
    assert_eq!(identity.puuid.as_deref(), Some("p"));
    assert_eq!(identity.level, Some(215));
}

#[test]
fn the_arguments_use_the_wire_spellings() {
    assert_eq!(
        serde_json::to_value(GetProfileForArgs { puuid: "p".into() }).unwrap(),
        json!({ "puuid": "p" })
    );
    assert_eq!(
        serde_json::to_value(SearchSummonerArgs {
            query: "Name#EUW".into()
        })
        .unwrap(),
        json!({ "query": "Name#EUW" })
    );
    assert_eq!(
        serde_json::to_value(GetSeasonRanksArgs { puuid: None }).unwrap(),
        json!({ "puuid": null }),
        "the own account is requested with an explicit null"
    );
    assert_eq!(
        serde_json::to_value(GetProfileStatsArgs {
            puuid: Some("p".into()),
            limit: 100
        })
        .unwrap(),
        json!({ "puuid": "p", "limit": 100 })
    );
    assert_eq!(
        serde_json::to_value(GetRankHistoryArgs {
            puuid: "p".into(),
            queue: "solo".into(),
            limit: 200
        })
        .unwrap(),
        json!({ "puuid": "p", "queue": "solo", "limit": 200 })
    );
}
