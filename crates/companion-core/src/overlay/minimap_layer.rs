//! The minimap layer of the overlay window, ported from the controller of
//! `ui/minimap-timers.js` (`create`: `observe`, `start`, `frame`), the
//! `onFrame` bridge of `ui/overlay.js` (the frame
//! `publish_native_overlay_minimap` carries) and `renderObservedMinimapLayers`
//! with its two observed layers (`ui/inhibitor-timers.js`,
//! `ui/aram-heal-timers.js`).
//!
//! Three kinds of numbers share the minimap:
//! - legacy markers: dragon and baron from the strict drake history and the
//!   jungle camps the user started by hand, only on a confirmed reference (a
//!   user frame or the measured Map12 profile, never the Map11 formula). They
//!   are the only numbers the native renderer receives;
//! - inhibitors, observed in the live events (`EventTime + 300 s`);
//! - heal relics, observed present→absent transitions of the capture
//!   snapshot (D-66), Map12 only.
//!
//! No clock lives here: every countdown runs against the game time of the
//! payload, and whether the evidence is fresh is the shell's gate decision,
//! handed in. Geometry comes only from [`minimap::resolve_geometry`].

use super::{inhibitors, relics, timeline, timers, valid_unit};
use crate::builds_model::js_ordered;
use crate::i18n::{t, Lang};
use crate::minimap::{self, Calibration, Geometry, GeometrySource, Hud, Point, Rect};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::cell::OnceCell;
use std::collections::BTreeMap;

/// `markers.slice(0, 32)` (minimap-timers.js:158); the backend refuses a
/// frame with more (native_overlay_bridge.rs, `MinimapFrame::valid`).
pub const MARKER_CAP: usize = 32;

/// The storage key the calibrations live under.
pub const CALIBRATION_KEY: &str = crate::prefs::keys::MINIMAP_CALIBRATION_V1;

/// `finite` of the minimap scripts: a JSON number (JSON has no NaN).
fn number(value: Option<&Value>) -> Option<f64> {
    value.filter(|v| v.is_number()).and_then(Value::as_f64)
}

/// A number the way `JSON.stringify` writes it: an integral value has no
/// fraction ("1750", not "1750.0"). The backend reads `remainingSeconds` as
/// an integer and would refuse "100.0".
pub(crate) fn js_number(value: f64) -> Value {
    serde_json::to_value(crate::js_value::JsNumber(value)).unwrap_or(Value::Null)
}

/// `JSON.stringify(JSON.parse(text))` for the numbers the stored values
/// carry: integral numbers lose a fraction the parser kept.
fn js_normalized(value: Value) -> Value {
    match value {
        Value::Number(n) if n.is_f64() => js_number(n.as_f64().unwrap_or(0.0)),
        Value::Array(items) => Value::Array(items.into_iter().map(js_normalized).collect()),
        Value::Object(map) => Value::Object(
            js_ordered(map)
                .into_iter()
                .map(|(key, item)| (key, js_normalized(item)))
                .collect(),
        ),
        other => other,
    }
}

/// A rect of four JSON numbers.
fn rect_of(value: &Value) -> Option<Rect> {
    let field = |key| number(value.get(key));
    Some(Rect {
        x: field("x")?,
        y: field("y")?,
        width: field("width")?,
        height: field("height")?,
    })
}

/// An anchor that is usable as a normalised point (`point` of the scripts).
fn unit_point(value: &Value) -> Option<Point> {
    let (x, y) = (number(value.get("x"))?, number(value.get("y"))?);
    ((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)).then_some(Point { x, y })
}

/// The view of a `live` payload `minimap::resolve_geometry` reads, built as
/// leniently as the JS reads the fields: a field of the wrong type is
/// missing. A minimap side that is no boolean leaves the HUD out, which is
/// what the JS concludes from it too (no layout key, no formula).
fn geometry_live(raw: Option<&Value>) -> Option<minimap::Live> {
    let raw = raw?.as_object()?;
    let map_id = number(raw.get("mapId"))?;
    if map_id != 11.0 && map_id != 12.0 {
        return None;
    }
    let milli = |hud: &Map<String, Value>, key: &str| {
        number(hud.get(key))
            .filter(|n| n.fract() == 0.0 && n.abs() < 9e15)
            .map(|n| n as i64)
    };
    let hud = raw.get("hud").and_then(Value::as_object).and_then(|hud| {
        Some(Hud {
            game_client_rect_px: hud.get("gameClientRectPx").and_then(rect_of),
            flip_minimap: hud.get("flipMinimap")?.as_bool()?,
            minimap_scale_milli: milli(hud, "minimapScaleMilli"),
            global_scale_milli: milli(hud, "globalScaleMilli"),
        })
    });
    Some(minimap::Live {
        map_id: map_id as i32,
        map_terrain: raw
            .get("mapTerrain")
            .and_then(Value::as_str)
            .map(str::to_owned),
        hud,
    })
}

