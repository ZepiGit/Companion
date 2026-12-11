//! Static jungle route from `ui/jungle-route.js` (`admitLive` :82,
//! `validateResponse` :119, `computePoints` :303).
//!
//! The route is a static public recommendation. This module never claims a camp
//! is cleared, computes no remaining time and never recolours a step. It holds
//! the pure decisions: whether a live snapshot may see a route
//! ([`admit`]), whether a backend response is usable
//! ([`validate_response`]), where the camps land on the minimap
//! ([`compute_points`]), the controller that asks for the route once per
//! session and keeps it until its evidence or its time runs out
//! ([`Controller`], the `create` of the script), and what the panel and the
//! minimap path show for the controller's snapshot ([`view`], the `render` of
//! the script). The shell supplies the clocks, the gates and the host call.
//!
//! Camp positions are the original Riot locators (CommunityDragon 16.20,
//! map11.bin.json), identical to ui/minimap-timers.js:67-86. Keys are Blitz
//! camp ids. The id has no `jungle:` prefix; the profile anchor is `jungle:${id}`.
//! Camp ids 6 and 12 are absent because they are not used.

use serde_json::{Map, Value};

use super::minimap_layer::{self, Calibrations, Origin};
use super::timeline;
use crate::i18n::{t, Lang};
use crate::minimap::MAP11_WORLD_SIZE;

const SOURCE: &str = "blitz-junglePaths";
/// How old the live evidence may be on either clock (`TTL_MS`).
const TTL_MS: f64 = 1200.0;
/// How long after its last step a route stays (`TIMEOUT_GRACE_S`).
const TIMEOUT_GRACE_S: f64 = 45.0;
#[cfg(any(test, feature = "test-support"))]
const ORANGE: &str = "rgba(255,148,23,0.47058823529411764)";
#[cfg(any(test, feature = "test-support"))]
const WHITE: &str = "rgba(255,255,255,0.47058823529411764)";

/// One camp locator: the Riot id, world position and the i18n label key.
struct Camp {
    id: &'static str,
    x: f64,
    z: f64,
    label_key: &'static str,
}

/// The twelve camps, in the order `CAMP_ROWS` declares them.
const CAMPS: &[(i32, Camp)] = &[
    (
        1,
        Camp {
            id: "OrderBlueBuff1",
            x: 3821.488525,
            z: 7901.054199,
            label_key: "minimap.blueBuff",
        },
    ),
    (
        2,
        Camp {
            id: "OrderWolves1",
            x: 3780.627930,
            z: 6443.983887,
            label_key: "minimap.wolves",
        },
    ),
    (
        3,
        Camp {
            id: "OrderVultures1",
            x: 6706.678223,
            z: 5521.043945,
            label_key: "minimap.raptors",
        },
    ),
    (
        4,
        Camp {
            id: "OrderRedBuff1",
            x: 7765.244141,
            z: 4020.187012,
            label_key: "minimap.redBuff",
        },
    ),
    (
        5,
        Camp {
            id: "OrderGolems1",
            x: 8482.470703,
            z: 2705.947998,
            label_key: "minimap.krugs",
        },
    ),
    (
        7,
        Camp {
            id: "ChaosBlueBuff1",
            x: 11031.728516,
            z: 6990.844238,
            label_key: "minimap.blueBuff",
        },
    ),
    (
        8,
        Camp {
            id: "ChaosWolves1",
            x: 11008.152344,
            z: 8387.408203,
            label_key: "minimap.wolves",
        },
    ),
    (
        9,
        Camp {
            id: "ChaosVultures1",
            x: 7986.997070,
            z: 9471.388672,
            label_key: "minimap.raptors",
        },
    ),
    (
        10,
        Camp {
            id: "ChaosRedBuff1",
            x: 7101.869141,
            z: 10900.546875,
            label_key: "minimap.redBuff",
        },
    ),
    (
        11,
        Camp {
            id: "ChaosGolems1",
            x: 6317.092285,
            z: 12146.458008,
            label_key: "minimap.krugs",
        },
    ),
    (
        13,
        Camp {
            id: "OrderOwlBear",
            x: 2110.627930,
            z: 8450.984375,
            label_key: "minimap.gromp",
        },
    ),
    (
        14,
        Camp {
            id: "ChaosOwlBear",
            x: 12703.628906,
            z: 6443.983887,
            label_key: "minimap.gromp",
        },
    ),
];

fn camp(id: i32) -> Option<&'static Camp> {
    CAMPS
        .iter()
        .find(|(camp_id, _)| *camp_id == id)
        .map(|(_, camp)| camp)
}

fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

/// A champion key the live client would actually send: 1 to 64 ASCII letters or digits.
fn valid_champion(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64 && value.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// A fetch time `Date` can represent. Anything else would throw in `toISOString`.
fn fetched_at_ok(n: f64) -> bool {
    // Number.isSafeInteger: the integer must survive a round trip through f64.
    // `toISOString` throws past MAX_DATE_MS, so a fetch time above it is rejected.
    n.is_finite()
        && (0.0..=crate::profile_history::time::MAX_DATE_MS).contains(&n)
        && n.fract() == 0.0
        && (n as i64) as f64 == n
}

fn valid_fetched_at(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| fetched_at_ok(*n))
}

