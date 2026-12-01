//! Golden tests for the overlay models A: every case in
//! `tests/golden/overlay_{item_diff,wards,inhibitors,relics,timers}.json`
//! (recorded from the running JS by `node tools/oracle/run.mjs`) must be
//! reproduced by the Rust ports in `companion_core::overlay`.
//!
//! The golden args are the JSON the JS received (undefined fields vanish, NaN
//! reads as null). The dispatchers below parse them into the typed inputs with
//! `Default` as the "unusable payload" fallback, the way the lenient input
//! structs treat a wrong-shaped field.

mod common;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::overlay::{inhibitors, item_diff, relics, timers, wards};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

/// A payload that does not even parse reads as the empty (invalid) payload.
fn parse<T: DeserializeOwned + Default>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap_or_default()
}

/// Model rows arrive as a JSON array; anything else is "no rows", and a
/// non-object row is an unusable row (the JS skips or rejects it).
fn parse_rows<T: DeserializeOwned + Default>(value: &Value) -> Vec<T> {
    value
        .as_array()
        .map(|rows| rows.iter().map(parse).collect())
        .unwrap_or_default()
}

fn args(case: &GoldenCase) -> &Vec<Value> {
    case.args.as_array().expect("args is a JSON array")
}

/// The JS number reading of an arg: anything but a finite number is NaN.
fn number(value: Option<&Value>) -> f64 {
    value.and_then(Value::as_f64).unwrap_or(f64::NAN)
}

fn check(cases: &[GoldenCase], minimum: usize, run: impl Fn(&GoldenCase) -> Value) {
    assert!(
        cases.len() >= minimum,
        "the golden file must record at least {minimum} cases, has {}",
        cases.len()
    );
    for case in cases {
        let actual = run(case);
        // Name the case before the comparison panics, so a red run points at it.
        std::panic::catch_unwind(|| assert_json_close(&actual, &case.result))
            .unwrap_or_else(|_| panic!("case {} diverges from the golden", case.id));
    }
}

#[test]
fn item_diff_reproduces_the_js_golden() {
    check(&load_golden("overlay_item_diff"), 60, |case| {
        assert_eq!(case.function, "Date.__itemDiffOracle");
        let a = args(case);
        let live: item_diff::ItemDiffLive = parse(&a[0]);
        let catalog: Option<item_diff::ItemCatalog> = serde_json::from_value(a[1].clone()).ok();
        serde_json::to_value(item_diff::compute(&live, catalog.as_ref())).unwrap()
    });
}

#[test]
fn wards_reproduce_the_js_golden() {
    check(&load_golden("overlay_wards"), 70, |case| {
        assert_eq!(case.function, "Date.__wardOracle");
        let mut state = wards::WardState::default();
        let mut states = Vec::new();
        for tick in args(case)[0].as_array().expect("ticks are an array") {
            let tick: wards::WardTick = parse(tick);
            state = wards::update(state, &tick);
            states.push(serde_json::to_value(&state).unwrap());
        }
        Value::Array(states)
    });
}

fn inhibitor_span(span: &inhibitors::InhibitorSpan) -> Value {
    json!({
        "key": span.key,
        "text": span.label,
        "source": "live",
        "left": span.left,
        "top": span.top,
        "width": span.width,
        "transform": span.transform,
        "fontSize": span.font_px,
        "shadow": span.shadow,
    })
}

#[test]
fn inhibitors_reproduce_the_js_golden() {
    check(&load_golden("overlay_inhibitors"), 100, |case| {
        assert_eq!(case.function, "Date.__inhibitorOracle");
        let a = args(case);
        match a[0].as_str().expect("args[0] names the function") {
            "model" => {
                let live: inhibitors::InhibitorLive = parse(&a[1]);
                let timers = inhibitors::model(&live, number(a.get(2)));
                serde_json::to_value(timers).unwrap()
            }
            "render" => {
                let rows: Vec<inhibitors::InhibitorTimerRow> = parse_rows(&a[1]);
                let geometry: inhibitors::PlacementGeometry = parse(&a[2]);
                let spans = inhibitors::spans(&rows, &geometry);
                json!({
                    "hidden": spans.is_empty(),
                    "spans": spans.iter().map(inhibitor_span).collect::<Vec<_>>(),
                })
            }
            other => panic!("unknown inhibitor function {other}"),
        }
    });
}

