//! The timeline panel (`#timers`) of `ui/overlay.js`: the rows of
//! [`timers::timer_rows_data`] (dragon, baron, respawns) and of
//! [`inhibitors::model`] merged and laid out on the time axis.
//!
//! The row model is [`build`]; it owns what `timerRowsData`, `renderTimers`,
//! `axisGeom`, `axisY` and `placeEvents` of the overlay decide: which rows the
//! two groups contribute, which are events (a row) and which stay a quiet
//! marker, where each one sits for the window height, and the texts. The
//! shell only draws the result. Time has no clock here: every countdown is
//! computed against the `gameTime` of the payload, exactly as the JS does, so
//! it moves with the `live` events and not with the frames.
//!
//! A group is a switch plus a hold key; the shell decides both and hands the
//! result in (`timers_open`, `inhibitors_open`). For the inhibitor group that
//! decision also covers the age of the evidence; the rest of its evidence
//! (session, foreground, map, clock direction) is judged here, with the same
//! checks as `liveEvidenceAllowed` and `inhibContextAllowed`.

use super::{
    inhibitors::{self, InhibitorLive},
    js_safe_integer,
    timers::{self, TimerLive, TimerRow, BRIDGE_QUEUES, SR_QUEUES},
};
use crate::i18n::{t, Lang};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::cmp::Ordering;

/// The modes with a two-team objective model (`TIMER_MODES`). Arena and the
/// special modes would distort the death colours, so the panel is off there.
const TIMER_MODES: [&str; 3] = ["CLASSIC", "ARAM", "KIWI"];

/// `AXIS` of the JS: the reference height, the axis height and row height at
/// that reference, and the countdown the top of the axis stands for (the baron
/// respawn).
const REFERENCE_HEIGHT: f64 = 1080.0;
const AXIS_HEIGHT: f64 = 561.0;
const ROW_HEIGHT: f64 = 26.0;
const GAP: f64 = 4.0;
const HORIZON_S: f64 = 360.0;
/// A row opens for an objective at 30 s and below.
const EVENT_S: f64 = 30.0;
/// `.tmx { width: 250px }`.
pub const AXIS_WIDTH: f64 = 250.0;

/// How a row is tinted: `""`, `soon`, `ally` or `enemy` in the JS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Soon,
    Ally,
    Enemy,
}

impl Tone {
    /// The class name the JS puts on the row and its marker.
    pub fn class(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Soon => "soon",
            Self::Ally => "ally",
            Self::Enemy => "enemy",
        }
    }

    fn of(class: &str) -> Self {
        match class {
            "soon" => Self::Soon,
            "ally" => Self::Ally,
            "enemy" => Self::Enemy,
            _ => Self::Plain,
        }
    }
}

/// A marker with its short label next to it: time and upper-cased name.
#[derive(Clone, Debug, PartialEq)]
pub struct Quiet {
    /// The marker's `top` on the axis, px.
    pub y: f64,
    pub text: String,
}

/// An opened row: a death timer or an objective at 30 s and below.
#[derive(Clone, Debug, PartialEq)]
pub struct EventRow {
    pub tone: Tone,
    pub label: String,
    pub value: String,
    /// The row's `top` and `height`, px.
    pub y: f64,
    pub height: f64,
    /// The marker's `top`: the middle of the row.
    pub mark_y: f64,
}

/// The axis as `renderTimers` builds it. `quiets` and `events` come in the
/// order the JS appends them: both sorted by remaining time, soonest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub height: f64,
    /// The three grid ticks at a quarter, a half and three quarters.
    pub grid: [f64; 3],
    pub now_label: String,
    pub quiets: Vec<Quiet>,
    pub events: Vec<EventRow>,
}

impl Axis {
    /// The panel's measured size, the `offsetWidth`/`offsetHeight` of `#timers`:
    /// the axis alone (rows and the "now" label hang outside its box).
    pub fn size(&self) -> (f64, f64) {
        (AXIS_WIDTH, self.height)
    }
}

/// `None` while the panel is hidden (`box.hidden = true`).
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    pub axis: Option<Axis>,
}

/// What one frame builds the timeline from.
#[derive(Clone, Copy, Debug)]
pub struct TimelineInput<'a> {
    /// The latest `live` payload.
    pub live: Option<&'a Value>,
    /// Master switch, `timers_v1` and the timers hold are open.
    pub timers_open: bool,
    /// Master switch, `inhibitors_v1`, the inhibitors hold and the evidence
    /// age are open.
    pub inhibitors_open: bool,
    /// The game clock of this session ran backwards at the last event, see
    /// [`clock_ran_backwards`].
    pub clock_backwards: bool,
    pub lang: Lang,
    /// `window.innerHeight`: the axis scales with it.
    pub view_height: f64,
}

/// One row before it is split into quiet and event.
struct Row {
    tone: Tone,
    label: String,
    value: String,
    remaining: f64,
    death: bool,
}