/// ui/jungle-route.js `admitLive`. `need_observed` is true for the controller,
/// which needs the source time for its intake ledger, and false for the
/// renderer, which has no clock of its own. Returns the admitted identity or
/// `None`. An unknown team is not red: only exactly `ORDER` or `CHAOS`.
fn admit(live: &Value, need_observed: bool) -> Option<Admitted> {
    let live = live.as_object()?;
    if live.get("inGame") != Some(&Value::Bool(true)) {
        return None;
    }
    let session = live
        .get("sessionKey")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let game_time = finite(live.get("gameTime")?)?;
    if game_time < 0.0 {
        return None;
    }
    // Only a real number 11 that matches mapId. Neither mapId nor mode stands in.
    let map_number = live.get("mapNumber").and_then(Value::as_i64)?;
    let map_id = live.get("mapId").and_then(Value::as_i64)?;
    if map_number != 11 || map_id != map_number {
        return None;
    }
    if let Some(events) = live.get("events") {
        if !events.is_null() {
            let events = events.as_array()?;
            for event in events {
                if event
                    .as_object()
                    .and_then(|e| e.get("name"))
                    .and_then(Value::as_str)
                    == Some("GameEnd")
                {
                    return None;
                }
            }
        }
    }
    let players = live.get("players")?.as_array()?;
    let mut me: Option<&Map<String, Value>> = None;
    let mut count = 0;
    for player in players {
        if let Some(obj) = player.as_object() {
            if obj.get("isMe") == Some(&Value::Bool(true)) {
                me = Some(obj);
                count += 1;
            }
        }
    }
    if count != 1 {
        return None;
    }
    let me = me?;
    let player_key = me
        .get("key")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let champion = me
        .get("championKey")
        .and_then(Value::as_str)
        .filter(|s| valid_champion(s))?;
    let side = match me.get("team").and_then(Value::as_str) {
        Some("ORDER") => "blue",
        Some("CHAOS") => "red",
        _ => return None,
    };
    // Smite is the evidence. The jungle position is not required. The raw spell
    // key is matched case-sensitively, only for the local player.
    let spells = me.get("spells")?.as_array()?;
    if spells.len() != 2
        || !spells.iter().any(|s| {
            s.as_str()
                .is_some_and(|name| name.contains("SummonerSmite"))
        })
    {
        return None;
    }
    // The renderer passes needObserved false and gets no observedAt back. The
    // controller needs it, and a non-finite source time rejects the snapshot.
    let observed = if need_observed {
        Some(finite(live.get("observedAtUnixMs")?)?)
    } else {
        None
    };
    // The JS builds the ledger key with `JSON.stringify([…])`
    // (ui/jungle-route.js:108); serialising keeps its escaping for quotes and
    // backslashes instead of hand-pasting the strings.
    let tuple = serde_json::to_string(&[session, player_key, champion, side]).ok()?;
    Some(Admitted {
        session_key: session.to_string(),
        player_key: player_key.to_string(),
        champion_key: champion.to_string(),
        side: Side::of_word(side)?,
        tuple_key: tuple,
        game_time,
        observed_at: observed,
    })
}

/// One validated step. An independent copy: extra fields on the input are dropped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub camp_id: i32,
    pub expected_time: f64,
}

/// Full step validation. One invalid entry discards the whole route, because a
/// renumbered partial route would mislead.
fn copy_steps(steps: &Value) -> Option<Vec<Step>> {
    let steps = steps.as_array()?;
    if steps.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(steps.len());
    for step in steps {
        let obj = step.as_object()?;
        let camp_id = obj.get("campId")?.as_i64()?;
        if camp_id != (camp_id as i32) as i64 || camp(camp_id as i32).is_none() {
            return None;
        }
        let expected = finite(obj.get("expectedTime")?)?;
        if expected < 0.0 {
            return None;
        }
        out.push(Step {
            camp_id: camp_id as i32,
            expected_time: expected,
        });
    }
    Some(out)
}

/// ui/jungle-route.js `validateResponse`. Anything unclear becomes `unavailable`
/// with no substitute route. An explicit `unavailable` keeps its valid source time.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
fn validate_response(response: &Value) -> Value {
    let checked = validate(response);
    json_map(&[
        ("status", Value::String(checked.status.as_str().to_string())),
        (
            "fetchedAt",
            checked.fetched_at.map(num).unwrap_or(Value::Null),
        ),
        (
            "steps",
            Value::Array(checked.steps.iter().map(step_json).collect()),
        ),
    ])
}

/// What [`validate`] makes of a backend response: `Ready` with its steps and
/// source time, or `Unavailable` without steps.
struct Checked {
    status: Status,
    fetched_at: Option<f64>,
    steps: Vec<Step>,
}

