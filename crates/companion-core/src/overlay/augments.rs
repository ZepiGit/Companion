//! The augment tier badges over the three selection cards, ported from
//! `ui/augment-selection.js` and `renderAugmentBadges` of `ui/overlay.js`.
//!
//! Three parts, each pinned to the running JS by a golden file: the geometry
//! of one plate (`cardAnchor`, `badgeLayout`, `scaleMetrics`), the
//! [`Controller`] that turns the stream of `augment-selection` snapshots into
//! the offer on screen, and [`badges`], the plates the page would draw.
//!
//! Blitz Legacy scales its selection plate with the client resolution. The
//! League UI scale cannot be read without a new data source, so it stays 1.0.
//! The overlay draws CSS pixels, which are physical pixels divided by
//! `origin.scale` exactly once. All rounding is `Math.round(x * 100) / 100`,
//! the same order as the JS, so the golden numbers hit exactly.

use serde_json::Value;

use crate::format::js_fixed;
use crate::i18n::Lang;
use crate::js_value::{js_round, js_trim, json_map, json_num, truthy_opt};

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
pub fn round2(value: f64) -> f64 {
    js_round(value * 100.0) / 100.0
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

#[cfg(any(test, feature = "test-support"))]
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

/// The sizes of one plate in CSS px, all from the resolution of the game
/// client (`scaleMetrics`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub resolution_scale: f64,
    pub icon: f64,
    pub tier_font: f64,
    pub text_height: f64,
    pub padding: f64,
    pub gap: f64,
    pub context_font: f64,
    pub context_line: f64,
    pub source_font: f64,
    pub source_line: f64,
    pub min_width: f64,
    pub compact_threshold: f64,
}

/// ui/augment-selection.js `scaleMetrics`, from a validated client rect and
/// origin scale.
fn scale_metrics(client: [f64; 4], scale: f64) -> Metrics {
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
    Metrics {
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
    }
}

// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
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

/// The card centre and top, mapped from capture pixels through the client
/// rect and the overlay origin, before any JSON encoding.
fn anchor_typed(snapshot: &Value, choice: &Value, origin: [f64; 3]) -> Option<(f64, f64)> {
    let geometry = snapshot.as_object()?.get("geometry")?;
    let g = geometry.as_object()?;
    let client = rect(g.get("gameClientRectPx"))?;
    let card = rect(choice.as_object()?.get("cardRectPx"))?;
    let [ox, oy, scale] = origin;
    let capture_w = g.get("captureWidthPx")?.as_f64()?;
    let capture_h = g.get("captureHeightPx")?.as_f64()?;
    if capture_w <= 0.0 || capture_h <= 0.0 {
        return None;
    }
    let left = (client[0] + (card[0] + card[2] / 2.0) * client[2] / capture_w - ox) / scale;
    let top = (client[1] + card[1] * client[3] / capture_h - oy) / scale;
    Some((left, top))
}

/// ui/augment-selection.js `cardAnchor`.
#[cfg(any(test, feature = "test-support"))]
fn card_anchor(snapshot: &Value, choice: &Value, origin: &Value) -> Option<Value> {
    let (left, top) = anchor_typed(snapshot, choice, origin_of(Some(origin))?)?;
    Some(json_map(&[
        ("left", json_num(left)),
        ("top", json_num(top)),
    ]))
}

/// Where one plate sits and how big it is, in CSS px of the overlay window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The horizontal centre; the plate is centred on it.
    pub left: f64,
    pub top: f64,
    pub max_width: f64,
    pub height: f64,
    /// Tier letter only: the text lines are dropped.
    pub compact: bool,
    pub metrics: Metrics,
}

/// ui/augment-selection.js `badgeLayout`. `None` when the plate cannot fit: the
/// caller draws nothing rather than guessing a position.
#[cfg(any(test, feature = "test-support"))]
fn badge_layout(
    snapshot: &Value,
    choice: &Value,
    origin: &Value,
    viewport: &Value,
) -> Option<Value> {
    let layout = layout(snapshot, choice, origin, viewport)?;
    Some(json_map(&[
        ("left", json_num(layout.left)),
        ("top", json_num(layout.top)),
        ("maxWidth", json_num(layout.max_width)),
        ("height", json_num(layout.height)),
        ("compact", Value::Bool(layout.compact)),
        ("metrics", metrics_json(&layout.metrics)),
    ]))
}

