//! Golden tests for the overlay B models: the static jungle route, the enemy
//! jungler heatmap, the augment badge geometry and the panel helpers. Every
//! case in `tests/golden/overlay_*.json` (recorded from the running JS by
//! `node tools/oracle/run.mjs`) must be reproduced by the Rust port.
//!
//! JSON cannot carry NaN, so the one NaN case (`clamp-nan`) is recorded as
//! null and re-checked here against the Rust port directly.

mod common;

use common::{assert_json_close, load_golden};
use serde_json::{json, Value};

#[test]
fn overlay_jungle_route_reproduces_the_js_golden() {
    let cases = load_golden("overlay_jungle_route");
    assert!(
        cases.len() >= 100,
        "the route golden must record the admission, response and point cases, has {}",
        cases.len()
    );
    for case in &cases {
        assert_eq!(case.function, "Date.__jungleRouteOracle");
        let actual = companion_core::overlay::jungle_route::dispatch(&case.args);
        assert_json_close(&actual, &case.result);
    }
}

#[test]
fn overlay_jungler_reproduces_the_js_golden() {
    let cases = load_golden("overlay_jungler");
    assert!(
        cases.len() >= 100,
        "the jungler golden must record the snapshot, status and heatmap cases, has {}",
        cases.len()
    );
    for case in &cases {
        assert_eq!(case.function, "Date.__junglerOracle");
        let actual = companion_core::overlay::jungler::dispatch(&case.args);
        assert_json_close(&actual, &case.result);
    }
}

#[test]
fn overlay_augments_reproduces_the_js_golden() {
    let cases = load_golden("overlay_augments");
    assert!(
        cases.len() >= 20,
        "the augment golden must record the four client sizes, has {}",
        cases.len()
    );
    for case in &cases {
        assert_eq!(case.function, "Date.__augmentOracle");
        let actual = companion_core::overlay::augments::dispatch(&case.args);
        assert_json_close(&actual, &case.result);
    }
}

#[test]
fn overlay_panels_reproduces_the_js_golden() {
    let cases = load_golden("overlay_panels");
    assert!(
        cases.len() >= 20,
        "the panel golden must record the clamp and hold cases, has {}",
        cases.len()
    );
    for case in &cases {
        let actual = companion_core::overlay::panels::dispatch(&case.function, &case.args);
        assert_json_close(&actual, &case.result);
    }
}

/// The placement decision of ui/overlay.js `applyPanelPositions`: a saved
/// position wins, an anchor applies only to a panel that was never moved, and
/// both are clamped. The numbers are what `clampPanelPos` returns for the same
/// inputs, so this pins the decision rather than a second copy of the clamp.
#[test]
fn panel_placement_prefers_saved_then_anchor_then_stack() {
    use companion_core::overlay::panels::{self, PanelPos};
    let saved = serde_json::json!({"panel": {"x": 1900.0, "y": 1060.0}});
    let saved = saved.as_object().unwrap();
    let pos = panels::read_panel_pos(saved, "panel").unwrap();
    let placed = panels::place_panel(
        Some(pos),
        Some((0.5, 0.5)),
        200.0,
        60.0,
        1920.0,
        1080.0,
        0.0,
        8.0,
    );
    assert_eq!(
        placed,
        PanelPos {
            x: 1720.0,
            y: 1020.0
        }
    );
    assert!(
        panels::read_panel_pos(saved, "skills").is_none(),
        "a panel without an entry was never moved"
    );
    let anchored = panels::place_panel(
        None,
        Some((1054.0 / 1920.0, 766.0 / 1080.0)),
        160.0,
        60.0,
        1920.0,
        1080.0,
        0.0,
        8.0,
    );
    assert_eq!(
        anchored,
        PanelPos {
            x: 1054.0,
            y: 766.0
        }
    );
    let stacked = panels::place_panel(
        None,
        None,
        160.0,
        60.0,
        1920.0,
        1080.0,
        (1920.0_f64 * 0.62).round(),
        8.0,
    );
    assert_eq!(stacked, PanelPos { x: 1190.0, y: 8.0 });
}

/// `clampPanelPos(NaN, …)` is `NaN` in JS. JSON recorded it as null, so the
/// port is checked here: a non-finite coordinate stays non-finite, exactly like
/// `Math.min`/`Math.max` do.
#[test]
fn clamp_panel_pos_keeps_nan_like_math_min() {
    let got = companion_core::overlay::panels::clamp_panel_pos(
        f64::NAN,
        10.0,
        200.0,
        60.0,
        1920.0,
        1080.0,
    );
    assert!(got.x.is_nan(), "x stays NaN");
    assert_eq!(got.y, 10.0);
    // JSON stringifies NaN to null, so the golden file records x as null while
    // the Rust value stays NaN. Pin both so the case and this test cannot drift.
    let cases = load_golden("overlay_panels");
    let recorded = cases.iter().find(|c| c.id == "clamp-nan").unwrap();
    assert!(
        recorded.result.get("x").is_some_and(Value::is_null),
        "JSON records NaN as null"
    );
    assert_eq!(recorded.result.get("y").and_then(Value::as_f64), Some(10.0));
    let _ = json!(null);
}
