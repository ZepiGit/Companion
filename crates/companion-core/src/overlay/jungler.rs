//! Enemy jungler model from `ui/jungle-tracker.js`.
//!
//! Pure functions only. The porting map names `validateSnapshot` (:147),
//! `deriveJunglerStatus` (:179), `unseenFactor` (:211), `spreadFactor` (:206),
//! `blobSpecs` (:250) and `heatmapPlan` (:377). The helpers those call
//! (`heatColor`, `probabilityFresh`, `minimapCssRect`, `nextHeatDeadlineMs`,
//! `sightingStrip`, `normalizeConfig`, `buildConfig`) live here too, because
//! the golden cases record them. The controller, the speech callouts (ticket
//! 36) and every DOM view stay out.
//!
//! `blob_specs` and `fade_plan` return drawing commands as data. Ticket 35
//! paints them. Nothing here draws.

use serde_json::{json, Map, Value};

const SCHEMA_VERSION: i64 = 1;
const STATUSES: [&str; 8] = [
    "time_limit",
    "disabled",
    "waiting_game",
    "unsupported",
    "needs_calibration",
    "loading_icons",
    "tracking",
    "unavailable",
];
const MIA_DANGER_SECONDS: f64 = 45.0;

/// Heat constants from `HEAT` in ui/jungle-tracker.js. The fade runs 350 ms and
/// its intermediate frames are drawn at 30 Hz at most, phase-locked to the fade
/// start (CHANGELOG, "Performance: Jungle Tracker ingame entlastet").
const HEAT_MIN_GAME_TIME: f64 = 75.0;
const HEAT_FRAME_TTL_MS: f64 = 3500.0;
const HEAT_GAME_STALE_MS: f64 = 15000.0;
#[cfg(any(test, feature = "test-support"))]
const HEAT_FADE_MS: f64 = 350.0;
#[cfg(any(test, feature = "test-support"))]
const HEAT_DRAW_HZ: f64 = 30.0;
const HEAT_RADIUS_RATIO: f64 = 0.07;
const HEAT_SPREAD_FULL: f64 = 0.3;
const HEAT_SPREAD_FLOOR: f64 = 0.25;
const HEAT_UNSEEN_FULL: f64 = 2.5;
const HEAT_UNSEEN_FLOOR: f64 = 0.05;
const HEAT_CENTER_MAX: f64 = 0.45;
const HEAT_CANVAS_MAX: f64 = 0.55;
const COLOR_LOW: [f64; 3] = [255.0, 184.0, 77.0];
const COLOR_HIGH: [f64; 3] = [255.0, 59.0, 71.0];

const STRIP_EXPIRE_MS: f64 = 180_000.0;
const STRIP_FRESH_MS: f64 = 5_000.0;

pub const ACTIVE_UNTIL_RANGE: std::ops::RangeInclusive<u16> = 5..=60;
const ACTIVE_UNTIL_OPTIONS: [u16; 9] = [5, 8, 10, 12, 14, 15, 20, 25, 30];

/// Preset minutes plus an existing custom value, in display order.
pub fn active_until_options(selected: Option<u16>) -> impl Iterator<Item = u16> {
    let mut extra = selected.filter(|minute| !ACTIVE_UNTIL_OPTIONS.contains(minute));
    let mut presets = ACTIVE_UNTIL_OPTIONS.into_iter().peekable();
    std::iter::from_fn(move || {
        if extra.is_some_and(|minute| presets.peek().is_none_or(|next| minute < *next)) {
            extra.take()
        } else {
            presets.next()
        }
    })
}

const LOST_AFTER_MIN: f64 = 10.0;
const LOST_AFTER_MAX: f64 = 300.0;

const DEFAULT_CONFIG: (&str, bool, bool, f64) = ("enabled", true, true, 15.0);

fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