/// `badgeLayout` with typed numbers, for the plate model. `None` when the
/// plate cannot fit, exactly as [`layout`] decides.
fn layout_typed(
    snapshot: &Value,
    choice: &Value,
    origin: [f64; 3],
    viewport: (f64, f64),
) -> Option<Layout> {
    if !origin.iter().all(|n| finite(*n)) || origin[2] <= 0.0 {
        return None;
    }
    let (anchor_left, anchor_top) = anchor_typed(snapshot, choice, origin)?;
    if !anchor_left.is_finite() || !anchor_top.is_finite() {
        return None;
    }
    let geometry = snapshot.as_object()?.get("geometry")?;
    let card = rect(choice.as_object()?.get("cardRectPx"))?;
    let (view_w, view_h) = viewport;
    if !finite(view_w) || !finite(view_h) {
        return None;
    }
    let g = geometry.as_object()?;
    let client = rect(g.get("gameClientRectPx"))?;
    let metrics = scale_metrics(client, origin[2]);
    let capture_w = g.get("captureWidthPx")?.as_f64()?;
    let capture_h = g.get("captureHeightPx")?.as_f64()?;
    let [_ox, oy, scale] = origin;
    let card_width = card[2] * client[2] / capture_w / scale;
    let card_height = card[3] * client[3] / capture_h / scale;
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
    Some(Layout {
        left,
        top,
        max_width,
        height,
        compact,
        metrics,
    })
}

/// [`layout_typed`] over JSON inputs, for the golden dispatcher only.
#[cfg(any(test, feature = "test-support"))]
pub fn layout(
    snapshot: &Value,
    choice: &Value,
    origin: &Value,
    viewport: &Value,
) -> Option<Layout> {
    let origin = origin_of(Some(origin))?;
    let view = viewport.as_object()?;
    let viewport = (view.get("width")?.as_f64()?, view.get("height")?.as_f64()?);
    layout_typed(snapshot, choice, origin, viewport)
}

/// The tier labels of the Blitz scale, best first.
pub const TIERS: [&str; 5] = ["S", "A", "B", "C", "D"];

/// `Math.min(evidenceTtlMs ?? 1200, 1200)`: no payload lives longer than this.
const TTL_CAP_MS: f64 = 1200.0;
/// `Number.MAX_SAFE_INTEGER`.
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
/// A card is rated only when its identity is this sure.
const MIN_IDENTITY_CONFIDENCE: f64 = 0.99;

/// `Number.isSafeInteger(value) && value >= 0` (`integer` of the script).
fn integer(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_f64)
        .is_some_and(|n| n.fract() == 0.0 && (0.0..=MAX_SAFE_INTEGER).contains(&n))
}

/// `Number.isFinite(value)`: a JSON number is always finite, anything else is no number.
fn finite_number(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn text(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str)
}

fn non_empty(value: Option<&Value>) -> bool {
    text(value).is_some_and(|s| !s.is_empty())
}

/// `a === b` for values read off a snapshot. A missing field is `undefined`,
/// `null` is its own value, numbers compare by value and an array or object is
/// only equal to itself, which `same_object` says.
fn strict_eq(a: Option<&Value>, b: Option<&Value>, same_object: bool) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Null), Some(Value::Null)) => true,
        (Some(Value::Bool(x)), Some(Value::Bool(y))) => x == y,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(Value::String(x)), Some(Value::String(y))) => x == y,
        (Some(Value::Array(_) | Value::Object(_)), Some(Value::Array(_) | Value::Object(_))) => {
            same_object
        }
        _ => false,
    }
}

/// `mode(value)` of the script: `arena`, `mayhem` or `aram-mayhem` (either case).
fn mode_of(value: Option<&Value>) -> Option<&'static str> {
    match text(value)?.to_lowercase().as_str() {
        "arena" => Some("arena"),
        "mayhem" | "aram-mayhem" => Some("mayhem"),
        _ => None,
    }
}