/// `live.hud.gameClientRectPx` with four numbers, the desktop rect of the
/// game client.
pub(crate) fn client_rect(live: Option<&Value>) -> Option<Rect> {
    rect_of(live?.get("hud")?.get("gameClientRectPx")?)
}

/// What `LolData.readJSON("minimapCalibration_v1", {})` hands the minimap.
#[derive(Clone, Debug, Default)]
pub struct Calibrations {
    stored: Stored,
    /// The stored text does not parse. `readJSON` removes such a value the
    /// first time it reads it.
    pub corrupt: bool,
    /// [`Self::table`], built once from `stored`: every geometry resolve
    /// reads it.
    table: BTreeMap<String, Calibration>,
}

/// Two reads of the same stored value are equal. The table is derived from
/// it and may hold NaN rects, which never compare equal.
impl PartialEq for Calibrations {
    fn eq(&self, other: &Self) -> bool {
        self.stored == other.stored && self.corrupt == other.corrupt
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Stored {
    /// Absent, unparsable or `null`: the fallback `{}`.
    #[default]
    Nothing,
    /// An object, in the key order `JSON.parse` gives it.
    Object(Map<String, Value>),
    /// Any other JSON value: no calibration, and a save writes it back as is.
    Other(Value),
}

impl Calibrations {
    pub fn read(raw: Option<&str>) -> Self {
        let Some(raw) = raw else {
            return Self::default();
        };
        match serde_json::from_str::<Value>(raw) {
            Err(_) => Self::of(Stored::Nothing, true),
            Ok(Value::Null) => Self::default(),
            Ok(Value::Object(map)) => Self::of(Stored::Object(js_ordered(map)), false),
            Ok(other) => Self::of(Stored::Other(other), false),
        }
    }

    fn of(stored: Stored, corrupt: bool) -> Self {
        // An entry the JS would find but refuse (`validReference` returns null
        // for it) still has to block every fallback, so it stays in the table
        // with a rect that can never be valid.
        let table = match &stored {
            Stored::Object(map) => map
                .iter()
                .map(|(key, entry)| (key.clone(), calibration_of(entry)))
                .collect(),
            _ => BTreeMap::new(),
        };
        Self {
            stored,
            corrupt,
            table,
        }
    }

    fn object(&self) -> Option<&Map<String, Value>> {
        match &self.stored {
            Stored::Object(map) => Some(map),
            _ => None,
        }
    }

    /// The table `minimap::resolve_geometry` reads.
    pub fn table(&self) -> &BTreeMap<String, Calibration> {
        &self.table
    }

    /// The valid anchors of the stored entry `key`, in its key order.
    fn anchors_of(&self, key: &str) -> Vec<(String, Point)> {
        self.object()
            .and_then(|map| map.get(key))
            .and_then(|entry| entry.get("anchors"))
            .and_then(Value::as_object)
            .map(|anchors| {
                anchors
                    .iter()
                    .filter_map(|(id, p)| unit_point(p).map(|p| (id.clone(), p)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `values[key] = value`, then at most 20 entries, oldest first out
    /// (minimap-timers.js:221-223), as the text `AppStorage.setItem` gets.
    pub(crate) fn saved_with(&self, key: &str, value: Value) -> String {
        let mut map = match &self.stored {
            Stored::Object(map) => map.clone(),
            Stored::Nothing => Map::new(),
            // Assigning a property to a primitive or an array changes nothing
            // JSON.stringify writes.
            Stored::Other(other) => return js_normalized(other.clone()).to_string(),
        };
        map.insert(key.to_owned(), value);
        let mut map = js_ordered(map);
        while map.len() > 20 {
            let Some(first) = map.keys().next().cloned() else {
                break;
            };
            map.shift_remove(&first);
        }
        js_normalized(Value::Object(map)).to_string()
    }
}

/// One stored entry as a typed calibration; see [`Calibrations::table`].
fn calibration_of(entry: &Value) -> Calibration {
    let never = Rect {
        x: f64::NAN,
        y: f64::NAN,
        width: f64::NAN,
        height: f64::NAN,
    };
    let rect = entry
        .as_object()
        .and_then(|entry| entry.get("rect"))
        .filter(|rect| rect.is_object())
        .and_then(rect_of)
        .unwrap_or(never);
    let anchors = entry
        .get("anchors")
        .and_then(Value::as_object)
        .map(|anchors| {
            anchors
                .iter()
                .filter_map(|(id, p)| {
                    let point = Point {
                        x: number(p.get("x"))?,
                        y: number(p.get("y"))?,
                    };
                    Some((id.clone(), point))
                })
                .collect()
        })
        .unwrap_or_default();
    Calibration { rect, anchors }
}

/// `MinimapGeometry.resolveGeometry(live, calibrations, { dpi })`.
pub(crate) fn resolve(
    live: Option<&Value>,
    calibrations: &Calibrations,
    dpi: f64,
) -> Option<Geometry> {
    minimap::resolve_geometry(&geometry_live(live)?, calibrations.table(), dpi)
}

/// `MinimapGeometry.layoutKey(live)`.
pub(crate) fn layout_key(live: Option<&Value>) -> Option<String> {
    minimap::layout_key(&geometry_live(live)?)
}

/// A confirmed reference: the physical frame of a user calibration or of
/// the measured profile, with the anchors in the order the JS keeps them.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub rect: Rect,
    pub anchors: Vec<(String, Point)>,
}

impl Reference {
    pub(crate) fn anchor(&self, id: &str) -> Option<Point> {
        self.anchors
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, point)| *point)
    }
}

/// `legacyReference` (minimap-timers.js:107): only a user frame or the
/// measured profile; the Map11 formula unlocks nothing.
pub(crate) fn legacy_reference(
    live: Option<&Value>,
    calibrations: &Calibrations,
) -> Option<Reference> {
    let geometry = resolve(live, calibrations, 1.0)?;
    let anchors = match geometry.source {
        GeometrySource::User => calibrations.anchors_of(geometry.key.as_deref()?),
        GeometrySource::Measured => minimap::MAP12_MEASURED_PROFILE
            .anchors
            .iter()
            .map(|(id, point)| ((*id).to_owned(), *point))
            .collect(),
        GeometrySource::Formula => return None,
    };
    Some(Reference {
        rect: geometry.physical,
        anchors,
    })
}

/// `targets(live)`.
pub(crate) fn targets(live: Option<&Value>) -> Vec<timers::Target> {
    live.map(|live| timers::targets(&timers::TimerLive::map_fields(live)))
        .unwrap_or_default()
}

/// `label(target)` of the view: side, name, relic index, lane.
pub(crate) fn target_label(target: &timers::Target, lang: Lang) -> String {
    let side = match target.side {
        Some(Some(side)) => format!("{} ", t(&format!("minimap.{side}"), lang)),
        _ => String::new(),
    };
    let index = target.index.map(|i| format!(" {i}")).unwrap_or_default();
    let lane = target.lane.map(|l| format!(" {l}")).unwrap_or_default();
    format!("{side}{}{index}{lane}", t(&target.label_key, lang))
}

/// The overlay window: its client origin on the desktop (physical pixels)
/// and its CSS scale (`devicePixelRatio`). Defined with the augments
/// overlay, which reads the same origin.
pub use super::augments::Origin;

impl Origin {
    /// The origin `renderObservedMinimapLayers` accepts.
    pub fn valid(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.scale.is_finite() && self.scale > 0.0
    }

    /// `clientToCss`: a desktop point in CSS pixels of the window.
    pub fn to_css(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        (self.scale.is_finite() && self.scale > 0.0)
            .then(|| ((x - self.x) / self.scale, (y - self.y) / self.scale))
    }
}

/// One manual camp timer, `{ id, kind, expiresAtGameTime }`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ManualTimer {
    pub id: String,
    pub kind: &'static str,
    pub expires_at_game_time: f64,
}

/// What `frame` reads besides the controller: the four gates of
/// minimap-timers.js:132-135.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameGates {
    pub enabled: bool,
    pub hold_visible: bool,
    pub visible: bool,
    /// The marker frame's evidence is fresh (`fresh()`, strictly below the
    /// TTL on both clocks); the shell's gate decides it.
    pub fresh: bool,
}

impl FrameGates {
    /// The options `render` passes (minimap-timers.js:307-308): numbers need
    /// the master switch and `timers_v1`; move mode opens the hold.
    pub fn of(master: bool, timers_on: bool, moving: bool, hold_open: bool, fresh: bool) -> Self {
        let enabled = master && timers_on;
        Self {
            enabled,
            hold_visible: enabled && (moving || hold_open),
            visible: true,
            fresh,
        }
    }
}

/// One marker of the frame, in desktop pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub id: String,
    pub x_px: f64,
    pub y_px: f64,
    pub kind: &'static str,
    /// `live` (dragon, baron) or `manual` (a started camp).
    pub source: &'static str,
    pub text: String,
    pub remaining_seconds: f64,
    pub expires_at_game_time: f64,
}

/// The markers of one frame (`frame().markers`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MinimapFrame {
    pub markers: Vec<Marker>,
}