impl Row {
    /// `isEvent`: an event needs a decision now, everything else is state.
    fn is_event(&self) -> bool {
        self.death || self.remaining <= EVENT_S
    }
}

/// The timeline for one frame (`renderTimers`).
pub fn build(input: &TimelineInput<'_>) -> Timeline {
    let hidden = Timeline { axis: None };
    let Some(live) = input.live else {
        return hidden;
    };
    let Some(p) = live.as_object() else {
        return hidden;
    };
    let in_game = p.get("inGame").is_some_and(js_truthy);
    let in_mode = p
        .get("gameMode")
        .and_then(Value::as_str)
        .is_some_and(|mode| TIMER_MODES.contains(&mode));
    if !in_game || !in_mode {
        return hidden;
    }

    let rows = rows_of(live, p, input);
    if rows.is_empty() {
        return hidden;
    }

    let geometry = Geometry::of(input.view_height);
    let mut events: Vec<&Row> = rows.iter().filter(|row| row.is_event()).collect();
    let mut quiets: Vec<&Row> = rows.iter().filter(|row| !row.is_event()).collect();
    // Stable, like the JS sort: equal remaining times keep the row order.
    events.sort_by(|a, b| by_remaining(a, b));
    quiets.sort_by(|a, b| by_remaining(a, b));

    let height = geometry.height;
    Timeline {
        axis: Some(Axis {
            height,
            grid: [0.25, 0.5, 0.75].map(|fraction| js_round(height * fraction)),
            now_label: t("overlay.timers.now", input.lang).into_owned(),
            quiets: quiets
                .iter()
                .map(|row| Quiet {
                    y: axis_y(row.remaining, height),
                    text: format!("{} {}", row.value, row.label.to_uppercase()),
                })
                .collect(),
            events: place_events(&events, &geometry),
        }),
    }
}

/// `timerRowsData` of ui/overlay.js: the objectives, then the inhibitors,
/// then the deaths. The separator the JS inserts is dropped by `renderTimers`,
/// so it never reaches the axis.
fn rows_of(live: &Value, p: &Map<String, Value>, input: &TimelineInput<'_>) -> Vec<Row> {
    let mut objectives = Vec::new();
    let mut deaths = Vec::new();
    if input.timers_open {
        let timer_live = TimerLive::deserialize(live).unwrap_or_default();
        for row in timers::timer_rows_data(&timer_live, false) {
            match row {
                TimerRow::Objective(row) => objectives.push(Row {
                    tone: Tone::of(row.cls),
                    label: t(row.label_key, input.lang).into_owned(),
                    value: row.val,
                    remaining: row.rem,
                    death: false,
                }),
                TimerRow::Death(row) => deaths.push(Row {
                    tone: Tone::of(row.cls),
                    label: row.lbl,
                    value: row.val,
                    remaining: row.rem,
                    death: true,
                }),
                TimerRow::Separator(_) => {}
            }
        }
    }
    if input.inhibitors_open {
        objectives.extend(inhibitor_rows(live, p, input));
    }
    objectives.extend(deaths);
    objectives
}

/// The inhibitor rows: the model, behind the same evidence and map gates the
/// minimap layer uses (`inhibitorTimers`).
fn inhibitor_rows(live: &Value, p: &Map<String, Value>, input: &TimelineInput<'_>) -> Vec<Row> {
    if !evidence_allowed(p, input.clock_backwards) || !context_allowed(p) {
        return Vec::new();
    }
    let Some(now) = p.get("gameTime").and_then(Value::as_f64) else {
        return Vec::new();
    };
    let inhibitor_live = InhibitorLive::deserialize(live).unwrap_or_default();
    inhibitors::model(&inhibitor_live, now)
        .into_iter()
        .map(|timer| {
            let team = t(
                if timer.team == "ORDER" {
                    "minimap.blue"
                } else {
                    "minimap.red"
                },
                input.lang,
            );
            let lane_key = format!("overlay.timer.lane.{}", timer.lane);
            let lane = t(&lane_key, input.lang);
            Row {
                tone: if timer.remaining <= EVENT_S {
                    Tone::Soon
                } else {
                    Tone::Plain
                },
                label: format!("{} {team} {lane}", t("minimap.inhibitor", input.lang)),
                value: timer.label,
                remaining: timer.remaining,
                death: false,
            }
        })
        .collect()
}

/// `liveEvidenceAllowed` without the parts the shell decides (master switch,
/// age of the evidence): a running game with a session and a game id, a usable
/// game time, the game in the foreground and a clock that did not run
/// backwards.
pub(crate) fn evidence_allowed(p: &Map<String, Value>, clock_backwards: bool) -> bool {
    p.get("inGame") == Some(&Value::Bool(true))
        && p.get("sessionKey")
            .and_then(Value::as_str)
            .is_some_and(|key| !key.is_empty())
        && p.get("gameId")
            .and_then(js_safe_integer)
            .is_some_and(|id| id > 0)
        && p.get("gameTime")
            .and_then(Value::as_f64)
            .is_some_and(|time| time >= 0.0)
        && p.get("hud")
            .and_then(|hud| hud.get("gameForeground"))
            .is_some_and(|foreground| foreground == &Value::Bool(true))
        && !clock_backwards
}