/// `patch(value)`: the `major.minor` a version string starts with.
fn patch_of(value: Option<&Value>) -> Option<&str> {
    let version = text(value)?;
    let digits = |from: usize| {
        version[from..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count()
    };
    let major = digits(0);
    if major == 0 || version.as_bytes().get(major) != Some(&b'.') {
        return None;
    }
    let minor = digits(major + 1);
    let end = major + 1 + minor;
    if minor == 0 || !(end == version.len() || version.as_bytes()[end] == b'.') {
        return None;
    }
    Some(&version[..end])
}

/// `Array.prototype.join("/")` of the entries a scale can hold.
fn join_scale(entries: &[Value]) -> String {
    entries
        .iter()
        .map(|entry| match entry {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(flag) => flag.to_string(),
            // Nested values never read as the scale; any mismatch will do.
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// `sourceMatches` of the script: whether one rating is a usable Blitz tier
/// for this offer and this wall-clock second.
fn source_matches(value: Option<&Value>, context: &Value, now_s: f64) -> bool {
    let Some(value) = value.and_then(Value::as_object) else {
        return false;
    };
    let provider = if truthy_opt(value.get("provider")) {
        value.get("provider")
    } else {
        value.get("source")
    };
    let mode = mode_of(value.get("mode"));
    if value.get("metadataSchema").and_then(Value::as_f64) != Some(3.0)
        || text(provider) != Some("blitz.gg")
        || text(value.get("status")) != Some("available")
        || mode.is_none()
        || mode != mode_of(context.get("mode"))
        || value.get("applicability").and_then(Value::as_str) != Some("base-only")
        || !value.get("modeVariant").is_some_and(Value::is_null)
        || !value.get("sourceVariant").is_some_and(Value::is_null)
    {
        return false;
    }
    // The provider population is rated per champion and mode, or per mode alone.
    // An unknown or named game variant is not an invented source filter.
    let champion = matches!(
        text(value.get("scope")),
        Some("champion" | "champion-base-only")
    );
    let population = if champion {
        let context_champion = context.get("championId");
        text(value.get("sourcePopulation")) == Some("champion-mode")
            && integer(context_champion)
            && context_champion.and_then(Value::as_f64) > Some(0.0)
            && strict_eq(value.get("championId"), context_champion, false)
    } else {
        text(value.get("scope")) == Some("mode")
            && text(value.get("sourcePopulation")) == Some("mode")
            && value.get("championId").is_some_and(Value::is_null)
    };
    let source_patch = patch_of(value.get("sourcePatch"));
    let live_patch = context.get("gamePatch");
    let scale = match value.get("scale") {
        Some(Value::Array(entries)) => Some(join_scale(entries)),
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    };
    let query = if mode == Some("arena") {
        "arena"
    } else {
        "aram_mayhem"
    };
    let source_url = format!(
        "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/{query}{}",
        if champion {
            format!(
                "_champion?champion_id={}",
                value
                    .get("championId")
                    .and_then(Value::as_f64)
                    .map_or_else(String::new, |id| id.to_string())
            )
        } else {
            "_augments".to_owned()
        }
    );
    let [generated, retrieved, evaluated, ttl, max_age] = [
        "sourceGeneratedAtUnixSeconds",
        "retrievedAtUnixSeconds",
        "evaluatedAtUnixSeconds",
        "ttlSeconds",
        "sourceMaxAgeSeconds",
    ]
    .map(|key| value.get(key));
    if !(population
        && source_patch.is_some()
        && (!truthy_opt(live_patch) || patch_of(live_patch) == source_patch)
        && scale.as_deref() == Some(TIERS.join("/").as_str())
        && non_empty(value.get("dataVersion"))
        && text(value.get("sourceUrl")) == Some(source_url.as_str())
        && [generated, retrieved, evaluated, ttl, max_age]
            .into_iter()
            .all(integer)
        && now_s.is_finite())
    {
        return false;
    }
    let number = |value: Option<&Value>| value.and_then(Value::as_f64).unwrap_or(f64::NAN);
    let (generated, retrieved, evaluated) =
        (number(generated), number(retrieved), number(evaluated));
    let (ttl, max_age) = (number(ttl), number(max_age));
    generated <= retrieved
        && retrieved <= evaluated
        && evaluated <= now_s
        && ttl > 0.0
        && ttl <= 3600.0
        && now_s - retrieved < ttl
        && max_age > 0.0
        && max_age <= 172_800.0
        && now_s - generated < max_age
}

/// Whether the snapshot is in a phase where an offer is open.
fn is_open_phase(current: &Value) -> bool {
    matches!(
        text(current.get("phase")),
        Some("pending_visible" | "pending_hidden")
    )
}

/// `obscure` of the script: the cards stay, their screen position is gone.
fn obscured(current: &Value, reason: &str) -> Value {
    let mut copy = current.clone();
    if let Some(object) = copy.as_object_mut() {
        object.insert("phase".into(), "pending_hidden".into());
        object.insert("dialogVisibility".into(), "unknown".into());
        object.insert("geometry".into(), Value::Null);
        if let Some(choices) = object.get_mut("choices").and_then(Value::as_array_mut) {
            for choice in choices {
                if let Some(choice) = choice.as_object_mut() {
                    choice.insert("cardRectPx".into(), Value::Null);
                }
            }
        }
        object.insert("uncertaintyReason".into(), reason.into());
    }
    copy
}

/// One card of the offer a [`Controller`] holds. It stays good until the next
/// snapshot replaces the offer: a card kept across a reroll rates nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceRef {
    epoch: u64,
    slot: usize,
}

/// The consumer of the `augment-selection` stream (`AugmentSelection.create`
/// of ui/augment-selection.js): the backend owns the selection state, this
/// keeps an open offer apart from fresh visible evidence and clears nothing on
/// alt-tab.
///
/// Time is a parameter, in milliseconds on one monotonic line. The script's
/// own timer, which hides the cards when their evidence runs out, is the
/// comparison `now >= expiry` made when the state is read.
#[derive(Clone, Debug)]
pub struct Controller {
    /// The accepted snapshot, or the empty placeholder an invalid one leaves.
    current: Option<Value>,
    /// Identity of the cards of `current`; moves with every replacement.
    epoch: u64,
    deadline: f64,
    visibility_deadline: f64,
    /// When the script's timer fires: set only for cards on screen.
    expiry: Option<f64>,
    generation: f64,
    revision: f64,
    enabled: bool,
    blocked_generation: f64,
}

impl Controller {
    /// `create({ enabled })`.
    pub fn new(enabled: bool) -> Self {
        Self {
            current: None,
            epoch: 0,
            deadline: 0.0,
            visibility_deadline: 0.0,
            expiry: None,
            generation: -1.0,
            revision: -1.0,
            enabled,
            blocked_generation: -1.0,
        }
    }

    fn open(&self) -> bool {
        self.current.as_ref().is_some_and(is_open_phase)
    }

    /// `accept(value, transportAge)`: takes a snapshot of the stream. `false`
    /// when it is dropped (an older revision, an ended generation, the master
    /// switch off); an invalid one is accepted and leaves an empty offer.
    /// `now_ms` is the receipt time and `transport_age_ms` how long the
    /// snapshot spent in transit, zero for an event.
    pub fn accept(&mut self, value: &Value, now_ms: f64, transport_age_ms: f64) -> bool {
        let Some(object) = value.as_object() else {
            return false;
        };
        if object.get("schemaVersion").and_then(Value::as_f64) != Some(1.0)
            || !integer(object.get("generation"))
            || !integer(object.get("revision"))
        {
            return false;
        }
        let number = |key: &str| object.get(key).and_then(Value::as_f64).unwrap_or(f64::NAN);
        let (generation, revision) = (number("generation"), number("revision"));
        if generation <= self.blocked_generation {
            return false;
        }
        if generation < self.generation
            || (generation == self.generation && revision <= self.revision)
        {
            return false;
        }
        if !self.enabled {
            // A new stream can arrive before the master event. Record its
            // revision, but buffer no cards and do not lock the generation.
            // Only a real session end raises the off barrier.
            self.generation = generation;
            self.revision = revision;
            if text(object.get("phase")) == Some("idle")
                && object.get("matchSessionId").is_some_and(Value::is_null)
            {
                self.blocked_generation = self.blocked_generation.max(generation);
            }
            return false;
        }
        let same_generation = generation == self.generation;
        self.generation = generation;
        self.revision = revision;
        self.expiry = None;
        let valid = self.is_valid(object, same_generation, transport_age_ms);
        let ttl = Self::ttl(object);
        let freshness_age = number("freshnessAgeMs");
        self.deadline = if valid {
            now_ms + (ttl.unwrap_or(f64::NAN) - freshness_age - transport_age_ms).max(0.0)
        } else {
            0.0
        };
        self.visibility_deadline = if valid
            && integer(object.get("visibilityAgeMs"))
            && integer(object.get("identityAgeMs"))
        {
            let age = number("visibilityAgeMs").max(number("identityAgeMs"));
            now_ms + (ttl.unwrap_or(f64::NAN) - age - transport_age_ms).max(0.0)
        } else {
            0.0
        };
        self.epoch += 1;
        self.current = Some(if valid {
            value.clone()
        } else {
            self.placeholder(object)
        });
        let pending_visible = text(object.get("phase")) == Some("pending_visible");
        if valid
            && (self.deadline <= now_ms || (pending_visible && self.visibility_deadline <= now_ms))
        {
            self.current = self
                .current
                .as_ref()
                .map(|current| obscured(current, "transport_evidence_expired"));
        }
        if self.is_visible(now_ms) {
            self.expiry = Some(self.deadline.min(self.visibility_deadline));
        }
        true
    }

    /// `Math.min(value.evidenceTtlMs ?? 1200, 1200)`. A TTL that is no number
    /// has none (the script would coerce a numeric string, the stream sends
    /// numbers).
    fn ttl(object: &serde_json::Map<String, Value>) -> Option<f64> {
        match object.get("evidenceTtlMs") {
            None | Some(Value::Null) => Some(TTL_CAP_MS),
            Some(value) => value.as_f64().map(|ttl| ttl.min(TTL_CAP_MS)),
        }
    }

    /// The validity rules of `accept`: the shape of the offer, its identity
    /// against the offer already held, its timing and, for cards on screen,
    /// their geometry.
    fn is_valid(
        &self,
        object: &serde_json::Map<String, Value>,
        same_generation: bool,
        transport_age_ms: f64,
    ) -> bool {
        let get = |key: &str| object.get(key);
        let phase = text(get("phase"));
        let mut valid = matches!(text(get("mode")), Some("mayhem" | "arena"))
            && match get("modeVariant") {
                Some(Value::Null) => true,
                Some(Value::String(variant)) => !variant.is_empty(),
                _ => false,
            }
            && non_empty(get("offerId"))
            && non_empty(get("matchSessionId"))
            && integer(get("championId"))
            && get("championId").and_then(Value::as_f64) > Some(0.0);
        let held = self
            .current
            .as_ref()
            .filter(|current| truthy_opt(current.get("matchSessionId")));
        if let (true, Some(held), Some("pending_visible" | "pending_hidden")) =
            (same_generation, held, phase)
        {
            valid = valid
                && ["matchSessionId", "championId", "mode", "modeVariant"]
                    .iter()
                    .all(|key| strict_eq(get(key), held.get(key), false));
        }
        let ttl = Self::ttl(object);
        valid = valid
            && integer(get("freshnessAgeMs"))
            && ttl.is_some_and(|ttl| ttl > 0.0)
            && transport_age_ms.is_finite()
            && transport_age_ms >= 0.0;
        let choices = get("choices").and_then(Value::as_array);
        // Exactly three cards, in slot order, each with a name and an identity
        // the consumer can rate on: anything else is no offer at all.
        valid = valid
            && choices.is_some_and(|choices| {
                choices.len() == 3
                    && choices.iter().enumerate().all(|(slot, choice)| {
                        choice.as_object().is_some_and(|choice| {
                            choice.get("slot").and_then(Value::as_f64) == Some(slot as f64)
                                && choice.get("key").is_some_and(Value::is_string)
                                && non_empty(choice.get("localizedName"))
                                && finite_number(choice.get("identityConfidence"))
                                    .is_some_and(|confidence| (0.0..=1.0).contains(&confidence))
                        })
                    })
            });
        valid = valid
            && ((phase == Some("pending_visible")
                && text(get("dialogVisibility")) == Some("visible"))
                || (phase == Some("pending_hidden")
                    && matches!(text(get("dialogVisibility")), Some("hidden" | "unknown"))));
        if valid && phase == Some("pending_visible") {
            valid = Self::geometry_is_valid(
                object,
                choices.map_or(&[][..], |choices| choices.as_slice()),
            );
        }
        valid
    }

    /// The extra rules of a snapshot whose cards are on screen: the capture
    /// space, the client rect, the ages the cards live on, and three card
    /// rects inside the capture in reading order.
    fn geometry_is_valid(object: &serde_json::Map<String, Value>, choices: &[Value]) -> bool {
        let Some(geometry) = object.get("geometry").and_then(Value::as_object) else {
            return false;
        };
        let (Some(capture_w), Some(capture_h)) = (
            finite_number(geometry.get("captureWidthPx")),
            finite_number(geometry.get("captureHeightPx")),
        ) else {
            return false;
        };
        if text(geometry.get("coordinateSpace")) != Some("capture_px")
            || rect(geometry.get("gameClientRectPx")).is_none()
            || capture_w <= 0.0
            || capture_h <= 0.0
            || !integer(object.get("visibilityAgeMs"))
            || !integer(object.get("identityAgeMs"))
        {
            return false;
        }
        let mut previous_right = None;
        choices.iter().all(|choice| {
            let Some([x, y, width, height]) = rect(choice.get("cardRectPx")) else {
                return false;
            };
            let inside = x >= 0.0 && y >= 0.0 && x + width <= capture_w && y + height <= capture_h;
            let ordered = previous_right.is_none_or(|right| right <= x);
            previous_right = Some(x + width);
            inside && ordered
        })
    }

    /// What an invalid snapshot leaves behind: no cards, no geometry, and the
    /// generation and revision it carried so the stream keeps its order.
    fn placeholder(&self, object: &serde_json::Map<String, Value>) -> Value {
        let phase = text(object.get("phase"))
            .filter(|phase| matches!(*phase, "idle" | "resolved" | "unknown"))
            .unwrap_or("unknown");
        let reason = match object.get("uncertaintyReason") {
            Some(reason) if truthy_opt(Some(reason)) => reason.clone(),
            _ => "invalid_snapshot".into(),
        };
        json_map(&[
            ("schemaVersion", 1.into()),
            ("generation", json_num(self.generation)),
            ("revision", json_num(self.revision)),
            ("phase", phase.into()),
            ("dialogVisibility", "unknown".into()),
            ("choices", Value::Array(Vec::new())),
            ("geometry", Value::Null),
            ("uncertaintyReason", reason),
        ])
    }

    /// `setEnabled(value, authoritative)`: the master switch. A confirmed off
    /// also invalidates queued cards; on the first unknown boot state, however,
    /// the initial snapshot may hydrate.
    pub fn set_enabled(&mut self, value: bool, authoritative: bool) {
        if !value && authoritative {
            self.blocked_generation = self.blocked_generation.max(self.generation);
        }
        self.enabled = value;
        if !self.enabled {
            self.expiry = None;
            self.current = None;
            self.deadline = 0.0;
            self.visibility_deadline = 0.0;
        }
    }

    /// Whether the evidence of the cards on screen has run out by `now_ms`.
    fn expired(&self, now_ms: f64) -> bool {
        self.expiry.is_some_and(|due| due <= now_ms)
    }

    /// `get()`: the snapshot, with its cards obscured once their evidence has
    /// run out.
    pub fn get(&self, now_ms: f64) -> Option<std::borrow::Cow<'_, Value>> {
        use std::borrow::Cow;
        let current = self.current.as_ref()?;
        if self.expired(now_ms) && is_open_phase(current) {
            Some(Cow::Owned(obscured(current, "transport_evidence_expired")))
        } else {
            Some(Cow::Borrowed(current))
        }
    }

    /// When the script's timer fires: the earlier deadline of the cards that
    /// were on screen when the offer was taken; `None` without such cards.
    pub fn expiry(&self) -> Option<f64> {
        self.expiry
    }

    /// `isOpen()`: an offer is held, whether or not its cards are on screen.
    pub fn is_open(&self) -> bool {
        self.open()
    }

    /// `isVisible()` (`overlayVisible`): fresh evidence, the dialog visible and
    /// the game in the foreground, not minimised, with a client rect to place
    /// the cards by.
    pub fn is_visible(&self, now_ms: f64) -> bool {
        let Some(current) = self.current.as_ref().filter(|_| self.open()) else {
            return false;
        };
        now_ms < self.deadline
            && now_ms < self.visibility_deadline
            && text(current.get("phase")) == Some("pending_visible")
            && text(current.get("dialogVisibility")) == Some("visible")
            && current.get("gameForeground") == Some(&Value::Bool(true))
            && current.get("gameMinimized") == Some(&Value::Bool(false))
            && rect(
                current
                    .get("geometry")
                    .and_then(|geometry| geometry.get("gameClientRectPx")),
            )
            .is_some()
    }

    /// The card in `slot` of the offer held now.
    pub fn choice(&self, slot: usize) -> Option<ChoiceRef> {
        let choices = self.current.as_ref()?.get("choices")?.as_array()?;
        (slot < choices.len()).then_some(ChoiceRef {
            epoch: self.epoch,
            slot,
        })
    }

    pub fn recognition(&self) -> Option<&Value> {
        self.current
            .as_ref()?
            .get("recognition")
            .filter(|r| r.is_object())
    }

    fn card(&self, choice: ChoiceRef) -> Option<&Value> {
        if !self.open() || choice.epoch != self.epoch {
            return None;
        }
        self.current.as_ref()?.get("choices")?.get(choice.slot)
    }

    pub fn identity_confidence(&self, choice: ChoiceRef) -> Option<f64> {
        finite_number(self.card(choice)?.get("identityConfidence"))
    }

    fn identified(&self, choice: ChoiceRef) -> Option<&Value> {
        let card = self.card(choice)?;
        (non_empty(card.get("key"))
            && finite_number(card.get("identityConfidence"))? >= MIN_IDENTITY_CONFIDENCE)
            .then_some(card)
    }

    pub fn effect(&self, choice: ChoiceRef) -> Option<&Value> {
        let effect = self.identified(choice)?.get("effect")?;
        let text = effect.get("text")?.as_str()?;
        if text.trim().is_empty()
            || text.chars().count() > 600
            || text.contains(['<', '>', '@'])
            || text.contains("{{")
        {
            return None;
        }
        Some(effect)
    }

    pub fn pick_rate(&self, choice: ChoiceRef, wall_now_s: f64) -> Option<f64> {
        self.rating(choice, wall_now_s)?;
        pick_rate_of(self.current.as_ref()?, self.card(choice)?.get("rating")?)
    }

    pub fn comparison(&self, choice: ChoiceRef, wall_now_s: f64) -> Option<&'static str> {
        let card = self.card(choice)?;
        let comparison = card.get("modeComparison")?;
        let primary = card.get("rating")?;
        let current = self.current.as_ref()?;
        if mode_of(current.get("mode")) != Some("mayhem")
            || text(primary.get("scope")) != Some("champion")
            || text(comparison.get("scope")) != Some("mode")
            || patch_of(primary.get("sourcePatch")) != patch_of(comparison.get("sourcePatch"))
            || self.rating(choice, wall_now_s).is_none()
            || !source_matches(Some(comparison), current, wall_now_s)
        {
            return None;
        }
        let label = text(comparison.get("label"))?;
        TIERS.into_iter().find(|tier| *tier == label)
    }

    /// `rating(choice)`: the tier label of a card of the offer held now, or
    /// `None` (the script's dash) when the card is no longer part of it, the
    /// ratings of the offer are not of one provider and scale, the source is
    /// not a valid Blitz source for it, or the card's identity is not sure.
    pub fn rating(&self, choice: ChoiceRef, wall_now_s: f64) -> Option<&'static str> {
        let current = self.current.as_ref()?;
        let card = self.identified(choice)?;
        let choices = current.get("choices")?.as_array()?;
        let rating = card.get("rating");
        let consistent = choices.iter().enumerate().all(|(slot, other)| {
            let other = other.get("rating");
            if text(other.and_then(|r| r.get("status"))) != Some("available") {
                return true;
            }
            let same = slot == choice.slot;
            ["provider", "scale"].iter().all(|key| {
                strict_eq(
                    other.and_then(|r| r.get(key)),
                    rating.and_then(|r| r.get(key)),
                    same,
                )
            })
        });
        if !consistent || !source_matches(rating, current, wall_now_s) {
            return None;
        }
        let label = text(rating?.get("label"))?;
        TIERS.into_iter().find(|tier| *tier == label)
    }
}

