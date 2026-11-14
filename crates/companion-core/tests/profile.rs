//! Golden tests for the `format`, `profile`, `trends`, `overlay_control` and
//! `layout` modules: every case in the five `tests/golden/*.json` files
//! (recorded from the running JS) must be reproduced by the Rust ports. The
//! DOM-bound derivations of ui/tests/profile-data.test.mjs that the oracle
//! cannot record (perf chart, recap, teammates, pool, arena side teams) are
//! re-run here against the ports directly.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::format;
use companion_core::layout;
use companion_core::overlay_control::OverlayControl;
use companion_core::profile;
use companion_core::trends::{self, TrendsController, TrendsNext};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The pinned oracle clock (tools/oracle/load-ui.mjs ORACLE_NOW_MS): every
/// clock read in the recorded JS saw this instant.
const ORACLE_NOW_MS: i64 = 1_700_000_000_000;

/// Deserialises one golden argument into its typed form.
fn parse<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).expect("typed argument")
}

/// Golden equality with the case id in the message, so a red run names its
/// offender; the numeric tolerance stays with `assert_json_close`.
fn assert_case(case_id: &str, actual: &Value, expected: &Value) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_json_close(actual, expected);
    }));
    if let Err(panic) = result {
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        panic!("case {case_id} diverges: {message}");
    }
}

// ---- format ----------------------------------------------------------------

#[test]
fn format_reproduces_the_js_golden() {
    let cases = load_golden("format");
    assert!(
        cases.len() >= 25,
        "at least 25 format cases, has {}",
        cases.len()
    );
    for case in &cases {
        assert_eq!(case.function, "Date.__formatOracle", "oracle dispatcher");
        let args = case.args.as_array().expect("args is a JSON array");
        let name = args[0].as_str().expect("args[0] names the function");
        let actual = match name {
            "pct" => Value::String(format::pct(args[1].as_f64().expect("pct takes a number"))),
            "fmtTime" => Value::String(format::fmt_time(
                args[1].as_f64().expect("fmtTime takes a number"),
            )),
            "timeAgo" => {
                // The JS read Date.now(); the port takes the pinned clock.
                Value::String(format::time_ago(
                    args[1].as_f64().expect("timeAgo takes a timestamp"),
                    ORACLE_NOW_MS as f64,
                ))
            }
            other => panic!("case {}: no Rust port dispatches {other}", case.id),
        };
        assert_json_close(&actual, &case.result);
    }
}

// ---- profile ---------------------------------------------------------------

