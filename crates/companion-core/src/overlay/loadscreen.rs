//! The loading-screen tracks of `ui/loadscreen.js`: the revision rule, the
//! layout of the ten 52 px tracks on the client's card grid, the field text of
//! each track and the visibility decision of the stage.
//!
//! Pure: the window size, the storage switches, the master switch and the
//! time arrive as arguments, no clock is read. The JS keeps `snapshot`,
//! `generation`, `revision`, `ended` and `hasRenderedGeneration` in closure
//! variables; [`Controller`] owns the same five. `render` takes `&self` and
//! returns what the JS writes into the DOM (`stage.hidden`,
//! `dataset.loadingReason`, `--s` and one `.trk` per placed player).
//!
//! The page renders when an event arrives, whether or not anything paints, and
//! those renders decide the fly-in: the first one that places tracks starts it
//! (the CSS animation runs from the moment its nodes are inserted), every later
//! one replaces the nodes and ends it. [`Controller::render_event`] is that
//! render with its effects, and the caller makes the call at the event; the
//! frame that paints later only reads [`Controller::fly_in`].
//!
//! The payload is read the way the JS reads it: a field of the wrong type is
//! missing, never an error, and one unusable player row fails the layout
//! instead of voiding the snapshot.

use super::{lenient, lenient_list};
use crate::prefs::keys;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The card grid measured at 2560 x 1440 (`CARD` in loadscreen.js).
const CARD_W: f64 = 337.0;
const CARD_ART: f64 = 502.0;
const CARD_GAP_X: f64 = 58.0;
const CARD_LEFT: f64 = 316.0;
const CARD_TOP_OWN: f64 = 91.0;
const CARD_TOP_OTHER: f64 = 790.0;
const BASE_W: f64 = 2560.0;
const BASE_H: f64 = 1440.0;

/// Game modes whose loading screen uses the verified card grid.
const MODES: [&str; 6] = ["CLASSIC", "ARAM", "ARURF", "URF", "ONEFORALL", "JADE"];

/// Entry stagger per track, in milliseconds (`(row * 5 + slot) * 45`).
const ENTRY_STAGGER_MS: u32 = 45;

/// How long one track's fly-in (`trk-in`) runs, in seconds.
pub const ENTRY_SECS: f64 = 0.42;

/// `Number.isSafeInteger` for a JSON number: an integer inside +-(2^53 - 1).
fn safe_integer(value: Option<&Value>) -> Option<i64> {
    let number = value?.as_f64()?;
    (number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0).then_some(number as i64)
}

/// `Number.isInteger`.
fn is_integer(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0
}

/// The `finite` helper of the script: a number that is finite and not negative.
fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

/// `Math.round`: half towards positive infinity.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// `Number.prototype.toFixed(1)`. JS picks the larger candidate when the
/// double lies exactly between two, Rust's formatter rounds such ties to even
/// (`2.25` is `"2.3"` in JS and `"2.2"` in Rust). A double sits exactly on a
/// tie only as odd/4, so that is the one case handled by hand.
fn to_fixed_1(value: f64) -> String {
    let quarters = value * 4.0;
    if quarters.fract() == 0.0 && (quarters.abs() as u64) % 2 == 1 {
        return format!("{:.1}", js_round(value * 10.0) / 10.0);
    }
    format!("{value:.1}")
}

/// `ROLE` of the script: provider spellings to the one-letter lane.
fn role_letter(main_role: Option<&str>) -> Option<&'static str> {
    match main_role.unwrap_or("").to_uppercase().as_str() {
        "TOP" => Some("T"),
        "JUNGLE" | "JGL" => Some("J"),
        "MIDDLE" | "MID" => Some("M"),
        "BOTTOM" | "BOT" | "ADC" => Some("B"),
        "UTILITY" | "SUPPORT" | "SUP" => Some("S"),
        _ => None,
    }
}