fn validate(response: &Value) -> Checked {
    let unavailable = |fetched_at: Option<f64>| Checked {
        status: Status::Unavailable,
        fetched_at,
        steps: Vec::new(),
    };
    let Some(obj) = response.as_object() else {
        return unavailable(None);
    };
    if obj.get("source").and_then(Value::as_str) != Some(SOURCE) {
        return unavailable(None);
    }
    let time = obj.get("fetchedAtUnixMs").and_then(valid_fetched_at);
    match obj.get("status").and_then(Value::as_str) {
        Some("ok") => match time.zip(obj.get("steps").and_then(copy_steps)) {
            Some((time, steps)) => Checked {
                status: Status::Ready,
                fetched_at: Some(time),
                steps,
            },
            None => unavailable(None),
        },
        Some("unavailable") => unavailable(time),
        _ => unavailable(None),
    }
}

// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
fn step_json(step: &Step) -> Value {
    json_map(&[
        ("campId", num(step.camp_id as f64)),
        ("expectedTime", num(step.expected_time)),
    ])
}

/// The twelve camp locators as the JS object, keyed by camp id in row order.
#[cfg(any(test, feature = "test-support"))]
fn camp_locators() -> Value {
    let mut out = Map::new();
    for (id, camp) in CAMPS {
        out.insert(
            id.to_string(),
            json_map(&[
                ("id", Value::String(camp.id.to_string())),
                ("x", num(camp.x)),
                ("z", num(camp.z)),
                ("labelKey", Value::String(camp.label_key.to_string())),
            ]),
        );
    }
    Value::Object(out)
}

#[cfg(any(test, feature = "test-support"))]
fn valid_geometry(geometry: &Value) -> Option<&Map<String, Value>> {
    let obj = geometry.as_object()?;
    let physical = obj.get("physical")?.as_object()?;
    let width = finite(physical.get("width")?)?;
    let height = finite(physical.get("height")?)?;
    if width > 0.0
        && height > 0.0
        && finite(physical.get("x")?).is_some()
        && finite(physical.get("y")?).is_some()
    {
        Some(obj)
    } else {
        None
    }
}

/// ui/jungle-route.js `computePoints`. Camp anchors in overlay CSS pixels, or
/// `None` (the layer then stays empty). The flip is already in the geometry
/// rect, and u/v are never mirrored. DPI is applied exactly once. One invalid
/// anchor empties the whole layer instead of drawing a partial route.
#[cfg(any(test, feature = "test-support"))]
fn compute_points(
    steps: &Value,
    geometry: &Value,
    live: &Value,
    origin: &Value,
) -> Option<Vec<Value>> {
    // An empty list is a valid input here: it yields no points. copy_steps
    // rejects it because a route response may not be empty.
    let steps = point_steps(steps)?;
    compute_points_owned(&steps, geometry, live, origin)
}

/// Steps for the point projection. Unlike copy_steps, an empty list is kept and
/// a step that is not a known camp fails the whole projection.
#[cfg(any(test, feature = "test-support"))]
fn point_steps(steps: &Value) -> Option<Vec<Step>> {
    let steps = steps.as_array()?;
    let mut out = Vec::with_capacity(steps.len());
    for step in steps {
        let obj = step.as_object()?;
        let camp_id = obj.get("campId")?.as_i64()?;
        camp(camp_id as i32)?;
        out.push(Step {
            camp_id: camp_id as i32,
            expected_time: 0.0,
        });
    }
    Some(out)
}

/// What a projection maps into: the game client's origin, the minimap's
/// physical rectangle and the overlay's origin with its scale.
#[derive(Clone, Copy)]
struct Frame {
    client_x: f64,
    client_y: f64,
    px0: f64,
    py0: f64,
    width: f64,
    height: f64,
    origin_x: f64,
    origin_y: f64,
    scale: f64,
}

/// The anchor of a camp key, see [`project_points`].
type AnchorOf<'a> = &'a dyn Fn(&str) -> Option<Option<(f64, f64)>>;

/// The projection every path shares. `anchor(key)` is `None` when the
/// profile has no anchor for the camp (the locator answers), `Some(None)`
/// when it has an unusable one (the whole projection fails), and
/// `Some(Some((u, v)))` for a usable anchor.
fn project_points(steps: &[Step], frame: &Frame, anchor: AnchorOf<'_>) -> Option<Vec<At>> {
    let Frame {
        client_x,
        client_y,
        px0,
        py0,
        width,
        height,
        origin_x,
        origin_y,
        scale,
    } = *frame;
    let mut points = Vec::with_capacity(steps.len());
    for step in steps {
        let loc = camp(step.camp_id)?;
        let key = format!("jungle:{}", loc.id);
        let (u, v) = match anchor(&key) {
            None => (loc.x / MAP11_WORLD_SIZE.x, 1.0 - loc.z / MAP11_WORLD_SIZE.z),
            Some(Some(uv)) => uv,
            Some(None) => return None,
        };
        let x = (client_x + px0 + u * width - origin_x) / scale;
        let y = (client_y + py0 + v * height - origin_y) / scale;
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        points.push(At { x, y });
    }
    Some(points)
}