/// `MinimapTimers.create()`: the live payload it last accepted, the session
/// and the manual camps in their start order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MinimapController {
    live: Option<Value>,
    /// The typed view of `live` and its calibration targets, read once when
    /// the payload is accepted: every frame builds its markers from them.
    timer_live: timers::TimerLive,
    targets: Vec<timers::Target>,
    session: Option<String>,
    manual: Vec<ManualTimer>,
}

impl MinimapController {
    pub fn new() -> Self {
        Self::default()
    }

    /// `observe(p)`: every `live` payload, before any gate. A new session, an
    /// invalid payload or a game clock that runs backwards ends the manual
    /// camps.
    pub fn observe(&mut self, payload: Option<&Value>) {
        let valid = payload.filter(|p| {
            p.get("inGame") == Some(&Value::Bool(true))
                && p.get("gameId")
                    .and_then(super::js_safe_integer)
                    .is_some_and(|id| id > 0)
                && p.get("sessionKey")
                    .and_then(Value::as_str)
                    .is_some_and(|key| !key.is_empty())
                && number(p.get("gameTime")).is_some_and(|time| time >= 0.0)
        });
        let next = valid.map(|p| {
            format!(
                "{}:{}",
                p["gameId"].as_f64().unwrap_or_default() as u64,
                p["sessionKey"].as_str().unwrap_or_default()
            )
        });
        let backwards = match (payload, &self.live) {
            (Some(p), Some(live)) => matches!(
                (number(p.get("gameTime")), number(live.get("gameTime"))),
                (Some(now), Some(before)) if now < before
            ),
            _ => false,
        };
        if next.is_none() || next != self.session || backwards {
            self.manual.clear();
        }
        self.session = next;
        self.timer_live = valid
            .map(|live| timers::TimerLive::deserialize(live).unwrap_or_default())
            .unwrap_or_default();
        self.targets = timers::targets(&self.timer_live);
        self.live = valid.cloned();
    }