/// Where the overlay window's client area sits on the desktop, in physical
/// pixels, and how many of those make a CSS pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}

impl Origin {
    /// `None` unless all three numbers are finite and the scale is positive:
    /// without a trustworthy origin nothing is placed.
    pub fn new(x: f64, y: f64, scale: f64) -> Option<Self> {
        ([x, y, scale].iter().all(|n| n.is_finite()) && scale > 0.0).then_some(Self { x, y, scale })
    }
}

/// Everything `renderAugmentBadges` reads besides the controller.
#[derive(Clone, Copy, Debug)]
pub struct Env {
    /// The master switch of the overlays.
    pub overlays_allowed: bool,
    /// The overlay window is not shown (`document.hidden`).
    pub window_hidden: bool,
    /// Move mode shows panel frames, no badges.
    pub moving: bool,
    pub origin: Option<Origin>,
    /// The `mayhemTier_v1` switch.
    pub mayhem_enabled: bool,
    /// The window's size in CSS px.
    pub viewport: (f64, f64),
    /// The receipt clock of the controller, in ms.
    pub now_ms: f64,
    /// The wall clock, in seconds since the Unix epoch.
    pub wall_now_s: f64,
    pub lang: Lang,
}

/// The colour of the pick-rate value. Blitz Legacy colours only that value, by
/// the numeric source tier; a letter label is no colour cue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickRateColor {
    /// The plate's own text colour.
    Neutral,
    Rgb(u8, u8, u8),
}