#[cfg(any(test, feature = "test-support"))]
fn compute_points_owned(
    steps: &[Step],
    geometry: &Value,
    live: &Value,
    origin: &Value,
) -> Option<Vec<Value>> {
    let geometry = valid_geometry(geometry)?;
    let client = live
        .as_object()?
        .get("hud")?
        .as_object()?
        .get("gameClientRectPx")?
        .as_object()?;
    let client_x = finite(client.get("x")?)?;
    let client_y = finite(client.get("y")?)?;
    let physical = geometry.get("physical")?.as_object()?;
    let px0 = finite(physical.get("x")?)?;
    let py0 = finite(physical.get("y")?)?;
    let width = finite(physical.get("width")?)?;
    let height = finite(physical.get("height")?)?;
    let anchors = geometry.get("anchors").and_then(Value::as_object);
    let origin = origin.as_object()?;
    let origin_x = finite(origin.get("x")?)?;
    let origin_y = finite(origin.get("y")?)?;
    let scale = finite(origin.get("scale")?)?;
    let anchor = |key: &str| -> Option<Option<(f64, f64)>> {
        let anchors = anchors?;
        anchors.contains_key(key).then(|| {
            let anchor = anchors.get(key)?.as_object()?;
            let u = finite(anchor.get("x")?)?;
            let v = finite(anchor.get("y")?)?;
            ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some((u, v))
        })
    };
    let frame = Frame {
        client_x,
        client_y,
        px0,
        py0,
        width,
        height,
        origin_x,
        origin_y,
        scale,
    };
    project_points(steps, &frame, &anchor).map(|points| {
        points
            .into_iter()
            .map(|point| json_map(&[("x", num(point.x)), ("y", num(point.y))]))
            .collect()
    })
}

/// [`project_points`] over a resolved geometry, for [`view`].
fn points_typed(
    steps: &[Step],
    geometry: &crate::minimap::Geometry,
    live: &Value,
    origin: &Origin,
) -> Option<Vec<At>> {
    let physical = &geometry.physical;
    if !(physical.width > 0.0
        && physical.height > 0.0
        && physical.x.is_finite()
        && physical.y.is_finite())
    {
        return None;
    }
    let client = live
        .as_object()?
        .get("hud")?
        .as_object()?
        .get("gameClientRectPx")?
        .as_object()?;
    let client_x = finite(client.get("x")?)?;
    let client_y = finite(client.get("y")?)?;
    let frame = Frame {
        client_x,
        client_y,
        px0: physical.x,
        py0: physical.y,
        width: physical.width,
        height: physical.height,
        origin_x: origin.x,
        origin_y: origin.y,
        scale: origin.scale,
    };
    project_points(steps, &frame, &|key: &str| {
        geometry.anchors.get(key).map(|point| {
            (point.x.is_finite()
                && point.y.is_finite()
                && (0.0..=1.0).contains(&point.x)
                && (0.0..=1.0).contains(&point.y))
            .then_some((point.x, point.y))
        })
    })
}

/// The sizes `buildMarkers` draws with. `S` is the Blitz drawing scale; only
/// the 7 px and 10 px floors are Companion's own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Metrics {
    pub s: f64,
    /// The dot radius and the digit font size of every step.
    pub radii: Vec<f64>,
    pub fonts: Vec<f64>,
    pub stroke_width: f64,
    pub ring: RingMetrics,
}

/// The box of the first marker's ring: the old stroke's outer circle
/// (`radius + 1`), so its 2 px border sits where the centred stroke did, and
/// the animation scales it up from the dot radius (`scale0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RingMetrics {
    pub radius: f64,
    pub size: f64,
    pub scale0: f64,
}

pub(crate) fn metrics(step_count: usize, scale_base: f64) -> Metrics {
    let s = 0.0031 * scale_base;
    let radii: Vec<f64> = (0..step_count)
        .map(|i| (13.0 * s * if i == 0 { 1.0 } else { 0.9 }).max(7.0))
        .collect();
    let fonts: Vec<f64> = (0..step_count)
        .map(|i| (16.0 * s * if i == 0 { 1.0 } else { 0.9 }).max(10.0))
        .collect();
    let first = radii.first().copied().unwrap_or(0.0);
    let ring_r = first + 5.0 * s;
    Metrics {
        s,
        radii,
        fonts,
        stroke_width: 3.5 * s,
        ring: RingMetrics {
            radius: ring_r,
            size: 2.0 * ring_r + 2.0,
            scale0: first / ring_r,
        },
    }
}

/// [`metrics`] as the oracle records it, with the colours of the steps.
#[cfg(any(test, feature = "test-support"))]
fn marker_metrics(step_count: usize, scale_base: f64) -> Value {
    let m = metrics(step_count, scale_base);
    let colors: Vec<Value> = (0..step_count)
        .map(|i| Value::String(Tone::of_step(i).css().to_string()))
        .collect();
    json_map(&[
        ("S", num(m.s)),
        (
            "radii",
            Value::Array(m.radii.iter().copied().map(num).collect()),
        ),
        (
            "fonts",
            Value::Array(m.fonts.iter().copied().map(num).collect()),
        ),
        ("strokeWidth", num(m.stroke_width)),
        ("colors", Value::Array(colors)),
        (
            "ring",
            json_map(&[
                ("radius", num(m.ring.radius)),
                ("size", num(m.ring.size)),
                ("scale0", num(m.ring.scale0)),
            ]),
        ),
    ])
}

