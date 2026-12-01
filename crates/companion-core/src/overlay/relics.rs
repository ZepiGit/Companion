//! ARAM heal relic countdowns (Map12), ported from `ui/aram-heal-timers.js`.
//!
//! Shows only observed present-to-absent transitions from the `relic-timers`
//! snapshot (WGC capture, backend `relic_tracker.rs`). No first spawn, no
//! manual start, no clock of its own: the countdown is the backend deadline
//! minus the live game time, so a game pause holds it. `model` checks the
//! backend values and never repairs or computes a deadline of its own;
//! `layout` is the arithmetic half of `render` (centre points, font size,
//! outline), and the renderer turns it into elements.
//!
//! Blitz legacy number style (spec-aram-heal.md 7/9): ceil, plain seconds
//! under 60, four diagonal physical 1 px shadows.

use super::{anchor_map, lenient, lenient_list, unit_point, valid_rect};
use crate::minimap::{Geometry, GeometrySource, Rect};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const IDS: [&str; 4] = ["heal:1", "heal:2", "heal:3", "heal:4"];
pub const ASSUMPTION: &str = "wiki-beam-2.5s";
/// 2.5 s beam phase (wiki assumption) plus 90 s respawn from pickup. Used
/// only to check the backend value; the UI never creates a deadline.
pub const SPAWN_OFFSET: f64 = 92.5;
const TOLERANCE: f64 = 1e-9;
/// Blitz legacy colours: normal, gold below 30 s.
pub const COLOR_NORMAL: &str = "#E2E4E9";
pub const COLOR_GOLD: &str = "#F0BD69";
/// Font size: 5 % of the physical minimap width (a style target, not a
/// coordinate source).
const FONT_RATIO: f64 = 0.05;

/// Format after one ceil: under 60 plain seconds, otherwise m:ss without a
/// leading minute zero. The native source rounds before formatting, so a
/// remainder of 29.1 still shows "30" and 59.1 shows "1:00".
pub fn label_for(seconds: f64) -> String {
    if seconds < 60.0 {
        return format!("{seconds}");
    }
    let rest = seconds % 60.0;
    format!(
        "{}:{}{}",
        (seconds / 60.0).floor(),
        if rest < 10.0 { "0" } else { "" },
        rest
    )
}

/// The boundary 30 is strict: 30 stays normal, 29 is gold.
pub fn color_for(seconds: f64) -> &'static str {
    if seconds < 30.0 {
        COLOR_GOLD
    } else {
        COLOR_NORMAL
    }
}

/// The `relic-timers` snapshot fields the model reads.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelicSnapshot {
    #[serde(default, deserialize_with = "lenient")]
    pub schema_version: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub session_key: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub revision: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub status: Option<String>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub relics: Option<Vec<Option<RelicRow>>>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelicRow {
    #[serde(default, deserialize_with = "lenient")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub state: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub assumption: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub pickup_game_time: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub next_spawn_game_time: Option<f64>,
}

/// The `live` fields the model reads. No fallback to `mapId`: a missing or
/// mismatched `mapNumber` shows nothing.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealLive {
    #[serde(default, deserialize_with = "lenient")]
    pub in_game: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub map_number: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub map_id: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub session_key: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub game_time: Option<f64>,
}

/// One running relic countdown.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HealTimer {
    pub id: String,
    pub session_key: String,
    pub pickup_game_time: f64,
    pub next_spawn_game_time: f64,
    pub assumption: &'static str,
    pub remaining: f64,
    pub seconds: f64,
    pub label: String,
    pub color: &'static str,
}

/// One relic row to a model entry, or `None`. Fail closed: nothing is
/// repaired, and the UI computes no new deadline.
fn timer_from(row: &RelicRow, session_key: &str, game_time: f64) -> Option<HealTimer> {
    if row.state.as_deref() != Some("absent") || row.assumption.as_deref() != Some(ASSUMPTION) {
        return None;
    }
    let pickup = row.pickup_game_time.filter(|p| p.is_finite())?;
    let next = row.next_spawn_game_time.filter(|n| n.is_finite())?;
    if pickup < 0.0 || pickup > game_time {
        return None;
    }
    if (next - (pickup + SPAWN_OFFSET)).abs() > TOLERANCE {
        return None;
    }
    // Raw difference to game time. A game pause holds game time, so the
    // countdown holds too.
    let remaining = next - game_time;
    if !remaining.is_finite() || remaining <= 0.0 {
        return None;
    }
    let seconds = remaining.ceil();
    Some(HealTimer {
        id: row.id.clone().expect("only known ids reach here"),
        session_key: session_key.to_string(),
        pickup_game_time: pickup,
        next_spawn_game_time: next,
        assumption: ASSUMPTION,
        remaining,
        seconds,
        label: label_for(seconds),
        color: color_for(seconds),
    })
}