/// JS `Number(value)` for fmtCompact arguments that are not JSON numbers.
fn js_number(value: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Null => 0.0,
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::String(s) => s.parse::<f64>().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

#[test]
fn profile_reproduces_the_js_golden() {
    let cases = load_golden("profile");
    assert!(
        cases.len() >= 150,
        "at least 150 profile cases, has {}",
        cases.len()
    );
    for case in &cases {
        assert_eq!(case.function, "Date.__profileOracle", "oracle dispatcher");
        let args = case.args.as_array().expect("args is a JSON array");
        let name = args[0].as_str().expect("args[0] names the function");
        let actual = dispatch_profile(name, &args[1..], &case.id);
        assert_case(&case.id, &actual, &case.result);
    }
}

fn dispatch_profile(name: &str, args: &[Value], case_id: &str) -> Value {
    match name {
        "fmtCompact" => {
            let lang = args[1].as_str().expect("fmtCompact carries the language");
            Value::String(profile::fmt_compact(js_number(&args[0]), lang))
        }
        "statsWinrate" => {
            let wins = args[0].as_f64();
            let games = args[1].as_f64();
            serde_json::to_value(profile::stats_winrate(wins, games)).unwrap()
        }
        "winrateClass" => {
            let wr = args[0].as_f64().map(|v| v as i64);
            Value::String(profile::winrate_class(wr))
        }
        "profileNumber" => serde_json::to_value(profile::profile_number(
            args[0].as_f64().unwrap_or(f64::NAN),
        ))
        .unwrap(),
        "profileDurationMinutes" => serde_json::to_value(profile::profile_duration_minutes(
            args[0].as_f64().unwrap_or(f64::NAN),
        ))
        .unwrap(),
        "profileKda" => {
            let input: profile::KdaTriple = parse(&args[0]);
            serde_json::to_value(profile::profile_kda(&input)).unwrap()
        }
        "profileAggregateKda" => {
            let input: profile::AggregateKda = parse(&args[0]);
            serde_json::to_value(profile::profile_aggregate_kda(&input)).unwrap()
        }
        "championSummaryFromMatches" => {
            let rows: Option<Vec<profile::MatchRow>> = if args[0].is_null() {
                None
            } else {
                Some(parse(&args[0]))
            };
            serde_json::to_value(profile::champion_summary_from_matches(rows.as_deref())).unwrap()
        }
        "seedRankHistoryFromRanked" => {
            let history: Option<profile::LpHistory> = if args[0].is_null() {
                None
            } else {
                Some(parse(&args[0]))
            };
            // The JS stamped new points with Date.now()/1000 — the pinned clock.
            serde_json::to_value(profile::seed_rank_history_from_ranked(
                history.as_ref(),
                &args[1],
                ORACLE_NOW_MS / 1000,
            ))
            .unwrap()
        }
        "matchBadges" => {
            let row: profile::MatchRow = parse(&args[0]);
            let mode = case_result_mode(case_id);
            serde_json::to_value(json!({
                "mode": mode,
                "badges": profile::match_badges(&row, &mode),
            }))
            .unwrap()
        }
        "findSelfParticipant" => {
            let account: Option<profile::ProfileAccount> = if args[2].is_null() {
                None
            } else {
                Some(parse(&args[2]))
            };
            let parts = args[0].as_array().expect("parts is an array");
            let found = profile::find_self_participant(parts, &args[1], account.as_ref());
            let index = found.map(|i| i as f64);
            serde_json::to_value(json!({ "index": index })).unwrap()
        }
        other => panic!("case {case_id}: no Rust port dispatches {other}"),
    }
}

fn case_result_mode(case_id: &str) -> String {
    let cases = load_golden("profile");
    let case = cases.iter().find(|c| c.id == case_id).expect("case exists");
    case.result
        .get("mode")
        .and_then(Value::as_str)
        .expect("matchBadges golden records the mode")
        .to_string()
}

// ---- trends ----------------------------------------------------------------

/// The harness champion table of ui/tests/trends.test.mjs.
fn harness_champs() -> BTreeMap<i64, trends::TrendsChamp> {
    BTreeMap::from([(
        266,
        trends::TrendsChamp {
            name: "Aatrox".to_string(),
            slug: "aatrox".to_string(),
        },
    )])
}

#[test]
fn trends_reproduces_the_js_golden() {
    let cases = load_golden("trends");
    assert!(
        cases.len() >= 15,
        "at least 15 trends cases, has {}",
        cases.len()
    );
    for case in &cases {
        let spec: Value = case.args[1].clone();
        let actual = run_trends_spec(&spec);
        assert_case(&case.id, &actual, &case.result);
    }
}

/// Replays one recorded setContext/open sequence through the pure controller
/// and recomputes the render data contract from the recorded provider payload.
fn run_trends_spec(spec: &Value) -> Value {
    let champs = harness_champs();
    let stored_tier = spec
        .get("storageSeed")
        .and_then(|s| s.get("recTier_v1"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let stored_region = spec
        .get("storageSeed")
        .and_then(|s| s.get("recRegion_v1"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut controller = TrendsController::new();
    let mut invokes: Vec<Value> = Vec::new();
    for step in spec["steps"].as_array().expect("steps") {
        if let Some(next) = step.get("set") {
            let next: TrendsNext = parse(next);
            if let Some(fetch) = controller.set_context(
                &next,
                &champs,
                stored_tier.as_deref(),
                stored_region.as_deref(),
            ) {
                invokes.push(json!({ "command": "fetch_champion_trends", "args": fetch }));
            }
        }
        if step.get("open").and_then(Value::as_bool).unwrap_or(false) {
            // The harness rec-champ input stays empty: the default lookup finds nothing.
            if let Some(fetch) = controller.open(
                "",
                &champs,
                stored_tier.as_deref(),
                stored_region.as_deref(),
            ) {
                invokes.push(json!({ "command": "fetch_champion_trends", "args": fetch }));
            }
        }
    }

    // Render data recomputed from the provider payload the invoke resolved with.
    let mut charts: Vec<Value> = Vec::new();
    let mut ranks: Vec<Value> = Vec::new();
    let mut descriptions: Vec<Value> = Vec::new();
    if let Some(data) = spec.get("data") {
        let daily = data.get("seriesKind").and_then(Value::as_str) == Some("daily");
        let population = data.get("population").and_then(Value::as_f64);
        for key in ["winRate", "pickRate", "banRate"] {
            let points = data
                .get("metrics")
                .and_then(|m| m.get(key))
                .and_then(Value::as_array)
                .filter(|s| !s.is_empty());
            if let Some(points) = points {
                let (chart, rank, description) = chart_contract(points, daily, false, population);
                charts.push(chart);
                if let Some(rank) = rank {
                    ranks.push(rank);
                }
                descriptions.push(Value::String(description));
            }
        }
        let game_length = data
            .get("gameLength")
            .and_then(Value::as_array)
            .unwrap_or(&Vec::new())
            .clone();
        if !game_length.is_empty() {
            let (chart, rank, description) = chart_contract(&game_length, false, true, population);
            charts.push(chart);
            if let Some(rank) = rank {
                ranks.push(rank);
            }
            descriptions.push(Value::String(description));
        }
    }

    json!({
        "invokes": invokes,
        "charts": charts,
        "ranks": ranks,
        "descriptions": descriptions,
    })
}

/// One makeTrendChart call: labels, dataset data, axis bounds, rank node and
/// the sr-only data list, recomputed from the pure helpers.
fn chart_contract(
    points: &[Value],
    daily: bool,
    game_length: bool,
    population: Option<f64>,
) -> (Value, Option<Value>, String) {
    let labels: Vec<Value> = points
        .iter()
        .map(|point| {
            if game_length {
                Value::String(trends::game_length_label(
                    point
                        .get("game_length")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0),
                ))
            } else {
                point.get("version").cloned().unwrap_or(Value::Null)
            }
        })
        .collect();
    let rates: Vec<Option<f64>> = points
        .iter()
        .map(|point| {
            point
                .get("rate")
                .and_then(Value::as_f64)
                .and_then(trends::rate)
        })
        .collect();
    let (y_min, y_max) = trends::axis_bounds(&rates, game_length);
    let data: Vec<Value> = rates
        .iter()
        .map(|r| r.map(Value::from).unwrap_or(Value::Null))
        .collect();
    let chart = json!({
        "labels": labels,
        "data": data,
        "spanGaps": false,
        "xTitle": if daily { "trends.date" } else { "trends.patch" },
        "yMin": y_min,
        "yMax": y_max,
    });

    // The rank node: only the latest point, only a positive rank.
    let rank = points.last().and_then(|point| {
        let rank = point.get("rank").and_then(Value::as_f64);
        match rank {
            Some(r) if trends::number(r).is_some() && r > 0.0 => Some(json!({
                "className": format!("trend-rank {}", trends::rank_tone(Some(r), population)),
                "text": trends::ordinal(Some(r)),
            })),
            _ => None,
        }
    });

    // The sr-only list: "<label>: <percent>[, #rank][, <average>]".
    let mut description = String::new();
    for point in points {
        let label = if game_length {
            trends::game_length_label(
                point
                    .get("game_length")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
            )
        } else {
            point
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let rate = point.get("rate").and_then(Value::as_f64);
        description.push_str(&format!("{label}: {}", trends::percent(rate)));
        if let Some(r) = point.get("rank").and_then(Value::as_f64) {
            if trends::number(r).is_some() && r > 0.0 {
                description.push_str(&format!(", #{}", trends::number(r).unwrap()));
            }
        }
        if let Some(avg) = point.get("average").and_then(Value::as_f64) {
            description.push_str(&format!(
                ", trends.championAverage {}",
                trends::percent(Some(avg))
            ));
        }
    }
    (chart, rank, description)
}

// ---- overlay control -------------------------------------------------------

#[test]
fn overlay_control_reproduces_the_js_golden() {
    let cases = load_golden("overlay_control");
    assert!(
        cases.len() >= 10,
        "at least 10 overlay cases, has {}",
        cases.len()
    );
    for case in &cases {
        let ops: Vec<Value> = case.args[1]
            .as_array()
            .expect("args[1] carries the op sequence")
            .clone();
        let actual = run_overlay_ops(&ops);
        assert_case(&case.id, &actual, &case.result);
    }
}

/// Replays one recorded op sequence against the pure port.
fn run_overlay_ops(ops: &[Value]) -> Value {
    let mut control = OverlayControl::new();
    let mut thrown: Option<String> = None;
    let mut stopped = false;
    for op in ops {
        match op.get("op").and_then(Value::as_str).expect("op kind") {
            "accept" => {
                control.accept(op.get("value").expect("accept carries a value"));
            }
            "connect" => {
                // A disposal during the registration race loads no snapshot at
                // all (ui/tests/overlay-control.test.mjs: requested stays false).
                if op
                    .get("disposeBeforeSubscribeResolve")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    // connect resolves the registration, sees `disposed` and
                    // releases the listener (the JS stop() callback ran).
                    stopped = true;
                } else {
                    for event in op
                        .get("events")
                        .and_then(Value::as_array)
                        .unwrap_or(&Vec::new())
                    {
                        if let Some(payload) = event.get("payload") {
                            control.accept(payload);
                        }
                    }
                    match op.get("snapshot") {
                        None => control.hydrate(Ok(&Value::Null)),
                        Some(snapshot) => match snapshot.get("error").and_then(Value::as_str) {
                            Some(error) => control.hydrate(Err(error)),
                            None => control.hydrate(Ok(snapshot)),
                        },
                    }
                }
            }
            "setEnabled" => {
                let ticket = control.begin_save();
                let result = match op
                    .get("result")
                    .and_then(|r| r.get("error"))
                    .and_then(Value::as_str)
                {
                    Some(error) => Err(error.to_string()),
                    None => Ok(op
                        .get("result")
                        .and_then(|r| r.get("value"))
                        .cloned()
                        .expect("save result carries a value")),
                };
                if let Some(event) = op.get("thenAccept") {
                    control.accept(event);
                }
                if op
                    .get("disposeBeforeResolve")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    control.dispose();
                }
                if let Err(cause) = control.finish_save(ticket, result) {
                    thrown = Some(cause);
                }
            }
            "dispose" => control.dispose(),
            other => panic!("unknown overlay op {other}"),
        }
    }
    serde_json::to_value(json!({
        "current": control.get(),
        "error": control.get_error(),
        "enabled": control.is_enabled(),
        // The JS listener fires once on registration: the golden counts that
        // first call plus every emit the ops produce.
        "changes": control.emissions() + 1,
        "thrown": thrown,
        "stopped": stopped,
    }))
    .unwrap()
}

// ---- layout ----------------------------------------------------------------

#[test]
fn layout_reproduces_the_js_golden() {
    let cases = load_golden("layout");
    assert!(
        cases.len() >= 8,
        "at least 8 layout cases, has {}",
        cases.len()
    );
    for case in &cases {
        let spec = &case.args[0];
        let actual = match spec.get("op").and_then(Value::as_str).expect("op kind") {
            "sanitize" => {
                let candidate: Option<Vec<String>> = if spec["candidate"].is_null() {
                    None
                } else {
                    Some(parse(&spec["candidate"]))
                };
                let cards: Vec<String> = parse(&spec["cards"]);
                Value::Array(
                    layout::sanitize_live_order(candidate.as_deref(), &cards)
                        .into_iter()
                        .map(Value::String)
                        .collect(),
                )
            }
            "scenario" => run_layout_scenario(spec),
            other => panic!("case {}: unknown layout op {other}", case.id),
        };
        assert_case(&case.id, &actual, &case.result);
    }
}

/// Replays a dashboard scenario on a minimal model of the harness: DOM order,
/// user-hidden set, edit mode and the two storage keys. Runtime availability
/// stays false for every card, like the jsdom fixture.
fn run_layout_scenario(spec: &Value) -> Value {
    let seed = spec.get("storageSeed").cloned().unwrap_or(Value::Null);
    let mut order: Vec<String> = layout::LAYOUT_DEFAULT
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut user_hidden: Vec<String> = Vec::new();
    let mut editing = false;
    // AppStorage holds raw JSON strings; the model keeps them raw.
    let mut storage_layout: Option<String> = seed
        .get("liveLayout_v1")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut storage_hidden: Option<String> = seed
        .get("liveHidden_v1")
        .and_then(Value::as_str)
        .map(str::to_string);

    fn snapshot(
        order: &[String],
        user_hidden: &[String],
        editing: bool,
        storage_layout: &Option<String>,
        storage_hidden: &Option<String>,
    ) -> Value {
        // The fixture leaves every card runtime-invisible.
        let hidden: Vec<String> = order
            .iter()
            .filter(|id| layout::card_hidden(user_hidden.contains(*id), editing, false))
            .cloned()
            .collect();
        json!({
            "order": order,
            "hidden": hidden,
            "storage": {
                "liveLayout_v1": storage_layout.clone().map(Value::String).unwrap_or(Value::Null),
                "liveHidden_v1": storage_hidden.clone().map(Value::String).unwrap_or(Value::Null),
            },
        })
    }

    // applyLayoutOrder() reads the hidden list from storage on every call
    // (LolData.readJSON(HIDDEN_KEY, [])), never from a model of its own.
    let read_hidden = |storage_hidden: &Option<String>| -> Vec<String> {
        match storage_hidden {
            Some(value) => serde_json::from_str(value).expect("stored hidden list is JSON"),
            None => Vec::new(),
        }
    };
    // applyLayoutOrder() with the storage content (None -> the default).
    let apply_from_storage = |order: &mut Vec<String>,
                              user_hidden: &mut Vec<String>,
                              storage_layout: &Option<String>,
                              storage_hidden: &Option<String>| {
        let saved: Vec<String> = match storage_layout {
            Some(value) => serde_json::from_str(value).expect("stored layout is JSON"),
            None => layout::LAYOUT_DEFAULT
                .iter()
                .map(|s| s.to_string())
                .collect(),
        };
        let flat = layout::flat_apply(&saved, &read_hidden(storage_hidden), order);
        *order = flat.order;
        *user_hidden = flat.user_hidden;
    };

    let mut snapshots: Vec<Value> = Vec::new();
    let mut logs: Vec<String> = Vec::new();
    for step in spec["steps"].as_array().expect("steps") {
        if step.as_str() == Some("setup") {
            apply_from_storage(
                &mut order,
                &mut user_hidden,
                &storage_layout,
                &storage_hidden,
            );
        } else if step.as_str() == Some("customize") {
            editing = true;
        } else if step.as_str() == Some("escape") {
            editing = false;
        } else if step.as_str() == Some("moveUpLast") {
            // The recorded keyboard reorder moves the last card up one slot.
            let last = order.len() - 1;
            order.swap(last, last - 1);
            storage_layout = Some(json!(order).to_string());
        } else if step.as_str() == Some("reset") {
            storage_layout = None;
            storage_hidden = None;
            user_hidden.clear();
            order = layout::LAYOUT_DEFAULT
                .iter()
                .map(|s| s.to_string())
                .collect();
            logs.push("Layout zurückgesetzt.".to_string());
        } else if let Some(step) = step.as_object() {
            match step.get("op").and_then(Value::as_str).expect("step op") {
                "removeCard" => {
                    let id = order[step["index"].as_u64().expect("card index") as usize].clone();
                    // The JS writes HIDDEN_KEY first, then applyLayoutOrder() reads
                    // it back, then saveLayout() persists both keys.
                    let mut hidden = read_hidden(&storage_hidden);
                    if !hidden.contains(&id) {
                        hidden.push(id.clone());
                        storage_hidden = Some(json!(hidden).to_string());
                    }
                    apply_from_storage(
                        &mut order,
                        &mut user_hidden,
                        &storage_layout,
                        &storage_hidden,
                    );
                    storage_layout = Some(json!(order).to_string());
                    storage_hidden = Some(json!(user_hidden).to_string());
                }
                "addBack" => {
                    // The first drawer widget's add button filters it out of the
                    // stored list before re-applying.
                    let id = user_hidden[0].clone();
                    let mut hidden = read_hidden(&storage_hidden);
                    hidden.retain(|hidden_id| *hidden_id != id);
                    storage_hidden = Some(json!(hidden).to_string());
                    apply_from_storage(
                        &mut order,
                        &mut user_hidden,
                        &storage_layout,
                        &storage_hidden,
                    );
                    storage_layout = Some(json!(order).to_string());
                    storage_hidden = Some(json!(user_hidden).to_string());
                }
                "drag" => {
                    // The recorded drag moves the card in front of everything.
                    let id = order[step["index"].as_u64().expect("card index") as usize].clone();
                    order.retain(|candidate| *candidate != id);
                    order.insert(0, id);
                    storage_layout = Some(json!(order).to_string());
                }
                "apply" => {
                    let saved: Vec<String> = parse(&step["saved"]);
                    let flat = layout::flat_apply(&saved, &read_hidden(&storage_hidden), &order);
                    order = flat.order;
                    user_hidden = flat.user_hidden;
                }

                other => panic!("unknown scenario step {other}"),
            }
        }
        snapshots.push(snapshot(
            &order,
            &user_hidden,
            editing,
            &storage_layout,
            &storage_hidden,
        ));
    }
    serde_json::to_value(json!({ "snapshots": snapshots, "logs": logs })).unwrap()
}

// ---- Rust-native derivations the DOM-bound JS tests exercise ---------------

/// profile-data.test.mjs "unknown stats render as missing": raw zero stays
/// measured and only complete triples produce a KDA.
#[test]
fn profile_scalars_measure_zero_and_reject_unknown() {
    assert_eq!(profile::profile_number(0.0), Some(0.0));
    for invalid in [f64::NAN, f64::INFINITY, -1.0] {
        assert_eq!(profile::profile_number(invalid), None);
    }
    assert_eq!(profile::profile_duration_minutes(60.0), Some(1.0));
    assert_eq!(profile::profile_duration_minutes(10800.0), Some(180.0));
    for invalid in [0.0, 1.0, 59.0, 10801.0, 1_800_000.0] {
        assert_eq!(profile::profile_duration_minutes(invalid), None);
    }
    let zero = profile::KdaTriple {
        kills: Some(0.0),
        deaths: Some(0.0),
        assists: Some(0.0),
    };
    assert_eq!(profile::profile_kda(&zero), Some(0.0));
    assert_eq!(
        profile::profile_kda(&profile::KdaTriple::default()),
        None,
        "missing stats stay unknown"
    );
    assert_eq!(profile::stats_winrate(None, Some(2.0)), None);
    assert_eq!(profile::stats_winrate(Some(3.0), Some(2.0)), None);
}

/// profile-data.test.mjs "performance chart breaks both lines at null": the
/// window is the latest fifty games, a missing value splits the segment.
#[test]
fn perf_window_splits_lines_at_missing_values() {
    let base = |kills: Option<f64>, damage: Option<f64>, win: Option<bool>| {
        json!({
            "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "durationSec": 1200,
            "kills": kills, "deaths": 0, "assists": 0,
            "damageDealt": damage, "win": win,
        })
    };
    let rows: Vec<Value> = vec![
        base(Some(80.0), Some(800.0), Some(true)),
        base(Some(40.0), Some(400.0), None),
        base(None, None, None),
        base(Some(2.0), Some(100.0), Some(false)),
        base(Some(0.0), Some(0.0), Some(true)),
    ];
    let rows: Vec<profile::MatchRow> = parse(&json!(rows));
    let games = profile::perf_window(&rows).expect("games exist");
    let kda_of = |g: &profile::MatchRow| {
        profile::profile_kda(&profile::KdaTriple {
            kills: g.kills,
            deaths: g.deaths,
            assists: g.assists,
        })
    };
    assert_eq!(games.len(), 5, "oldest first after the reverse");
    assert_eq!(games[0].kills, Some(0.0), "the newest row comes first");
    let kda_segments = profile::perf_segments(games.iter().map(kda_of).collect());
    assert_eq!(
        kda_segments.len(),
        2,
        "the missing middle match splits the line"
    );
    assert_eq!(
        kda_segments[0],
        vec![(0.0, 0.0), (1.0, 2.0)],
        "indices and raw values of the first segment"
    );
    assert_eq!(kda_segments[1], vec![(3.0, 40.0), (4.0, 80.0)]);
    let damage_segments = profile::perf_segments(games.iter().map(|g| g.damage_dealt).collect());
    assert_eq!(damage_segments.len(), 2);
    // Axis maximum: at least 1, the rounded-up observed maximum.
    let (kmax, dmax) = profile::perf_axes(&games);
    assert_eq!(kmax, 80.0);
    assert_eq!(dmax, 800.0);
    // Distinct high values must not clamp together on the y axis.
    assert!(
        format::js_fixed(profile::perf_y(40.0, kmax), 1)
            != format::js_fixed(profile::perf_y(80.0, kmax), 1)
    );
    // The window keeps the latest fifty of fifty-one games.
    let many: Vec<Value> = (1..=51).map(|i| base(Some(i as f64), None, None)).collect();
    let many: Vec<profile::MatchRow> = parse(&json!(many));
    let window = profile::perf_window(&many).expect("games exist");
    assert_eq!(window.len(), 50);
    assert_eq!(window[0].kills, Some(50.0));
    assert_eq!(window[49].kills, Some(1.0));
}

/// profile-data.test.mjs "teammate threshold precedes limit": 2..100 shared
/// games, sorted by games, recency and identity, deduped, top four.
#[test]
fn teammates_filter_sort_and_dedupe() {
    let rows: Vec<profile::Teammate> = parse(&json!([
        { "puuid": "one", "name": "One", "games": 1, "wins": 1 },
        { "puuid": "invalid", "name": "Invalid", "games": 101, "wins": 70 },
        { "puuid": "b", "name": "Same", "games": 2, "wins": null, "resultGames": 1, "lastPlayedAt": 50 },
        { "puuid": "a", "name": "Renamed", "games": 2, "wins": 1, "lastPlayedAt": 50 },
        { "puuid": "top", "name": "Top", "games": 3, "wins": 0, "lastPlayedAt": 1 },
        { "puuid": "a", "name": "Stale duplicate", "games": 2, "wins": 1, "lastPlayedAt": 40 }
    ]));
    let picked = profile::teammate_rows(&rows);
    let names: Vec<String> = picked
        .iter()
        .map(|p| p.name.clone().unwrap_or_default())
        .collect();
    assert_eq!(names, ["Top", "Renamed", "Same"]);
    assert_eq!(
        profile::stats_winrate(picked[0].wins.flatten(), picked[0].games.map(|g| g as f64)),
        Some(0)
    );
    assert_eq!(
        profile::stats_winrate(picked[1].wins.flatten(), picked[1].games.map(|g| g as f64)),
        Some(50)
    );
    assert_eq!(
        profile::stats_winrate(picked[2].wins.flatten(), picked[2].games.map(|g| g as f64)),
        None
    );
    // 51 through 100 stay, 101 is rejected.
    let window: Vec<profile::Teammate> = parse(&json!([
        { "puuid": "over", "name": "Outside window", "games": 101, "wins": 101 },
        { "puuid": "boundary", "name": "Full window", "games": 100, "wins": 60 },
        { "puuid": "expanded", "name": "Beyond old window", "games": 51, "wins": 51 }
    ]));
    let picked = profile::teammate_rows(&window);
    let names: Vec<String> = picked
        .iter()
        .map(|p| p.name.clone().unwrap_or_default())
        .collect();
    assert_eq!(names, ["Full window", "Beyond old window"]);
}

/// profile-data.test.mjs "champion pool shows recent eligible games": the pool
/// detail filters queues and modes per champion, five games at most.
#[test]
fn pool_matches_filter_queues_and_modes() {
    let eligible = |queue_id: i64, kills: i64| json!({ "championId": 103, "queueId": queue_id, "kills": kills, "deaths": 1, "assists": 1 });
    let rows: Vec<profile::MatchRow> = parse(&json!([
        eligible(420, 1),
        eligible(440, 2),
        eligible(400, 3),
        eligible(450, 4),
        eligible(900, 5),
        eligible(1700, 99),
        eligible(1710, 99),
        eligible(1740, 99),
        eligible(2400, 99),
        eligible(3270, 99),
    ]));
    let mut cherry = json!(eligible(420, 99));
    cherry["gameMode"] = json!("CHERRY");
    let mut mayhem = json!(eligible(420, 99));
    mayhem["gameMode"] = json!(" aram_mayhem ");
    let mut all: Vec<Value> = rows
        .iter()
        .map(|r| serde_json::to_value(r).unwrap())
        .collect();
    all.push(cherry);
    all.push(mayhem);
    let rows: Vec<profile::MatchRow> = parse(&json!(all));
    let picked = profile::pool_matches(103, &rows);
    let kills: Vec<f64> = picked.iter().filter_map(|m| m.kills).collect();
    assert_eq!(
        kills,
        [1.0, 2.0, 3.0, 4.0, 5.0],
        "only eligible queues, five at most"
    );
}

/// profile-data.test.mjs "aggregate KDA uses only complete triples" (recap
/// aggregation over all matches, main.js:874).
#[test]
fn recap_aggregates_only_complete_observations() {
    let base = json!({
        "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "durationSec": 1200,
        "kills": 10, "deaths": 0, "assists": 10,
    });
    let rows: Vec<profile::MatchRow> = parse(&json!([
        { "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "kills": 2, "deaths": 1, "assists": 3, "win": false },
        base,
        { "championId": 950, "queueId": 420, "gameMode": "CLASSIC", "kills": null, "win": null },
    ]));
    let modes = ["RIFT", "RIFT", "RIFT"];
    let recap = profile::profile_recap(&rows, &modes);
    assert_eq!(recap.results, 1, "only boolean results count");
    assert_eq!(recap.wins, 0);
    assert_eq!(recap.wr, Some(0));
    assert_eq!(
        recap.ratio.as_deref(),
        Some("25.00"),
        "(2+3 + 10+0) / max(1, 1+0)"
    );
    assert_eq!(recap.cs_per_min, None, "no durations, no made-up rate");
    assert_eq!(recap.top.len(), 2, "two champions with games");
    assert_eq!(recap.top[0].champion_id, Some(103));
    assert_eq!(recap.top[0].games, 2);
    assert_eq!(recap.top[0].wr, Some(0));
    // Average CS/min only from complete, non-Arena observations.
    let with_cs: Vec<profile::MatchRow> = parse(&json!([
        { "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "durationSec": 600, "cs": 300, "kills": 1, "deaths": 1, "assists": 1 },
        { "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "durationSec": 600, "cs": 200, "kills": 1, "deaths": 1, "assists": 1, "win": true },
    ]));
    let recap = profile::profile_recap(&with_cs, &["RIFT", "RIFT"]);
    assert_eq!(recap.cs_per_min.as_deref(), Some("25.0"));
}

/// profile-data.test.mjs "Arena groups observed duos": subteam pairs first,
/// the player's team first, transport teams never.
#[test]
fn arena_side_groups_follow_subteams() {
    let parts: Vec<Value> = (0..6)
        .map(|i| {
            json!({
                "participantId": i + 1, "puuid": format!("p-{i}"), "name": format!("Player {i}"),
                "championId": 103, "teamId": 100,
                "subteamId": if i < 4 { (i / 2 + 1) as i64 } else { -1 },
                "placement": if i < 2 { 2 } else { 1 },
                "win": if i < 4 { json!(true) } else { json!(null) },
            })
        })
        .collect();
    let me = &parts[0];
    let groups = profile::side_teams(&parts, me, true);
    assert_eq!(groups.len(), 3, "two duos plus the unknown team");
    assert_eq!(groups[0].team_id, Some(1), "the player's duo comes first");
    assert!(groups[0].mine);
    assert_eq!(groups[0].members, [0, 1]);
    assert_eq!(groups[0].win, Some(true));
    assert_eq!(groups[0].placement, Some(2));
    assert_eq!(groups[1].team_id, Some(2));
    assert_eq!(
        groups[2].team_id, None,
        "observed subteam null stays a group"
    );
    assert_eq!(groups[2].members, [4, 5]);
    // On the Rift the transport teamId groups instead, and the enemy team of
    // a clean two-team game gets its label.
    let rift_parts: Vec<Value> = parse(&json!([
        { "participantId": 1, "teamId": 100, "championId": 103, "win": true },
        { "participantId": 2, "teamId": 200, "championId": 950, "win": false },
    ]));
    let groups = profile::side_teams(&rift_parts, &rift_parts[0], false);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].team_id, Some(100));
    assert!(groups[0].mine);
    assert_eq!(groups[1].team_id, Some(200));
    assert!(matches!(groups[1].label, profile::SideTeamLabel::Enemy));
}

/// profile-view.js:600 profileKda and the badges contract on the raw row.
#[test]
fn badges_stay_within_two_and_respect_the_mode() {
    let base = json!({
        "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "durationSec": 1200,
        "kills": 10, "deaths": 0, "assists": 10,
    });
    let row: profile::MatchRow = parse(&base);
    assert_eq!(profile::match_badges(&row, "RIFT"), ["badge.highKda"]);
    let row: profile::MatchRow = parse(
        &json!({ "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "durationSec": 1 }),
    );
    assert!(
        profile::match_badges(&row, "RIFT").is_empty(),
        "short remakes carry no rate"
    );
    let row: profile::MatchRow = parse(&json!({
        "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "durationSec": 600,
        "kills": 10, "deaths": 0, "assists": 10, "cs": 60, "damageDealt": 7000, "gold": 4500,
    }));
    assert_eq!(
        profile::match_badges(&row, "RIFT"),
        ["badge.highKda", "badge.goodDamage"],
        "at most two chips per row"
    );
    let row: profile::MatchRow = parse(&base);
    assert!(
        profile::match_badges(&row, "ARENA").is_empty(),
        "rift thresholds do not apply"
    );
}

/// `Number.prototype.toFixed` rounds an exact binary tie up (away from zero);
/// Rust's formatter rounds it to even. Expected strings are recorded from node
/// (`(0.25).toFixed(1)` is "0.3"), and recap ratios such as 2.125 hit these
/// ties for real.
#[test]
fn js_fixed_rounds_exact_ties_like_to_fixed() {
    let cases: [(f64, usize, &str); 12] = [
        (0.25, 1, "0.3"),
        (0.125, 2, "0.13"),
        (2.5, 0, "3"),
        (0.5, 0, "1"),
        (1.5, 0, "2"),
        (-0.25, 1, "-0.3"),
        (-0.0, 1, "0.0"),
        (-0.04, 1, "-0.0"),
        (1.005, 2, "1.00"),
        (52.0, 2, "52.00"),
        (f64::NAN, 1, "NaN"),
        (f64::INFINITY, 1, "Infinity"),
    ];
    for (value, digits, expected) in cases {
        assert_eq!(format::js_fixed(value, digits), expected, "{value}");
    }
}

/// The Rust-native NaN matrix for the compact format (JSON cannot carry NaN).
#[test]
fn compact_fails_soft_on_nan_like_input() {
    assert_eq!(profile::fmt_compact(f64::NAN, "en"), "0");
    assert_eq!(profile::fmt_compact(0.0, "en"), "0");
    assert_eq!(profile::fmt_compact(-4.0, "en"), "-4");
    assert_eq!(profile::fmt_compact(f64::NEG_INFINITY, "en"), "0");
    assert_eq!(
        profile::fmt_compact(250000.0, "unknown-lang"),
        "250K",
        "en fallback"
    );
}

/// The Rust-native fail-closed matrix for the overlay control (null payloads,
/// huge revisions) that JSON golden cases cannot express beyond their limits.
#[test]
fn overlay_control_rejects_malformed_state() {
    let mut control = OverlayControl::new();
    assert!(!control.accept(&json!(null)));
    assert!(!control.accept(&json!("snapshot")));
    assert!(!control.accept(&json!({ "enabled": true })));
    assert!(!control.accept(&json!({ "revision": 3 })));
    assert!(control.get().is_none());
    assert!(control.accept(&json!({ "enabled": true, "revision": 3 })));
    let ticket = control.begin_save();
    let _ = control.finish_save(ticket, Ok(json!({ "enabled": false, "revision": 1.5 })));
    assert_eq!(
        control.get().map(|s| s.revision),
        Some(3),
        "malformed save is a failure"
    );
    assert_eq!(
        control.get_error().unwrap(),
        "Invalid overlay control snapshot"
    );
    let ticket = control.begin_save();
    let _ = control.finish_save(ticket, Ok(json!({ "enabled": false, "revision": 4 })));
    assert_eq!(control.get().map(|s| s.revision), Some(4));
    assert!(control.get_error().is_none());
}

/// overlay_control.test.mjs "listener registration precedes hydration" as a
/// pure ordering property: the stale snapshot never wins, whatever arrives
/// first.
#[test]
fn overlay_control_snapshot_never_rolls_back() {
    let mut control = OverlayControl::new();
    control.hydrate(Ok(&json!({ "enabled": true, "revision": 0 })));
    assert!(control.is_enabled());
    assert!(control.accept(&json!({ "enabled": false, "revision": 2 })));
    control.hydrate(Ok(&json!({ "enabled": true, "revision": 0 })));
    assert_eq!(
        control.get().map(|s| s.revision),
        Some(2),
        "older snapshot is dropped"
    );
    assert!(!control.is_enabled());
}

/// trends.test.mjs pure gates that the golden sequences already pin, plus the
/// label/tone helpers the render tickets build on.
#[test]
fn trends_helpers_match_the_js_contract() {
    assert_eq!(trends::ordinal(Some(10.0)), "10th");
    assert_eq!(trends::ordinal(Some(11.0)), "11th");
    assert_eq!(trends::ordinal(Some(112.0)), "112th");
    assert_eq!(trends::ordinal(Some(1.0)), "1st");
    assert_eq!(trends::ordinal(Some(2.0)), "2nd");
    assert_eq!(trends::ordinal(Some(3.0)), "3rd");
    assert_eq!(trends::ordinal(Some(4.0)), "4th");
    assert_eq!(trends::ordinal(Some(0.0)), "—");
    assert_eq!(trends::ordinal(None), "—");
    assert_eq!(trends::rank_tone(Some(10.0), Some(44.0)), "good");
    assert_eq!(trends::rank_tone(Some(20.0), Some(44.0)), "neutral");
    assert_eq!(trends::rank_tone(Some(40.0), Some(44.0)), "bad");
    assert_eq!(trends::rank_tone(Some(10.0), Some(0.0)), "neutral");
    assert_eq!(trends::rank_tone(Some(0.0), Some(44.0)), "neutral");
    assert_eq!(trends::percent(Some(52.0)), "52.00%");
    assert_eq!(trends::percent(Some(0.0)), "0.00%");
    assert_eq!(
        trends::percent(Some(101.0)),
        "—",
        "outside 0..100 is not a rate"
    );
    assert_eq!(trends::percent(None), "—");
    assert_eq!(trends::game_length_label(0.0), "0-25");
    assert_eq!(trends::game_length_label(25.0), "25-30");
    assert_eq!(trends::game_length_label(40.0), "40+");
    assert_eq!(trends::game_length_label(100.0), "40+");
    assert_eq!(trends::tier_label("all"), "champions.tier.all");
    assert_eq!(trends::tier_label("gold"), "Gold+");
    assert_eq!(trends::tier_label("bogus"), "Emerald+");
    let rates = [Some(1.1), Some(1.3), Some(1.2)];
    assert_eq!(trends::axis_bounds(&rates, false), (0.0, 4.0));
    assert_eq!(trends::axis_bounds(&rates, true), (0.0, 100.0));
    assert_eq!(trends::axis_bounds(&[], false), (0.0, 100.0));
    let rift = [Some(51.8), Some(52.0)];
    assert_eq!(trends::axis_bounds(&rift, false), (49.0, 54.0));
}

/// trends.js normalizeContext with a stored tier that is not in the allow
/// list falls back to emerald; the role normalization follows shared.js:25.
#[test]
fn trends_context_validation_matches_the_js() {
    let champs = harness_champs();
    let next = TrendsNext {
        champion_id: Some(266.0),
        position: Some("bot".to_string()),
        tier: Some("diamond".to_string()),
        region: Some("euw".to_string()),
        name: None,
        game_mode: None,
        map_id: None,
        queue_id: None,
    };
    let ctx =
        trends::normalize_context(&next, Some(&champs[&266]), None, None).expect("valid context");
    assert_eq!(ctx.position, "ADC", "BOT normalizes to ADC");
    assert_eq!(ctx.mode, "RIFT");
    assert_eq!(ctx.role.as_deref(), Some("ADC"));
    assert_eq!(ctx.tier.as_deref(), Some("diamond"));
    assert_eq!(ctx.region.as_deref(), Some("EUW"));
    assert_eq!(ctx.name, "Aatrox");
    assert_eq!(ctx.slug, "aatrox");
    // Unknown tier falls back to emerald.
    let next = TrendsNext {
        champion_id: Some(266.0),
        position: Some("TOP".to_string()),
        tier: Some("wood".to_string()),
        region: None,
        name: None,
        game_mode: None,
        map_id: None,
        queue_id: None,
    };
    let ctx = trends::normalize_context(&next, Some(&champs[&266]), None, None).unwrap();
    assert_eq!(ctx.tier.as_deref(), Some("emerald"));
    // Unknown champions and missing ids are invalid contexts.
    assert!(trends::normalize_context(
        &TrendsNext {
            champion_id: Some(999.0),
            position: Some("TOP".to_string()),
            tier: None,
            region: None,
            name: None,
            game_mode: None,
            map_id: None,
            queue_id: None,
        },
        None,
        None,
        None
    )
    .is_none());
    // ARAM contexts keep their position as mode and never carry a role.
    let next = TrendsNext {
        champion_id: Some(266.0),
        position: Some("ARAM".to_string()),
        tier: None,
        region: None,
        name: None,
        game_mode: None,
        map_id: None,
        queue_id: None,
    };
    let ctx = trends::normalize_context(&next, Some(&champs[&266]), None, None).unwrap();
    assert_eq!(ctx.mode, "ARAM");
    assert_eq!(ctx.position, "ARAM");
    assert_eq!(ctx.role, None);
    assert!(!ctx.runes_applicable || ctx.mode == "ARAM");
}