    fn game_time(&self) -> Option<f64> {
        number(self.live.as_ref()?.get("gameTime"))
    }

    /// `start(id, duration, calibrations)`: a manual camp needs fresh
    /// evidence, a confirmed reference, a target that can be started by hand
    /// with a usable point, and a whole number of seconds in 1..=3600. A camp
    /// that runs already keeps its place in the order and restarts.
    pub fn start(
        &mut self,
        id: &str,
        duration: f64,
        calibrations: &Calibrations,
        fresh: bool,
    ) -> bool {
        let Some(game_time) = self.game_time() else {
            return false;
        };
        if !fresh {
            return false;
        }
        let Some(reference) = legacy_reference(self.live.as_ref(), calibrations) else {
            return false;
        };
        let Some(target) = self
            .targets
            .iter()
            .find(|target| target.id == id && target.manual == Some(true))
        else {
            return false;
        };
        let anchor = reference.anchor(id).or(target.point);
        if !anchor.is_some_and(|p| valid_unit(&p))
            || duration.fract() != 0.0
            || !(1.0..=3600.0).contains(&duration)
        {
            return false;
        }
        let timer = ManualTimer {
            id: id.to_owned(),
            kind: target.kind,
            expires_at_game_time: game_time + duration,
        };
        match self.manual.iter_mut().find(|item| item.id == id) {
            Some(item) => *item = timer,
            None => self.manual.push(timer),
        }
        true
    }

    /// `clearManual()`.
    pub fn clear_manual(&mut self) {
        self.manual.clear();
    }

    /// `frame(options)` at a render: like [`peek`](Self::peek), and a manual
    /// camp that has run out leaves the start order for good, as the JS
    /// deletes it there (a later start puts it at the end).
    pub fn frame(&mut self, gates: FrameGates, calibrations: &Calibrations) -> MinimapFrame {
        let frame = self.build(gates, calibrations);
        if frame.is_some() {
            if let Some(game_time) = self.game_time() {
                self.manual
                    .retain(|item| item.expires_at_game_time - game_time > 0.0);
            }
        }
        frame.unwrap_or_default()
    }