/// `AramHealTimers.model(snapshot, live)`. Session identity comes only from
/// `sessionKey`, never from game id, map or wall clock. A duplicate id is
/// contradictory: every row with that id is dropped. Output order is the
/// fixed id order.
pub fn model(snapshot: &RelicSnapshot, live: &HealLive) -> Vec<HealTimer> {
    let revision_ok = snapshot
        .revision
        .is_some_and(|r| r >= 0.0 && r.fract() == 0.0 && r <= 9_007_199_254_740_991.0);
    let Some(relics) = &snapshot.relics else {
        return Vec::new();
    };
    if snapshot.schema_version != Some(1.0)
        || snapshot.status.as_deref() != Some("tracking")
        || !revision_ok
    {
        return Vec::new();
    }
    // The live context: in game on Map12, map number equal to map id, a
    // session key and a game time.
    if live.in_game != Some(true) || live.map_number != Some(12.0) || live.map_id != live.map_number
    {
        return Vec::new();
    }
    let session_key = live.session_key.as_deref().filter(|k| !k.is_empty());
    let game_time = live.game_time.filter(|t| t.is_finite() && *t >= 0.0);
    let (Some(session_key), Some(game_time)) = (session_key, game_time) else {
        return Vec::new();
    };
    if snapshot.session_key.as_deref() != Some(session_key) {
        return Vec::new();
    }

    let mut by_id: BTreeMap<&str, Option<&RelicRow>> = BTreeMap::new();
    for row in relics.iter().flatten() {
        let Some(id) = row.id.as_deref().filter(|id| IDS.contains(id)) else {
            continue;
        };
        let duplicate = by_id.contains_key(id);
        by_id.insert(id, if duplicate { None } else { Some(row) });
    }
    IDS.iter()
        .filter_map(|id| by_id.get(id).copied().flatten())
        .filter_map(|row| timer_from(row, session_key, game_time))
        .collect()
}

/// A model row as the renderer receives it; wrong-typed fields read as absent
/// so a corrupt row fails the checks instead of failing a whole payload.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealTimerRow {
    #[serde(default, deserialize_with = "lenient")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub assumption: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub remaining: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub seconds: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub label: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub color: Option<String>,
}

impl From<&HealTimer> for HealTimerRow {
    fn from(timer: &HealTimer) -> Self {
        Self {
            id: Some(timer.id.clone()),
            assumption: Some(timer.assumption.to_string()),
            remaining: Some(timer.remaining),
            seconds: Some(timer.seconds),
            label: Some(timer.label.clone()),
            color: Some(timer.color.to_string()),
        }
    }
}

impl HealTimerRow {
    /// A corrupt row is never drawn; label and colour must match `seconds`
    /// exactly (one formatting source of truth).
    fn is_valid(&self) -> bool {
        if !self.id.as_deref().is_some_and(|id| IDS.contains(&id))
            || self.assumption.as_deref() != Some(ASSUMPTION)
        {
            return false;
        }
        let (Some(remaining), Some(seconds)) = (self.remaining, self.seconds) else {
            return false;
        };
        if !remaining.is_finite() || remaining <= 0.0 {
            return false;
        }
        // Number.isSafeInteger(seconds) && seconds > 0
        if seconds.fract() != 0.0 || seconds <= 0.0 || seconds > 9_007_199_254_740_991.0 {
            return false;
        }
        if remaining.ceil() != seconds {
            return false;
        }
        self.label.as_deref() == Some(label_for(seconds).as_str())
            && self.color.as_deref() == Some(color_for(seconds))
    }
}

/// The geometry fields the view reads. Anchors stay raw because each one is
/// checked when it is used.
#[derive(Deserialize, Clone, Debug, Default)]
pub struct RelicGeometry {
    #[serde(default, deserialize_with = "lenient")]
    pub source: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub physical: Option<Rect>,
    #[serde(default, deserialize_with = "lenient")]
    pub css: Option<Rect>,
    #[serde(default, deserialize_with = "anchor_map")]
    pub anchors: Option<BTreeMap<String, Value>>,
}

impl From<&Geometry> for RelicGeometry {
    fn from(geometry: &Geometry) -> Self {
        Self {
            source: Some(
                match geometry.source {
                    GeometrySource::User => "user",
                    GeometrySource::Measured => "measured",
                    GeometrySource::Formula => "formula",
                }
                .to_string(),
            ),
            physical: Some(geometry.physical),
            css: Some(geometry.css),
            anchors: Some(
                geometry
                    .anchors
                    .iter()
                    .map(|(key, point)| (key.clone(), serde_json::to_value(point).unwrap()))
                    .collect(),
            ),
        }
    }
}