fn num(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

fn obj(value: &Value) -> Option<&Map<String, Value>> {
    value.as_object()
}

/// JS `Math.round`: half away from zero.
fn js_round(value: f64) -> f64 {
    value.round()
}

fn clamp01(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

/// A usable rect: finite numbers, positive sides.
fn rect_of(value: &Value) -> Option<Value> {
    let r = obj(value)?;
    let (Some(x), Some(y), Some(width), Some(height)) = (
        r.get("x").and_then(finite),
        r.get("y").and_then(finite),
        r.get("width").and_then(finite),
        r.get("height").and_then(finite),
    ) else {
        return None;
    };
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some(json!({"x": x, "y": y, "width": width, "height": height}))
}

fn str_of(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).unwrap_or("").to_string()
}

fn str_or_null(value: Option<&Value>) -> Value {
    match value.and_then(Value::as_str) {
        Some(text) if !text.is_empty() => Value::String(text.to_string()),
        _ => Value::Null,
    }
}

/// ui/jungle-tracker.js `normalizeConfig`. Incoming values are clamped to the
/// backend range 10..=300 and rounded. A missing flag rejects the whole config.
pub fn normalize_config(value: &Value) -> Option<Value> {
    let v = obj(value)?;
    let enabled = v.get("enabled")?.as_bool()?;
    let heatmap = v.get("heatmapEnabled")?.as_bool()?;
    let callouts = v.get("calloutsEnabled")?.as_bool()?;
    let lost = finite(v.get("lostAfterSeconds")?)?;
    let lost = js_round(lost).clamp(LOST_AFTER_MIN, LOST_AFTER_MAX);
    let mut config = json!({"enabled": enabled, "heatmapEnabled": heatmap, "calloutsEnabled": callouts, "lostAfterSeconds": lost});
    if let Some(until) = v.get("activeUntilMinute").filter(|value| !value.is_null()) {
        let minute = until.as_u64().filter(|minute| {
            u16::try_from(*minute).is_ok_and(|minute| ACTIVE_UNTIL_RANGE.contains(&minute))
        })?;
        config["activeUntilMinute"] = json!(minute);
    }
    Some(config)
}

/// ui/jungle-tracker.js `buildConfig`. A patch over the base, validated strictly:
/// an out-of-range `lostAfterSeconds` is an error, never a silent correction.
pub fn build_config(patch: &Value, base: Option<&Value>) -> Result<Value, String> {
    let mut merged = Map::new();
    let defaults = json!({"enabled": false, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": DEFAULT_CONFIG.3});
    for (key, value) in defaults.as_object().unwrap() {
        merged.insert(key.clone(), value.clone());
    }
    if let Some(base) = base.and_then(Value::as_object) {
        for (key, value) in base {
            merged.insert(key.clone(), value.clone());
        }
    }
    if let Some(patch) = patch.as_object() {
        for (key, value) in patch {
            merged.insert(key.clone(), value.clone());
        }
    }
    let lost = merged.get("lostAfterSeconds").and_then(finite);
    if lost.is_none_or(|n| !(LOST_AFTER_MIN..=LOST_AFTER_MAX).contains(&n)) {
        return Err("lostAfterSeconds must be between 10 and 300".to_string());
    }
    if merged.get("activeUntilMinute").is_some_and(|value| {
        !value.is_null()
            && value.as_u64().is_none_or(|minute| {
                !u16::try_from(minute).is_ok_and(|minute| ACTIVE_UNTIL_RANGE.contains(&minute))
            })
    }) {
        return Err("activeUntilMinute must be an integer between 5 and 60".to_owned());
    }
    normalize_config(&Value::Object(merged))
        .ok_or_else(|| "Invalid jungle tracker config".to_string())
}

fn normalize_jungler(value: &Value) -> Option<Value> {
    let j = obj(value)?;
    let champion_id = j
        .get("championId")
        .and_then(Value::as_i64)
        .filter(|n| *n == (*n as i32) as i64)
        .unwrap_or(0);
    let respawn = j.get("respawnSeconds").and_then(finite);
    let mia = j
        .get("miaDuration")
        .and_then(finite)
        .filter(|n| *n > 0.0)
        .unwrap_or(0.0);
    let last_seen = j.get("lastSeenAtGameTime").and_then(finite);
    Some(json!({
        "champion": str_of(j.get("champion")),
        "championId": champion_id,
        "isDead": j.get("isDead") == Some(&Value::Bool(true)),
        "respawnSeconds": respawn.map(num).unwrap_or(Value::Null),
        "location": str_or_null(j.get("location")),
        "region": str_or_null(j.get("region")),
        "lastKnownLocation": str_or_null(j.get("lastKnownLocation")),
        "miaDuration": mia,
        "isMia": j.get("isMia") == Some(&Value::Bool(true)),
        "lastSeenAtGameTime": last_seen.map(num).unwrap_or(Value::Null),
    }))
}

fn normalize_probability(value: &Value) -> Option<Value> {
    let p = obj(value)?;
    if p.get("type").and_then(Value::as_str) != Some("jungler_probability") {
        return None;
    }
    let cells_in = p.get("cells")?.as_array()?;
    let spread = finite(p.get("spread")?)?;
    let unseen = finite(p.get("unseen_s")?)?;
    let timestamp = finite(p.get("timestamp")?)?;
    let mut cells = Vec::new();
    for cell in cells_in {
        let Some(c) = cell.as_object() else { continue };
        let (Some(x), Some(y), Some(prob)) = (
            c.get("x").and_then(finite),
            c.get("y").and_then(finite),
            c.get("p").and_then(finite),
        ) else {
            continue;
        };
        cells.push(json!({"x": x, "y": y, "p": prob}));
    }
    Some(json!({
        "type": "jungler_probability",
        "champion": str_of(p.get("champion")),
        "cells": cells,
        "spread": spread,
        "unseen_s": unseen,
        "is_dead": p.get("is_dead") == Some(&Value::Bool(true)),
        "respawn_in_s": p.get("respawn_in_s").and_then(finite).map(num).unwrap_or(Value::Null),
        "game_time": p.get("game_time").and_then(finite).map(num).unwrap_or(Value::Null),
        "timestamp": timestamp,
    }))
}

fn normalize_sighting(value: &Value) -> Option<Value> {
    let s = obj(value)?;
    if s.get("type").and_then(Value::as_str) != Some("jungler_sighting") {
        return None;
    }
    let location = s
        .get("location")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())?;
    let timestamp = finite(s.get("timestamp")?)?;
    let reason = s.get("reason").and_then(Value::as_str)?;
    if reason != "appeared" && reason != "moved" {
        return None;
    }
    Some(json!({
        "type": "jungler_sighting",
        "champion": str_of(s.get("champion")),
        "location": location,
        "region": str_of(s.get("region")),
        "unseen_s": s.get("unseen_s").and_then(finite).unwrap_or(0.0),
        "game_time": s.get("game_time").and_then(finite).map(num).unwrap_or(Value::Null),
        "timestamp": timestamp,
        "reason": reason,
    }))
}

/// ui/jungle-tracker.js `validateSnapshot`. A wrong schema, status, revision or
/// config rejects the whole snapshot. In `disabled`, `waiting_game` or `time_limit`, nothing
/// from an earlier game is carried over.
pub fn validate_snapshot(raw: &Value) -> Option<Value> {
    let raw = obj(raw)?;
    if raw.get("schemaVersion").and_then(Value::as_i64) != Some(SCHEMA_VERSION) {
        return None;
    }
    let revision = raw.get("revision").and_then(Value::as_i64)?;
    if revision < 0 || (revision as f64) > 9_007_199_254_740_991.0 {
        return None;
    }
    let status = raw.get("status").and_then(Value::as_str)?;
    if !STATUSES.contains(&status) {
        return None;
    }
    let config = normalize_config(raw.get("config")?)?;
    let session = match raw.get("sessionKey") {
        None | Some(Value::Null) => Value::Null,
        Some(Value::String(text)) => Value::String(text.clone()),
        Some(_) => return None,
    };
    let observed = finite(raw.get("observedAtUnixMs")?)?;
    if observed < 0.0 {
        return None;
    }
    let geometry = raw.get("geometry").and_then(|g| {
        let g = obj(g)?;
        let client = rect_of(g.get("gameClientRectPx")?)?;
        let minimap = rect_of(g.get("minimapRectPx")?)?;
        Some(json!({"gameClientRectPx": client, "minimapRectPx": minimap}))
    });
    let carry = !matches!(status, "disabled" | "waiting_game" | "time_limit");
    Some(json!({
        "schemaVersion": SCHEMA_VERSION,
        "revision": revision,
        "sessionKey": session,
        "gameTime": raw.get("gameTime").and_then(finite).map(num).unwrap_or(Value::Null),
        "status": status,
        "reason": str_or_null(raw.get("reason")),
        "config": config,
        "observedAtUnixMs": observed,
        "geometry": geometry.unwrap_or(Value::Null),
        "jungler": if carry { raw.get("jungler").and_then(normalize_jungler).unwrap_or(Value::Null) } else { Value::Null },
        "probability": if carry { raw.get("probability").and_then(normalize_probability).unwrap_or(Value::Null) } else { Value::Null },
        "sighting": if carry { raw.get("sighting").and_then(normalize_sighting).unwrap_or(Value::Null) } else { Value::Null },
    }))
}

/// ui/jungle-tracker.js `deriveJunglerStatus`. Unknown or never seen is UNSEEN,
/// not MIA. MIA needs evidence: a last location, a last seen time or a measured
/// duration. Dead beats everything else.
pub fn derive_jungler_status(jungler: &Value) -> Value {
    let Some(j) = obj(jungler) else {
        return json!({"kind": "none", "level": "muted", "location": Value::Null, "seconds": 0});
    };
    if j.get("isDead") == Some(&Value::Bool(true)) {
        let seconds = j
            .get("respawnSeconds")
            .and_then(Value::as_f64)
            .map(|n| js_round(n.max(0.0).ceil()));
        return json!({"kind": "dead", "level": "safe", "location": j.get("lastKnownLocation").cloned().unwrap_or(Value::Null), "seconds": seconds.map(num).unwrap_or(Value::Null)});
    }
    if j.get("location") != Some(&Value::Null) && j.get("location").is_some_and(|v| !v.is_null()) {
        return json!({"kind": "spotted", "level": "info", "location": j.get("location").cloned().unwrap_or(Value::Null), "seconds": 0});
    }
    let mia = j.get("miaDuration").and_then(Value::as_f64).unwrap_or(0.0);
    let last = j.get("lastKnownLocation").cloned().unwrap_or(Value::Null);
    let evidence =
        !last.is_null() || j.get("lastSeenAtGameTime").is_some_and(|v| !v.is_null()) || mia > 0.0;
    if j.get("isMia") == Some(&Value::Bool(true)) && evidence {
        let level = if mia >= MIA_DANGER_SECONDS {
            "danger"
        } else {
            "warning"
        };
        return json!({"kind": "mia", "level": level, "location": last, "seconds": mia.floor()});
    }
    if mia > 0.0 && !last.is_null() {
        return json!({"kind": "fading", "level": "info", "location": last, "seconds": mia.floor()});
    }
    json!({"kind": "unseen", "level": "muted", "location": Value::Null, "seconds": 0})
}

/// ui/jungle-tracker.js `describeJungler`. `translate` stands in for `t`: the
/// golden cases record either the bare key or the key plus its variables.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
fn describe_jungler(status: &Value, echo_vars: bool) -> Value {
    let status = obj(status).cloned().unwrap_or_default();
    let kind = status.get("kind").and_then(Value::as_str).unwrap_or("");
    let t = |key: &str, vars: Option<&Value>| -> String {
        if echo_vars {
            if let Some(vars) = vars {
                return format!("{key}{vars}");
            }
        }
        key.to_string()
    };
    let last_seen = status.get("location").cloned().unwrap_or(Value::Null);
    let (level, chip, detail) = match kind {
        "none" => (
            "muted".to_string(),
            Value::Null,
            t("jungle.panel.none", None),
        ),
        "dead" => {
            let seconds = status.get("seconds").cloned().unwrap_or(Value::Null);
            let detail = if seconds.is_null() {
                t("jungle.panel.respawnUnknown", None)
            } else {
                t("jungle.panel.respawnIn", Some(&json!({"seconds": seconds})))
            };
            (
                status
                    .get("level")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                Value::String(t("jungle.panel.dead", None)),
                detail,
            )
        }
        "spotted" => (
            status
                .get("level")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            Value::String(t("jungle.panel.spotted", None)),
            str_of(status.get("location")),
        ),
        "mia" => {
            let seconds = status.get("seconds").and_then(Value::as_f64).unwrap_or(0.0);
            let chip = format!("{} {}", t("jungle.panel.mia", None), clock_text(seconds));
            let detail = if last_seen.is_null() {
                t("jungle.panel.notSeen", None)
            } else {
                t(
                    "jungle.panel.lastSeen",
                    Some(&json!({"location": last_seen})),
                )
            };
            (
                status
                    .get("level")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                Value::String(chip),
                detail,
            )
        }
        "fading" => {
            let seconds = status.get("seconds").and_then(Value::as_f64).unwrap_or(0.0);
            let chip = t(
                "jungle.panel.agoShort",
                Some(&json!({"time": format!("{seconds}s")})),
            );
            (
                status
                    .get("level")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                Value::String(chip),
                t(
                    "jungle.panel.lastSeen",
                    Some(&json!({"location": last_seen})),
                ),
            )
        }
        _ => (
            "muted".to_string(),
            Value::Null,
            t("jungle.panel.notSeen", None),
        ),
    };
    json!({"level": level, "chip": chip, "detail": detail})
}

pub(crate) fn clock_text(seconds: f64) -> String {
    let whole = seconds.floor() as i64;
    format!("{}:{:02}", whole.div_euclid(60), whole.rem_euclid(60))
}

/// ui/jungle-tracker.js `spreadFactor`. A non-positive spread keeps full intensity.
fn spread_factor(spread: f64) -> f64 {
    if spread <= 0.0 {
        return 1.0;
    }
    if spread >= HEAT_SPREAD_FULL {
        return HEAT_SPREAD_FLOOR;
    }
    1.0 - (spread / HEAT_SPREAD_FULL) * (1.0 - HEAT_SPREAD_FLOOR)
}

/// ui/jungle-tracker.js `unseenFactor`. A non-positive unseen time is the floor.
fn unseen_factor(unseen_s: f64) -> f64 {
    if unseen_s <= 0.0 {
        return HEAT_UNSEEN_FLOOR;
    }
    if unseen_s >= HEAT_UNSEEN_FULL {
        return 1.0;
    }
    HEAT_UNSEEN_FLOOR + (unseen_s / HEAT_UNSEEN_FULL) * (1.0 - HEAT_UNSEEN_FLOOR)
}

pub(crate) fn frame_factor(frame: &Value) -> f64 {
    let frame = obj(frame).cloned().unwrap_or_default();
    let spread = frame.get("spread").and_then(Value::as_f64).unwrap_or(0.0);
    let unseen = frame.get("unseen_s").and_then(Value::as_f64).unwrap_or(0.0);
    spread_factor(spread) * unseen_factor(unseen)
}

/// ui/jungle-tracker.js `heatColor`. Colour follows the raw probability, not the
/// probability normalised to the strongest cell.
fn heat_color(probability: f64) -> [i64; 3] {
    let t = clamp01(probability);
    [0, 1, 2].map(|i| js_round(COLOR_LOW[i] + (COLOR_HIGH[i] - COLOR_LOW[i]) * t) as i64)
}

fn max_probability(cells: &[Value]) -> f64 {
    cells
        .iter()
        .filter_map(|c| obj(c).and_then(|o| o.get("p")).and_then(Value::as_f64))
        .map(clamp01)
        .fold(0.0, f64::max)
}

/// The centre share of the canvas maximum for one probability.
fn center_base(probability: f64, max_p: f64) -> f64 {
    (clamp01(probability) / max_p) * (HEAT_CENTER_MAX / HEAT_CANVAS_MAX)
}

fn blob_alpha(base: f64, factor: f64) -> f64 {
    if factor <= 0.0 {
        return 0.0;
    }
    (base * factor).min(1.0)
}

/// ui/jungle-tracker.js `blobSpecs`. Cells are normalised minimap positions, with
/// no transpose and no mirroring. A cell whose alpha falls to zero is dropped.
/// The radius is 7 % of the minimap width.
pub fn blob_specs(cells: &[Value], size: &Value, factor: f64) -> Vec<Value> {
    let size = obj(size).cloned().unwrap_or_default();
    let width = size.get("width").and_then(Value::as_f64).unwrap_or(0.0);
    let height = size.get("height").and_then(Value::as_f64).unwrap_or(0.0);
    let max_p = max_probability(cells);
    if max_p <= 0.0 {
        return vec![];
    }
    let radius = width * HEAT_RADIUS_RATIO;
    let mut specs = Vec::new();
    for cell in cells {
        let Some(c) = obj(cell) else { continue };
        let (Some(x), Some(y), Some(p)) = (
            c.get("x").and_then(Value::as_f64),
            c.get("y").and_then(Value::as_f64),
            c.get("p").and_then(Value::as_f64),
        ) else {
            continue;
        };
        let base = center_base(p, max_p);
        let alpha = blob_alpha(base, factor);
        if alpha <= 0.0 {
            continue;
        }
        let color = heat_color(p);
        specs.push(json!({"x": x * width, "y": y * height, "radius": radius, "color": color, "alpha": alpha}));
    }
    specs
}

/// ui/jungle-tracker.js `centerAlpha`.
#[cfg(any(test, feature = "test-support"))]
fn center_alpha(probability: f64, max_p: f64, factor: f64) -> f64 {
    if max_p <= 0.0 {
        return 0.0;
    }
    blob_alpha(center_base(probability, max_p), factor)
}

/// A frame counts as fresh for `frameTtlMs` after its local receipt. No receipt
/// means expired. A clock step back of up to one second stays tolerated.
fn probability_fresh(received_at: Option<f64>, now_ms: f64) -> bool {
    let Some(received_at) = received_at else {
        return false;
    };
    if !received_at.is_finite() {
        return false;
    }
    let age = now_ms - received_at;
    (-1000.0..HEAT_FRAME_TTL_MS).contains(&age)
}

/// ui/jungle-tracker.js `heatmapPlan`. Decides what the minimap shows: hidden,
/// a respawn chip, or the probability cells.
pub fn heatmap_plan(snapshot: Option<&Value>, ctx: &Value) -> Value {
    let hidden = |reason: &str| json!({"mode": "hidden", "reason": reason});
    let ctx = obj(ctx).cloned().unwrap_or_default();
    let now_ms = ctx.get("nowMs").and_then(Value::as_f64).unwrap_or(0.0);
    let game_live = ctx.get("gameLive") == Some(&Value::Bool(true));
    let moving = ctx.get("moving") == Some(&Value::Bool(true));
    let allowed = ctx.get("allowed").unwrap_or(&Value::Bool(true)) != &Value::Bool(false);
    let received_at = ctx.get("probabilityReceivedAt").and_then(Value::as_f64);
    if !allowed {
        return hidden("overlay-off");
    }
    if moving {
        return hidden("edit");
    }
    let Some(snapshot) = snapshot.and_then(Value::as_object) else {
        return hidden("no-snapshot");
    };
    let config = snapshot.get("config").and_then(Value::as_object);
    if config.is_none_or(|c| {
        c.get("enabled") != Some(&Value::Bool(true))
            || c.get("heatmapEnabled") != Some(&Value::Bool(true))
    }) {
        return hidden("config");
    }
    if snapshot.get("status").and_then(Value::as_str) != Some("tracking") {
        return hidden("status");
    }
    if snapshot.get("geometry").is_none_or(Value::is_null) {
        return hidden("no-geometry");
    }
    if !game_live {
        return hidden("stale-game");
    }
    let Some(frame) = snapshot.get("probability").filter(|f| !f.is_null()) else {
        return hidden("no-frame");
    };
    if !probability_fresh(received_at, now_ms) {
        return hidden("expired");
    }
    let game_time = frame.get("game_time").and_then(Value::as_f64);
    if game_time.is_none_or(|t| t < HEAT_MIN_GAME_TIME) {
        return hidden("early");
    }
    if frame.get("is_dead") == Some(&Value::Bool(true)) {
        let seconds = frame
            .get("respawn_in_s")
            .and_then(Value::as_f64)
            .map(|n| js_round(n.max(0.0)));
        return json!({"mode": "respawn", "seconds": seconds.map(num).unwrap_or(Value::Null)});
    }
    let cells = frame.get("cells").and_then(Value::as_array);
    if cells.is_none_or(|c| c.is_empty()) {
        return hidden("no-cells");
    }
    json!({"mode": "cells", "frame": frame})
}

/// Physical pixels to CSS pixels of the overlay window, through the origin and
/// its scale. The scale is applied exactly once.
pub fn minimap_css_rect(geometry: Option<&Value>, origin: Option<&Value>) -> Option<Value> {
    let geometry = geometry?;
    let origin = obj(origin?)?;
    let (Some(ox), Some(oy), Some(scale)) = (
        origin.get("x").and_then(finite),
        origin.get("y").and_then(finite),
        origin.get("scale").and_then(finite),
    ) else {
        return None;
    };
    if scale <= 0.0 {
        return None;
    }
    let g = obj(geometry)?;
    let client = obj(g.get("gameClientRectPx")?)?;
    let minimap = obj(g.get("minimapRectPx")?)?;
    let (cx, cy) = (finite(client.get("x")?)?, finite(client.get("y")?)?);
    let (mx, my, mw, mh) = (
        finite(minimap.get("x")?)?,
        finite(minimap.get("y")?)?,
        finite(minimap.get("width")?)?,
        finite(minimap.get("height")?)?,
    );
    Some(
        json!({"left": (cx + mx - ox) / scale, "top": (cy + my - oy) / scale, "width": mw / scale, "height": mh / scale}),
    )
}

/// Next moment at which the heatmap decision changes without a new snapshot.
pub fn next_heat_deadline_ms(
    snapshot: Option<&Value>,
    clock: Option<&Value>,
    now_ms: f64,
    received_at: Option<f64>,
) -> Option<f64> {
    let mut candidates = Vec::new();
    if snapshot
        .and_then(|s| s.get("probability"))
        .is_some_and(|p| !p.is_null())
    {
        if let Some(received_at) = received_at.filter(|n| n.is_finite()) {
            candidates.push(received_at + HEAT_FRAME_TTL_MS);
        }
    }
    if let Some(at) = clock
        .and_then(Value::as_object)
        .and_then(|c| c.get("at"))
        .and_then(Value::as_f64)
    {
        candidates.push(at + HEAT_GAME_STALE_MS);
    }
    candidates
        .into_iter()
        .filter(|t| *t > now_ms)
        .reduce(f64::min)
        .map(|t| t - now_ms)
}

/// ui/jungle-tracker.js `sightingStrip`. Age counts from the local receipt, not
/// from the sensor timestamp. No receipt means no strip.
pub fn sighting_strip(
    snapshot: Option<&Value>,
    now_ms: f64,
    received_at: Option<f64>,
) -> Option<Value> {
    let snapshot = snapshot?;
    let sighting = snapshot.get("sighting").filter(|s| !s.is_null())?;
    // `!snapshot.sessionKey`: no key, null and the empty string have no strip.
    let session = snapshot.get("sessionKey").and_then(Value::as_str);
    if session.is_none_or(str::is_empty) {
        return None;
    }
    let received_at = received_at.filter(|n| n.is_finite())?;
    let elapsed = (now_ms - received_at).max(0.0);
    if elapsed > STRIP_EXPIRE_MS {
        return None;
    }
    Some(json!({
        "location": sighting.get("location").cloned().unwrap_or(Value::Null),
        "seconds": (elapsed / 1000.0).floor().max(0.0),
        "fresh": elapsed < STRIP_FRESH_MS,
        "reason": sighting.get("reason").cloned().unwrap_or(Value::Null),
    }))
}

#[cfg(any(test, feature = "test-support"))]
/// The fade schedule of `createHeatmapRenderer` as data. One entry per callback
/// the caller supplies: whether that callback draws, and the progress it draws.
/// The first callback and the first callback with `progress >= 1` always draw.
/// In between, only the first callback at or after each `k * (1000/30)` ms
/// deadline draws. The deadline is phase-locked to the fade start, not to the
/// previous draw.
fn fade_plan(start_ms: f64, callbacks_ms: &[f64]) -> Value {
    let interval = 1000.0 / HEAT_DRAW_HZ;
    let mut next_due = f64::NEG_INFINITY;
    let mut frames = Vec::new();
    for at in callbacks_ms {
        let elapsed = at - start_ms;
        let progress = (elapsed / HEAT_FADE_MS).clamp(0.0, 1.0);
        let draw = progress >= 1.0 || elapsed >= next_due;
        frames.push(json!({"elapsed": elapsed, "progress": progress, "draw": draw}));
        if draw {
            next_due = ((elapsed.max(0.0) / interval).floor() + 1.0) * interval;
        }
        if progress >= 1.0 {
            break;
        }
    }
    json!({"fadeMs": HEAT_FADE_MS, "drawHz": HEAT_DRAW_HZ, "frames": frames})
}

/// Golden dispatcher. args[0] names the recorded function.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn dispatch(args: &Value) -> Value {
    let args = args.as_array().expect("args is an array");
    let name = args[0].as_str().expect("args[0] names the function");
    let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
    match name {
        "validateSnapshot" => validate_snapshot(arg(1)).unwrap_or(Value::Null),
        "deriveJunglerStatus" => derive_jungler_status(arg(1)),
        "describeJungler" => describe_jungler(arg(1), arg(2).as_str() == Some("echo-vars")),
        "spreadFactor" => num(spread_factor(arg(1).as_f64().unwrap_or(f64::NAN))),
        "unseenFactor" => num(unseen_factor(arg(1).as_f64().unwrap_or(f64::NAN))),
        "frameFactor" => num(frame_factor(arg(1))),
        "heatColor" => json!(heat_color(arg(1).as_f64().unwrap_or(0.0))),
        "blobSpecs" => json!(blob_specs(
            arg(1).as_array().map(Vec::as_slice).unwrap_or(&[]),
            arg(2),
            arg(3).as_f64().unwrap_or(0.0)
        )),
        "centerAlpha" => num(center_alpha(
            arg(1).as_f64().unwrap_or(0.0),
            arg(2).as_f64().unwrap_or(0.0),
            arg(3).as_f64().unwrap_or(0.0),
        )),
        "heatmapPlan" => heatmap_plan(arg(1).as_object().map(|_| arg(1)), arg(2)),
        "probabilityFresh" => json!(probability_fresh(
            arg(1).as_f64(),
            arg(2).as_f64().unwrap_or(0.0)
        )),
        "minimapCssRect" => minimap_css_rect(
            arg(1).as_object().map(|_| arg(1)),
            arg(2).as_object().map(|_| arg(2)),
        )
        .unwrap_or(Value::Null),
        "nextHeatDeadlineMs" => next_heat_deadline_ms(
            arg(1).as_object().map(|_| arg(1)),
            arg(2).as_object().map(|_| arg(2)),
            arg(3).as_f64().unwrap_or(0.0),
            arg(4).as_f64(),
        )
        .map(num)
        .unwrap_or(Value::Null),
        "sightingStrip" => sighting_strip(
            arg(1).as_object().map(|_| arg(1)),
            arg(2).as_f64().unwrap_or(0.0),
            arg(3).as_f64(),
        )
        .unwrap_or(Value::Null),
        "normalizeConfig" => normalize_config(arg(1)).unwrap_or(Value::Null),
        "buildConfig" => match build_config(arg(1), arg(2).as_object().map(|_| arg(2))) {
            Ok(config) => json!({"ok": config}),
            Err(message) => json!({"error": message}),
        },
        "fadePlan" => {
            let input = obj(arg(1)).cloned().unwrap_or_default();
            let start = input.get("startMs").and_then(Value::as_f64).unwrap_or(0.0);
            let callbacks: Vec<f64> = input
                .get("callbacksMs")
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            fade_plan(start, &callbacks)
        }
        other => panic!("no jungler port dispatches {other}"),
    }
}
