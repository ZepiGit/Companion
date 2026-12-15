//! The enemy jungler as the overlay page keeps it: the controller of
//! `ui/jungle-tracker.js` (`createController`), the status card
//! (`createPanelView`), the minimap layer with its cross-fade
//! (`createHeatmapView`, `createHeatmapRenderer`) and the moments the page
//! renders them (`ui/overlay.js:1156-1195`).
//!
//! The page builds a DOM and keeps it until the next render, so this module
//! keeps the same: [`Page`] holds what the card and the layer show, and
//! renders when the events of the page say so. What shows, the texts, every
//! timer and every decision of the fade are pinned to the running page by
//! `tests/golden/overlay_jungler_panel.json`
//! (`tools/oracle/cases/overlay_jungler_panel.mjs`). Nothing here reads a
//! clock: the caller hands in both, [`Clocks`]. Ages count on the monotonic
//! one; the wall clock only places a snapshot's `observedAtUnixMs` on it.
//!
//! Only estimates are drawn: the cells of a probability frame, never a point.

use serde_json::{json, Value};

use crate::i18n::{self, Lang};

use super::jungler as pure;
use super::minimap_layer::Origin;

/// The two clocks of one moment: `Date.now()` and the monotonic line, both in
/// milliseconds.
pub use super::jungle_route::Clocks;

/// A request for the tracker's snapshot that the host has not answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HydrationId(pub u64);

/// How the catalogue names the icon of a champion (`LolData.champIconUrl`):
/// the URL once it knows the champion, none before.
#[derive(Clone, Default)]
pub struct IconLookup(Option<std::sync::Arc<dyn Fn(i64) -> Option<String> + Send + Sync>>);

impl IconLookup {
    pub fn new(lookup: impl Fn(i64) -> Option<String> + Send + Sync + 'static) -> Self {
        Self(Some(std::sync::Arc::new(lookup)))
    }

    fn url(&self, champion_id: i64) -> Option<String> {
        self.0.as_ref()?(champion_id)
    }

    /// Whether `other` is this lookup or a clone of it. Two lookups built apart
    /// are never the same, whatever they answer.
    pub fn is_same(&self, other: &IconLookup) -> bool {
        match (&self.0, &other.0) {
            (Some(this), Some(that)) => std::sync::Arc::ptr_eq(this, that),
            (None, None) => true,
            _ => false,
        }
    }
}

impl std::fmt::Debug for IconLookup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IconLookup")
    }
}

/// What the page reads when it renders.
#[derive(Clone, Debug)]
pub struct Env {
    /// `I18N.getLang()`.
    pub lang: Lang,
    /// `overlaysAllowed()`.
    pub allowed: bool,
    /// The panel's hold lets it show (`data-holdhidden` is absent).
    pub hold_open: bool,
    /// Move mode is on.
    pub moving: bool,
    /// The window's origin and scale, once known.
    pub origin: Option<Origin>,
    /// Animations run: `uiAnim_v1` is not `"0"` and the system does not ask
    /// for reduced motion.
    pub animates: bool,
    /// The speech engine behind the voice callouts.
    pub speech: Speech,
    /// The catalogue's champion icons, as they are when the card is built.
    pub icon: IconLookup,
}

/// The state of the voice callouts' engine (`speech.getState()`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Speech {
    #[default]
    Ready,
    Unavailable,
    Failed(String),
}

/// How much of the status card's tint a level carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Muted,
    Safe,
    Info,
    Warning,
    Danger,
}

impl Level {
    fn of(name: &str) -> Self {
        match name {
            "safe" => Self::Safe,
            "info" => Self::Info,
            "warning" => Self::Warning,
            "danger" => Self::Danger,
            _ => Self::Muted,
        }
    }
}

/// The head of the card: the champion and what is known of its state.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    /// The icon's URL when the catalogue knew the champion as the card was
    /// built (`iconUrl(championId)`). The page builds no `img` otherwise and
    /// asks again only at its next render.
    pub icon: Option<String>,
    pub name: String,
    pub chip: Option<String>,
}

/// The line under the head.
#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    /// `.ov-jungler__detail`, under a head.
    Line(String),
    /// `.ov-jungler__none`, the card without a jungler.
    None(String),
}

/// The card itself, `.ov-jungler`.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub level: Level,
    pub head: Option<Head>,
    pub detail: Detail,
}

/// `.gank-sighting`: where the jungler was seen and how long ago.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub seen: String,
    pub ago: String,
    /// `gank-sighting--fresh`, the first five seconds.
    pub fresh: bool,
}

/// What a tracking card shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Tracking {
    pub card: Card,
    pub strip: Option<Strip>,
    /// The note that the heatmap is an estimate.
    pub estimate: Option<String>,
    /// The note that voice callouts do not work.
    pub speech: Option<String>,
}

/// What follows the card's title.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Tracking(Tracking),
    /// A state that is not tracking: a note and its explanation.
    State {
        note: String,
        detail: String,
    },
}

/// The children of `#jungler`.
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    pub title: String,
    pub body: Body,
}

/// `#jungler`: whether the page hides it and what its children are.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelNode {
    pub hidden: bool,
    pub content: Option<Content>,
    /// How often the page replaced the children.
    pub rebuilds: u64,
    /// The monotonic moment of the last replacement. The CSS animations of
    /// the new elements begin there.
    pub built_at_ms: f64,
}

/// The layer over the minimap as the page's DOM holds it: what its elements
/// carry stays until a render changes it, whether or not they show.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatNode {
    /// `#jungler-heatmap`, hidden at the start.
    pub hidden: bool,
    /// Its place, once a render has set one.
    pub rect: Option<Rect>,
    /// The canvas.
    pub canvas_hidden: bool,
    /// The respawn chip and its text.
    pub respawn_hidden: bool,
    pub chip: String,
    /// The tag that says the cells are an estimate.
    pub tag_hidden: bool,
    pub tag: String,
}

/// The layer over the minimap, as it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub rect: Rect,
    pub body: LayerBody,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LayerBody {
    /// The probability cells and the tag that says they are an estimate.
    Cells { tag: String },
    /// The jungler is dead: how long until it is back.
    Respawn { chip: String },
}

