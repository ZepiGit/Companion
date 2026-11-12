//! Augment badge geometry from `ui/augment-selection.js` (`cardAnchor` :79,
//! `badgeLayout` :88, `scaleMetrics` :55).
//!
//! Blitz Legacy scales its selection plate with the client resolution. The
//! League UI scale cannot be read without a new data source, so it stays 1.0.
//! The overlay draws CSS pixels, which are physical pixels divided by
//! `origin.scale` exactly once. All rounding is `Math.round(x * 100) / 100`,
//! the same order as the JS, so the golden numbers hit exactly.

use serde_json::{Map, Value};

const RESOLUTION_W: f64 = 3840.0;
const RESOLUTION_H: f64 = 2400.0;
/// Bottom edge of the description, estimated at 85 % of the card (between the
/// measured 80 % and 90 %). Companion has no game UI node to anchor to.
const DESC_BOTTOM_FRACTION: f64 = 0.85;
/// Blitz' measured 'Tier' text height is about 70 % of the em box.
const TEXT_HEIGHT_FRACTION: f64 = 0.7;
const ICON_RATIO: f64 = 50.0;
const PADDING_RATIO: f64 = 0.7;
const GAP_RATIO: f64 = 0.5;
/// Legibility floor in CSS px.
const MIN_TEXT_CSS: f64 = 10.0;

/// `Math.round(value * 100) / 100`, the rounding every metric goes through.
fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.min(max).max(min)
}

fn finite(value: f64) -> bool {
    value.is_finite()
}

/// A rect is usable when all four numbers are finite and both sides are positive.
fn rect(value: Option<&Value>) -> Option<[f64; 4]> {
    let obj = value?.as_object()?;
    let x = obj.get("x")?.as_f64()?;
    let y = obj.get("y")?.as_f64()?;
    let width = obj.get("width")?.as_f64()?;
    let height = obj.get("height")?.as_f64()?;
    if [x, y, width, height].iter().all(|n| finite(*n)) && width > 0.0 && height > 0.0 {
        Some([x, y, width, height])
    } else {
        None
    }
}

fn origin_of(origin: Option<&Value>) -> Option<[f64; 3]> {
    let obj = origin?.as_object()?;
    let x = obj.get("x")?.as_f64()?;
    let y = obj.get("y")?.as_f64()?;
    let scale = obj.get("scale")?.as_f64()?;
    if [x, y, scale].iter().all(|n| finite(*n)) && scale > 0.0 {
        Some([x, y, scale])
    } else {
        None
    }
}

struct Metrics {
    resolution_scale: f64,
    icon: f64,
    tier_font: f64,
    text_height: f64,
    padding: f64,
    gap: f64,
    context_font: f64,
    context_line: f64,
    source_font: f64,
    source_line: f64,
    min_width: f64,
    compact_threshold: f64,
}

/// ui/augment-selection.js `scaleMetrics`. Returns `None` when the client rect
/// or the origin cannot be trusted.
fn scale_metrics(geometry: Option<&Value>, origin: Option<&Value>) -> Option<Metrics> {
    let client = rect(geometry?.as_object()?.get("gameClientRectPx"))?;
    let [_, _, scale] = origin_of(origin)?;
    let resolution_scale = clamp(
        0.5 * (client[2] / RESOLUTION_W + client[3] / RESOLUTION_H),
        0.4,
        1.0,
    );
    // trunc toward zero, like Math.trunc, then divided by the overlay scale once.
    let icon = round2((ICON_RATIO * resolution_scale).trunc() / scale);
    let tier_font = icon;
    let text_height = round2(TEXT_HEIGHT_FRACTION * tier_font);
    let padding = round2(PADDING_RATIO * text_height);
    let gap = round2(GAP_RATIO * text_height);
    let context_font = round2((text_height / 2.0).max(MIN_TEXT_CSS));
    let context_line = round2(context_font * 14.0 / 12.0);
    let source_font = round2((text_height * 11.0 / 24.0).max(MIN_TEXT_CSS));
    let source_line = round2(source_font * 12.0 / 11.0);
    // The 2 px tier edge and the 1 px right border sit inside the box but use width.
    let min_width = round2(icon + 2.0 * padding + 3.0);
    // 65 is the minimum copy width of the old 164-wide plate at 12 px.
    let compact_threshold = round2(min_width + gap + 65.0 * context_font / 12.0);
    Some(Metrics {
        resolution_scale,
        icon,
        tier_font,
        text_height,
        padding,
        gap,
        context_font,
        context_line,
        source_font,
        source_line,
        min_width,
        compact_threshold,
    })
}

fn metrics_json(m: &Metrics) -> Value {
    json_map(&[
        ("resolutionScale", json_num(m.resolution_scale)),
        ("icon", json_num(m.icon)),
        ("tierFont", json_num(m.tier_font)),
        ("textHeight", json_num(m.text_height)),
        ("padding", json_num(m.padding)),
        ("gap", json_num(m.gap)),
        ("contextFont", json_num(m.context_font)),
        ("contextLine", json_num(m.context_line)),
        ("sourceFont", json_num(m.source_font)),
        ("sourceLine", json_num(m.source_line)),
        ("minWidth", json_num(m.min_width)),
        ("compactThreshold", json_num(m.compact_threshold)),
    ])
}

