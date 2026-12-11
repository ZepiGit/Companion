//! Overlay models A, ported from the pure side of `ui/item-diff.js`,
//! `ui/ward-counter.js`, `ui/inhibitor-timers.js`, `ui/aram-heal-timers.js`
//! and `ui/minimap-timers.js`.
//!
//! Game time and wall time are parameters (`now_game_time`, `game_time`); the
//! crate reads no clock. DOM work (the `render` functions) belongs to the
//! render tickets; where `render` computes placement numbers from a geometry,
//! that arithmetic lives here as `spans` / `layout` so the numbers are pinned
//! by the golden files, and the renderer only turns them into elements.
//!
//! Input types model exactly the fields of the `live` and `relic-timers`
//! payloads the JS reads. The JS reads them defensively (a field of the wrong
//! type is "missing"), so every scalar field is lenient: a value of the wrong
//! type deserializes as `None` instead of failing the whole payload, and
//! unknown fields are ignored. Validation then follows the JS line by line.

pub mod inhibitors;
pub mod item_diff;
pub mod loadscreen;
pub mod minimap_layer;
pub mod minimap_tool;
pub mod relics;
pub mod timers;
pub mod wards;

use crate::minimap::{Geometry, Point, Rect};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::BTreeMap;

/// Deserializes a field leniently: a value of the wrong type (or null) reads
/// as absent, mirroring the `typeof x === "..."` guards of the JS.
pub(crate) fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

/// A list field: `None` unless the value is an array (`Array.isArray`). An
/// element that does not read as `T` becomes `None`, so one malformed entry
/// never voids the list; the consumer decides what a missing entry means.
pub(crate) fn lenient_list<'de, D, T>(deserializer: D) -> Result<Option<Vec<Option<T>>>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(items) => Some(
            items
                .into_iter()
                .map(|item| serde_json::from_value(item).ok())
                .collect(),
        ),
        _ => None,
    })
}

/// A list of raw JSON entries, for lists whose entries the JS validates one
/// by one (`items`): `None` unless the value is an array.
pub(crate) fn raw_list<'de, D>(deserializer: D) -> Result<Option<Vec<Value>>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(items) => Some(items),
        _ => None,
    })
}

/// A map of normalised anchor points: `None` unless the value is an object.
/// Entries stay raw because the JS checks each anchor when it uses it.
pub(crate) fn anchor_map<'de, D>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, Value>>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match Value::deserialize(deserializer)? {
        Value::Object(map) => Some(map.into_iter().collect()),
        _ => None,
    })
}

/// The anchors of a geometry as raw values, the shape the timer views store.
pub(crate) fn anchor_values(geometry: &Geometry) -> BTreeMap<String, Value> {
    geometry
        .anchors
        .iter()
        .map(|(key, point)| (key.clone(), serde_json::to_value(point).unwrap()))
        .collect()
}

/// `Number.isInteger` for a raw JSON value.
pub(crate) fn js_integer(value: &Value) -> Option<f64> {
    let number = value.as_f64()?;
    (number.is_finite() && number.fract() == 0.0).then_some(number)
}

/// `Number.isSafeInteger` for a raw JSON value.
pub(crate) fn js_safe_integer(value: &Value) -> Option<u64> {
    let number = js_integer(value)?;
    (number.abs() <= 9_007_199_254_740_991.0 && number >= 0.0).then_some(number as u64)
}

/// A rect whose numbers are finite and whose sides are positive (the
/// `validRect` of the minimap scripts).
pub(crate) fn valid_rect(rect: &Rect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|n| n.is_finite())
        && rect.width > 0.0
        && rect.height > 0.0
}

/// An anchor point is usable when both coordinates are finite and in 0..=1.
pub(crate) fn unit_point(value: &Value) -> Option<Point> {
    let point: Point = serde_json::from_value(value.clone()).ok()?;
    (point.x.is_finite()
        && point.y.is_finite()
        && (0.0..=1.0).contains(&point.x)
        && (0.0..=1.0).contains(&point.y))
    .then_some(point)
}
pub mod app_locale;
pub mod augments;
pub mod callouts;
pub mod jungle_route;
pub mod jungler;
pub mod jungler_page;
pub mod next_buy;
pub mod panels;
pub mod skills;
pub mod timeline;
