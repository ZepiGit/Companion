//! Inhibitor timers for the minimap, ported from `ui/inhibitor-timers.js`.
//!
//! `model` is pure: game time is an argument and every deadline is Riot
//! EventTime + 300 s on both maps. Team and lane come from the backend
//! normaliser (`inhibTeam` / `inhibLane`); the raw `inhib` field is never
//! read. `spans` is the arithmetic half of `render`: where each label sits and
//! how big it is, from a geometry as delivered by `minimap::resolve_geometry`
//! (css px, client local, flip/DPI/GlobalScale already applied). Turning the
//! spans into elements is the renderer's job.

use super::{anchor_map, lenient, lenient_list, unit_point, valid_rect};
use crate::minimap::{project_anchor280, Anchor280, Geometry, Rect, INHIBITOR_ANCHORS_280};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Every deadline is the Riot event time plus 300 s on both maps.
pub const DURATION_S: f64 = 300.0;
const TEAMS: [&str; 2] = ["ORDER", "CHAOS"];
const LANES: [&str; 3] = ["top", "mid", "bot"];
/// Stable output order: ORDER top/mid/bot, then CHAOS top/mid/bot.
pub const KEYS: [&str; 6] = [
    "ORDER:top",
    "ORDER:mid",
    "ORDER:bot",
    "CHAOS:top",
    "CHAOS:mid",
    "CHAOS:bot",
];
/// OP.GG text outline: eight directions, blur 0.
pub const SHADOW_DIRS: [[f64; 2]; 8] = [
    [-1.0, -1.0],
    [0.0, -1.0],
    [1.0, -1.0],
    [1.0, 0.0],
    [1.0, 1.0],
    [0.0, 1.0],
    [-1.0, 1.0],
    [-1.0, 0.0],
];

/// Anchor keys match the calibrations of `ui/minimap-timers.js`:
/// T1 = ORDER, T2 = CHAOS, L/C/R = top/mid/bot.
fn anchor_key(team: &str, lane: &str) -> String {
    let team = if team == "ORDER" { "T1" } else { "T2" };
    let lane = match lane {
        "top" => "L",
        "mid" => "C",
        _ => "R",
    };
    format!("inhib:{team}:{lane}")
}

/// The `live` fields the model reads. `mapNumber` is the raw map approval;
/// there is no fallback to an LCU map.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct InhibitorLive {
    #[serde(default, deserialize_with = "lenient")]
    pub in_game: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub map_number: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub map_id: Option<f64>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub events: Option<Vec<Option<InhibitorEvent>>>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct InhibitorEvent {
    #[serde(default, deserialize_with = "lenient")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub time: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub inhib_team: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub inhib_lane: Option<String>,
}

/// One running inhibitor countdown.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InhibitorTimer {
    pub key: String,
    pub team: String,
    pub lane: String,
    pub map_id: u8,
    pub anchor_key: String,
    pub expires_at_game_time: f64,
    pub remaining: f64,
    pub label: String,
}

/// m:ss without a leading zero on minutes. `remaining > 0` guarantees
/// seconds >= 1, so it never shows 0:00.
fn format_label(remaining: f64) -> String {
    let seconds = remaining.ceil();
    format!(
        "{}:{:02}",
        (seconds / 60.0).floor(),
        (seconds % 60.0) as i64
    )
}

#[derive(Clone, Copy)]
struct Latest {
    time: f64,
    respawn: bool,
}

/// `InhibitorTimers.model(live, nowGameTime)`. Only a numeric `mapNumber`
/// selects the map, and it must match `mapId`. Per canonical team:lane the
/// event with the latest time wins, regardless of array order, raw alias or
/// event id; on a tie, respawn wins (the conservative choice).
pub fn model(live: &InhibitorLive, now_game_time: f64) -> Vec<InhibitorTimer> {
    if !now_game_time.is_finite() || now_game_time < 0.0 {
        return Vec::new();
    }
    let Some(events) = &live.events else {
        return Vec::new();
    };
    if live.in_game != Some(true) {
        return Vec::new();
    }
    let map = match live.map_number {
        Some(n) if n == 11.0 || n == 12.0 => n as u8,
        _ => return Vec::new(),
    };
    if live.map_id != live.map_number {
        return Vec::new();
    }

    let mut latest: BTreeMap<String, Latest> = BTreeMap::new();
    for event in events.iter().flatten() {
        let respawn = event.name.as_deref() == Some("InhibRespawned");
        if !respawn && event.name.as_deref() != Some("InhibKilled") {
            continue;
        }
        let Some(time) = event
            .time
            .filter(|t| t.is_finite() && *t >= 0.0 && *t <= now_game_time)
        else {
            continue;
        };
        let (Some(team), Some(lane)) = (event.inhib_team.as_deref(), event.inhib_lane.as_deref())
        else {
            continue;
        };
        if !TEAMS.contains(&team) || !LANES.contains(&lane) {
            continue;
        }
        if map == 12 && lane != "mid" {
            continue;
        }
        let candidate = Latest { time, respawn };
        let replace = match latest.get(&format!("{team}:{lane}")) {
            None => true,
            Some(prev) => time > prev.time || (time == prev.time && respawn && !prev.respawn),
        };
        if replace {
            latest.insert(format!("{team}:{lane}"), candidate);
        }
    }

    let mut timers = Vec::new();
    for key in KEYS {
        let Some(last) = latest.get(key) else {
            continue;
        };
        if last.respawn {
            continue;
        }
        let expires_at_game_time = last.time + DURATION_S;
        let remaining = expires_at_game_time - now_game_time;
        if !expires_at_game_time.is_finite() || !remaining.is_finite() || remaining <= 0.0 {
            continue;
        }
        let (team, lane) = key.split_once(':').expect("keys are team:lane");
        timers.push(InhibitorTimer {
            key: key.to_string(),
            team: team.to_string(),
            lane: lane.to_string(),
            map_id: map,
            anchor_key: anchor_key(team, lane),
            expires_at_game_time,
            remaining,
            label: format_label(remaining),
        });
    }
    timers
}