    /// The frame for these gates without changing the controller.
    pub fn peek(&self, gates: FrameGates, calibrations: &Calibrations) -> MinimapFrame {
        self.build(gates, calibrations).unwrap_or_default()
    }

    /// `None` where `frame` returns before it reaches the manual camps.
    fn build(&self, gates: FrameGates, calibrations: &Calibrations) -> Option<MinimapFrame> {
        let live = self.live.as_ref()?;
        if !gates.enabled || !gates.hold_visible || !gates.visible || !gates.fresh {
            return None;
        }
        let reference = legacy_reference(Some(live), calibrations)?;
        let client = client_rect(Some(live))?;
        let game_time = self.game_time()?;
        let available = &self.targets;
        // Swiftplay and the other modes have no automatic markers (strict
        // rows only answer on the verified queues and terrain).
        let mut entries: Vec<(String, &'static str, &'static str, f64, f64)> =
            timers::timer_rows_data(&self.timer_live, true)
                .into_iter()
                .filter_map(|row| match row {
                    timers::TimerRow::Objective(row) => Some((
                        row.anchor_key.to_owned(),
                        row.marker_kind,
                        "live",
                        row.rem,
                        row.expires_at_game_time,
                    )),
                    _ => None,
                })
                .collect();
        for item in &self.manual {
            let rem = item.expires_at_game_time - game_time;
            if rem > 0.0 {
                entries.push((
                    item.id.clone(),
                    item.kind,
                    "manual",
                    rem,
                    item.expires_at_game_time,
                ));
            }
        }
        let mut markers = Vec::new();
        for (id, kind, source, rem, expires) in entries {
            let Some(target) = available.iter().find(|target| target.id == id) else {
                continue;
            };
            let Some(anchor) = reference.anchor(&id).or(target.point) else {
                continue;
            };
            if !valid_unit(&anchor) {
                continue;
            }
            let prefix = if source == "manual" { "M " } else { "" };
            markers.push(Marker {
                x_px: client.x + reference.rect.x + anchor.x * reference.rect.width,
                y_px: client.y + reference.rect.y + anchor.y * reference.rect.height,
                id,
                kind,
                source,
                text: format!("{prefix}{}", timers::clock_text(rem)),
                remaining_seconds: rem.ceil(),
                expires_at_game_time: expires,
            });
        }
        markers.truncate(MARKER_CAP);
        Some(MinimapFrame { markers })
    }
}

/// The frame `onFrame` hands `publish_native_overlay_minimap`
/// (ui/overlay.js:1128-1138): the backend's own evidence binding of the
/// latest `live` payload and the markers with the six fields the bridge
/// knows. Without a binding nothing goes out: the output path never invents
/// a timestamp or a game context. The bridge sets its TTL itself.
pub fn bridge_payload(frame: &MinimapFrame, live: Option<&Value>) -> Option<Value> {
    let binding = live?.get("evidenceBinding")?;
    if !timeline::js_truthy(binding) {
        return None;
    }
    let markers: Vec<Value> = frame
        .markers
        .iter()
        .map(|marker| {
            json!({
                "xPx": js_number(marker.x_px),
                "yPx": js_number(marker.y_px),
                "text": marker.text,
                "remainingSeconds": js_number(marker.remaining_seconds),
                "source": marker.source,
                "kind": marker.kind,
            })
        })
        .collect();
    Some(json!({ "evidenceBinding": binding, "markers": markers }))
}

/// `lastNativeMinimapFrame`: a frame goes out only when it differs from the
/// last one that did; a refused publish clears the memory, so the same frame
/// goes out again at the next render.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BridgePublisher {
    last: Option<String>,
}

impl BridgePublisher {
    /// The frame to send now, or `None`.
    pub fn offer(&mut self, payload: Option<Value>) -> Option<Value> {
        let Some(payload) = payload else {
            self.last = None;
            return None;
        };
        let signature = payload.to_string();
        if self.last.as_deref() == Some(signature.as_str()) {
            return None;
        }
        self.last = Some(signature);
        Some(payload)
    }

    /// The host refused a publish (the `.catch` of overlay.js:1138).
    pub fn rejected(&mut self) {
        self.last = None;
    }
}

/// One marker badge (`.minimap-timer`), centred on its CSS point.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkerBadge {
    pub id: String,
    pub text: String,
    pub source: &'static str,
    pub kind: &'static str,
    /// `Manual timer · Blue Wolves` or `Observed event · Baron`, in the UI
    /// language.
    pub title: String,
    pub left: f64,
    pub top: f64,
}