impl PickRateColor {
    /// `pickRateColor(tierId)`.
    fn of(tier_id: Option<&Value>) -> Self {
        let Some(id) = tier_id
            .and_then(Value::as_f64)
            .filter(|id| id.is_finite() && id.fract() == 0.0)
        else {
            return Self::Neutral;
        };
        match id as i64 {
            1 | 2 => Self::Rgb(0x24, 0xE8, 0xCC),
            3 => Self::Rgb(0xBC, 0xC1, 0xC5),
            4 | 5 => Self::Rgb(0xFC, 0x5C, 0x5C),
            _ => Self::Neutral,
        }
    }
}

/// The second line of a plate.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// The provider's name.
    Blitz,
    /// The champion's Arena pick rate, as the label with its trailing space
    /// and the percentage with two decimals.
    PickRate {
        label: String,
        value: String,
        color: PickRateColor,
    },
}

/// One tier plate over a card.
#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    pub slot: usize,
    pub tier: &'static str,
    /// `arena` or `mayhem`: Mayhem has its own tier colours.
    pub mode: String,
    pub compact: bool,
    /// The horizontal centre of the plate and its top, in CSS px.
    pub left: f64,
    pub top: f64,
    pub max_width: f64,
    pub height: f64,
    pub metrics: Metrics,
    /// The first text line, without the second line of a compact plate.
    pub context: String,
    pub source: Source,
}