/// A model row as the renderer receives it. Wrong-typed fields read as absent
/// so a corrupt row fails `is_valid` instead of failing a whole payload.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct InhibitorTimerRow {
    #[serde(default, deserialize_with = "lenient")]
    pub key: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub map_id: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub anchor_key: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub remaining: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub label: Option<String>,
}

impl From<&InhibitorTimer> for InhibitorTimerRow {
    fn from(timer: &InhibitorTimer) -> Self {
        Self {
            key: Some(timer.key.clone()),
            map_id: Some(f64::from(timer.map_id)),
            anchor_key: Some(timer.anchor_key.clone()),
            remaining: Some(timer.remaining),
            label: Some(timer.label.clone()),
        }
    }
}

impl InhibitorTimerRow {
    /// A corrupt row is never drawn.
    fn is_valid(&self) -> bool {
        self.key.as_deref().is_some_and(|k| KEYS.contains(&k))
            && matches!(self.map_id, Some(m) if m == 11.0 || m == 12.0)
            && self.anchor_key.is_some()
            && self.remaining.is_some_and(|r| r.is_finite() && r > 0.0)
            && self.label.as_deref().is_some_and(|l| !l.is_empty())
    }
}

/// The geometry fields the placement reads: the css rect and the normalised
/// anchors. Anchors stay raw because each one is checked when it is used.
#[derive(Deserialize, Clone, Debug, Default)]
pub struct PlacementGeometry {
    #[serde(default, deserialize_with = "lenient")]
    pub css: Option<Rect>,
    #[serde(default, deserialize_with = "anchor_map")]
    pub anchors: Option<BTreeMap<String, Value>>,
}

impl From<&Geometry> for PlacementGeometry {
    fn from(geometry: &Geometry) -> Self {
        Self {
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

/// Where one label sits, in css px inside the host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub left: f64,
    pub top: f64,
    /// Only the Map11 text box carries its own width.
    pub width: Option<f64>,
    pub transform: &'static str,
}

fn table_anchor(key: &str) -> Option<&'static Anchor280> {
    INHIBITOR_ANCHORS_280
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, anchor)| anchor)
}

/// Timer position in css px inside the host. Point anchors (user or Map12
/// measure points) win and mark the centre. Without a point, only Map11 falls
/// back to the OP.GG 280-unit text box (`top` is its upper edge). Otherwise
/// `None`, no substitute.
pub fn placement(
    key: &str,
    anchor_key: &str,
    map_id: f64,
    geometry: &PlacementGeometry,
    css: &Rect,
) -> Option<Placement> {
    let point = geometry
        .anchors
        .as_ref()
        .and_then(|anchors| anchors.get(anchor_key))
        .and_then(unit_point);
    if let Some(point) = point {
        return Some(Placement {
            left: css.x + point.x * css.width,
            top: css.y + point.y * css.height,
            width: None,
            transform: "translate(-50%, -50%)",
        });
    }
    if map_id != 11.0 {
        return None;
    }
    let boxed = project_anchor280(css, table_anchor(key)?)?;
    Some(Placement {
        left: boxed.center_x,
        top: boxed.top,
        width: Some(boxed.width),
        transform: "translateX(-50%)",
    })
}

/// One label ready to draw. `shadow` are the eight zero-blur offsets in css
/// px, in the OP.GG order of [`SHADOW_DIRS`]; the colour is `#1c1c1f`.
#[derive(Clone, Debug, PartialEq)]
pub struct InhibitorSpan {
    pub key: String,
    pub label: String,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub transform: &'static str,
    pub font_px: f64,
    pub shadow: [[f64; 2]; 8],
}

/// The arithmetic of `InhibitorTimers.render`: one span per valid row, the
/// first row of a key wins, rows without a placement are dropped. An empty
/// result means the host is hidden.
pub fn spans(timers: &[InhibitorTimerRow], geometry: &PlacementGeometry) -> Vec<InhibitorSpan> {
    let Some(css) = geometry.css.filter(valid_rect) else {
        return Vec::new();
    };
    let q = css.width / 280.0;
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for timer in timers {
        if !timer.is_valid() {
            continue;
        }
        let key = timer.key.as_deref().expect("valid rows carry a key");
        if seen.contains(&key) {
            continue;
        }
        let anchor_key = timer
            .anchor_key
            .as_deref()
            .expect("valid rows carry an anchor");
        let map_id = timer.map_id.expect("valid rows carry a map");
        let Some(pos) = placement(key, anchor_key, map_id, geometry, &css) else {
            continue;
        };
        seen.push(key);
        out.push(InhibitorSpan {
            key: key.to_string(),
            label: timer.label.clone().expect("valid rows carry a label"),
            left: pos.left,
            top: pos.top,
            width: pos.width.unwrap_or(24.0 * q),
            transform: pos.transform,
            font_px: 10.0 * q,
            shadow: SHADOW_DIRS.map(|[dx, dy]| [dx * q, dy * q]),
        });
    }
    out
}
