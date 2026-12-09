//! The jungle tracker settings of the overlay cards: the controller that
//! holds the backend's snapshot and config (`createController` of
//! ui/jungle-tracker.js) and the settings binder that shows it (`bindSettings`
//! with the calibration proposal flow).
//!
//! State comes only from the backend snapshot; the page shows the latest
//! answer and guesses nothing. Revisions are strictly monotonic, a save is
//! applied only while it is the newest, and a calibration proposal is a read-only
//! suggestion that is never applied by itself and expires with its context.

use serde_json::{json, Map, Value};

use crate::builds_model::js_ordered;
use crate::i18n::{t, Lang};
use crate::overlay::jungler::{build_config, validate_snapshot};

/// A game counts as live while its clock moved at most this long ago.
const GAME_STALE_MS: f64 = 15_000.0;

/// The slider covers 10 to 30 s in steps of 5; the backend accepts 10 to 300.
pub const LOST_AFTER_MIN: f64 = 10.0;
pub const LOST_AFTER_MAX: f64 = 30.0;

const LIVE_STATUSES: [&str; 4] = [
    "unsupported",
    "needs_calibration",
    "loading_icons",
    "tracking",
];

/// The tracker controls; no minute limit means the whole game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub heatmap_enabled: bool,
    pub callouts_enabled: bool,
    pub lost_after_seconds: f64,
    pub active_until_minute: Option<u16>,
}

impl Config {
    fn from_normalized(value: &Value) -> Option<Self> {
        Some(Self {
            enabled: value.get("enabled")?.as_bool()?,
            heatmap_enabled: value.get("heatmapEnabled")?.as_bool()?,
            callouts_enabled: value.get("calloutsEnabled")?.as_bool()?,
            lost_after_seconds: value.get("lostAfterSeconds")?.as_f64()?,
            active_until_minute: value
                .get("activeUntilMinute")
                .and_then(Value::as_u64)
                .map(|minute| minute as u16),
        })
    }

    /// The wire form. The backend reads the timeout as an integer, and the
    /// normalized value is always a whole number of seconds.
    pub fn to_value(&self) -> Value {
        let mut value = json!({
            "enabled": self.enabled, "heatmapEnabled": self.heatmap_enabled,
            "calloutsEnabled": self.callouts_enabled,
            "lostAfterSeconds": self.lost_after_seconds as i64,
        });
        if let Some(minute) = self.active_until_minute {
            value["activeUntilMinute"] = json!(minute);
        }
        value
    }
}

/// The parts of a validated snapshot the settings read.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub revision: i64,
    pub status: String,
    pub reason: Option<String>,
    pub session_key: Option<String>,
    pub game_time: Option<f64>,
    pub config: Config,
    pub observed_at_unix_ms: f64,
}