/// What the geometry yields for drawing: the css rect, the valid anchors and
/// the sizes in css px.
#[derive(Clone, Debug, PartialEq)]
pub struct HealView {
    pub css: Rect,
    pub anchors: BTreeMap<String, crate::minimap::Point>,
    pub font_px: f64,
    /// One physical pixel in css px, the offset of every outline shadow.
    pub outline: f64,
}

/// Geometry to draw measures, or `None`. Only measured or user sources
/// qualify; formula or missing geometry never yields relic positions.
pub fn view_from(geometry: &RelicGeometry) -> Option<HealView> {
    if !matches!(geometry.source.as_deref(), Some("user" | "measured")) {
        return None;
    }
    let (physical, css) = (geometry.physical?, geometry.css?);
    let anchors = geometry.anchors.as_ref()?;
    if !valid_rect(&physical) || !valid_rect(&css) {
        return None;
    }
    // css is client-local and already divided by dpi. DPI is used only for
    // physical font and outline units; both axes must give the same ratio.
    let dpi = physical.width / css.width;
    let dpi_y = physical.height / css.height;
    if !dpi.is_finite() || dpi <= 0.0 || !dpi_y.is_finite() || (dpi - dpi_y).abs() > TOLERANCE {
        return None;
    }
    // Native rounding to whole physical pixels before css scaling. No clamp.
    let font_px = (FONT_RATIO * physical.width).round() / dpi;
    if !font_px.is_finite() || font_px <= 0.0 {
        return None;
    }
    // Only the anchors that are usable points survive; the JS checks the same
    // conditions when it looks an id up, so an invalid one drops only its id.
    let anchors = anchors
        .iter()
        .filter_map(|(id, value)| unit_point(value).map(|point| (id.clone(), point)))
        .collect();
    Some(HealView {
        css,
        anchors,
        font_px,
        outline: 1.0 / dpi,
    })
}

/// One countdown ready to draw: a centre point and the style numbers. The
/// four shadow offsets are the diagonal physical pixels (blur 0, black), in
/// the order top-left, top-right, bottom-left, bottom-right.
#[derive(Clone, Debug, PartialEq)]
pub struct HealSpan {
    pub id: String,
    pub label: String,
    pub color: String,
    pub left: f64,
    pub top: f64,
    pub transform: &'static str,
    pub font_px: f64,
    pub shadow: [[f64; 2]; 4],
}

/// Four diagonal shadows, each 1 physical pixel (css offset 1/dpi). No text
/// stroke and no eight-way shadow.
pub fn outline_shadow(outline: f64) -> [[f64; 2]; 4] {
    let (n, p) = (-outline, outline);
    [[n, n], [p, n], [n, p], [p, p]]
}

/// The drawable timers: valid rows in the fixed id order, with an anchor in
/// the view. A duplicate id drops every row of that id. Without a view
/// nothing is drawn.
pub fn drawables(timers: &[HealTimerRow], view: Option<&HealView>) -> Vec<HealSpan> {
    let Some(view) = view else {
        return Vec::new();
    };
    let mut seen: BTreeMap<&str, Option<&HealTimerRow>> = BTreeMap::new();
    for timer in timers {
        let Some(id) = timer.id.as_deref().filter(|id| IDS.contains(id)) else {
            continue;
        };
        let duplicate = seen.contains_key(id);
        seen.insert(id, if duplicate { None } else { Some(timer) });
    }
    let shadow = outline_shadow(view.outline);
    let mut out = Vec::new();
    for id in IDS {
        let Some(Some(timer)) = seen.get(id) else {
            continue;
        };
        if !timer.is_valid() {
            continue;
        }
        // Centre point taken directly from the normalised anchor. No +12, no
        // 280-px offset, no mirroring.
        let Some(point) = view.anchors.get(id) else {
            continue;
        };
        out.push(HealSpan {
            id: id.to_string(),
            label: timer.label.clone().expect("valid rows carry a label"),
            color: timer.color.clone().expect("valid rows carry a colour"),
            left: view.css.x + point.x * view.css.width,
            top: view.css.y + point.y * view.css.height,
            transform: "translate(-50%, -50%)",
            font_px: view.font_px,
            shadow,
        });
    }
    out
}

/// The arithmetic of `AramHealTimers.render`. An empty result means the host
/// is hidden.
pub fn layout(timers: &[HealTimerRow], geometry: &RelicGeometry) -> Vec<HealSpan> {
    drawables(timers, view_from(geometry).as_ref())
}