/// A blob of the heatmap: a radial gradient from `alpha` at its centre to
/// nothing at its edge, in CSS pixels of the layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Blob {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub color: [i64; 3],
    pub alpha: f64,
}

/// One command run on the canvas: `setTransform`, `clearRect` and the blobs
/// that follow.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    pub at_ms: f64,
    pub transform: [f64; 6],
    pub clear: Option<[f64; 4]>,
    pub blobs: Vec<Blob>,
}

/// What the canvas shows now.
#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    /// CSS size of the layer.
    pub size: (f64, f64),
    pub blobs: Vec<Blob>,
}

/// `HEAT.gameStaleMs`: the game counts as over after this long without a
/// moving game clock.
pub(crate) const GAME_STALE_MS: f64 = 15_000.0;
/// `HEAT.fadeMs`.
pub const FADE_MS: f64 = 350.0;
/// The interval of the 30 Hz draw targets, `1000 / HEAT.drawHz`.
const DRAW_INTERVAL_MS: f64 = 1000.0 / 30.0;
/// The `+ 5` of the timers that wait for a deadline.
const TIMER_MARGIN_MS: f64 = 5.0;
/// The refresh of the card while a sighting strip counts seconds.
const STRIP_TICK_MS: f64 = 1000.0;
/// Statuses in which a game is running (`LIVE_STATUSES`).
pub(crate) const LIVE_STATUSES: [&str; 4] = [
    "unsupported",
    "needs_calibration",
    "loading_icons",
    "tracking",
];
/// `STRIP.expireMs` and `HEAT.frameTtlMs`: a snapshot that did not arrive as an
/// event gets no receipt for a sighting or a frame that is already older.
const STRIP_LIFETIME_MS: f64 = 180_000.0;
const FRAME_LIFETIME_MS: f64 = 3_500.0;
/// `retryMs` of the controller: it asks for its snapshot again after this long.
const RETRY_MS: f64 = 5_000.0;
/// How many sighting receipts the controller remembers.
const RECEIPT_CAP: usize = 64;
/// The shell reads its monotonic clock in nanoseconds: a moment within one of
/// them of a deadline has reached it.
pub const CLOCK_RESOLUTION_MS: f64 = 1e-6;

// ---------------------------------------------------------------------------
// The two CSS animations of the card (ui/jungle-tracker.css:44, 49). They
// begin when the page builds their element, which is every render, so the
// caller measures from [`PanelNode::built_at_ms`].

/// `jungle-pulse`: the glow around a danger card runs `1s ease-in-out
/// infinite alternate` from opacity 0 to 1. `elapsed_ms` is the time since
/// its element was built; the result is the opacity of the glow.
pub fn glow_opacity(elapsed_ms: f64) -> f64 {
    let elapsed = elapsed_ms.max(0.0);
    let iteration = (elapsed / 1000.0).floor();
    let progress = elapsed / 1000.0 - iteration;
    // Every second iteration runs backwards.
    let directed = if iteration % 2.0 == 1.0 {
        1.0 - progress
    } else {
        progress
    };
    ease_in_out(directed)
}

/// How long a fresh sighting's strip pulses: `1.2s ease-in-out 2`.
pub const STRIP_PULSE_MS: f64 = 2400.0;

/// The background of a fresh strip (`jungle-sighting-pulse`): from nothing at
/// the start to `rgba(245, 196, 81, .18)` in the middle and back, each half
/// eased. The result is how much of that colour shows, in `[0, 1]`; after the
/// second iteration nothing does.
pub fn strip_glow(elapsed_ms: f64) -> f64 {
    let elapsed = elapsed_ms.max(0.0);
    if elapsed >= STRIP_PULSE_MS {
        return 0.0;
    }
    let progress = (elapsed / 1200.0).fract();
    if progress < 0.5 {
        ease_in_out(progress * 2.0)
    } else {
        1.0 - ease_in_out((progress - 0.5) * 2.0)
    }
}

/// `ease-in-out`, `cubic-bezier(0.42, 0, 0.58, 1)`: the curve's y where its x
/// is `x`.
fn ease_in_out(x: f64) -> f64 {
    const X1: f64 = 0.42;
    const X2: f64 = 0.58;
    let at = |t: f64, a: f64, b: f64| {
        3.0 * (1.0 - t).powi(2) * t * a + 3.0 * (1.0 - t) * t * t * b + t.powi(3)
    };
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for _ in 0..60 {
        let mid = (low + high) / 2.0;
        if at(mid, X1, X2) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    at((low + high) / 2.0, 0.0, 1.0)
}

impl Content {
    /// Whether the card has an element that animates `elapsed_ms` after the
    /// page built it: the glow of a danger card, always, or the pulse of a
    /// fresh strip until it has run twice.
    pub fn animates_at(&self, elapsed_ms: f64) -> bool {
        match &self.body {
            Body::Tracking(tracking) => {
                tracking.card.level == Level::Danger
                    || tracking
                        .strip
                        .as_ref()
                        .is_some_and(|strip| strip.fresh && elapsed_ms < STRIP_PULSE_MS)
            }
            Body::State { .. } => false,
        }
    }
}

// ---------------------------------------------------------------------------
// The controller.

/// A snapshot the controller holds, validated.
#[derive(Clone, Debug)]
struct Held {
    value: Value,
    revision: i64,
    /// `observedAtUnixMs` placed on the monotonic line: the moment the
    /// observation happened, from the age it already had on arrival.
    observed_ms: f64,
}

impl Held {
    fn status(&self) -> &str {
        self.value["status"].as_str().unwrap_or("")
    }

    fn session(&self) -> Option<&str> {
        self.value["sessionKey"].as_str()
    }

    /// The session a sighting is received under. The page asks
    /// `!snapshot.sessionKey` there, which an empty key fails as well as a
    /// missing one (ui/jungle-tracker.js:433, 442).
    fn sighting_session(&self) -> Option<&str> {
        self.session().filter(|session| !session.is_empty())
    }

    fn game_time(&self) -> Option<f64> {
        self.value["gameTime"].as_f64()
    }

    fn flag(&self, key: &str) -> bool {
        self.value["config"][key] == Value::Bool(true)
    }

    fn present(&self, key: &str) -> Option<&Value> {
        Some(&self.value[key]).filter(|value| !value.is_null())
    }
}

/// `clock` of the controller: the reference moment of a session's game time.
#[derive(Clone, Debug)]
struct GameClock {
    session: Option<String>,
    game_time: Option<f64>,
    at_ms: f64,
}

#[derive(Clone, Debug)]
struct ProbabilityReceipt {
    session: Option<String>,
    frame: Value,
    /// When the frame was received; none for one that was already too old on
    /// a snapshot that did not arrive as an event.
    at_ms: Option<f64>,
}

/// Where a snapshot came from (`source` of `accept`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The `jungle-tracker` event.
    Event,
    /// The host's answer to `get_jungle_tracker_snapshot`.
    Snapshot,
}