#[cfg(any(test, feature = "test-support"))]
fn num(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

#[cfg(any(test, feature = "test-support"))]
fn json_map(entries: &[(&str, Value)]) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.insert((*key).to_string(), value.clone());
    }
    Value::Object(map)
}

/// Which team the own player is on: the side a route is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Blue,
    Red,
}

impl Side {
    /// The word of the `get_jungle_route` argument and of the snapshot.
    #[cfg(any(test, feature = "test-support"))]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Red => "red",
        }
    }

    fn of_word(word: &str) -> Option<Self> {
        match word {
            "blue" => Some(Self::Blue),
            "red" => Some(Self::Red),
            _ => None,
        }
    }
}

/// Where the controller stands (`status` of its snapshot).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Disabled,
    WaitingGame,
    Loading,
    Ready,
    Unavailable,
    TimedOut,
}

impl Status {
    #[cfg(any(test, feature = "test-support"))]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::WaitingGame => "waiting_game",
            Self::Loading => "loading",
            Self::Ready => "ready",
            Self::Unavailable => "unavailable",
            Self::TimedOut => "timed_out",
        }
    }
}

/// The two switches `observe` reads: the opt-in (`jungleRoute_v1`) and the
/// master switch. Both must be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gates {
    pub enabled: bool,
    pub master_enabled: bool,
}

/// The clocks the controller judges its evidence on, in milliseconds: the wall
/// clock (`nowUnixMs`, against the source time of a snapshot) and the
/// monotonic one (`nowMonoMs`, against its arrival).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clocks {
    pub wall_ms: f64,
    pub mono_ms: f64,
}

/// The identity of one `get_jungle_route` request. An answer commits only
/// while it is the newest request of the controller, whether it is a route or
/// an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(u64);

/// A route the controller wants from the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteRequest {
    pub id: RequestId,
    pub champion_key: String,
    pub side: Side,
}

/// What `get()` returns: the route and who it is for, or nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub status: Status,
    pub session_key: Option<String>,
    pub player_key: Option<String>,
    pub champion_key: Option<String>,
    pub side: Option<Side>,
    pub fetched_at: Option<f64>,
    pub game_time: Option<f64>,
    pub steps: Vec<Step>,
}

impl Snapshot {
    fn empty(status: Status) -> Self {
        Self {
            status,
            session_key: None,
            player_key: None,
            champion_key: None,
            side: None,
            fetched_at: None,
            game_time: None,
            steps: Vec::new(),
        }
    }
}

/// The identity `admit_live` proves, with the fields the controller reads.
struct Admitted {
    session_key: String,
    player_key: String,
    champion_key: String,
    side: Side,
    tuple_key: String,
    game_time: f64,
    observed_at: Option<f64>,
}

/// [`admit`] as the JSON object the golden dispatcher records.
#[cfg(any(test, feature = "test-support"))]
fn admit_live(live: &Value, need_observed: bool) -> Option<Value> {
    let admitted = admit(live, need_observed)?;
    let mut out = Map::new();
    out.insert(
        "sessionKey".to_string(),
        Value::String(admitted.session_key),
    );
    out.insert("playerKey".to_string(), Value::String(admitted.player_key));
    out.insert(
        "championKey".to_string(),
        Value::String(admitted.champion_key),
    );
    out.insert(
        "side".to_string(),
        Value::String(admitted.side.as_str().to_string()),
    );
    out.insert("tupleKey".to_string(), Value::String(admitted.tuple_key));
    out.insert("gameTime".to_string(), num(admitted.game_time));
    if let Some(observed) = admitted.observed_at {
        out.insert("observedAt".to_string(), num(observed));
    }
    Some(Value::Object(out))
}

/// The private intake ledger: the last tuple admitted, its source time, when
/// it arrived and its game time. A gate or route reset does not clear it, so
/// switching off and on again with the same live value cannot make old
/// evidence look fresh.
#[derive(Clone, Debug)]
struct Ledger {
    tuple_key: String,
    observed_at: f64,
    arrival_mono: f64,
    game_time: f64,
}

/// The route of the current tuple.
#[derive(Clone, Debug)]
struct Selection {
    tuple_key: String,
    session_key: String,
    player_key: String,
    champion_key: String,
    side: Side,
    status: Status,
    fetched_at: Option<f64>,
    game_time: f64,
    steps: Vec<Step>,
}

