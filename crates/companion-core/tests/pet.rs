//! Golden test for the `pet` module: every case in `tests/golden/pet.json`
//! (recorded from `ui/pet.js`) must be reproduced by the Rust port.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::pet::{self, Bond, Hand, Rect};
use serde_json::{json, Value};

#[test]
fn pet_reproduces_the_js_golden() {
    let cases = load_golden("pet");
    assert!(cases.len() >= 11, "the pet golden file is incomplete");
    for case in &cases {
        assert_eq!(case.function, "Date.__petOracle", "case {}", case.id);
        assert_json_close(&dispatch(case), &case.result);
    }
}

fn dispatch(case: &common::GoldenCase) -> Value {
    let args = case.args.as_array().expect("args is a JSON array");
    match args[0].as_str().unwrap() {
        "buildOccupancy" => occupancy(&args[1], &args[2], &args[3]),
        "findPath" => path(&args[1], &args[2], &args[3], &args[4], &args[5]),
        "presenceOff" => json!(pet::off_duration(
            args[1].as_str().unwrap(),
            args[2].as_f64().unwrap(),
            args[3].as_f64().unwrap(),
            args[4].as_f64().unwrap(),
            args[5].as_f64().unwrap(),
        )),
        "biteDelay" => json!(pet::bite_delay(args[1].as_u64().unwrap() as u32)),
        other => panic!("{}: no port for {other}", case.id),
    }
}

fn rects(value: &Value) -> Vec<Rect> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|rect| Rect {
            x: rect["x"].as_f64().unwrap(),
            y: rect["y"].as_f64().unwrap(),
            w: rect["w"].as_f64().unwrap(),
            h: rect["h"].as_f64().unwrap(),
        })
        .collect()
}

fn occupancy(width: &Value, height: &Value, hard: &Value) -> Value {
    let grid = pet::Grid::build(
        width.as_f64().unwrap(),
        height.as_f64().unwrap(),
        &rects(hard),
    );
    json!({ "gw": grid.gw, "gh": grid.gh, "walk": grid.walk, "cost": grid.cost, "quiet": grid.quiet.len() })
}

fn path(width: &Value, height: &Value, hard: &Value, from: &Value, to: &Value) -> Value {
    let grid = pet::Grid::build(
        width.as_f64().unwrap(),
        height.as_f64().unwrap(),
        &rects(hard),
    );
    match pet::astar(
        &grid,
        from.as_u64().unwrap() as usize,
        to.as_u64().unwrap() as usize,
    ) {
        Some(cells) => json!(cells),
        None => Value::Null,
    }
}

fn saved(meals: u32) -> Bond {
    Bond::read(Some(&format!(
        r#"{{"schemaVersion":1,"mealsAccepted":{meals},"firstTouch":false,"milestones":{{}}}}"#
    )))
}

#[test]
fn a_match_cancels_the_open_feeding_and_keeps_the_meals() {
    let bond = saved(3);
    let feeding = pet::relate(&bond, Hand::Holding, 40.0, 0.0, 0.0, true, "offer");
    assert_eq!(feeding.activity, "feeding");
    let stopped = pet::relate(&bond, feeding.hand, 0.0, 0.0, 0.0, true, "match");
    assert_eq!(stopped.hand, Hand::Empty);
    assert_eq!(stopped.meals, 3);
    assert!(!stopped.wrote);
}

#[test]
fn a_meal_counts_only_after_the_store_keeps_it() {
    let bond = saved(0);
    let feeding = pet::relate(&bond, Hand::Holding, 40.0, 0.0, 0.0, true, "offer");
    let early = pet::relate(&bond, feeding.hand, 0.1, 0.0, 0.0, true, "tick");
    assert!(!early.wrote, "the bite waits for its delay");
    let bitten = pet::relate(&bond, feeding.hand, 1.0, 0.0, 0.0, true, "tick");
    assert!(bitten.wrote);
    assert_eq!(bitten.meals, 1);
    let returned = pet::relate(&saved(1), bitten.hand, 0.0, 0.0, 0.0, false, "tick");
    assert_eq!(returned.meals, 0);
    assert_eq!(returned.hand, Hand::Holding);
}

#[test]
fn the_first_touch_waits_for_six_meals_and_its_own_write() {
    let shy = pet::relate(&saved(5), Hand::Empty, 10.0, 0.0, 0.0, true, "touch");
    assert_eq!(shy.activity, "shy");
    assert!(!shy.wrote);
    let touched = pet::relate(&saved(6), Hand::Empty, 10.0, 0.0, 0.0, true, "touch");
    assert!(touched.wrote);
    assert!(touched.first_touch);
    let again = pet::relate(&saved(6), Hand::Empty, 10.0, 0.0, 9.0, true, "touch");
    assert_eq!(again.activity, "idle");
    assert!(!again.wrote);
}