/// One Mayhem player respawn countdown on the minimap surface.
#[derive(Clone, Debug, PartialEq)]
pub struct RespawnBadge {
    pub id: String,
    pub text: String,
    pub tone: timeline::Tone,
    pub left: f64,
    pub top: f64,
}

/// A layer host placed on the game client in CSS pixels
/// (`placeMinimapHost`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerHost {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The inhibitor layer: its host and the labels, placed inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct InhibitorLayer {
    pub host: LayerHost,
    pub spans: Vec<inhibitors::InhibitorSpan>,
}

/// The heal relic layer: its host and the countdowns, placed inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct HealLayer {
    pub host: LayerHost,
    pub spans: Vec<relics::HealSpan>,
}

/// Everything the minimap layer paints in one frame. A layer without a
/// label is hidden (`host.hidden = spans.length === 0`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerView {
    /// The resolved minimap bounds in overlay CSS pixels. This is the same
    /// geometry used by the observed layers, including the client origin.
    pub minimap: Option<LayerHost>,
    pub markers: Vec<MarkerBadge>,
    /// Mayhem player respawns, shown on the minimap surface instead of the
    /// timeline. Empty unless the minimap geometry is resolved.
    pub respawns: Vec<RespawnBadge>,
    pub inhibitors: Option<InhibitorLayer>,
    pub heals: Option<HealLayer>,
}

/// What one frame of the layer is built from. The gates the shell owns
/// (master switch, storage switches, hold keys, evidence age) arrive
/// decided; the evidence the payload itself carries is judged here.
#[derive(Clone, Copy, Debug)]
pub struct LayerInput<'a> {
    /// The latest `live` payload (`lastLive`).
    pub live: Option<&'a Value>,
    /// The accepted `relic-timers` snapshot.
    pub relic: Option<&'a Value>,
    pub calibrations: &'a Calibrations,
    pub origin: Option<Origin>,
    pub moving: bool,
    /// The game clock of the session ran backwards at the last event.
    pub clock_backwards: bool,
    /// The markers of the frame for this moment.
    pub frame: &'a MinimapFrame,
    /// Master switch, `inhibitors_v1`, fresh live evidence and the mode's
    /// hold policy (Mayhem shows observed map timers without a key).
    pub inhibitors_open: bool,
    /// Mayhem player respawns use the timer switch and minimap geometry.
    pub respawns_open: bool,
    /// Master switch, the mode's hold policy and fresh live and relic evidence.
    pub heals_open: bool,
    pub lang: Lang,
}

/// `placeMinimapHost`: the observed layers cover the game client, in CSS pixels.
fn place_host(live: &Value, origin: &Origin) -> Option<LayerHost> {
    let client = client_rect(Some(live))?;
    Some(LayerHost {
        left: (client.x - origin.x) / origin.scale,
        top: (client.y - origin.y) / origin.scale,
        width: client.width / origin.scale,
        height: client.height / origin.scale,
    })
}

/// The resolved minimap bounds in overlay CSS pixels. Unlike the observed
/// layer host, this is the minimap itself and includes the client offset.
fn minimap_host(
    input: &LayerInput<'_>,
    geometry: &OnceCell<Option<Geometry>>,
) -> Option<LayerHost> {
    let origin = input.origin.filter(Origin::valid)?;
    let client = place_host(input.live?, &origin)?;
    let map = layer_geometry(geometry, input, &origin)?.css;
    Some(LayerHost {
        left: client.left + map.x,
        top: client.top + map.y,
        width: map.width,
        height: map.height,
    })
}

impl LayerView {
    /// One frame of the layer (`render` of the marker view plus
    /// `renderObservedMinimapLayers`).
    pub fn build(input: &LayerInput<'_>) -> Self {
        let geometry = OnceCell::new();
        let minimap = minimap_host(input, &geometry);
        Self {
            respawns: mayhem_respawns(input, minimap),
            minimap,
            markers: marker_badges(input),
            inhibitors: inhibitor_layer(input, &geometry),
            heals: heal_layer(input, &geometry),
        }
    }
}

/// Mayhem keeps player respawns on the minimap surface. The live payload gives
/// the countdown and champion identity, while the resolved minimap host gives
/// the only placement geometry; absent geometry produces no row.
fn mayhem_respawns(input: &LayerInput<'_>, host: Option<LayerHost>) -> Vec<RespawnBadge> {
    let (Some(host), Some(live)) = (host, input.live) else {
        return Vec::new();
    };
    if !input.respawns_open || base(input).is_none() {
        return Vec::new();
    }
    let timer_live = timers::TimerLive::deserialize(live).unwrap_or_default();
    timers::timer_rows_data(&timer_live, true)
        .into_iter()
        .filter_map(|row| match row {
            timers::TimerRow::Death(row) => Some(row),
            _ => None,
        })
        // The left edge stays clear of the bridge and the augment strip.
        .take(((host.height - 60.0) / 18.0) as usize)
        .enumerate()
        .map(|(index, row)| RespawnBadge {
            id: row.key,
            text: format!("{} {}", row.lbl, row.val),
            tone: timeline::Tone::of(row.cls),
            left: host.left + 3.0,
            top: host.top + 60.0 + index as f64 * 18.0,
        })
        .collect()
}