/// `TIER` of the script.
fn tier_letters(tier: &str) -> Option<&'static str> {
    Some(match tier {
        "IRON" => "I",
        "BRONZE" => "B",
        "SILVER" => "S",
        "GOLD" => "G",
        "PLATINUM" => "P",
        "EMERALD" => "E",
        "DIAMOND" => "D",
        "MASTER" => "M",
        "GRANDMASTER" => "GM",
        "CHALLENGER" => "C",
        _ => return None,
    })
}

/// `DIV` of the script; an unknown division reads as none.
fn division_digit(division: Option<&str>) -> &'static str {
    match division {
        Some("I") => "1",
        Some("II") => "2",
        Some("III") => "3",
        Some("IV") => "4",
        _ => "",
    }
}

/// One entry of `recentResults`: the track reads only `win`.
#[derive(Deserialize, Clone, Debug, Default)]
struct RecentResult {
    #[serde(default, deserialize_with = "lenient")]
    win: Option<bool>,
}

/// `champKda`: the three averages the KDA ratio is made of.
#[derive(Deserialize, Clone, Debug, Default)]
struct ChampKda {
    #[serde(default, deserialize_with = "lenient")]
    k: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    d: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    a: Option<f64>,
}

/// One row of `players`, with exactly the fields the tracks read.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct Player {
    #[serde(default, deserialize_with = "lenient")]
    team: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    slot: Option<f64>,
    #[serde(default, rename = "self", deserialize_with = "lenient")]
    is_self: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    main_role: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    bot: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    tier: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    division: Option<String>,
    #[serde(default, deserialize_with = "lenient_list")]
    recent_results: Option<Vec<Option<RecentResult>>>,
    #[serde(default, deserialize_with = "lenient")]
    recent_games: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    recent_win_rate: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    champ_games: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    champ_wins: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    champ_kda: Option<ChampKda>,
}

impl Player {
    /// `p.team === team` for the two teams.
    fn on_team(&self, team: u8) -> bool {
        self.team == Some(f64::from(team))
    }

    /// The slot when it is a whole number (`Number.isInteger(p.slot)`).
    fn slot_index(&self) -> Option<i64> {
        self.slot.filter(|s| is_integer(*s)).map(|s| s as i64)
    }

    fn is_self(&self) -> bool {
        self.is_self == Some(true)
    }

    /// `results(p)`: the last ten wins and losses, or none unless every entry
    /// carries a boolean `win`.
    fn results(&self) -> Option<Vec<bool>> {
        let list = self
            .recent_results
            .as_ref()
            .filter(|list| !list.is_empty())?;
        let wins: Option<Vec<bool>> = list
            .iter()
            .map(|entry| entry.as_ref().and_then(|entry| entry.win))
            .collect();
        wins.map(|wins| wins.into_iter().take(10).collect())
    }

    /// `rankShort(p)`: tier letters plus division, a dash for the unranked,
    /// nothing for bots and unknown tiers.
    fn rank_short(&self) -> Option<String> {
        if self.bot == Some(true) {
            return None;
        }
        let tier = self.tier.as_deref()?;
        if tier.is_empty() || tier == "NONE" {
            return Some("\u{2013}".to_owned());
        }
        let letters = tier_letters(tier)?;
        let apex = matches!(tier, "MASTER" | "GRANDMASTER" | "CHALLENGER");
        let digit = if apex {
            ""
        } else {
            division_digit(self.division.as_deref())
        };
        Some(format!("{letters}{digit}"))
    }

    /// `form(p)`: wins out of the recent results, else rebuilt from the count
    /// and win rate of the profile.
    fn form(&self) -> Option<String> {
        if let Some(run) = self.results() {
            let wins = run.iter().filter(|won| **won).count();
            return Some(format!("{wins}/{}", run.len()));
        }
        let games = self.recent_games.filter(|g| is_integer(*g) && *g > 0.0)?;
        let rate = finite(self.recent_win_rate).filter(|rate| *rate <= 1.0)?;
        Some(format!("{}/{}", js_round(rate * games), games))
    }

