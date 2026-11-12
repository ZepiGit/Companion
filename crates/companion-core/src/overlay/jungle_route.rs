//! Static jungle route from `ui/jungle-route.js` (`admitLive` :82,
//! `validateResponse` :119, `computePoints` :303).
//!
//! The route is a static public recommendation. This module never claims a camp
//! is cleared, computes no remaining time and never recolours a step. The
//! controller that fetches and caches the route, and the renderer that builds
//! the DOM, stay with ticket 34. What lives here is the pure decision: whether
//! a live snapshot may see a route, whether a backend response is usable, and
//! where the camps land on the minimap.
//!
//! Camp positions are the original Riot locators (CommunityDragon 16.20,
//! map11.bin.json), identical to ui/minimap-timers.js:67-86. Keys are Blitz
//! camp ids. The id has no `jungle:` prefix; the profile anchor is `jungle:${id}`.
//! Camp ids 6 and 12 are absent because they are not used.

use serde_json::{Map, Value};

const SOURCE: &str = "blitz-junglePaths";
const WORLD_SIZE: f64 = 14850.0;
/// `toISOString` throws past this, so a fetch time above it is rejected.
const MAX_DATE_MS: f64 = 8_640_000_000_000_000.0;
const ORANGE: &str = "rgba(255,148,23,0.47058823529411764)";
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
fn valid_fetched_at(value: &Value) -> Option<f64> {
    let n = value.as_f64()?;
    // Number.isSafeInteger: the integer must survive a round trip through f64.
    if n.is_finite()
        && (0.0..=MAX_DATE_MS).contains(&n)
        && n.fract() == 0.0
        && (n as i64) as f64 == n
    {
        return Some(n);
    }
    None
}

/// ui/jungle-route.js `admitLive`. `need_observed` is true for the controller,
/// which needs the source time for its intake ledger, and false for the
/// renderer, which has no clock of its own. Returns the admitted identity or
/// `None`. An unknown team is not red: only exactly `ORDER` or `CHAOS`.
pub fn admit_live(live: &Value, need_observed: bool) -> Option<Value> {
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
    let tuple = format!("[\"{session}\",\"{player_key}\",\"{champion}\",\"{side}\"]");
    let mut out = Map::new();
    out.insert("sessionKey".to_string(), Value::String(session.to_string()));
    out.insert(
        "playerKey".to_string(),
        Value::String(player_key.to_string()),
    );
    out.insert(
        "championKey".to_string(),
        Value::String(champion.to_string()),
    );
    out.insert("side".to_string(), Value::String(side.to_string()));
    out.insert("tupleKey".to_string(), Value::String(tuple));
    out.insert("gameTime".to_string(), num(game_time));
    if let Some(observed) = observed {
        out.insert("observedAt".to_string(), num(observed));
    }
    Some(Value::Object(out))
}

/// One validated step. An independent copy: extra fields on the input are dropped.
struct Step {
    camp_id: i32,
    expected_time: f64,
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
pub fn validate_response(response: &Value) -> Value {
    let unavailable = |fetched_at: Option<f64>| {
        json_map(&[
            ("status", Value::String("unavailable".to_string())),
            ("fetchedAt", fetched_at.map(num).unwrap_or(Value::Null)),
            ("steps", Value::Array(vec![])),
        ])
    };
    let Some(obj) = response.as_object() else {
        return unavailable(None);
    };
    if obj.get("source").and_then(Value::as_str) != Some(SOURCE) {
        return unavailable(None);
    }
    let time = obj.get("fetchedAtUnixMs").and_then(valid_fetched_at);
    match obj.get("status").and_then(Value::as_str) {
        Some("ok") => match time.and_then(|_| obj.get("steps")).and_then(copy_steps) {
            Some(steps) if time.is_some() => json_map(&[
                ("status", Value::String("ready".to_string())),
                ("fetchedAt", num(time.unwrap())),
                ("steps", Value::Array(steps.iter().map(step_json).collect())),
            ]),
            _ => unavailable(None),
        },
        Some("unavailable") => unavailable(time),
        _ => unavailable(None),
    }
}

fn step_json(step: &Step) -> Value {
    json_map(&[
        ("campId", num(step.camp_id as f64)),
        ("expectedTime", num(step.expected_time)),
    ])
}

/// The twelve camp locators as the JS object, keyed by camp id in row order.
pub fn camp_locators() -> Value {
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
pub fn compute_points(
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
    let mut points = Vec::with_capacity(steps.len());
    for step in steps {
        let loc = camp(step.camp_id)?;
        let key = format!("jungle:{}", loc.id);
        let (u, v) = if anchors.is_some_and(|a| a.contains_key(&key)) {
            let anchor = anchors?.get(&key)?.as_object()?;
            let u = finite(anchor.get("x")?)?;
            let v = finite(anchor.get("y")?)?;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                return None;
            }
            (u, v)
        } else {
            (loc.x / WORLD_SIZE, 1.0 - loc.z / WORLD_SIZE)
        };
        let x = (client_x + px0 + u * width - origin_x) / scale;
        let y = (client_y + py0 + v * height - origin_y) / scale;
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        points.push(json_map(&[("x", num(x)), ("y", num(y))]));
    }
    Some(points)
}

/// ui/jungle-route.js `formatClock`: ceil to whole seconds, then `m:ss`.
pub fn format_clock(seconds: f64) -> String {
    let total = seconds.ceil() as i64;
    let minutes = total.div_euclid(60);
    let rest = total.rem_euclid(60);
    format!("{minutes}:{rest:02}")
}

/// Marker geometry of `buildMarkers`, without the DOM. Ticket 34 draws these
/// numbers. `S` is the Blitz drawing scale; only the 7 px and 10 px floors are
/// Companion's own.
pub fn marker_metrics(step_count: usize, scale_base: f64) -> Value {
    let s = 0.0031 * scale_base;
    let radii: Vec<f64> = (0..step_count)
        .map(|i| (13.0 * s * if i == 0 { 1.0 } else { 0.9 }).max(7.0))
        .collect();
    let fonts: Vec<f64> = (0..step_count)
        .map(|i| (16.0 * s * if i == 0 { 1.0 } else { 0.9 }).max(10.0))
        .collect();
    let ring_r = radii.first().copied().unwrap_or(0.0) + 5.0 * s;
    let colors: Vec<Value> = (0..step_count)
        .map(|i| Value::String(if i == 0 { ORANGE } else { WHITE }.to_string()))
        .collect();
    json_map(&[
        ("S", num(s)),
        (
            "radii",
            Value::Array(radii.iter().copied().map(num).collect()),
        ),
        (
            "fonts",
            Value::Array(fonts.iter().copied().map(num).collect()),
        ),
        ("strokeWidth", num(3.5 * s)),
        ("colors", Value::Array(colors)),
        (
            "ring",
            json_map(&[
                ("radius", num(ring_r)),
                ("size", num(2.0 * ring_r + 2.0)),
                (
                    "scale0",
                    num(radii.first().copied().unwrap_or(0.0) / ring_r),
                ),
            ]),
        ),
    ])
}

fn num(value: f64) -> Value {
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

/// Golden dispatcher. args[0] names the recorded function.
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
        "formatClock" => Value::String(format_clock(args[1].as_f64().unwrap_or(0.0))),
        "markerMetrics" => {
            let count = args[1].as_array().map(Vec::len).unwrap_or(0);
            marker_metrics(count, args[2].as_f64().unwrap_or(0.0))
        }
        other => panic!("no jungle route port dispatches {other}"),
    }
}