/// The geometry the observed layers share in one frame, at `origin.scale`.
fn layer_geometry<'g>(
    geometry: &'g OnceCell<Option<Geometry>>,
    input: &LayerInput<'_>,
    origin: &Origin,
) -> Option<&'g Geometry> {
    geometry
        .get_or_init(|| resolve(input.live, input.calibrations, origin.scale))
        .as_ref()
}

fn marker_badges(input: &LayerInput<'_>) -> Vec<MarkerBadge> {
    let Some(origin) = input.origin else {
        return Vec::new();
    };
    // No running camp, no badge: the targets are only read to name one.
    if input.frame.markers.is_empty() {
        return Vec::new();
    }
    let options = targets(input.live);
    input
        .frame
        .markers
        .iter()
        .filter_map(|marker| {
            let (left, top) = origin.to_css(marker.x_px, marker.y_px)?;
            let what = t(
                if marker.source == "manual" {
                    "minimap.manual"
                } else {
                    "minimap.observed"
                },
                input.lang,
            );
            let place = options
                .iter()
                .find(|target| target.id == marker.id)
                .map(|target| target_label(target, input.lang))
                .unwrap_or_default();
            Some(MarkerBadge {
                id: marker.id.clone(),
                text: marker.text.clone(),
                source: marker.source,
                kind: marker.kind,
                title: format!("{what} · {place}"),
                left,
                top,
            })
        })
        .collect()
}

/// The part of `base` the payload decides: no move mode, a usable origin
/// and `liveEvidenceAllowed` without the master switch and the age, which
/// arrive with the gates.
fn base<'a>(input: &LayerInput<'a>) -> Option<(&'a Map<String, Value>, Origin)> {
    let origin = input.origin.filter(Origin::valid)?;
    let live = input.live?.as_object()?;
    (!input.moving && timeline::evidence_allowed(live, input.clock_backwards))
        .then_some((live, origin))
}

fn inhibitor_layer(
    input: &LayerInput<'_>,
    geometry: &OnceCell<Option<Geometry>>,
) -> Option<InhibitorLayer> {
    if !input.inhibitors_open {
        return None;
    }
    let (live, origin) = base(input)?;
    if !timeline::context_allowed(live) {
        return None;
    }
    let raw = input.live?;
    let host = place_host(raw, &origin)?;
    let geometry = layer_geometry(geometry, input, &origin)?;
    let now = number(live.get("gameTime"))?;
    let model = inhibitors::model(
        &inhibitors::InhibitorLive::deserialize(raw).unwrap_or_default(),
        now,
    );
    let rows: Vec<inhibitors::InhibitorTimerRow> = model.iter().map(Into::into).collect();
    let spans = inhibitors::spans(&rows, &geometry.into());
    (!spans.is_empty()).then_some(InhibitorLayer { host, spans })
}