/// The controller of `JungleRoute.create`: one request per tuple (session,
/// player, champion, side), the route kept while the live evidence stays
/// fresh and for 45 s after its last step. It reads no clock of its own; every
/// call gets the clocks, and the host call is the request `observe` returns.
#[derive(Clone, Debug)]
pub struct Controller {
    /// Invalidates pending answers.
    generation: u64,
    /// Without a selection: `Disabled` or `WaitingGame`.
    mode: Status,
    selection: Option<Selection>,
    gates_on: bool,
    ledger: Option<Ledger>,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller {
    pub fn new() -> Self {
        Self {
            generation: 0,
            mode: Status::Disabled,
            selection: None,
            gates_on: false,
            ledger: None,
        }
    }

    /// Whether the live evidence of `tuple_key` is fresh: its source time and
    /// its arrival are both between 0 and 1200 ms old.
    fn ledger_fresh(&self, tuple_key: &str, clocks: Clocks) -> bool {
        let Some(ledger) = self.ledger.as_ref().filter(|l| l.tuple_key == tuple_key) else {
            return false;
        };
        if !clocks.wall_ms.is_finite()
            || !clocks.mono_ms.is_finite()
            || !ledger.arrival_mono.is_finite()
        {
            return false;
        }
        let source_age = clocks.wall_ms - ledger.observed_at;
        let mono_age = clocks.mono_ms - ledger.arrival_mono;
        (0.0..=TTL_MS).contains(&source_age) && (0.0..=TTL_MS).contains(&mono_age)
    }

    /// Notes an admitted tick in the ledger. Returns whether the game clock
    /// ran backwards within the same tuple. A replay (the same tuple and
    /// source time) refreshes nothing.
    fn record_ledger(&mut self, admitted: &Admitted, clocks: Clocks) -> bool {
        let observed_at = admitted.observed_at.unwrap_or(f64::NAN);
        let same = self
            .ledger
            .as_ref()
            .filter(|ledger| ledger.tuple_key == admitted.tuple_key);
        if same.is_some_and(|ledger| ledger.observed_at == observed_at) {
            return false;
        }
        let rewind = same.is_some_and(|ledger| admitted.game_time < ledger.game_time);
        self.ledger = Some(Ledger {
            tuple_key: admitted.tuple_key.clone(),
            observed_at,
            arrival_mono: clocks.mono_ms,
            game_time: admitted.game_time,
        });
        rewind
    }

    /// Ends the selection and invalidates every pending answer.
    fn drop_selection(&mut self, mode: Status) {
        self.generation += 1;
        self.selection = None;
        self.mode = mode;
    }

    /// The snapshot of this moment. A route whose live evidence is no longer
    /// fresh is reported as `WaitingGame` without changing the session.
    pub fn get(&self, clocks: Clocks) -> Snapshot {
        let Some(selection) = &self.selection else {
            return Snapshot::empty(self.mode);
        };
        if !self.ledger_fresh(&selection.tuple_key, clocks) {
            return Snapshot::empty(Status::WaitingGame);
        }
        Snapshot {
            status: selection.status,
            session_key: Some(selection.session_key.clone()),
            player_key: Some(selection.player_key.clone()),
            champion_key: Some(selection.champion_key.clone()),
            side: Some(selection.side),
            fetched_at: selection.fetched_at,
            game_time: Some(selection.game_time),
            steps: if selection.status == Status::Ready {
                selection.steps.clone()
            } else {
                Vec::new()
            },
        }
    }

    /// `observe(live, gates)`: the latest `live` payload and the switches.
    /// Returns the request to make when a new tuple needs its route.
    pub fn observe(
        &mut self,
        live: Option<&Value>,
        gates: Gates,
        clocks: Clocks,
    ) -> Option<RouteRequest> {
        let admitted = live.and_then(|live| admit(live, true));
        let rewind = admitted
            .as_ref()
            .is_some_and(|admitted| self.record_ledger(admitted, clocks));
        self.gates_on = gates.enabled && gates.master_enabled;
        if !self.gates_on {
            self.drop_selection(Status::Disabled);
            return None;
        }
        let Some(admitted) = admitted else {
            self.drop_selection(Status::WaitingGame);
            return None;
        };
        if self
            .selection
            .as_ref()
            .is_some_and(|selection| selection.tuple_key != admitted.tuple_key || rewind)
        {
            self.drop_selection(Status::WaitingGame);
        }
        let fresh = self.ledger_fresh(&admitted.tuple_key, clocks);
        let ledger_game_time = self.ledger.as_ref().map(|ledger| ledger.game_time);
        match &mut self.selection {
            None if fresh => return Some(self.start_request(&admitted, ledger_game_time)),
            None => self.mode = Status::WaitingGame,
            Some(selection) if fresh => {
                selection.game_time = ledger_game_time.unwrap_or(selection.game_time);
                selection.apply_timeout();
            }
            Some(_) => {}
        }
        None
    }

    fn start_request(&mut self, admitted: &Admitted, game_time: Option<f64>) -> RouteRequest {
        self.generation += 1;
        self.selection = Some(Selection {
            tuple_key: admitted.tuple_key.clone(),
            session_key: admitted.session_key.clone(),
            player_key: admitted.player_key.clone(),
            champion_key: admitted.champion_key.clone(),
            side: admitted.side,
            status: Status::Loading,
            fetched_at: None,
            game_time: game_time.unwrap_or(admitted.game_time),
            steps: Vec::new(),
        });
        RouteRequest {
            id: RequestId(self.generation),
            champion_key: admitted.champion_key.clone(),
            side: admitted.side,
        }
    }

    /// The host's answer to request `id`; `None` is a failed call. An answer
    /// of an older request is dropped, whichever way it went. One that
    /// arrives after the gates closed or the evidence ran out is dropped too
    /// and ends the request, so the next fresh tick may ask again.
    pub fn commit(&mut self, id: RequestId, response: Option<&Value>, clocks: Clocks) {
        let Some(selection) = &self.selection else {
            return;
        };
        if id.0 != self.generation || selection.status != Status::Loading {
            return;
        }
        if !self.gates_on || !self.ledger_fresh(&selection.tuple_key, clocks) {
            self.drop_selection(Status::WaitingGame);
            return;
        }
        let checked = validate(response.unwrap_or(&Value::Null));
        if let Some(selection) = &mut self.selection {
            selection.status = checked.status;
            selection.fetched_at = checked.fetched_at;
            selection.steps = checked.steps;
            if selection.status == Status::Ready {
                selection.apply_timeout();
            }
        }
    }
}

/// The highest expected time of the route: the last step counts by its time,
/// not by its place in the list.
fn last_expected(steps: &[Step]) -> f64 {
    steps
        .iter()
        .map(|step| step.expected_time)
        .fold(f64::NEG_INFINITY, f64::max)
}

impl Selection {
    /// A route ends 45 s after its highest expected time (equality still
    /// shows).
    fn apply_timeout(&mut self) {
        if self.status == Status::Ready
            && self.game_time > last_expected(&self.steps) + TIMEOUT_GRACE_S
        {
            self.status = Status::TimedOut;
            self.steps = Vec::new();
        }
    }
}

/// Which of the two colours a shape of the path has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The first target.
    First,
    Other,
}