/// `liveMapAllowed`: only a numeric `mapNumber` equal to `mapId` selects a
/// map; there is no fallback.
pub(crate) fn map_allowed(p: &Map<String, Value>, map: f64) -> bool {
    let number = |key: &str| p.get(key).filter(|v| v.is_number()).and_then(Value::as_f64);
    number("mapNumber") == Some(map) && number("mapId") == Some(map)
}

/// `inhibContextAllowed`: the Rift queues on the default terrain, or the
/// bridge map's heal context.
pub(crate) fn context_allowed(p: &Map<String, Value>) -> bool {
    let mode = p.get("gameMode").and_then(Value::as_str);
    let queue = p
        .get("queueId")
        .filter(|v| v.is_number())
        .and_then(Value::as_f64);
    let default_terrain = p.get("mapTerrain").and_then(Value::as_str) == Some("Default");
    if map_allowed(p, 11.0) {
        return mode == Some("CLASSIC")
            && queue.is_some_and(|q| SR_QUEUES.contains(&q))
            && default_terrain;
    }
    map_allowed(p, 12.0)
        && matches!(mode, Some("ARAM" | "KIWI"))
        && queue.is_some_and(|q| BRIDGE_QUEUES.contains(&q))
        && default_terrain
}

/// `axisGeom`: the axis, the row and the gap scale with the window height,
/// down to a floor.
struct Geometry {
    height: f64,
    row_height: f64,
    gap: f64,
}

impl Geometry {
    fn of(view_height: f64) -> Self {
        let scale = view_height / REFERENCE_HEIGHT;
        Self {
            height: js_round(AXIS_HEIGHT * scale).max(180.0),
            row_height: js_round(ROW_HEIGHT * scale).max(20.0),
            gap: js_round(GAP * scale).max(3.0),
        }
    }
}

/// `axisY`: 0 s at the bottom, the horizon at the top.
fn axis_y(remaining: f64, height: f64) -> f64 {
    let fraction = remaining.clamp(0.0, HORIZON_S) / HORIZON_S;
    js_round(height * (1.0 - fraction))
}

/// `placeEvents`: event rows stack from the bottom up so several deaths do not
/// overlap. The marker stays at the middle of the row, and the gap applies
/// between two rows only.
fn place_events(events: &[&Row], geometry: &Geometry) -> Vec<EventRow> {
    let mut floor = geometry.height;
    events
        .iter()
        .map(|row| {
            let y = axis_y(row.remaining, geometry.height)
                .min(floor - geometry.row_height)
                .max(0.0);
            floor = y - geometry.gap;
            EventRow {
                tone: row.tone,
                label: row.label.clone(),
                value: row.value.clone(),
                y,
                height: geometry.row_height,
                mark_y: y + js_round(geometry.row_height / 2.0),
            }
        })
        .collect()
}

fn by_remaining(a: &Row, b: &Row) -> Ordering {
    a.remaining.total_cmp(&b.remaining)
}

/// The check the `live` listener makes when an event arrives: within one
/// session the game clock never runs backwards, and a payload whose clock does
/// is not evidence. The shell keeps the result with the payload, because the
/// JS decides it at the event and not at the next frame.
pub fn clock_ran_backwards(previous: Option<&Value>, next: Option<&Value>) -> bool {
    let (Some(previous), Some(next)) = (previous, next) else {
        return false;
    };
    if !js_truthy(previous) || !js_truthy(next) {
        return false;
    }
    let (before, after) = (previous.get("gameTime"), next.get("gameTime"));
    let finite = |value: Option<&Value>| value.filter(|v| v.is_number()).and_then(Value::as_f64);
    strict_equals(previous.get("sessionKey"), next.get("sessionKey"))
        && matches!((finite(before), finite(after)), (Some(before), Some(after)) if after < before)
}

/// JS `===` on two properties, absent meaning `undefined`. Arrays and objects
/// are never equal: two payloads never share one.
fn strict_equals(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Null), Some(Value::Null)) => true,
        (Some(Value::Bool(a)), Some(Value::Bool(b))) => a == b,
        (Some(Value::String(a)), Some(Value::String(b))) => a == b,
        (Some(Value::Number(a)), Some(Value::Number(b))) => a.as_f64() == b.as_f64(),
        _ => false,
    }
}

/// JS truthiness of a parsed payload value.
pub(crate) fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JS `Math.round`: halves go up, also at the last bit below a half.
fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}