fn heal_layer(input: &LayerInput<'_>, geometry: &OnceCell<Option<Geometry>>) -> Option<HealLayer> {
    if !input.heals_open {
        return None;
    }
    let (live, origin) = base(input)?;
    // `healContextAllowed`: the bridge queues on Map12's default terrain.
    if !timeline::bridge_context_allowed(live) {
        return None;
    }
    let raw = input.live?;
    let host = place_host(raw, &origin)?;
    let geometry = layer_geometry(geometry, input, &origin)?;
    let snapshot = relics::RelicSnapshot::deserialize(input.relic?).unwrap_or_default();
    let heal_live = relics::HealLive::deserialize(raw).unwrap_or_default();
    let rows: Vec<relics::HealTimerRow> = relics::model(&snapshot, &heal_live)
        .iter()
        .map(Into::into)
        .collect();
    let spans = relics::layout(&rows, &geometry.into());
    (!spans.is_empty()).then_some(HealLayer { host, spans })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live() -> Value {
        json!({
            "inGame": true, "gameId": 7, "sessionKey": "s", "gameTime": 100,
            "gameMode": "CLASSIC", "mapId": 11, "mapNumber": 11, "queueId": 420,
            "mapTerrain": "Default", "events": [],
            "hud": { "gameClientRectPx": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
                     "flipMinimap": false, "minimapScaleMilli": 1000, "globalScaleMilli": 1000 },
        })
    }

    fn calibrated() -> Calibrations {
        Calibrations::read(Some(
            r#"{"11:Default:1920:1080:1000:1000:0":{"rect":{"x":1640,"y":800,"width":280,"height":280},"anchors":{}}}"#,
        ))
    }

    fn open() -> FrameGates {
        FrameGates::of(true, true, false, true, true)
    }

    #[test]
    fn the_frame_holds_at_most_thirty_two_markers() {
        // Real data reaches 16 at most (two pits, fourteen camps); the cap is
        // the bridge's limit, so it is pinned on its own.
        let mut controller = MinimapController::new();
        controller.observe(Some(&live()));
        let calibrations = calibrated();
        let camps: Vec<String> = targets(Some(&live()))
            .into_iter()
            .filter(|target| target.manual == Some(true))
            .map(|target| target.id)
            .collect();
        for id in &camps {
            assert!(controller.start(id, 60.0, &calibrations, true), "{id}");
        }
        let one = controller.peek(open(), &calibrations).markers[0].clone();
        controller.manual = (0..40)
            .map(|i| ManualTimer {
                id: one.id.clone(),
                kind: "jungle",
                expires_at_game_time: 200.0 + f64::from(i),
            })
            .collect();
        // The bridge's limit, written out: `MinimapFrame::valid` refuses 33.
        assert_eq!(controller.peek(open(), &calibrations).markers.len(), 32);
    }

    #[test]
    fn a_number_is_written_the_way_json_stringify_writes_it() {
        assert_eq!(js_number(1750.0).to_string(), "1750");
        assert_eq!(js_number(-0.0).to_string(), "0");
        assert_eq!(js_number(0.25).to_string(), "0.25");
        assert_eq!(js_number(10.0 / 280.0).to_string(), "0.03571428571428571");
    }

    #[test]
    fn a_save_keeps_twenty_entries_and_the_key_order() {
        let entries: Map<String, Value> = (0..20)
            .map(|i| (format!("k{i}"), json!({ "rect": {} })))
            .collect();
        let stored = Calibrations::read(Some(&Value::Object(entries).to_string()));
        let saved: Value =
            serde_json::from_str(&stored.saved_with("new", json!({ "rect": 1 }))).unwrap();
        let keys: Vec<&String> = saved.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 20);
        assert_eq!(keys[0], "k1", "the oldest entry leaves");
        assert_eq!(keys[19], "new");
        let again: Value =
            serde_json::from_str(&stored.saved_with("k5", json!({ "rect": 2 }))).unwrap();
        let keys: Vec<&String> = again.as_object().unwrap().keys().collect();
        assert_eq!(keys[5], "k5", "an existing key keeps its place");
    }

    #[test]
    fn an_invalid_user_entry_blocks_every_fallback() {
        let measured = json!({
            "mapId": 12, "mapTerrain": "Default",
            "hud": { "gameClientRectPx": { "x": 0, "y": 0, "width": 2560, "height": 1440 },
                     "flipMinimap": false, "minimapScaleMilli": 1470, "globalScaleMilli": 550 },
        });
        let empty = Calibrations::read(None);
        assert!(resolve(Some(&measured), &empty, 1.0).is_some());
        for entry in [
            r#""text""#,
            r#"{"rect":"no"}"#,
            r#"{"rect":{"x":1,"y":1,"width":"2","height":2}}"#,
        ] {
            let stored = Calibrations::read(Some(&format!(
                r#"{{"12:Default:2560:1440:1470:550:0":{entry}}}"#
            )));
            assert_eq!(resolve(Some(&measured), &stored, 1.0), None, "{entry}");
        }
        assert!(Calibrations::read(Some("not json")).corrupt);
        assert!(!Calibrations::read(Some("null")).corrupt);
    }

    #[test]
    fn two_reads_of_one_stored_value_are_equal() {
        // The refused entry stands in the table with a NaN rect; equality
        // compares what is stored, so a value equals a second read of itself.
        let text = r#"{"12:Default:2560:1440:1470:550:0":{"rect":"no"}}"#;
        let stored = Calibrations::read(Some(text));
        assert!(stored.table()["12:Default:2560:1440:1470:550:0"]
            .rect
            .x
            .is_nan());
        assert_eq!(stored, Calibrations::read(Some(text)));
        assert_ne!(stored, Calibrations::read(Some("{}")));
    }
}