impl Tone {
    fn of_step(index: usize) -> Self {
        if index == 0 {
            Self::First
        } else {
            Self::Other
        }
    }

    /// The colour as the script writes it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn css(self) -> &'static str {
        match self {
            Self::First => ORANGE,
            Self::Other => WHITE,
        }
    }
}

/// One camp of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub camp_id: i32,
    pub number: usize,
    pub name: String,
    /// `Expected 1:45`.
    pub time: String,
}

/// The texts of the panel; `note` says why the minimap path is missing.
#[derive(Clone, Debug, PartialEq)]
pub struct Texts {
    pub title: String,
    pub static_line: String,
    pub source: String,
    pub fetched: String,
    pub note: Option<String>,
    pub rows: Vec<Row>,
}

/// A point of the path, in CSS pixels of the overlay window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub x: f64,
    pub y: f64,
}

/// What the panel and the minimap path show: the content of the `render` of
/// the script. Two views are equal when the script would not rebuild its
/// nodes for them, which is when the ring's animation keeps running.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteView {
    pub texts: Texts,
    /// The camps on the minimap, or `None` while the geometry is missing.
    pub points: Option<Vec<At>>,
    pub scale_base: f64,
}

/// `.jungle-route__ring { border: 2px solid ORANGE }`, set by the renderer.
pub const RING_BORDER_PX: f64 = 2.0;

/// A line between two steps; the one that leaves the first step is orange.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub from: At,
    pub to: At,
    pub tone: Tone,
    pub width: f64,
}

/// The dot of step `step` (counted from 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub step: usize,
    pub at: At,
    pub radius: f64,
    pub tone: Tone,
}

/// The step's number, white with a black outline behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Digit {
    pub text: String,
    pub at: At,
    pub font: f64,
    pub outline: f64,
}

/// The ring around the first dot: its box in CSS pixels and the scale its
/// animation starts from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub left: f64,
    pub top: f64,
    pub size: f64,
    pub scale0: f64,
}

/// The shapes of the minimap path, lines under the dots under the digits.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub links: Vec<Link>,
    pub dots: Vec<Dot>,
    pub digits: Vec<Digit>,
    pub ring: Ring,
}

impl RouteView {
    /// The path on the minimap (`buildMarkers`), or `None` while the geometry
    /// is missing.
    pub fn path(&self) -> Option<Path> {
        let points = self.points.as_ref()?;
        let first = points.first()?;
        let m = metrics(points.len(), self.scale_base);
        let links = points
            .windows(2)
            .enumerate()
            .map(|(i, pair)| Link {
                from: pair[0],
                to: pair[1],
                tone: Tone::of_step(i),
                width: m.stroke_width,
            })
            .collect();
        let dots = points
            .iter()
            .enumerate()
            .map(|(i, at)| Dot {
                step: i + 1,
                at: *at,
                radius: m.radii[i],
                tone: Tone::of_step(i),
            })
            .collect();
        let digits = points
            .iter()
            .enumerate()
            .map(|(i, at)| Digit {
                text: (i + 1).to_string(),
                at: *at,
                font: m.fonts[i],
                outline: (m.fonts[i] * 0.22).max(2.0),
            })
            .collect();
        Some(Path {
            links,
            dots,
            digits,
            ring: Ring {
                left: first.x - m.ring.size / 2.0,
                top: first.y - m.ring.size / 2.0,
                size: m.ring.size,
                scale0: m.ring.scale0,
            },
        })
    }
}

/// What `render` reads besides the snapshot.
pub struct ViewInput<'a> {
    pub snapshot: &'a Snapshot,
    /// The latest `live` payload.
    pub live: Option<&'a Value>,
    /// `minimapCalibration_v1`; the geometry is resolved only while the
    /// route may show.
    pub calibrations: &'a Calibrations,
    pub origin: Option<Origin>,
    /// The gates the shell owns: master switch, opt-in, window shown, the
    /// hold key and the age of the live evidence. The payload's own
    /// evidence (running game, session, foreground, Map 11) is judged here.
    pub visible: bool,
    pub moving: bool,
    /// The game clock of the session ran backwards at the last tick.
    pub clock_backwards: bool,
    pub lang: Lang,
}