    /// Champion win rate in percent.
    fn champ_win_rate(&self) -> Option<String> {
        let games = self.champ_games.filter(|g| is_integer(*g) && *g > 0.0)?;
        let wins = self
            .champ_wins
            .filter(|w| is_integer(*w) && *w >= 0.0 && *w <= games)?;
        Some(format!("{}%", js_round(wins / games * 100.0)))
    }

    /// `(k + a) / d` with one decimal; no deaths read as infinite, or zero
    /// without any takedowns.
    fn kda_ratio(&self) -> Option<String> {
        let kda = self.champ_kda.as_ref()?;
        let (k, d, a) = (finite(kda.k)?, finite(kda.d)?, finite(kda.a)?);
        if d == 0.0 {
            let takedowns = k + a > 0.0;
            return Some(if takedowns { "\u{221e}" } else { "0.0" }.to_owned());
        }
        Some(to_fixed_1((k + a) / d))
    }
}

/// The five `lsField_<field>` switches. A field is on unless its key holds the
/// literal `"0"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSwitches {
    pub role: bool,
    pub rank: bool,
    pub champwr: bool,
    pub form: bool,
    pub kda: bool,
}

impl Default for FieldSwitches {
    fn default() -> Self {
        Self {
            role: true,
            rank: true,
            champwr: true,
            form: true,
            kda: true,
        }
    }
}

impl FieldSwitches {
    /// Reads the switches through a storage lookup (`AppStorage.getItem`).
    pub fn from_lookup<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Self {
        let on = |field: &str| get(&keys::ls_field(field)) != Some("0");
        Self {
            role: on("role"),
            rank: on("rank"),
            champwr: on("champwr"),
            form: on("form"),
            kda: on("kda"),
        }
    }
}

/// `LolData.loadingCalibration()`: the user's offset of the track grid, bounded.
///
/// This is the value of the storage key `loadingCalibration_v1` as the
/// settings card writes it (`ui/loading-view.js`) and the page reads it
/// (`ui/shared.js`); `prefs::LoadingCalibration` is this type. Missing fields
/// read as the page's defaults; [`Calibration::from_pref`] additionally
/// clamps to the limits the reader enforces.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    #[serde(default)]
    pub enabled: bool,
    /// Percent, 25 to 200.
    #[serde(default = "default_scale")]
    pub scale: f64,
    /// Percent of the window width, -50 to 50.
    #[serde(default)]
    pub x: f64,
    /// Percent of the window height, -50 to 50.
    #[serde(default)]
    pub y: f64,
}

fn default_scale() -> f64 {
    100.0
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            enabled: false,
            scale: default_scale(),
            x: 0.0,
            y: 0.0,
        }
    }
}

impl Calibration {
    /// Parses the stored `loadingCalibration_v1` text. Absent, unparsable or
    /// non-object values give the defaults; every number outside its limits is
    /// clamped, every non-number falls back.
    pub fn from_pref(stored: Option<&str>) -> Self {
        let value: Option<Value> = stored.and_then(|text| serde_json::from_str(text).ok());
        let field = |key: &str| value.as_ref().and_then(|v| v.get(key));
        let bounded = |key: &str, min: f64, max: f64, fallback: f64| {
            field(key)
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite())
                .map_or(fallback, |n| n.max(min).min(max))
        };
        Self {
            enabled: field("enabled").and_then(Value::as_bool) == Some(true),
            scale: bounded("scale", 25.0, 200.0, 100.0),
            x: bounded("x", -50.0, 50.0, 0.0),
            y: bounded("y", -50.0, 50.0, 0.0),
        }
    }
}

/// Everything `render` reads besides the snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Env {
    /// The window size in CSS px (the logical size of the viewport).
    pub width: f64,
    pub height: f64,
    pub calibration: Calibration,
    pub fields: FieldSwitches,
    /// `window.overlayControl.isEnabled() === true`: unknown counts as off.
    pub enabled: bool,
}