/// `template.replace("{champion}", name)`: the name is a replacement string,
/// so `$$`, `$&`, `` $` `` and `$'` in it are patterns, as in the script.
fn replace_champion(template: &str, name: &str) -> String {
    const PLACEHOLDER: &str = "{champion}";
    let Some(at) = template.find(PLACEHOLDER) else {
        return template.to_owned();
    };
    let (before, after) = (&template[..at], &template[at + PLACEHOLDER.len()..]);
    let mut out = String::from(before);
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('$') => out.push('$'),
            Some('&') => out.push_str(PLACEHOLDER),
            Some('`') => out.push_str(before),
            Some('\'') => out.push_str(after),
            _ => {
                out.push('$');
                continue;
            }
        }
        chars.next();
    }
    out.push_str(after);
    out
}

/// `pickRateOf`: a pick rate exists only for Blitz's populated Arena champion
/// population; the other source, freshness and identity guards live in the
/// rating label.
fn pick_rate_of(snapshot: &Value, rating: &Value) -> Option<f64> {
    let rate = finite_number(rating.get("pickRate")).filter(|rate| (0.0..=1.0).contains(rate))?;
    (text(snapshot.get("mode")) == Some("arena")
        && text(rating.get("mode")) == Some("arena")
        && text(rating.get("scope")) == Some("champion")
        && text(rating.get("sourcePopulation")) == Some("champion-mode")
        && text(rating.get("provider")) == Some("blitz.gg"))
    .then_some(rate)
}

