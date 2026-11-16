//! Roundtrip oracle for the `fetch_champion_trends` payload. Each fixture
//! deserializes into the typed shape and serializes back to the same JSON —
//! unknown keys included and explicit `null` members included (the Arena
//! series has no rank, the mode series no rank deltas, the answer of a lane
//! without a ranking no population).
//!
//! The fixtures are output of the backend producer, not of the preview mock:
//! `checked_opgg_api_trends` over the live op.gg capture of Diana in ARAM (also
//! run through the Rift branch of `fetch_champion_trends`, which is how a
//! lane answer is built), `parse_opgg_trends` over a page scrape with the
//! rank deltas and the population added the way `opgg_champion_trends` does,
//! the same answer with the `stale` flag a cache hit after a failed fetch
//! carries, `normalize_trends` over the live Lolalytics capture of Diana in
//! Arena, and `unavailable_trends` for Mayhem and for a failed source. The
//! writer ran once as a test in `companion-backend` and was removed again.

#[allow(dead_code)]
mod common;

use common::{assert_json_close, repo_root};
use companion_ipc::payloads::trends::ChampionTrendsPayload;
use companion_ipc::Field;
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let path = repo_root()
        .join("crates/companion-ipc/tests/fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is JSON: {error}"))
}

fn roundtrip(payload: &Value) -> ChampionTrendsPayload {
    let typed: ChampionTrendsPayload = serde_json::from_value(payload.clone())
        .unwrap_or_else(|error| panic!("the payload deserializes: {error}"));
    let back = serde_json::to_value(&typed).expect("the typed payload serializes");
    assert_json_close(&back, payload);
    typed
}

const FIXTURES: [&str; 7] = [
    "trends_aram.json",
    "trends_rift.json",
    "trends_rift_page.json",
    "trends_rift_stale.json",
    "trends_arena.json",
    "trends_mayhem_unavailable.json",
    "trends_error.json",
];

#[test]
fn every_trends_fixture_roundtrips() {
    for name in FIXTURES {
        roundtrip(&fixture(name));
    }
}

#[test]
fn the_lane_answer_carries_what_the_view_reads() {
    let rift = roundtrip(&fixture("trends_rift.json"));
    assert_eq!(rift.status.as_deref(), Some("available"));
    assert_eq!(rift.champion_id.copied(), Some(131));
    assert_eq!(rift.mode.as_deref(), Some("RIFT"));
    assert_eq!(rift.position.as_deref(), Some("ADC"));
    assert_eq!(rift.population.copied(), Some(173.0));
    let metrics = rift.metrics.value().expect("metrics");
    let wins = metrics.win_rate.value().expect("win rates");
    assert!(wins.len() >= 2);
    assert!(wins.iter().all(|point| point.rank.copied().is_some()));
    let lengths = rift.game_length.value().expect("game length buckets");
    // The capture names two buckets: the API serves what it has.
    assert_eq!(lengths.len(), 2);
    assert_eq!(lengths[0].game_length.copied(), Some(0));
    // The API path writes no rank deltas.
    assert!(rift
        .summary
        .value()
        .is_some_and(|summary| summary.rank_delta.is_absent()));
}

#[test]
fn the_page_scrape_has_rank_deltas_and_no_status() {
    let page = roundtrip(&fixture("trends_rift_page.json"));
    assert!(page.status.is_absent());
    let delta = page
        .summary
        .value()
        .and_then(|summary| summary.rank_delta.value())
        .expect("rank deltas");
    assert_eq!(delta.win_rate.copied(), Some(-4.0));
    assert_eq!(page.population.copied(), Some(44.0));
    let stale = roundtrip(&fixture("trends_rift_stale.json"));
    assert_eq!(stale.stale.copied(), Some(true));
}

#[test]
fn explicit_nulls_survive_where_the_producer_writes_them() {
    let arena = roundtrip(&fixture("trends_arena.json"));
    assert_eq!(arena.series_kind.as_deref(), Some("daily"));
    assert!(matches!(arena.position, Field::Null));
    assert!(matches!(arena.population, Field::Null));
    let wins = arena
        .metrics
        .value()
        .and_then(|metrics| metrics.win_rate.value())
        .expect("daily win rates");
    assert!(wins.iter().all(|point| matches!(point.rank, Field::Null)));
    assert!(wins.iter().all(|point| point.date.value().is_some()));

    let unavailable = roundtrip(&fixture("trends_mayhem_unavailable.json"));
    assert_eq!(unavailable.status.as_deref(), Some("unavailable"));
    assert!(matches!(unavailable.patch, Field::Null));
    let error = roundtrip(&fixture("trends_error.json"));
    assert_eq!(error.status.as_deref(), Some("error"));
    assert_eq!(error.reason.as_deref(), Some("transport"));
}

#[test]
fn a_null_member_is_not_a_missing_member() {
    let with_null = json!({ "status": "available", "population": null, "gameLength": [{ "game_length": 0, "rate": 50, "average": null, "rank": null }] });
    let typed = roundtrip(&with_null);
    assert!(matches!(typed.population, Field::Null));
    let missing = roundtrip(&json!({ "status": "available" }));
    assert!(missing.population.is_absent());
}

#[test]
fn the_preview_mock_shape_loads() {
    // The mock leaves `metrics` out and names the three rate lists at the top.
    let mock = json!({
        "status": "unavailable", "reason": "preview-no-trend-series", "mode": "RIFT",
        "position": "ADC", "patch": null, "winRate": [], "pickRate": [], "banRate": [], "gameLength": []
    });
    let typed = roundtrip(&mock);
    assert!(typed.metrics.is_absent());
    assert_eq!(typed.status.as_deref(), Some("unavailable"));
}

#[test]
fn a_wrong_shape_is_refused() {
    for wrong in [
        json!({ "metrics": "nope" }),
        json!({ "gameLength": { "0": 1 } }),
        json!({ "championId": "266" }),
        json!({ "metrics": { "winRate": [{ "rank": "first" }] } }),
        json!({ "population": "many" }),
    ] {
        assert!(
            serde_json::from_value::<ChampionTrendsPayload>(wrong.clone()).is_err(),
            "{wrong}"
        );
    }
}