/// A snapshot the revision rule accepted, with the script's defaults applied.
#[derive(Clone, Debug)]
struct Snapshot {
    active: bool,
    reason: Option<String>,
    presentation: String,
    /// `false` when the mode is set and outside [`MODES`].
    mode_supported: bool,
    players: Vec<Player>,
}

/// The kinds of field a track prints, in print order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Role,
    Rank,
    ChampWinRate,
    Form,
    Kda,
}

impl FieldKind {
    /// The i18n key of the field's tooltip (`settings.ls.<field>`).
    #[cfg(any(test, feature = "test-support"))]
    pub fn title_key(self) -> &'static str {
        match self {
            Self::Role => "settings.ls.role",
            Self::Rank => "settings.ls.rank",
            Self::ChampWinRate => "settings.ls.champwr",
            Self::Form => "settings.ls.form",
            Self::Kda => "settings.ls.kda",
        }
    }

    /// The CSS class of the field in loadscreen.html.
    #[cfg(any(test, feature = "test-support"))]
    pub fn class(self) -> &'static str {
        match self {
            Self::Role => "f-role",
            Self::Rank => "f-rank",
            Self::ChampWinRate => "f-wr",
            Self::Form => "f-form",
            Self::Kda => "f-kda",
        }
    }
}

/// One printed field of a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub kind: FieldKind,
    pub text: String,
}

/// One `.trk` of the stage.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub team: u8,
    pub slot: u8,
    /// The lane opponent: red edge and corner tick.
    pub lane: bool,
    /// Position and height in CSS px inside the stage.
    pub left: f64,
    pub top: f64,
    pub height: f64,
    /// `true` once a render of this generation has placed tracks: the JS then
    /// sets `animation: none`, so an incremental update does not fly in again.
    pub settled: bool,
    /// Fly-in delay of the first render of a generation that placed tracks;
    /// none once settled.
    pub delay_ms: Option<u32>,
    pub fields: Vec<Field>,
    /// The form glyphs (`+` win, `.` loss), newest first, with a label.
    pub run: Option<Vec<bool>>,
}

/// What one JS `render()` leaves in the DOM.
#[derive(Clone, Debug, PartialEq)]
pub struct Render {
    /// `stage.dataset.loadingReason`.
    pub reason: String,
    /// `stage.hidden`.
    pub hidden: bool,
    /// The `--s` the tracks were laid out with; none while hidden.
    pub scale: Option<f64>,
    pub tracks: Vec<Track>,
}

impl Render {
    fn cleared(reason: String) -> Self {
        Self {
            reason,
            hidden: true,
            scale: None,
            tracks: Vec::new(),
        }
    }
}

/// `layout()`: the grid origin and pitch for this window, or none when the
/// geometry or the roster is not one the verified grid fits.
struct Layout {
    scale: f64,
    top: f64,
    left: f64,
    pitch: f64,
    team_order: [u8; 2],
    /// Index of the own player in the snapshot's roster, found by `layout`.
    own_index: usize,
}

/// Whether the window geometry is one the verified card grid cannot fit:
/// no size at all, or the wrong aspect ratio without a calibration.
fn unsupported_geometry(env: &Env) -> bool {
    env.width <= 0.0
        || env.height <= 0.0
        || (!env.calibration.enabled && (env.width - env.height * BASE_W / BASE_H).abs() > 2.0)
}

/// The `trk-in` animation on the nodes of a generation's first render that
/// placed tracks. A CSS animation runs on the clock of its nodes, which start
/// when they are inserted, so it is anchored at the render and not at the
/// first paint: a window shown late joins it where it is, or finds it over.
#[derive(Clone, Debug, PartialEq)]
pub struct FlyIn {
    started: f64,
    delays: Vec<((u8, u8), u32)>,
}