fn badge_content(
    snapshot: &Value,
    controller: &Controller,
    slot: usize,
    env: &Env,
) -> Option<(&'static str, String, String, Source)> {
    // The controller's validated label is the only rating source. Without a
    // valid S/A/B/C/D no plate is made and no placeholder is drawn.
    let tier = controller.rating(controller.choice(slot)?, env.wall_now_s)?;
    let choice = snapshot.get("choices")?.get(slot)?;
    let rating = choice
        .get("rating")
        .filter(|rating| truthy_opt(Some(rating)))?;
    let t = |key: &str| crate::i18n::t(key, env.lang).into_owned();
    let champion = text(snapshot.get("championName")).map_or("", js_trim);
    let scope = if text(rating.get("scope")) == Some("mode") {
        t("overlay.augments.badgeGeneral")
    } else if !champion.is_empty() {
        replace_champion(&t("overlay.augments.badgeForChampion"), champion)
    } else {
        t("overlay.augments.badgeChampion")
    };
    let (context, source) = match pick_rate_of(snapshot, rating) {
        None => (scope, Source::Blitz),
        Some(rate) => (
            format!("Blitz · {scope}"),
            Source::PickRate {
                label: format!("{} ", t("overlay.augments.pickRate")),
                value: format!("{}%", js_fixed(rate * 100.0, 2)),
                color: PickRateColor::of(rating.get("tierId")),
            },
        ),
    };
    Some((
        tier,
        text(snapshot.get("mode"))?.to_owned(),
        context,
        source,
    ))
}