fn relic_span(span: &relics::HealSpan) -> Value {
    json!({
        "id": span.id,
        "text": span.label,
        "source": "capture",
        "assumption": relics::ASSUMPTION,
        "left": span.left,
        "top": span.top,
        "transform": span.transform,
        "fontSize": span.font_px,
        "color": span.color,
        "shadow": span.shadow,
    })
}

#[test]
fn relics_reproduce_the_js_golden() {
    check(&load_golden("overlay_relics"), 120, |case| {
        assert_eq!(case.function, "Date.__healOracle");
        let a = args(case);
        match a[0].as_str().expect("args[0] names the function") {
            "model" => {
                let snapshot: relics::RelicSnapshot = parse(&a[1]);
                let live: relics::HealLive = parse(&a[2]);
                serde_json::to_value(relics::model(&snapshot, &live)).unwrap()
            }
            "render" => {
                let rows: Vec<relics::HealTimerRow> = parse_rows(&a[1]);
                let geometry: relics::RelicGeometry = parse(&a[2]);
                let spans = relics::layout(&rows, &geometry);
                json!({
                    "hidden": spans.is_empty(),
                    "spans": spans.iter().map(relic_span).collect::<Vec<_>>(),
                })
            }
            other => panic!("unknown relic function {other}"),
        }
    });
}

#[test]
fn timers_reproduce_the_js_golden() {
    check(&load_golden("overlay_timers"), 100, |case| {
        assert_eq!(case.function, "Date.__timersOracle");
        let a = args(case);
        match a[0].as_str().expect("args[0] names the function") {
            "timerRowsData" => {
                let live: timers::TimerLive = parse(&a[1]);
                let strict = a.get(2).and_then(Value::as_bool).unwrap_or(false);
                serde_json::to_value(timers::timer_rows_data(&live, strict)).unwrap()
            }
            "targets" => {
                let live: timers::TimerLive = parse(&a[1]);
                serde_json::to_value(timers::targets(&live)).unwrap()
            }
            "clockText" => json!(timers::clock_text(number(a.get(1)))),
            other => panic!("unknown timers function {other}"),
        }
    });
}

/// The golden cases cannot carry NaN or Infinity (JSON turns them into null),
/// so the non-finite clock matrix of the JS suite runs against the port here.
#[test]
fn non_finite_clocks_fail_closed() {
    let live: inhibitors::InhibitorLive = serde_json::from_value(json!({
        "inGame": true, "mapNumber": 11, "mapId": 11,
        "events": [{"name": "InhibKilled", "time": 540, "inhibTeam": "ORDER", "inhibLane": "top"}],
    }))
    .unwrap();
    for now in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
        assert!(inhibitors::model(&live, now).is_empty(), "clock {now}");
    }
    assert_eq!(inhibitors::model(&live, 600.0).len(), 1);
}

/// Both formats of a heal countdown are integers after one `ceil`, so there is
/// no decimal rounding in this module; the equal-tie rounding trap of
/// `toFixed` (ticket 18) does not apply. This pins the one place that looks
/// like a boundary: a remainder of 29.1 still reads "30" and gold starts at 29.
#[test]
fn heal_labels_use_one_ceil() {
    assert_eq!(relics::label_for(93.0), "1:33");
    assert_eq!(relics::label_for(60.0), "1:00");
    assert_eq!(relics::label_for(59.0), "59");
    assert_eq!(relics::label_for(1.0), "1");
    assert_eq!(relics::color_for(30.0), "#E2E4E9");
    assert_eq!(relics::color_for(29.0), "#F0BD69");
    assert_eq!(timers::clock_text(59.1), "1:00");
    assert_eq!(timers::clock_text(-4.0), "0:00");
}
