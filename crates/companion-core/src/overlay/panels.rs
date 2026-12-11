//! Panel position and hold helpers from `ui/shared.js` (`clampPanelPos` :917,
//! `holdConfigFor` :928, `panelHoldVisible` :938, `distinctHoldKeys` :943).
//!
//! The stored JSON keeps its keys: `overlayPanelPos_v1` is an object of panel
//! id to `{x, y}`, `overlayHold_v1` is an object of panel id to `{mode, key}`.
//! A missing or broken hold entry falls back to hold-on-Tab, the default the
//! user asked for.

use serde::{Deserialize, Serialize};
#[cfg(any(test, feature = "test-support"))]
use serde_json::json;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// A panel position in CSS pixels, the shape stored under `overlayPanelPos_v1`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct PanelPos {
    pub x: f64,
    pub y: f64,
}

/// One panel's hold-to-show config, the shape stored under `overlayHold_v1`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HoldConfig {
    pub mode: String,
    pub key: String,
}

/// ui/shared.js `clampPanelPos`. `Math.max(0, view - panel)` never goes
/// negative, so a panel larger than the viewport lands at 0. The arithmetic
/// follows JS: a NaN coordinate stays NaN, because `Math.min(NaN, x)` is NaN.
pub fn clamp_panel_pos(
    x: f64,
    y: f64,
    panel_w: f64,
    panel_h: f64,
    view_w: f64,
    view_h: f64,
) -> PanelPos {
    let max_x = js_max(0.0, view_w - panel_w);
    let max_y = js_max(0.0, view_h - panel_h);
    PanelPos {
        x: js_max(0.0, js_min(x, max_x)),
        y: js_max(0.0, js_min(y, max_y)),
    }
}

/// JS `Math.min`: any NaN argument makes the result NaN, unlike `f64::min`.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// JS `Math.max`: any NaN argument makes the result NaN, unlike `f64::max`.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// ui/shared.js `holdConfigFor`. Only the exact mode `"always"` is kept, except
/// itemdiff is always key-held. A missing entry or empty key defaults to Tab.
pub fn hold_config_for(all: Option<&Map<String, Value>>, panel_id: &str) -> HoldConfig {
    let entry = all.and_then(|m| m.get(panel_id)).and_then(Value::as_object);
    let mode = match entry.and_then(|e| e.get("mode")).and_then(Value::as_str) {
        Some("always") if panel_id != "itemdiff" => "always",
        _ => "hold",
    };
    let key = entry
        .and_then(|e| e.get("key"))
        .and_then(Value::as_str)
        .filter(|k| !k.is_empty())
        .unwrap_or("Tab");
    HoldConfig {
        mode: mode.to_string(),
        key: key.to_string(),
    }
}

/// ui/shared.js `panelHoldVisible`. `"always"` ignores the held keys.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
fn panel_hold_visible(cfg: &HoldConfig, down_keys: &BTreeSet<String>) -> bool {
    cfg.mode == "always" || down_keys.contains(&cfg.key)
}

/// ui/shared.js `distinctHoldKeys`. Only panels in hold mode contribute, and a
/// key shared by several panels appears once. The order follows the panel id
/// list, which is what the JS insertion order of the Set produces.
pub fn distinct_hold_keys(all: Option<&Map<String, Value>>, panel_ids: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut keys = Vec::new();
    for id in panel_ids {
        let cfg = hold_config_for(all, id);
        if cfg.mode == "hold" && seen.insert(cfg.key.clone()) {
            keys.push(cfg.key);
        }
    }
    keys
}

/// Reads one saved position out of an `overlayPanelPos_v1` object. A missing
/// panel or a non-numeric coordinate is `None`, so the caller falls back to its
/// anchor or stack (ui/overlay.js:131).
pub fn read_panel_pos(saved: &Map<String, Value>, panel_id: &str) -> Option<PanelPos> {
    let entry = saved.get(panel_id)?.as_object()?;
    Some(PanelPos {
        x: entry.get("x")?.as_f64()?,
        y: entry.get("y")?.as_f64()?,
    })
}

/// The pure placement decision of ui/overlay.js `applyPanelPositions` for one
/// panel: a saved position wins, an anchor applies only when the panel was
/// never moved, and everything is clamped to the viewport. The eight arguments
/// are the inputs of that one decision; folding them into a struct would hide
/// which of them the caller computed.
#[allow(clippy::too_many_arguments)]
pub fn place_panel(
    saved: Option<PanelPos>,
    anchor: Option<(f64, f64)>,
    panel_w: f64,
    panel_h: f64,
    view_w: f64,
    view_h: f64,
    stack_x: f64,
    stack_y: f64,
) -> PanelPos {
    if let Some(pos) = saved {
        return clamp_panel_pos(pos.x, pos.y, panel_w, panel_h, view_w, view_h);
    }
    if let Some((fx, fy)) = anchor {
        return clamp_panel_pos(
            js_round(view_w * fx),
            js_round(view_h * fy),
            panel_w,
            panel_h,
            view_w,
            view_h,
        );
    }
    clamp_panel_pos(stack_x, stack_y, panel_w, panel_h, view_w, view_h)
}

/// JS `Math.round`: half away from zero, and NaN stays NaN.
fn js_round(value: f64) -> f64 {
    if value.is_nan() {
        f64::NAN
    } else {
        value.round()
    }
}

/// Golden dispatcher. `fn_name` is the recorded call: a `LolData` method, or
/// the arrow wrapper the hold-visibility cases use.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn dispatch(fn_name: &str, args: &Value) -> Value {
    let args = args.as_array().expect("args is an array");
    if fn_name.contains("clampPanelPos") {
        let n = |i: usize| args[i].as_f64().unwrap_or(f64::NAN);
        let pos = clamp_panel_pos(n(0), n(1), n(2), n(3), n(4), n(5));
        return finite_or_null(json!({"x": pos.x, "y": pos.y}));
    }
    if fn_name.contains("holdConfigFor") {
        let all = args[0].as_object();
        let id = args[1].as_str().unwrap_or("");
        return json!(hold_config_for(all, id));
    }
    if fn_name.contains("panelHoldVisible") {
        let mode = args[0].as_str().unwrap_or("").to_string();
        let key = args[1].as_str().unwrap_or("").to_string();
        let down = args[2]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        return json!(panel_hold_visible(&HoldConfig { mode, key }, &down));
    }
    if fn_name.contains("distinctHoldKeys") {
        let all = args[0].as_object();
        let ids: Vec<String> = args[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        return json!(distinct_hold_keys(all, &ids));
    }
    panic!("no panel port dispatches {fn_name}");
}

/// JSON has no NaN. The golden file records a NaN result as null, so a
/// non-finite number becomes null on the way out.
#[cfg(any(test, feature = "test-support"))]
fn finite_or_null(value: Value) -> Value {
    match value {
        Value::Number(n) if n.as_f64().is_some_and(|v| !v.is_finite()) => Value::Null,
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, finite_or_null(v)))
                .collect(),
        ),
        Value::Array(list) => Value::Array(list.into_iter().map(finite_or_null).collect()),
        other => other,
    }
}