/// `createController`, without the commands and the hydration: the overlay
/// process takes its snapshots from events only.
#[derive(Clone, Debug, Default)]
struct Tracker {
    current: Option<Held>,
    clock: Option<GameClock>,
    /// First local receipt of each sighting, per session and sensor stamp; none
    /// for one that was too old when a snapshot that is no event brought it.
    receipts: Vec<(String, Option<f64>)>,
    probability: Option<ProbabilityReceipt>,
}

impl Tracker {
    /// `accept(raw, "event")`: revisions are strictly monotonic, older or
    /// equal states are dropped.
    fn accept(&mut self, raw: &Value, source: Source, clocks: Clocks) -> bool {
        let Some(value) = pure::validate_snapshot(raw) else {
            return false;
        };
        let revision = value["revision"].as_i64().unwrap_or(0);
        if self
            .current
            .as_ref()
            .is_some_and(|held| revision <= held.revision)
        {
            return false;
        }
        let observed = value["observedAtUnixMs"].as_f64().unwrap_or(0.0);
        let held = Held {
            value,
            revision,
            observed_ms: clocks.mono_ms - (clocks.wall_ms - observed),
        };
        self.track_clock(&held, observed, clocks);
        self.note_sighting(&held, source, clocks);
        self.note_probability(&held, source, clocks);
        self.current = Some(held);
        true
    }

    /// `trackClock`: the reference moment is the arrival, or the observation
    /// when that lies earlier.
    fn track_clock(&mut self, held: &Held, observed: f64, clocks: Clocks) {
        let session = held.session().map(str::to_owned);
        let game_time = held.game_time();
        let unchanged = self
            .clock
            .as_ref()
            .is_some_and(|clock| clock.session == session && clock.game_time == game_time);
        if unchanged {
            return;
        }
        let behind = if observed > 0.0 {
            (clocks.wall_ms - observed).max(0.0)
        } else {
            0.0
        };
        self.clock = Some(GameClock {
            session,
            game_time,
            at_ms: clocks.mono_ms - behind,
        });
    }

    /// The receipt key of a sighting: its session and sensor stamp.
    fn receipt_key(session: &str, sighting: &Value) -> String {
        format!(
            "{session}|{}",
            sighting["timestamp"].as_f64().unwrap_or(0.0)
        )
    }

    /// `noteReceipt`: a sighting is received once per session and stamp.
    fn note_sighting(&mut self, held: &Held, source: Source, clocks: Clocks) {
        let (Some(sighting), Some(session)) = (held.present("sighting"), held.sighting_session())
        else {
            return;
        };
        let key = Self::receipt_key(session, sighting);
        if self.receipts.iter().any(|(known, _)| *known == key) {
            return;
        }
        let stamp = sighting["timestamp"].as_f64().unwrap_or(0.0);
        let too_old =
            source != Source::Event && clocks.wall_ms - stamp * 1000.0 > STRIP_LIFETIME_MS;
        self.receipts
            .push((key, (!too_old).then_some(clocks.mono_ms)));
        if self.receipts.len() > RECEIPT_CAP {
            self.receipts.remove(0);
        }
    }

    /// `noteProbabilityReceipt`: a frame is new when its session or its
    /// content differs from the last one seen; an unchanged repeat does not
    /// renew its lifetime.
    fn note_probability(&mut self, held: &Held, source: Source, clocks: Clocks) {
        let Some(frame) = held.present("probability") else {
            return;
        };
        let session = held.session().map(str::to_owned);
        if self
            .probability
            .as_ref()
            .is_some_and(|last| last.session == session && last.frame == *frame)
        {
            return;
        }
        let stamp = frame["timestamp"].as_f64().unwrap_or(0.0);
        let too_old =
            source != Source::Event && clocks.wall_ms - stamp * 1000.0 > FRAME_LIFETIME_MS;
        self.probability = Some(ProbabilityReceipt {
            session,
            frame: frame.clone(),
            at_ms: (!too_old).then_some(clocks.mono_ms),
        });
    }

    /// `probabilityReceivedAt`: the receipt of the frame in the current
    /// snapshot.
    fn probability_received_at(&self) -> Option<f64> {
        let held = self.current.as_ref()?;
        held.present("probability")?;
        self.probability.as_ref()?.at_ms
    }

    /// `sightingReceivedAt`.
    fn sighting_received_at(&self) -> Option<f64> {
        let held = self.current.as_ref()?;
        let sighting = held.present("sighting")?;
        let session = held.sighting_session()?;
        let key = Self::receipt_key(session, sighting);
        self.receipts
            .iter()
            .find(|(known, _)| *known == key)
            .and_then(|(_, at)| *at)
    }

    /// `isGameLive`: a game runs while its clock moves; it counts as over
    /// after [`GAME_STALE_MS`] without a new game time.
    fn is_game_live(&self, now_ms: f64) -> bool {
        let Some(held) = &self.current else {
            return false;
        };
        if !LIVE_STATUSES.contains(&held.status()) || held.session().is_none() {
            return false;
        }
        let reference = match (&self.clock, held.game_time()) {
            (Some(clock), Some(_)) => clock.at_ms,
            _ => held.observed_ms,
        };
        now_ms - reference <= GAME_STALE_MS
    }
}