/// `render`: the view of this snapshot, or `None` when both hosts stay empty.
///
/// The route shows only for a `Ready` snapshot of the tuple the live payload
/// proves right now, with a source time `Date` can write, no later than 45 s
/// after its last step, while the game is in the foreground and the window's
/// origin is known.
pub fn view(input: &ViewInput<'_>) -> Option<RouteView> {
    let snapshot = input.snapshot;
    if snapshot.status != Status::Ready || snapshot.steps.is_empty() {
        return None;
    }
    let live = input.live?;
    let live_object = live.as_object()?;
    // `visible` of `renderJungleRoute`: the shell's gates and, from the
    // payload, `liveEvidenceAllowed` on a numerically consistent Map 11.
    if !(input.visible
        && !input.moving
        && timeline::evidence_allowed(live_object, input.clock_backwards)
        && timeline::map_allowed(live_object, 11.0))
    {
        return None;
    }
    let admitted = admit(live, false)?;
    let origin = input.origin.filter(Origin::valid)?;
    let fetched_at = snapshot.fetched_at.filter(|time| fetched_at_ok(*time))?;
    let game_time = snapshot.game_time.filter(|time| *time >= 0.0)?;
    if snapshot.session_key.as_deref() != Some(admitted.session_key.as_str())
        || snapshot.player_key.as_deref() != Some(admitted.player_key.as_str())
        || snapshot.champion_key.as_deref() != Some(admitted.champion_key.as_str())
        || snapshot.side != Some(admitted.side)
    {
        return None;
    }
    let limit = last_expected(&snapshot.steps) + TIMEOUT_GRACE_S;
    if game_time > limit || admitted.game_time > limit {
        return None;
    }
    let camps: Vec<&Camp> = snapshot
        .steps
        .iter()
        .map(|step| camp(step.camp_id))
        .collect::<Option<_>>()?;

    let geometry = minimap_layer::resolve(Some(live), input.calibrations, origin.scale);
    let points = geometry
        .as_ref()
        .and_then(|geometry| points_typed(&snapshot.steps, geometry, live, &origin));
    let tr = |key: &str| t(key, input.lang).into_owned();
    let iso = iso_string(fetched_at);
    let template = tr("jungleRoute.fetched");
    let expected = tr("jungleRoute.expected");
    let texts = Texts {
        title: tr("jungleRoute.title"),
        static_line: tr("jungleRoute.static"),
        source: tr("jungleRoute.source"),
        fetched: if template.contains("{time}") {
            template.replace("{time}", &iso)
        } else {
            format!("{template} {iso}")
        },
        note: points.is_none().then(|| tr("jungleRoute.geometryMissing")),
        rows: snapshot
            .steps
            .iter()
            .zip(camps)
            .enumerate()
            .map(|(index, (step, camp))| Row {
                camp_id: step.camp_id,
                number: index + 1,
                name: tr(camp.label_key),
                time: format!(
                    "{expected} {}",
                    super::timers::clock_text(step.expected_time)
                ),
            })
            .collect(),
    };
    let scale_base = match (&points, &geometry) {
        (Some(_), Some(geometry)) => geometry.physical.width / origin.scale,
        _ => 0.0,
    };
    Some(RouteView {
        texts,
        points,
        scale_base,
    })
}

/// `new Date(ms).toISOString()` for a time `fetched_at_ok` accepts: years past
/// 9999 take the expanded form (`+010000-01-01T00:00:00.000Z`).
fn iso_string(ms: f64) -> String {
    const DAY_MS: i64 = 86_400_000;
    let ms = ms as i64;
    let days = ms.div_euclid(DAY_MS);
    let rest = ms.rem_euclid(DAY_MS);
    // Civil date from days since 1970-01-01 (proleptic Gregorian).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let year = if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else if year < 0 {
        format!("-{:06}", -year)
    } else {
        format!("+{year:06}")
    };
    format!(
        "{year}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1000 % 60,
        rest % 1000
    )
}

/// Golden dispatcher. args[0] names the recorded function.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn dispatch(args: &Value) -> Value {
    let args = args.as_array().expect("args is an array");
    let name = args[0].as_str().expect("args[0] names the function");
    match name {
        "admitLive" => {
            admit_live(&args[1], args[2].as_bool().unwrap_or(false)).unwrap_or(Value::Null)
        }
        "validateResponse" => validate_response(&args[1]),
        "computePoints" => compute_points(&args[1], &args[2], &args[3], &args[4])
            .map(Value::Array)
            .unwrap_or(Value::Null),
        "campLocators" => camp_locators(),
        "formatClock" => Value::String(super::timers::clock_text(args[1].as_f64().unwrap_or(0.0))),
        "markerMetrics" => {
            let count = args[1].as_array().map(Vec::len).unwrap_or(0);
            marker_metrics(count, args[2].as_f64().unwrap_or(0.0))
        }
        other => panic!("no jungle route port dispatches {other}"),
    }
}