impl FlyIn {
    /// The time of the render that inserted the nodes, on the caller's clock.
    pub fn started(&self) -> f64 {
        self.started
    }

    /// The animation delay of the track at `team`/`slot`; none for a track
    /// that was not among the nodes of that render.
    pub fn delay_ms(&self, team: u8, slot: u8) -> Option<u32> {
        self.delays
            .iter()
            .find(|(key, _)| *key == (team, slot))
            .map(|(_, delay)| *delay)
    }

    /// Whether any node is still before the end of its animation at `now`.
    pub fn running(&self, now: f64) -> bool {
        let last = self.delays.iter().map(|(_, delay)| *delay).max();
        last.is_some_and(|last| now - self.started < f64::from(last) / 1000.0 + ENTRY_SECS)
    }
}

/// The state of `loadscreen.js` between events.
#[derive(Clone, Debug)]
pub struct Controller {
    snapshot: Option<Snapshot>,
    generation: i64,
    revision: i64,
    ended: bool,
    has_rendered_generation: bool,
    /// The animation of the nodes the page has on screen, while they are the
    /// ones of a generation's first render.
    fly_in: Option<FlyIn>,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller {
    pub fn new() -> Self {
        Self {
            snapshot: None,
            generation: -1,
            revision: -1,
            ended: false,
            has_rendered_generation: false,
            fly_in: None,
        }
    }

    /// The fly-in the page's current nodes carry, if they are the first ones
    /// of the current generation. A later render, or a new generation, ends
    /// it for good.
    pub fn fly_in(&self) -> Option<&FlyIn> {
        self.fly_in.as_ref()
    }

    /// The generation of the accepted snapshot, `-1` before the first.
    #[cfg(any(test, feature = "test-support"))]
    pub fn generation(&self) -> i64 {
        self.generation
    }

    /// The revision of the accepted snapshot, `-1` before the first.
    #[cfg(any(test, feature = "test-support"))]
    pub fn revision(&self) -> i64 {
        self.revision
    }

    /// `receive(payload)`: validates the shape, applies the revision rule and
    /// keeps the snapshot. Returns whether the payload was accepted; the
    /// caller calls [`Self::render_event`] after an accepted one.
    ///
    /// An older generation never replaces a newer one, within a generation an
    /// equal or older revision is dropped, and a generation that saw an end
    /// stays dead until a newer generation starts.
    pub fn receive(&mut self, payload: &Value) -> bool {
        let Some(active) = payload.get("active").and_then(Value::as_bool) else {
            return false;
        };
        let Some(generation) = safe_integer(payload.get("generation")).filter(|g| *g >= 0) else {
            return false;
        };
        if generation < self.generation {
            return false;
        }
        let Some(revision) = safe_integer(payload.get("revision")).filter(|r| *r >= 1) else {
            return false;
        };
        if generation == self.generation && (self.ended || revision <= self.revision) {
            return false;
        }
        if generation > self.generation {
            self.revision = -1;
            self.ended = false;
            self.has_rendered_generation = false;
            self.fly_in = None;
        }
        self.generation = generation;
        self.revision = revision;
        self.ended = self.ended || !active;
        if self.ended {
            self.has_rendered_generation = false;
            self.fly_in = None;
        }
        self.snapshot = Some(Snapshot {
            active,
            reason: payload
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_owned),
            presentation: match payload.get("presentation") {
                None | Some(Value::Null) => if active { "visible" } else { "hidden" }.to_owned(),
                Some(Value::String(text)) => text.clone(),
                Some(_) => String::new(),
            },
            mode_supported: match payload.get("mode") {
                None | Some(Value::Null) | Some(Value::Bool(false)) => true,
                Some(Value::String(mode)) => mode.is_empty() || MODES.contains(&mode.as_str()),
                Some(Value::Number(number)) => number.as_f64() == Some(0.0),
                Some(_) => false,
            },
            players: if active {
                payload
                    .get("players")
                    .and_then(Value::as_array)
                    .map(|rows| {
                        rows.iter()
                            .map(|row| serde_json::from_value(row.clone()).unwrap_or_default())
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
        });
        true
    }

    /// `render()` with its effects, at `now` (seconds on the caller's clock):
    /// the page's render for one event, whether or not a window paints it.
    /// The render replaces the page's nodes, which ends the fly-in of the
    /// previous ones. The first render of a generation that places tracks
    /// starts the fly-in and sets `hasRenderedGeneration`; a render that
    /// places none leaves both alone.
    pub fn render_event(&mut self, env: &Env, now: f64) -> Render {
        let render = self.render(env);
        self.fly_in = None;
        if !render.tracks.is_empty() {
            if !self.has_rendered_generation {
                self.fly_in = Some(FlyIn {
                    started: now,
                    delays: render
                        .tracks
                        .iter()
                        .filter_map(|track| {
                            track
                                .delay_ms
                                .map(|delay| ((track.team, track.slot), delay))
                        })
                        .collect(),
                });
            }
            self.has_rendered_generation = true;
        }
        render
    }

    /// `layout(players)`.
    fn layout(snapshot: &Snapshot, env: &Env) -> Option<Layout> {
        let Env {
            width,
            height,
            calibration,
            ..
        } = *env;
        if unsupported_geometry(env) {
            return None;
        }
        if !snapshot.mode_supported {
            return None;
        }
        let players = &snapshot.players;
        let placeable = |p: &Player| {
            (p.on_team(1) || p.on_team(2)) && p.slot_index().is_some_and(|s| (0..=4).contains(&s))
        };
        if players.len() != 10 || !players.iter().all(placeable) {
            return None;
        }
        for team in [1, 2] {
            let mut slots: Vec<i64> = players
                .iter()
                .filter(|p| p.on_team(team))
                .filter_map(Player::slot_index)
                .collect();
            let count = slots.len();
            slots.sort_unstable();
            slots.dedup();
            if count != 5 || slots.len() != 5 {
                return None;
            }
        }
        // The own team's client card is always at the top, even on the red side.
        let mut selves = players.iter().enumerate().filter(|(_, p)| p.is_self());
        let (own_index, own) = selves.next()?;
        if selves.next().is_some() {
            return None;
        }
        let scale = if calibration.enabled {
            (width / BASE_W).min(height / BASE_H) * calibration.scale / 100.0
        } else {
            height / BASE_H
        };
        let origin_x = if calibration.enabled {
            (width - BASE_W * scale) / 2.0 + width * calibration.x / 100.0
        } else {
            0.0
        };
        let top = if calibration.enabled {
            (height - BASE_H * scale) / 2.0 + height * calibration.y / 100.0
        } else {
            0.0
        };
        let own_team = if own.on_team(1) { 1 } else { 2 };
        Some(Layout {
            scale,
            top,
            left: origin_x + CARD_LEFT * scale,
            pitch: (CARD_W + CARD_GAP_X) * scale,
            team_order: [own_team, if own_team == 1 { 2 } else { 1 }],
            own_index,
        })
    }

    /// `track(p, isLane)`: the fields in print order, none when nothing prints.
    fn fields(player: &Player, switches: &FieldSwitches) -> Vec<Field> {
        let mut fields = Vec::new();
        let mut add = |kind: FieldKind, text: Option<String>| {
            if let Some(text) = text {
                fields.push(Field { kind, text });
            }
        };
        if switches.role {
            add(
                FieldKind::Role,
                role_letter(player.main_role.as_deref()).map(str::to_owned),
            );
        }
        if switches.rank {
            add(FieldKind::Rank, player.rank_short());
        }
        if switches.champwr {
            add(FieldKind::ChampWinRate, player.champ_win_rate());
        }
        if switches.form {
            add(FieldKind::Form, player.form());
        }
        if switches.kda {
            add(FieldKind::Kda, player.kda_ratio());
        }
        fields
    }

    /// `render()`: what the stage shows for the current snapshot and
    /// environment. Pure; [`Self::render_event`] adds the render's effects.
    pub fn render(&self, env: &Env) -> Render {
        let snapshot = self.snapshot.as_ref();
        let reason = snapshot.and_then(|s| s.reason.clone()).unwrap_or_default();
        if !env.enabled {
            let disabled = snapshot.is_some_and(|s| s.active);
            return Render::cleared(if disabled {
                "disabled".to_owned()
            } else {
                reason
            });
        }
        let Some(snapshot) = snapshot.filter(|s| s.active) else {
            return Render::cleared(reason);
        };
        let reason_is = |name: &str| snapshot.reason.as_deref() == Some(name);
        if ["disabled", "liveOnly", "notForeground"]
            .iter()
            .any(|name| reason_is(name))
            || (snapshot.presentation != "visible" && !reason_is("unsupportedLayout"))
        {
            return Render::cleared(reason);
        }
        let players = &snapshot.players;
        let Some(layout) = Self::layout(snapshot, env) else {
            let diagnosis = if unsupported_geometry(env) {
                "unsupportedLayout"
            } else if players.len() < 10 {
                "rosterPending"
            } else if !players.iter().any(Player::is_self) {
                "identityPending"
            } else {
                "unsupportedLayout"
            };
            return Render::cleared(diagnosis.to_owned());
        };
        // Geometry or calibration can be corrected locally before the next
        // backend snapshot; the stale diagnostic never changes the session.
        let reason = if reason_is("unsupportedLayout") {
            String::new()
        } else {
            reason
        };
        let own = &players[layout.own_index];
        let own_letter = role_letter(own.main_role.as_deref());
        let mut opponents = players.iter().enumerate().filter(|(_, p)| {
            own_letter.is_some()
                && p.team != own.team
                && role_letter(p.main_role.as_deref()) == own_letter
        });
        let lane = match (opponents.next(), opponents.next()) {
            (Some((index, _)), None) => Some(index),
            _ => None,
        };
        let mut tracks = Vec::new();
        for (index, player) in players.iter().enumerate() {
            let fields = Self::fields(player, &env.fields);
            if fields.is_empty() {
                continue;
            }
            let team = if player.on_team(1) { 1 } else { 2 };
            let slot = player.slot_index().expect("the layout checked the slot") as u8;
            let row = layout
                .team_order
                .iter()
                .position(|t| *t == team)
                .expect("both teams are in the order");
            let run = if env.fields.form {
                player.results()
            } else {
                None
            };
            tracks.push(Track {
                team,
                slot,
                lane: lane == Some(index),
                left: layout.left + f64::from(slot) * layout.pitch + layout.scale,
                top: layout.top + ([CARD_TOP_OWN, CARD_TOP_OTHER][row] + 4.0) * layout.scale,
                height: CARD_ART * layout.scale,
                settled: self.has_rendered_generation,
                delay_ms: (!self.has_rendered_generation)
                    .then(|| (row as u32 * 5 + u32::from(slot)) * ENTRY_STAGGER_MS),
                fields,
                run,
            });
        }
        Render {
            reason,
            hidden: tracks.is_empty(),
            scale: (!tracks.is_empty()).then_some(layout.scale),
            tracks,
        }
    }
}

/// The accessible label of the form glyphs: the heading, then one word per
/// game. The caller passes the translator, so the label follows the UI language.
pub fn run_label(run: &[bool], translate: impl Fn(&str) -> String) -> String {
    let games: Vec<String> = run
        .iter()
        .map(|won| {
            translate(if *won {
                "loadingView.win"
            } else {
                "loadingView.loss"
            })
        })
        .collect();
    format!("{}: {}", translate("loadingView.recent"), games.join(", "))
}