impl Snapshot {
    /// A snapshot the shared validator accepted.
    fn parse(raw: &Value) -> Option<Self> {
        let valid = validate_snapshot(raw)?;
        Some(Self {
            revision: valid.get("revision")?.as_i64()?,
            status: valid.get("status")?.as_str()?.to_owned(),
            reason: valid
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_owned),
            session_key: valid
                .get("sessionKey")
                .and_then(Value::as_str)
                .map(str::to_owned),
            game_time: valid.get("gameTime").and_then(Value::as_f64),
            config: Config::from_normalized(valid.get("config")?)?,
            observed_at_unix_ms: valid.get("observedAtUnixMs")?.as_f64()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Clock {
    session: Option<String>,
    game_time: Option<f64>,
    at: f64,
}

/// What the settings paint of the controller (see [`Controller::signature`]).
pub type Signature = (
    Option<(String, Option<String>, Config)>,
    bool,
    Option<String>,
    Option<String>,
);

/// One started config save.
#[derive(Clone, Debug, PartialEq)]
pub struct SetTicket {
    /// The full config the save sends.
    pub config: Config,
    sequence: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Controller {
    current: Option<Snapshot>,
    error: Option<String>,
    config_error: Option<String>,
    pending: Option<(Config, u64)>,
    sequence: u64,
    clock: Option<Clock>,
    /// Counts the moments the controller notified its listeners.
    emissions: u64,
}

fn message_of(cause: &str) -> String {
    cause.to_owned()
}

impl Controller {
    pub fn get(&self) -> Option<&Snapshot> {
        self.current.as_ref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn config_error(&self) -> Option<&str> {
        self.config_error.as_deref()
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// The config the page shows: the one being saved, else the confirmed one.
    pub fn effective_config(&self) -> Option<Config> {
        self.pending
            .as_ref()
            .map(|(config, _)| *config)
            .or_else(|| self.current.as_ref().map(|snapshot| snapshot.config))
    }

    /// How often the controller notified its listeners; a caller compares two
    /// readings to know whether to refresh what listens.
    pub fn emissions(&self) -> u64 {
        self.emissions
    }

    /// What the settings paint of the controller: equal before and after an
    /// event means nothing visible changed.
    pub fn signature(&self) -> Signature {
        (
            self.current
                .as_ref()
                .map(|s| (s.status.clone(), s.reason.clone(), s.config)),
            self.pending.is_some(),
            self.error.clone(),
            self.config_error.clone(),
        )
    }

    /// The switch state of the jungler card: the confirmed `enabled`.
    pub fn enabled(&self) -> Option<bool> {
        self.current
            .as_ref()
            .map(|snapshot| snapshot.config.enabled)
    }

    /// Revisions are strictly monotonic: an older or equal state is dropped,
    /// and so is an invalid one.
    pub fn accept(&mut self, raw: &Value, now_ms: f64) -> bool {
        let Some(snapshot) = Snapshot::parse(raw) else {
            return false;
        };
        if self
            .current
            .as_ref()
            .is_some_and(|current| snapshot.revision <= current.revision)
        {
            return false;
        }
        self.error = None;
        let reference = if snapshot.observed_at_unix_ms > 0.0 {
            now_ms.min(snapshot.observed_at_unix_ms)
        } else {
            now_ms
        };
        let moved = self.clock.as_ref().is_none_or(|clock| {
            clock.session != snapshot.session_key || clock.game_time != snapshot.game_time
        });
        if moved {
            self.clock = Some(Clock {
                session: snapshot.session_key.clone(),
                game_time: snapshot.game_time,
                at: reference,
            });
        }
        self.current = Some(snapshot);
        self.emissions += 1;
        true
    }

    /// The reply to the initial getter. A failure counts only while nothing
    /// is known yet: an event that already arrived is not discredited.
    pub fn hydrate(&mut self, reply: Result<&Value, &str>, now_ms: f64) {
        match reply {
            Ok(raw) => {
                self.accept(raw, now_ms);
                if self.current.is_none() {
                    self.error = Some("Invalid jungle tracker snapshot".to_owned());
                    self.emissions += 1;
                }
            }
            Err(cause) => {
                if self.current.is_none() {
                    self.error = Some(message_of(cause));
                    self.emissions += 1;
                }
            }
        }
    }

    /// Starts a save of `patch` over the config being saved (or the
    /// confirmed one). The patch is validated strictly; an invalid one, or a
    /// controller that has not loaded yet, is an error and sends nothing.
    pub fn begin_set(&mut self, patch: &Value) -> Result<SetTicket, String> {
        let Some(current) = &self.current else {
            return Err(self
                .error
                .clone()
                .unwrap_or_else(|| "Jungle tracker state is not loaded yet".to_owned()));
        };
        let base = self
            .pending
            .as_ref()
            .map_or(current.config, |(config, _)| *config);
        let desired = build_config(patch, Some(&base.to_value()))?;
        let desired = Config::from_normalized(&desired).ok_or("Invalid jungle tracker config")?;
        self.sequence += 1;
        self.pending = Some((desired, self.sequence));
        self.config_error = None;
        self.emissions += 1;
        Ok(SetTicket {
            config: desired,
            sequence: self.sequence,
        })
    }

    /// The reply to a save. A valid snapshot is offered to the accept rule;
    /// only the newest save clears the pending state and reports its failure.
    pub fn finish_set(
        &mut self,
        ticket: &SetTicket,
        reply: Result<&Value, String>,
        now_ms: f64,
    ) -> Result<(), String> {
        let outcome = match reply {
            Ok(raw) if Snapshot::parse(raw).is_some() => {
                self.accept(raw, now_ms);
                Ok(())
            }
            Ok(_) => Err("Invalid jungle tracker response".to_owned()),
            Err(cause) => Err(message_of(&cause)),
        };
        if ticket.sequence == self.sequence {
            self.pending = None;
            if let Err(cause) = &outcome {
                self.config_error = Some(cause.clone());
            }
            self.emissions += 1;
        }
        outcome
    }

    /// A game runs: the status says so, the session is known and the game
    /// clock moved recently.
    pub fn is_game_live(&self, now_ms: f64) -> bool {
        let Some(current) = &self.current else {
            return false;
        };
        if !LIVE_STATUSES.contains(&current.status.as_str()) || current.session_key.is_none() {
            return false;
        }
        let reference = match (&self.clock, current.game_time) {
            (Some(clock), Some(_)) => clock.at,
            _ => current.observed_at_unix_ms,
        };
        now_ms - reference <= GAME_STALE_MS
    }
}

// ---- the calibration proposal -----------------------------------------------------------

/// A suggested minimap frame, validated.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub layout_key: String,
    pub x: serde_json::Number,
    pub y: serde_json::Number,
    pub width: serde_json::Number,
    pub height: serde_json::Number,
    pub confidence: f64,
}

fn finite(value: Option<&Value>) -> Option<f64> {
    value?.as_f64().filter(|number| number.is_finite())
}

/// `validateProposal`: a layout key, a frame between 64 and 1200 px at a
/// non-negative origin and a confidence between 0 and 100.
pub fn validate_proposal(raw: &Value) -> Option<Proposal> {
    let layout_key = raw
        .get("layoutKey")?
        .as_str()
        .filter(|key| !key.is_empty())?;
    let rect = raw.get("rect")?;
    let [x, y, width, height] = ["x", "y", "width", "height"].map(|name| finite(rect.get(name)));
    let (x, y, width, height) = (x?, y?, width?, height?);
    if x < 0.0 || y < 0.0 || width < 64.0 || height < 64.0 || width > 1200.0 || height > 1200.0 {
        return None;
    }
    let confidence = finite(raw.get("confidence"))?;
    if !(0.0..=100.0).contains(&confidence) {
        return None;
    }
    let number = |name: &str| match rect.get(name) {
        Some(Value::Number(number)) => number.clone(),
        _ => unreachable!("validated above"),
    };
    Some(Proposal {
        layout_key: layout_key.to_owned(),
        x: number("x"),
        y: number("y"),
        width: number("width"),
        height: number("height"),
        confidence,
    })
}

impl Proposal {
    fn rect(&self) -> [f64; 4] {
        [&self.x, &self.y, &self.width, &self.height]
            .map(|number| number.as_f64().expect("a finite number"))
    }
}

/// A confidence in 0 to 1 reads as a fraction, anything above as percent.
pub fn confidence_percent(confidence: f64) -> i64 {
    (if confidence <= 1.0 {
        confidence * 100.0
    } else {
        confidence
    })
    .round() as i64
}

/// Two frames are the same when every side differs by at most 3 % of the
/// wider one.
fn rects_close(a: [f64; 4], b: [f64; 4]) -> bool {
    let tolerance = 0.03 * a[2].max(b[2]);
    (0..4).all(|i| (a[i] - b[i]).abs() <= tolerance)
}

/// The most layouts `minimapCalibration_v1` keeps.
const MAX_LAYOUTS: usize = 20;

/// `mergeCalibration`: writes the confirmed frame under its layout key and
/// leaves every other layout alone. The layout's anchors stay only when the
/// new frame is practically the old one, because they are relative to it.
/// More than 20 layouts drop the oldest others.
pub fn merge_calibration(all: &Value, proposal: &Proposal) -> Value {
    let previous = all.as_object().cloned().unwrap_or_default();
    let mut out: Map<String, Value> = previous
        .iter()
        .filter(|(key, _)| **key != proposal.layout_key)
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let old = previous.get(&proposal.layout_key);
    let old_rect = old.and_then(|entry| entry.get("rect")).and_then(|rect| {
        let numbers = ["x", "y", "width", "height"].map(|name| finite(rect.get(name)));
        Some([numbers[0]?, numbers[1]?, numbers[2]?, numbers[3]?])
    });
    let same_frame = old_rect.is_some_and(|rect| rects_close(rect, proposal.rect()));
    let anchors = match old.and_then(|entry| entry.get("anchors")) {
        Some(Value::Object(anchors)) if same_frame => Value::Object(anchors.clone()),
        _ => json!({}),
    };
    out.insert(
        proposal.layout_key.clone(),
        json!({
            "rect": { "x": proposal.x, "y": proposal.y, "width": proposal.width, "height": proposal.height },
            "anchors": anchors,
        }),
    );
    let mut out = js_ordered(out);
    let keys: Vec<String> = out.keys().cloned().collect();
    for key in keys {
        if out.len() <= MAX_LAYOUTS {
            break;
        }
        if key != proposal.layout_key {
            out.shift_remove(&key);
        }
    }
    Value::Object(out)
}

// ---- the settings binder -------------------------------------------------------------------

/// A client rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClientRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ClientRect {
    /// A rectangle with finite numbers and positive sides, `rectOf`.
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Option<Self> {
        let usable =
            [x, y, width, height].iter().all(|n| n.is_finite()) && width > 0.0 && height > 0.0;
        usable.then_some(Self {
            x,
            y,
            width,
            height,
        })
    }
}

/// What the running game offers for a calibration: the layout key of its HUD,
/// the client rectangle and the identity of the live session.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveContext {
    pub layout_key: Option<String>,
    pub client_rect: Option<ClientRect>,
    pub live_session_key: Value,
    pub game_id: Value,
}

/// The context a proposal is valid in: a calibration needs a tracked game,
/// and everything that identifies it must stay the same until the user
/// confirms.
#[derive(Clone, Debug, PartialEq)]
pub struct CalContext {
    session_key: String,
    layout_key: String,
    client_rect: ClientRect,
    live_session_key: Value,
    game_id: Value,
}

/// Everything the binder reads from the page.
pub struct Inputs<'a> {
    pub controller: &'a Controller,
    pub in_game: bool,
    pub can_open: bool,
    pub live: Option<&'a LiveContext>,
    /// Speech output is available in this window.
    pub speech: bool,
    pub now_ms: f64,
    pub lang: Lang,
}

/// `format()` of ui/jungle-tracker.js: `{name}` is replaced when a value is
/// given, otherwise it stays.
fn format(text: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end)
                if !after[..end].is_empty()
                    && after[..end]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                let name = &after[..end];
                match vars.iter().find(|(key, _)| *key == name) {
                    Some((_, value)) => out.push_str(value),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn tr(lang: Lang, key: &str, vars: &[(&str, String)]) -> String {
    format(&t(key, lang), vars)
}

/// What the jungler details paint.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsView {
    pub enabled_checked: bool,
    pub heatmap_checked: bool,
    pub callouts_checked: bool,
    /// The three switches are off while the config is unknown or a save runs.
    pub switches_disabled: bool,
    /// The slider position and its label, `None` until a config is known (the
    /// markup's own 15 shows).
    pub lost_value: Option<String>,
    pub lost_text: Option<String>,
    pub lost_disabled: bool,
    pub status: String,
    pub callouts_status: String,
    pub open_disabled: bool,
    pub detect_disabled: bool,
    pub calibration_status: String,
    /// The proposal box is shown while a proposal exists.
    pub proposal_hidden: bool,
    /// The text of the proposal. A hidden box keeps the text of the last
    /// proposal it showed.
    pub proposal_text: String,
    pub confirm_disabled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct JungleSettings {
    detecting: bool,
    confirming: bool,
    proposal: Option<Proposal>,
    proposal_context: Option<CalContext>,
    message: Option<String>,
    /// The slider position while the user drags it, before the value commits.
    previewing: Option<String>,
    /// The text the proposal box showed last; it stays in the hidden box.
    last_proposal_text: String,
}

impl JungleSettings {
    pub fn proposal(&self) -> Option<&Proposal> {
        self.proposal.as_ref()
    }

    /// The context a calibration would run in right now, if any.
    fn context(inputs: &Inputs) -> Option<CalContext> {
        let snapshot = inputs.controller.get()?;
        let live = inputs.live?;
        if !snapshot.config.enabled
            || !inputs.controller.is_game_live(inputs.now_ms)
            || !inputs.in_game
            || !inputs.can_open
        {
            return None;
        }
        Some(CalContext {
            session_key: snapshot.session_key.clone().filter(|key| !key.is_empty())?,
            layout_key: live.layout_key.clone().filter(|key| !key.is_empty())?,
            client_rect: live.client_rect?,
            live_session_key: live.live_session_key.clone(),
            game_id: live.game_id.clone(),
        })
    }

    fn invalidate(&mut self, lang: Lang) {
        self.proposal = None;
        self.proposal_context = None;
        self.message = Some(tr(lang, "jungle.detect.stale", &[]));
    }

    /// The first half of `render()`: a proposal whose context is gone expires.
    /// Runs on every render, visible or not, so a context that changed and
    /// came back cannot make an expired proposal confirmable again.
    pub fn sync(&mut self, inputs: &Inputs) {
        let context = Self::context(inputs);
        if self.proposal.is_some() && self.proposal_context != context {
            self.invalidate(inputs.lang);
        }
    }

    /// `statusText()`.
    fn status_text(inputs: &Inputs) -> String {
        let controller = inputs.controller;
        let lang = inputs.lang;
        if controller.get().is_none() {
            if let Some(error) = controller.error() {
                return tr(
                    lang,
                    "jungle.status.unavailableBody",
                    &[("error", error.to_owned())],
                );
            }
        }
        if let Some(error) = controller.config_error() {
            return tr(lang, "jungle.save.failed", &[("error", error.to_owned())]);
        }
        if controller.is_pending() {
            return tr(lang, "jungle.save.saving", &[]);
        }
        let Some(snapshot) = controller.get() else {
            return tr(lang, "jungle.status.loading", &[]);
        };
        if snapshot.status == "time_limit" {
            return tr(
                lang,
                "jungle.status.time_limit",
                &[(
                    "minute",
                    snapshot
                        .config
                        .active_until_minute
                        .map(|minute| minute.to_string())
                        .unwrap_or_default(),
                )],
            );
        }
        let base = tr(lang, &format!("jungle.status.{}", snapshot.status), &[]);
        match &snapshot.reason {
            Some(reason) if !reason.is_empty() => format!("{base} — {reason}"),
            _ => base,
        }
    }

    /// `render()`: expire a stale proposal, then take the proposal text the
    /// box keeps when it hides.
    pub fn render(&mut self, inputs: &Inputs) -> SettingsView {
        self.sync(inputs);
        let view = self.view(inputs);
        if self.proposal.is_some() {
            self.last_proposal_text.clone_from(&view.proposal_text);
        }
        view
    }

    /// What the controls show.
    pub fn view(&self, inputs: &Inputs) -> SettingsView {
        let controller = inputs.controller;
        let lang = inputs.lang;
        let config = controller.effective_config();
        let known = config.is_some();
        let busy = controller.is_pending();
        let context = Self::context(inputs);
        let (lost_value, lost_text) = match (&self.previewing, config) {
            (Some(value), _) => (Some(value.clone()), Some(value.clone())),
            (None, Some(config)) => (
                Some(super::loadscreen::js_number(
                    config
                        .lost_after_seconds
                        .clamp(LOST_AFTER_MIN, LOST_AFTER_MAX),
                )),
                Some(super::loadscreen::js_number(config.lost_after_seconds)),
            ),
            (None, None) => (None, None),
        };
        let mut message = self.message.clone().filter(|text| !text.is_empty());
        if message.is_none() && self.proposal.is_none() {
            message = match config {
                None => None,
                Some(config) if !config.enabled => {
                    Some(tr(lang, "jungle.detect.needsEnabled", &[]))
                }
                Some(_) if !inputs.in_game => Some(tr(lang, "jungle.detect.needsGame", &[])),
                Some(_) => None,
            };
        }
        SettingsView {
            enabled_checked: config.is_some_and(|c| c.enabled),
            heatmap_checked: config.is_some_and(|c| c.heatmap_enabled),
            callouts_checked: config.is_some_and(|c| c.callouts_enabled),
            switches_disabled: !known || busy,
            lost_value,
            lost_text,
            lost_disabled: !known
                || busy
                || !config.is_some_and(|c| c.callouts_enabled)
                || !inputs.speech,
            status: Self::status_text(inputs),
            callouts_status: if config.is_some_and(|c| c.callouts_enabled) && !inputs.speech {
                tr(lang, "jungle.speech.unavailableMain", &[])
            } else {
                String::new()
            },
            open_disabled: !inputs.can_open,
            detect_disabled: !(known
                && !busy
                && context.is_some()
                && !self.detecting
                && !self.confirming),
            calibration_status: message.unwrap_or_default(),
            proposal_hidden: self.proposal.is_none(),
            proposal_text: self.proposal.as_ref().map_or_else(
                || self.last_proposal_text.clone(),
                |proposal| {
                    let [x, y, width, height] = proposal.rect().map(|n| n.round() as i64);
                    tr(
                        lang,
                        "jungle.detect.proposal",
                        &[
                            ("layout", proposal.layout_key.clone()),
                            ("x", x.to_string()),
                            ("y", y.to_string()),
                            ("w", width.to_string()),
                            ("h", height.to_string()),
                            ("c", confidence_percent(proposal.confidence).to_string()),
                        ],
                    )
                },
            ),
            confirm_disabled: self.proposal.is_none()
                || busy
                || self.confirming
                || self.proposal_context != context,
        }
    }

    /// The slider moved: its label follows before the value commits.
    pub fn slider_input(&mut self, value: &str) {
        self.previewing = Some(value.to_owned());
    }

    /// The slider was released: the value commits, the label follows the
    /// config again.
    pub fn slider_change(&mut self) {
        self.previewing = None;
    }

    /// The detect button: the context to run in, or `None` when the click
    /// does nothing.
    pub fn begin_detect(&mut self, inputs: &Inputs) -> Option<CalContext> {
        let context = Self::context(inputs)?;
        if self.detecting || self.confirming || inputs.controller.is_pending() {
            return None;
        }
        self.detecting = true;
        self.proposal = None;
        self.proposal_context = None;
        self.message = Some(tr(inputs.lang, "jungle.detect.running", &[]));
        Some(context)
    }

    /// The reply to the detection. The proposal counts only when the context
    /// is still the one the detection ran in, it is for the same layout and it
    /// lies inside the client.
    pub fn finish_detect(
        &mut self,
        inputs: &Inputs,
        context: &CalContext,
        reply: Result<&Value, String>,
    ) {
        let lang = inputs.lang;
        let outcome: Result<(), String> = match reply {
            Err(cause) => Err(cause),
            Ok(raw) => {
                if Self::context(inputs).as_ref() != Some(context) {
                    self.invalidate(lang);
                    self.detecting = false;
                    return;
                }
                match validate_proposal(raw) {
                    Some(proposal)
                        if proposal.layout_key == context.layout_key && {
                            let [x, y, width, height] = proposal.rect();
                            x + width <= context.client_rect.width
                                && y + height <= context.client_rect.height
                        } =>
                    {
                        self.proposal = Some(proposal);
                        self.proposal_context = Some(context.clone());
                        self.message = None;
                        Ok(())
                    }
                    _ => Err(tr(lang, "jungle.detect.invalid", &[])),
                }
            }
        };
        if let Err(cause) = outcome {
            self.message = Some(tr(lang, "jungle.detect.failed", &[("error", cause)]));
        }
        self.detecting = false;
    }

    /// The discard button: forget the proposal.
    pub fn discard(&mut self) {
        if self.confirming {
            return;
        }
        self.proposal = None;
        self.proposal_context = None;
        self.message = None;
    }

    /// The confirm button. Returns the proposal to write, or `None` when the
    /// click does nothing; a proposal whose context moved on expires instead.
    pub fn begin_confirm(&mut self, inputs: &Inputs) -> Option<Proposal> {
        if self.proposal.is_none() || self.confirming || inputs.controller.is_pending() {
            return None;
        }
        if self.proposal_context != Self::context(inputs) {
            self.invalidate(inputs.lang);
            return None;
        }
        self.confirming = true;
        self.proposal.clone()
    }

    /// The write of the confirmed frame finished.
    pub fn finish_confirm(&mut self, lang: Lang, chosen: &Proposal, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.message = Some(tr(
                    lang,
                    "jungle.detect.saved",
                    &[("layout", chosen.layout_key.clone())],
                ));
                self.proposal = None;
                self.proposal_context = None;
            }
            Err(cause) => {
                self.message = Some(tr(lang, "jungle.detect.confirmFailed", &[("error", cause)]));
            }
        }
        self.confirming = false;
    }
}