/// ui/augment-selection.js `cardAnchor`. The card centre and top, mapped from
/// capture pixels through the client rect and the overlay origin.
pub fn card_anchor(snapshot: &Value, choice: &Value, origin: &Value) -> Option<Value> {
    let geometry = snapshot.as_object()?.get("geometry")?;
    let g = geometry.as_object()?;
    let client = rect(g.get("gameClientRectPx"))?;
    let card = rect(choice.as_object()?.get("cardRectPx"))?;
    let [ox, oy, scale] = origin_of(Some(origin))?;
    let capture_w = g.get("captureWidthPx")?.as_f64()?;
    let capture_h = g.get("captureHeightPx")?.as_f64()?;
    if capture_w <= 0.0 || capture_h <= 0.0 {
        return None;
    }
    let left = (client[0] + (card[0] + card[2] / 2.0) * client[2] / capture_w - ox) / scale;
    let top = (client[1] + card[1] * client[3] / capture_h - oy) / scale;
    Some(json_map(&[
        ("left", json_num(left)),
        ("top", json_num(top)),
    ]))
}

/// ui/augment-selection.js `badgeLayout`. `None` when the plate cannot fit: the
/// caller draws nothing rather than guessing a position.
pub fn badge_layout(
    snapshot: &Value,
    choice: &Value,
    origin: &Value,
    viewport: &Value,
) -> Option<Value> {
    let anchor = card_anchor(snapshot, choice, origin)?;
    let geometry = snapshot.as_object()?.get("geometry")?;
    let card = rect(choice.as_object()?.get("cardRectPx"))?;
    let view = viewport.as_object()?;
    let view_w = view.get("width")?.as_f64()?;
    let view_h = view.get("height")?.as_f64()?;
    if !finite(view_w) || !finite(view_h) {
        return None;
    }
    let metrics = scale_metrics(Some(geometry), Some(origin))?;
    let g = geometry.as_object()?;
    let client = rect(g.get("gameClientRectPx"))?;
    let capture_w = g.get("captureWidthPx")?.as_f64()?;
    let capture_h = g.get("captureHeightPx")?.as_f64()?;
    let [_ox, oy, scale] = origin_of(Some(origin))?;
    let card_width = card[2] * client[2] / capture_w / scale;
    let card_height = card[3] * client[3] / capture_h / scale;
    let anchor_left = anchor.get("left")?.as_f64()?;
    let anchor_top = anchor.get("top")?.as_f64()?;
    // The card and the viewport share CSS pixels. The margin stays 8.
    let first = (anchor_left - card_width / 2.0 + 8.0).max(8.0);
    let last = (anchor_left + card_width / 2.0 - 8.0).min(view_w - 8.0);
    let max_width = round2(last - first);
    if max_width < metrics.min_width {
        return None;
    }
    let compact = max_width < metrics.compact_threshold;
    let content = if compact {
        metrics.icon
    } else {
        metrics
            .icon
            .max(round2(metrics.context_line + metrics.source_line))
    };
    // The 1 px top and bottom border sits inside the box but uses space.
    let height = round2(content + 2.0 * metrics.padding + 2.0);
    // 20 % of the plate sits above the description's bottom edge, 80 % below.
    let desc_bottom = anchor_top + DESC_BOTTOM_FRACTION * card_height;
    let client_top = (client[1] - oy) / scale;
    let client_bottom = (client[1] + client[3] - oy) / scale;
    let highest_top = (client_top + 8.0).max(8.0);
    let lowest_top = view_h.min(client_bottom) - 8.0 - height;
    if lowest_top < highest_top {
        return None;
    }
    let top = round2(lowest_top.min(highest_top.max(desc_bottom - 0.2 * height)));
    let left = round2((last - max_width / 2.0).min((first + max_width / 2.0).max(anchor_left)));
    Some(json_map(&[
        ("left", json_num(left)),
        ("top", json_num(top)),
        ("maxWidth", json_num(max_width)),
        ("height", json_num(height)),
        ("compact", Value::Bool(compact)),
        ("metrics", metrics_json(&metrics)),
    ]))
}

fn json_num(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

fn json_map(entries: &[(&str, Value)]) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.insert((*key).to_string(), value.clone());
    }
    Value::Object(map)
}

/// Golden dispatcher. args[0] names `badgeLayout` or `cardAnchor`.
pub fn dispatch(args: &Value) -> Value {
    let args = args.as_array().expect("args is an array");
    let name = args[0].as_str().expect("args[0] names the function");
    let result = match name {
        "badgeLayout" => badge_layout(&args[1], &args[2], &args[3], &args[4]),
        "cardAnchor" => card_anchor(&args[1], &args[2], &args[3]),
        other => panic!("no augment port dispatches {other}"),
    };
    result.unwrap_or(Value::Null)
}