// ---------------------------------------------------------------------------
// Texts.

/// `format` of the script: `{name}` is replaced by its variable, a name that
/// has none stays as it is.
fn fill(text: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let name_len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let closes = name_len > 0 && after[name_len..].starts_with('}');
        let value = closes
            .then(|| vars.iter().find(|(name, _)| *name == &after[..name_len]))
            .flatten();
        match value {
            Some((_, value)) => {
                out.push_str(value);
                rest = &after[name_len + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `tr(key, vars)`: the dictionary's text in `lang`, then the variables.
pub(crate) fn tr(lang: Lang, key: &str, vars: &[(&str, String)]) -> String {
    fill(&i18n::t(key, lang), vars)
}

/// What `describeJungler` makes of a status: the card's level, its chip and
/// its detail line.
pub struct Described {
    pub level: Level,
    pub chip: Option<String>,
    pub detail: String,
}

pub fn describe(status: &Value, lang: Lang) -> Described {
    let level = Level::of(status["level"].as_str().unwrap_or("muted"));
    let location = status["location"].as_str();
    let seconds = status["seconds"].as_f64();
    let last_seen = |location: &str| {
        tr(
            lang,
            "jungle.panel.lastSeen",
            &[("location", location.to_owned())],
        )
    };
    match status["kind"].as_str().unwrap_or("") {
        "none" => Described {
            level: Level::Muted,
            chip: None,
            detail: tr(lang, "jungle.panel.none", &[]),
        },
        "dead" => Described {
            level,
            chip: Some(tr(lang, "jungle.panel.dead", &[])),
            detail: match seconds {
                None => tr(lang, "jungle.panel.respawnUnknown", &[]),
                Some(seconds) => tr(
                    lang,
                    "jungle.panel.respawnIn",
                    &[("seconds", crate::format::js_number_string(seconds))],
                ),
            },
        },
        "spotted" => Described {
            level,
            chip: Some(tr(lang, "jungle.panel.spotted", &[])),
            detail: location.unwrap_or("").to_owned(),
        },
        "mia" => Described {
            level,
            chip: Some(format!(
                "{} {}",
                tr(lang, "jungle.panel.mia", &[]),
                pure::clock_text(seconds.unwrap_or(0.0))
            )),
            detail: match location {
                None => tr(lang, "jungle.panel.notSeen", &[]),
                Some(location) => last_seen(location),
            },
        },
        "fading" => Described {
            level,
            chip: Some(tr(
                lang,
                "jungle.panel.agoShort",
                &[(
                    "time",
                    format!(
                        "{}s",
                        crate::format::js_number_string(seconds.unwrap_or(0.0))
                    ),
                )],
            )),
            detail: last_seen(location.unwrap_or("")),
        },
        _ => Described {
            level: Level::Muted,
            chip: None,
            detail: tr(lang, "jungle.panel.notSeen", &[]),
        },
    }
}

// ---------------------------------------------------------------------------
// The card.

/// The context `heatmap_plan` is judged under: the card and the layer ask
/// the same question with the gates each side owns.
fn heatmap_context(
    now_ms: f64,
    game_live: bool,
    received: Option<f64>,
    moving: bool,
    allowed: bool,
) -> Value {
    json!({
        "nowMs": now_ms,
        "gameLive": game_live,
        "probabilityReceivedAt": received,
        "moving": moving,
        "allowed": allowed,
    })
}

/// `describeTracker`: which state the tracker is in, as far as the card
/// needs it.
struct Model {
    /// `inGame`: a game is running and the tracker works in it.
    in_game: bool,
    /// The state of a running game (a status), for the notes of those that
    /// are not tracking.
    status: String,
    reason: Option<String>,
    strip: Option<Value>,
    jungler: Option<Value>,
    heatmap_active: bool,
}

fn describe_tracker(tracker: &Tracker, now_ms: f64) -> Model {
    let mut model = Model {
        in_game: false,
        status: String::new(),
        reason: None,
        strip: None,
        jungler: None,
        heatmap_active: false,
    };
    let Some(held) = &tracker.current else {
        return model;
    };
    model.reason = held.value["reason"].as_str().map(str::to_owned);
    let status = held.status();
    let game_live = tracker.is_game_live(now_ms);
    if matches!(
        status,
        "disabled" | "waiting_game" | "unavailable" | "time_limit"
    ) || !game_live
    {
        return model;
    }
    model.in_game = true;
    model.status = status.to_owned();
    model.strip = pure::sighting_strip(Some(&held.value), now_ms, tracker.sighting_received_at());
    model.jungler = held.present("jungler").cloned();
    if status == "tracking" {
        let plan = pure::heatmap_plan(
            Some(&held.value),
            &heatmap_context(
                now_ms,
                game_live,
                tracker.probability_received_at(),
                false,
                true,
            ),
        );
        model.heatmap_active = plan["mode"] == "cells";
    }
    model
}

/// `buildJunglerBlock` of a tracking card, or the note and detail of the
/// states that are not tracking.
fn build_body(model: &Model, held: &Held, env: &Env) -> Body {
    let lang = env.lang;
    if model.status != "tracking" {
        let key = |suffix: &str| format!("jungle.status.{}{suffix}", model.status);
        return Body::State {
            note: tr(lang, &key(""), &[]),
            detail: model
                .reason
                .clone()
                .unwrap_or_else(|| tr(lang, &key("Body"), &[])),
        };
    }
    let status = match &model.jungler {
        Some(jungler) => pure::derive_jungler_status(jungler),
        None => json!({"kind": "none", "level": "muted", "location": null, "seconds": 0}),
    };
    let described = describe(&status, lang);
    let head = model.jungler.as_ref().map(|jungler| Head {
        icon: jungler["championId"]
            .as_i64()
            .filter(|id| *id != 0)
            .and_then(|id| env.icon.url(id)),
        name: jungler["champion"].as_str().unwrap_or("").to_owned(),
        chip: described.chip.clone(),
    });
    let detail = if head.is_some() {
        Detail::Line(described.detail)
    } else {
        Detail::None(described.detail)
    };
    let strip = model.strip.as_ref().map(|strip| Strip {
        seen: tr(
            lang,
            "jungle.strip.seen",
            &[(
                "location",
                strip["location"].as_str().unwrap_or("").to_owned(),
            )],
        ),
        ago: tr(
            lang,
            "jungle.strip.ago",
            &[(
                "seconds",
                crate::format::js_number_string(strip["seconds"].as_f64().unwrap_or(0.0)),
            )],
        ),
        fresh: strip["fresh"] == Value::Bool(true),
    });
    let speech = match &env.speech {
        Speech::Ready => None,
        _ if !held.flag("calloutsEnabled") => None,
        Speech::Unavailable => Some(tr(lang, "jungle.speech.unavailable", &[])),
        Speech::Failed(error) => Some(tr(lang, "jungle.speech.error", &[("error", error.clone())])),
    };
    Body::Tracking(Tracking {
        card: Card {
            level: described.level,
            head,
            detail,
        },
        strip,
        estimate: model
            .heatmap_active
            .then(|| tr(lang, "jungle.estimate.note", &[])),
        speech,
    })
}

// ---------------------------------------------------------------------------
// The cross-fade.

/// A frame's cells and the factor its spread and unseen time give them.
#[derive(Clone, Debug)]
struct Target {
    cells: Vec<Value>,
    factor: f64,
}

#[derive(Clone, Copy, Debug)]
struct Backing {
    width: f64,
    height: f64,
    dpr: f64,
}

/// A running fade: where it comes from, where it goes and where its 30 Hz
/// targets are.
#[derive(Clone, Debug)]
struct Anim {
    from: Option<Target>,
    target: Target,
    size: (f64, f64),
    dpr: f64,
    start_ms: f64,
    /// The next target, in milliseconds after the start; the first callback
    /// draws whatever it is.
    next_due_ms: f64,
}

/// `createHeatmapRenderer`: draws frames with a 350 ms cross-fade, at 30 Hz
/// at most, the first and the last image always.
#[derive(Clone, Debug, Default)]
struct Fade {
    committed: Option<Target>,
    backing: Option<Backing>,
    anim: Option<Anim>,
    canvas: Option<Canvas>,
    generation: u64,
    /// The recorded canvas commands while a test records them.
    #[cfg(any(test, feature = "test-support"))]
    log: Option<Vec<Draw>>,
}

impl Fade {
    fn size_canvas(&mut self, size: (f64, f64), dpr: f64) -> bool {
        let width = (size.0 * dpr).round().max(1.0);
        let height = (size.1 * dpr).round().max(1.0);
        if self
            .backing
            .is_some_and(|b| b.width == width && b.height == height && b.dpr == dpr)
        {
            return false;
        }
        self.backing = Some(Backing { width, height, dpr });
        true
    }

    fn blobs(cells: &[Value], size: (f64, f64), factor: f64) -> Vec<Blob> {
        pure::blob_specs(cells, &json!({"width": size.0, "height": size.1}), factor)
            .into_iter()
            .map(|spec| Blob {
                x: spec["x"].as_f64().unwrap_or(0.0),
                y: spec["y"].as_f64().unwrap_or(0.0),
                radius: spec["radius"].as_f64().unwrap_or(0.0),
                color: [0, 1, 2].map(|i| spec["color"][i].as_i64().unwrap_or(0)),
                alpha: spec["alpha"].as_f64().unwrap_or(0.0),
            })
            .collect()
    }

    /// Keeps a canvas command while a test records them; the shipped build
    /// never builds one.
    fn record(&mut self, draw: impl FnOnce() -> Draw) {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(log) = &mut self.log {
            log.push(draw());
        }
        #[cfg(not(any(test, feature = "test-support")))]
        let _ = draw;
    }

    /// `draw`: the old image fades out under the new one coming in.
    fn draw(
        &mut self,
        size: (f64, f64),
        dpr: f64,
        from: Option<&Target>,
        to: &Target,
        progress: f64,
        now_ms: f64,
    ) {
        let mut blobs = Vec::new();
        if let Some(from) = from.filter(|_| progress < 1.0) {
            blobs.extend(Self::blobs(
                &from.cells,
                size,
                from.factor * (1.0 - progress),
            ));
        }
        blobs.extend(Self::blobs(&to.cells, size, to.factor * progress));
        // The recorded copy is only made while recording.
        self.record(|| Draw {
            at_ms: now_ms,
            transform: [dpr, 0.0, 0.0, dpr, 0.0, 0.0],
            clear: Some([0.0, 0.0, size.0, size.1]),
            blobs: blobs.clone(),
        });
        self.canvas = Some(Canvas { size, blobs });
        self.generation += 1;
    }

    /// `paint(frame, size, dpr)`.
    fn paint(&mut self, frame: &Value, size: (f64, f64), dpr: f64, now_ms: f64, reduced: bool) {
        if self.size_canvas(size, dpr) {
            self.anim = None;
            self.committed = None;
        }
        let next = Target {
            cells: frame["cells"].as_array().cloned().unwrap_or_default(),
            factor: pure::frame_factor(frame),
        };
        if let (Some(committed), None) = (&self.committed, &self.anim) {
            if committed.cells == next.cells {
                // Same cells: only the spread or unseen factor changed, so
                // update at once.
                if committed.factor != next.factor {
                    self.draw(size, dpr, None, &next, 1.0, now_ms);
                    self.committed = Some(next);
                }
                return;
            }
        }
        // Drawing the same target again must not restart a running fade.
        if self.anim.as_ref().is_some_and(|anim| {
            anim.target.factor == next.factor && anim.target.cells == next.cells
        }) {
            return;
        }
        self.anim = None;
        let from = self.committed.clone();
        if from.is_none() || reduced {
            self.draw(size, dpr, None, &next, 1.0, now_ms);
            self.committed = Some(next);
            return;
        }
        self.anim = Some(Anim {
            from,
            target: next,
            size,
            dpr,
            start_ms: now_ms,
            next_due_ms: f64::NEG_INFINITY,
        });
    }

    /// `clear()`.
    fn clear(&mut self, now_ms: f64) {
        self.anim = None;
        self.committed = None;
        if let Some(backing) = self.backing {
            self.record(|| Draw {
                at_ms: now_ms,
                transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                clear: Some([0.0, 0.0, backing.width, backing.height]),
                blobs: Vec::new(),
            });
            self.canvas = None;
            self.generation += 1;
        }
    }

    /// The callback of the display's refresh. Intermediate images are drawn
    /// at 30 Hz at most, phase-locked to the start of the fade: the first
    /// callback and the one that reaches progress 1 always draw, in between
    /// only the first callback at or after each target does.
    fn frame(&mut self, now_ms: f64) {
        let Some(mut anim) = self.anim.take() else {
            return;
        };
        let elapsed = now_ms - anim.start_ms;
        let progress = (elapsed / FADE_MS).clamp(0.0, 1.0);
        if progress >= 1.0 || elapsed >= anim.next_due_ms {
            self.draw(
                anim.size,
                anim.dpr,
                anim.from.as_ref(),
                &anim.target,
                progress,
                now_ms,
            );
            anim.next_due_ms =
                ((elapsed.max(0.0) / DRAW_INTERVAL_MS).floor() + 1.0) * DRAW_INTERVAL_MS;
        }
        if progress < 1.0 {
            self.anim = Some(anim);
        } else {
            self.committed = Some(anim.target);
        }
    }

    /// The moment a refresh next changes the canvas.
    fn next_frame_ms(&self, now_ms: f64) -> Option<f64> {
        let anim = self.anim.as_ref()?;
        if anim.next_due_ms == f64::NEG_INFINITY {
            return Some(now_ms);
        }
        Some((anim.start_ms + anim.next_due_ms).min(anim.start_ms + FADE_MS))
    }
}

// ---------------------------------------------------------------------------
// The page.

#[derive(Clone, Copy, Debug)]
struct Timer {
    due_ms: f64,
    seq: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TimerKind {
    /// The card's one-second refresh while a sighting strip counts seconds.
    Interval,
    /// The card's wait for the moment the game counts as over.
    Watch,
    /// The layer's wait for the next deadline of its decision.
    Heat,
    /// The controller's wait before it asks for its snapshot again.
    Retry,
}

#[derive(Clone, Debug, Default)]
struct Timers {
    interval: Option<Timer>,
    watch: Option<Timer>,
    heat: Option<Timer>,
    retry: Option<Timer>,
    seq: u64,
}

impl Timers {
    fn arm(&mut self, due_ms: f64) -> Timer {
        self.seq += 1;
        Timer {
            due_ms,
            seq: self.seq,
        }
    }

    fn slot(&mut self, kind: TimerKind) -> &mut Option<Timer> {
        match kind {
            TimerKind::Interval => &mut self.interval,
            TimerKind::Watch => &mut self.watch,
            TimerKind::Heat => &mut self.heat,
            TimerKind::Retry => &mut self.retry,
        }
    }

    /// The timer due first at or before `now_ms`; of two due at the same
    /// moment, the one armed first.
    fn due(&self, now_ms: f64) -> Option<(TimerKind, Timer)> {
        [
            (TimerKind::Interval, self.interval),
            (TimerKind::Watch, self.watch),
            (TimerKind::Heat, self.heat),
            (TimerKind::Retry, self.retry),
        ]
        .into_iter()
        .filter_map(|(kind, timer)| Some((kind, timer?)))
        .filter(|(_, timer)| timer.due_ms <= now_ms + CLOCK_RESOLUTION_MS)
        .min_by(|a, b| {
            a.1.due_ms
                .total_cmp(&b.1.due_ms)
                .then(a.1.seq.cmp(&b.1.seq))
        })
    }

    fn next(&self) -> Option<f64> {
        [self.interval, self.watch, self.heat, self.retry]
            .into_iter()
            .flatten()
            .map(|timer| timer.due_ms)
            .reduce(f64::min)
    }
}

/// The controller's dealings with the host: one request at a time.
#[derive(Clone, Debug, Default)]
struct Hydration {
    /// A request is wanted and not yet taken. A request in flight is the
    /// other half of `connecting`: wanting once covers both, because a
    /// second `connect` is refused while either holds.
    wanted: bool,
    next: u64,
    in_flight: Option<u64>,
}

/// The enemy jungler of the overlay page.
#[derive(Clone, Debug)]
pub struct Page {
    tracker: Tracker,
    hydration: Hydration,
    node: PanelNode,
    heat: HeatNode,
    fade: Fade,
    timers: Timers,
}

impl Default for Page {
    fn default() -> Self {
        Self::new()
    }
}

impl Page {
    pub fn new() -> Self {
        Self {
            tracker: Tracker::default(),
            hydration: Hydration::default(),
            node: PanelNode {
                hidden: true,
                content: None,
                rebuilds: 0,
                built_at_ms: 0.0,
            },
            heat: HeatNode {
                hidden: true,
                rect: None,
                canvas_hidden: false,
                respawn_hidden: true,
                chip: String::new(),
                tag_hidden: true,
                tag: String::new(),
            },
            fade: Fade::default(),
            timers: Timers::default(),
        }
    }

    /// `controller.accept` of an event, and the render its change causes
    /// (`controller.onChange(renderJungle)`). Returns whether the snapshot
    /// was taken.
    pub fn accept(&mut self, raw: &Value, env: &Env, clocks: Clocks) -> bool {
        self.accept_from(raw, Source::Event, env, clocks)
    }

    fn accept_from(&mut self, raw: &Value, source: Source, env: &Env, clocks: Clocks) -> bool {
        if !self.tracker.accept(raw, source, clocks) {
            return false;
        }
        self.render(env, clocks);
        true
    }

    /// `connect()` of the controller: the page wants its snapshot from the
    /// host. It takes no second request while one is out.
    pub fn connect(&mut self) {
        if self.hydration.wanted || self.hydration.in_flight.is_some() {
            return;
        }
        self.hydration.wanted = true;
    }

    /// End the subscription without recycling request ids or canvas generations.
    /// A drag still paints the card that was visible when the drag began.
    pub fn disconnect(&mut self, moving: bool, now_ms: f64) {
        self.hydration.wanted = false;
        self.hydration.in_flight = None;
        self.timers = Timers::default();
        self.tracker = Tracker::default();
        self.heat.hidden = true;
        self.fade.clear(now_ms);
        if !moving {
            self.node.hidden = true;
            self.node.content = None;
        }
    }

    /// Inspect before taking a mutable copy of a shared page.
    pub fn request_pending(&self) -> bool {
        self.hydration.wanted
    }

    /// The request the page wants sent, once.
    pub fn take_request(&mut self) -> Option<HydrationId> {
        if !self.hydration.wanted {
            return None;
        }
        self.hydration.wanted = false;
        self.hydration.next += 1;
        self.hydration.in_flight = Some(self.hydration.next);
        Some(HydrationId(self.hydration.next))
    }

    /// The host's answer to a request: `accept(await load(), "snapshot")`. A
    /// snapshot that is older than the one the page holds changes nothing. An
    /// answer that leaves the page without any snapshot, a failed call or an
    /// invalid one, is a failure: the page renders and asks again after
    /// [`RETRY_MS`]. An answer to a request that is not the one out is
    /// ignored. Returns whether the answer's snapshot was taken.
    pub fn hydrated(
        &mut self,
        id: HydrationId,
        answer: Result<&Value, ()>,
        env: &Env,
        clocks: Clocks,
    ) -> bool {
        if self.hydration.in_flight != Some(id.0) {
            return false;
        }
        self.hydration.in_flight = None;
        let taken = match answer {
            Ok(raw) => self.accept_from(raw, Source::Snapshot, env, clocks),
            Err(()) => false,
        };
        if self.tracker.current.is_none() {
            self.render(env, clocks);
            if self.timers.retry.is_none() {
                let timer = self.timers.arm(clocks.mono_ms + RETRY_MS);
                self.timers.retry = Some(timer);
            }
        }
        taken
    }

    /// The validated snapshot the controller holds (`controller.get()`).
    pub fn snapshot(&self) -> Option<&Value> {
        self.tracker.current.as_ref().map(|held| &held.value)
    }

    /// `renderJungle()`: the card, then the layer.
    pub fn render(&mut self, env: &Env, clocks: Clocks) {
        self.render_panel(env, clocks);
        self.render_heat(env, clocks);
    }

    /// `junglePanel.render()`.
    pub fn render_panel(&mut self, env: &Env, clocks: Clocks) {
        let now = clocks.mono_ms;
        if env.moving {
            // Move mode shows what the card held; its timers stop.
            self.timers.interval = None;
            self.timers.watch = None;
            return;
        }
        let model = describe_tracker(&self.tracker, now);
        let enabled = self.enabled() == Some(true);
        let visible = env.allowed && env.hold_open && enabled && model.in_game;
        self.node.hidden = !visible;
        self.arm_watch(now);
        // Either way the page replaces the children, which starts the CSS
        // animations of the new elements over.
        self.node.rebuilds += 1;
        self.node.built_at_ms = now;
        let Some(held) = self.tracker.current.as_ref().filter(|_| visible) else {
            self.node.content = None;
            self.timers.interval = None;
            return;
        };
        self.node.content = Some(Content {
            title: tr(env.lang, "jungle.panel.title", &[]),
            body: build_body(&model, held, env),
        });
        match (model.strip.is_some(), self.timers.interval.is_some()) {
            (true, false) => {
                let timer = self.timers.arm(now + STRIP_TICK_MS);
                self.timers.interval = Some(timer);
            }
            (false, true) => self.timers.interval = None,
            _ => {}
        }
    }

    /// The wait for the moment the game counts as over without a new
    /// snapshot (`createStaleWatch`).
    fn arm_watch(&mut self, now_ms: f64) {
        self.timers.watch = None;
        let Some(clock) = &self.tracker.clock else {
            return;
        };
        if !self.tracker.is_game_live(now_ms) {
            return;
        }
        let wait = clock.at_ms + GAME_STALE_MS - now_ms;
        if wait > 0.0 {
            let timer = self.timers.arm(now_ms + wait + TIMER_MARGIN_MS);
            self.timers.watch = Some(timer);
        }
    }

    /// `jungleHeat.render()`.
    fn render_heat(&mut self, env: &Env, clocks: Clocks) {
        let now = clocks.mono_ms;
        self.timers.heat = None;
        let held = self.tracker.current.as_ref();
        let received = self.tracker.probability_received_at();
        let plan = pure::heatmap_plan(
            held.map(|held| &held.value),
            &heatmap_context(
                now,
                self.tracker.is_game_live(now),
                received,
                env.moving,
                env.allowed,
            ),
        );
        let mode = plan["mode"].as_str().unwrap_or("hidden");
        let css = held.filter(|_| mode != "hidden").and_then(|held| {
            let origin = env
                .origin
                .map(|o| json!({"x": o.x, "y": o.y, "scale": o.scale}));
            pure::minimap_css_rect(Some(&held.value["geometry"]), origin.as_ref())
        });
        match css {
            None => {
                self.heat.hidden = true;
                self.fade.clear(now);
                self.heat.respawn_hidden = true;
            }
            Some(css) => {
                let number = |key: &str| css[key].as_f64().unwrap_or(0.0);
                let rect = Rect {
                    left: number("left"),
                    top: number("top"),
                    width: number("width"),
                    height: number("height"),
                };
                self.heat.hidden = false;
                self.heat.rect = Some(rect);
                if mode == "respawn" {
                    self.fade.clear(now);
                    self.heat.canvas_hidden = true;
                    self.heat.tag_hidden = true;
                    self.heat.respawn_hidden = false;
                    self.heat.chip = match plan["seconds"].as_f64() {
                        None => tr(env.lang, "jungle.heatmap.respawningUnknown", &[]),
                        Some(seconds) => tr(
                            env.lang,
                            "jungle.heatmap.respawning",
                            &[("seconds", crate::format::js_number_string(seconds))],
                        ),
                    };
                } else {
                    self.heat.respawn_hidden = true;
                    self.heat.canvas_hidden = false;
                    self.heat.tag_hidden = false;
                    self.heat.tag = tr(env.lang, "jungle.estimate.tag", &[]);
                    let dpr = env.origin.map_or(1.0, |origin| origin.scale);
                    self.fade.paint(
                        &plan["frame"],
                        (rect.width, rect.height),
                        dpr,
                        now,
                        !env.animates,
                    );
                }
            }
        }
        // Only the deadlines of the frame and of the game clock change the
        // decision without a snapshot; while a gate is closed, showing again
        // always comes from a new render.
        let gated = mode == "hidden"
            && matches!(
                plan["reason"].as_str(),
                Some("overlay-off" | "edit" | "config" | "status" | "no-geometry")
            );
        let clock = self
            .tracker
            .clock
            .as_ref()
            .map(|clock| json!({"at": clock.at_ms}));
        let wait = pure::next_heat_deadline_ms(
            held.map(|held| &held.value),
            clock.as_ref(),
            now,
            received,
        );
        if let (false, Some(wait), Some(held)) = (gated, wait, held) {
            if held.status() == "tracking" {
                let timer = self.timers.arm(now + wait + TIMER_MARGIN_MS);
                self.timers.heat = Some(timer);
            }
        }
    }

    /// Runs the timers that are due at `clocks`, each at its own moment: the
    /// render of a timer sees the clocks as they were when it fired.
    pub fn run_timers(&mut self, env: &Env, clocks: Clocks) {
        while let Some((kind, timer)) = self.timers.due(clocks.mono_ms) {
            let at = Clocks {
                wall_ms: clocks.wall_ms - (clocks.mono_ms - timer.due_ms),
                mono_ms: timer.due_ms,
            };
            match kind {
                TimerKind::Interval => {
                    // An interval is armed again before it runs, so that a
                    // render can stop it.
                    *self.timers.slot(kind) = Some(Timer {
                        due_ms: timer.due_ms + STRIP_TICK_MS,
                        seq: timer.seq,
                    });
                    self.render_panel(env, at);
                }
                TimerKind::Watch => {
                    *self.timers.slot(kind) = None;
                    self.render_panel(env, at);
                }
                TimerKind::Heat => {
                    *self.timers.slot(kind) = None;
                    self.render_heat(env, at);
                }
                TimerKind::Retry => {
                    *self.timers.slot(kind) = None;
                    self.connect();
                }
            }
        }
    }

    /// The moment the next timer is due.
    pub fn next_timer_ms(&self) -> Option<f64> {
        self.timers.next()
    }

    /// A hidden overlay must wake for snapshot retries, not for visual timers.
    pub fn next_retry_ms(&self) -> Option<f64> {
        self.timers.retry.map(|timer| timer.due_ms)
    }

    /// The callback of the display's refresh while a fade runs.
    pub fn frame(&mut self, now_ms: f64) {
        self.fade.frame(now_ms);
    }

    /// Whether a fade runs and asks for display refreshes.
    pub fn animating(&self) -> bool {
        self.fade.anim.is_some()
    }

    /// The moment a refresh next changes what the canvas shows.
    pub fn next_frame_ms(&self, now_ms: f64) -> Option<f64> {
        self.fade.next_frame_ms(now_ms)
    }

    pub fn node(&self) -> &PanelNode {
        &self.node
    }

    /// The tracker's switch in the snapshot the page holds, `None` before the
    /// first one.
    pub fn enabled(&self) -> Option<bool> {
        self.tracker
            .current
            .as_ref()
            .map(|held| held.flag("enabled"))
    }

    /// The layer's elements.
    #[cfg(any(test, feature = "test-support"))]
    pub fn heat(&self) -> &HeatNode {
        &self.heat
    }

    /// The layer while it shows.
    pub fn layer(&self) -> Option<Layer> {
        if self.heat.hidden {
            return None;
        }
        let rect = self.heat.rect?;
        let body = if !self.heat.respawn_hidden {
            LayerBody::Respawn {
                chip: self.heat.chip.clone(),
            }
        } else {
            LayerBody::Cells {
                tag: self.heat.tag.clone(),
            }
        };
        Some(Layer { rect, body })
    }

    /// The canvas content; `None` while it is clear.
    pub fn canvas(&self) -> Option<&Canvas> {
        self.fade.canvas.as_ref()
    }

    /// How often the canvas changed.
    pub fn canvas_generation(&self) -> u64 {
        self.fade.generation
    }

    /// The canvas size in device pixels, as the element carries it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn backing(&self) -> (f64, f64) {
        self.fade
            .backing
            .map_or((300.0, 150.0), |backing| (backing.width, backing.height))
    }

    /// Records every canvas command from now on (for tests).
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn record(&mut self, on: bool) {
        self.fade.log = on.then(Vec::new);
    }

    /// The recorded commands, oldest first.
    #[cfg(any(test, feature = "test-support"))]
    pub fn take_draws(&mut self) -> Vec<Draw> {
        self.fade
            .log
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::fill;

    /// `{name}` takes its variable; a name without one, an empty or a
    /// malformed brace stays as written. The settings card and the page share
    /// this one filler.
    #[test]
    fn the_filler_replaces_only_known_well_formed_names() {
        let vars = [("a", "1".to_owned()), ("b_2", "two".to_owned())];
        assert_eq!(fill("x {a} y {b_2}", &vars), "x 1 y two");
        assert_eq!(fill("{c} {a}", &vars), "{c} 1");
        assert_eq!(fill("{a b} {} {", &vars), "{a b} {} {");
        assert_eq!(fill("{a{b_2}}", &vars), "{atwo}");
        assert_eq!(fill("{{a}}", &vars), "{1}");
    }
}