/// `renderBadge` for one card: `None` without a valid label, a rating or room.
fn badge_of(
    snapshot: &Value,
    controller: &Controller,
    slot: usize,
    origin: [f64; 3],
    viewport: (f64, f64),
    env: &Env,
) -> Option<Badge> {
    let (tier, mode, context, source) = badge_content(snapshot, controller, slot, env)?;
    let choice = snapshot.get("choices")?.get(slot)?;
    let layout = layout_typed(snapshot, choice, origin, viewport)?;
    Some(Badge {
        slot,
        tier,
        mode,
        compact: layout.compact,
        left: layout.left,
        top: layout.top,
        max_width: layout.max_width,
        height: layout.height,
        metrics: layout.metrics,
        context,
        source,
    })
}

/// Keep the slots of unrated cards empty so a tier never labels a different choice.
pub fn minimap_badges(
    controller: &Controller,
    env: &Env,
    host: super::minimap_layer::LayerHost,
) -> Vec<Badge> {
    let Some(origin) = env.origin else {
        return Vec::new();
    };
    if !env.overlays_allowed
        || env.window_hidden
        || env.moving
        || !env.mayhem_enabled
        || !controller.is_visible(env.now_ms)
    {
        return Vec::new();
    }
    let Some(snapshot) = controller.get(env.now_ms) else {
        return Vec::new();
    };
    if snapshot["mode"] != "mayhem" {
        return Vec::new();
    }
    let Some(client) = rect(snapshot["geometry"].get("gameClientRectPx")) else {
        return Vec::new();
    };
    let mut metrics = scale_metrics(client, origin.scale);
    metrics.icon = metrics.icon.min(24.0);
    metrics.tier_font = metrics.icon;
    metrics.padding = metrics.padding.min(6.0);
    let height = metrics.icon + 2.0 * metrics.padding + 2.0;
    let width = host.width / 3.0;
    if width < height + 1.0 || host.height < height + 8.0 {
        return Vec::new();
    }
    (0..3)
        .filter_map(|slot| {
            let tier = controller.rating(controller.choice(slot)?, env.wall_now_s)?;
            Some(Badge {
                slot,
                tier,
                mode: "mayhem".into(),
                compact: true,
                left: host.left + width * (slot as f64 + 0.5),
                top: host.top + 8.0,
                max_width: width,
                height,
                metrics,
                context: String::new(),
                source: Source::Blitz,
            })
        })
        .collect()
}

/// The plates `renderAugmentBadges` of ui/overlay.js puts on screen: none
/// unless the overlays are allowed, the window is shown, move mode is off, the
/// window's origin is known, the Mayhem tier switch is on and the controller
/// says the cards are visible; then one plate per rated card.
pub fn badges(controller: &Controller, env: &Env) -> Vec<Badge> {
    let Some(origin) = env.origin else {
        return Vec::new();
    };
    if !env.overlays_allowed
        || env.window_hidden
        || env.moving
        || !env.mayhem_enabled
        || !controller.is_visible(env.now_ms)
    {
        return Vec::new();
    }
    let Some(snapshot) = controller.get(env.now_ms) else {
        return Vec::new();
    };
    if !snapshot
        .get("geometry")
        .is_some_and(|geometry| !geometry.is_null())
    {
        return Vec::new();
    }
    let origin = [origin.x, origin.y, origin.scale];
    let viewport = env.viewport;
    let slots = snapshot
        .get("choices")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    (0..slots)
        .filter_map(|slot| badge_of(&snapshot, controller, slot, origin, viewport, env))
        .collect()
}

/// Golden dispatcher. args[0] names `badgeLayout` or `cardAnchor`.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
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
