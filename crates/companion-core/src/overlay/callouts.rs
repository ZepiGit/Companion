//! The voice callouts of the enemy jungle tracker: `createSpeech` and
//! `speechText` of ui/jungle-tracker.js, and the voice an utterance is spoken
//! with.
//!
//! The page speaks a sighting only when its reason is `"appeared"`, once per
//! session and sensor stamp, and only while the tracker, its callouts and the
//! overlays are on and the sighting is at most ten seconds old on the wall
//! clock. A snapshot that did not arrive as an event (the start snapshot, a
//! command's answer) is remembered and never spoken. The page never cancels a
//! running utterance; a new one queues behind it. It sets the text and the
//! language tag and nothing else, so volume, rate and pitch stay at the
//! Web Speech defaults.
//!
//! Every decision is pinned to the running page by
//! `crates/companion-core/tests/golden/overlay_callouts.json`.
//! Nothing here reads a clock or talks to an engine: the caller hands in the
//! wall clock and the function that speaks.

use std::collections::VecDeque;

use serde_json::Value;

use super::jungler_page::{Source, Speech};
use crate::overlay_cards::loadscreen::js_number;

/// `SPEECH_MAX_AGE_MS`: a sighting older than this on the wall clock is not
/// spoken.
pub const MAX_AGE_MS: f64 = 10_000.0;
/// How many alerts the page remembers (`seen`).
const MEMORY: usize = 64;
/// `SpeechSynthesisUtterance.volume`: the page never sets it, so it keeps the
/// Web Speech default, the top of its range 0..=1.
pub const VOLUME: f32 = 1.0;
/// The error the page reports when the engine has no reason of its own.
const NO_REASON: &str = "speech error";

/// What the page hands the engine (`new SpeechSynthesisUtterance(text)` with
/// its `lang`).
#[derive(Clone, Debug, PartialEq)]
pub struct Utterance {
    pub text: String,
    /// The BCP 47 tag the voice is picked for.
    pub lang: &'static str,
    /// In 0..=1, as `SpeechSynthesisUtterance.volume`.
    pub volume: f32,
}

/// What `consider` decided (its return value in the page).
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// No sighting, or none in a session.
    None,
    /// This alert was already handled.
    Duplicate,
    /// The snapshot did not arrive as an event: remembered, not spoken.
    Hydrated,
    /// The jungler moved; only an appearance is announced.
    Silent,
    /// The tracker, its callouts or the overlays are off.
    Disabled,
    /// The sighting is older than [`MAX_AGE_MS`].
    Stale,
    /// There is no engine.
    Unavailable,
    /// The engine took the utterance.
    Spoken(Utterance),
    /// The engine threw while taking it.
    Error(String),
}

impl Outcome {
    /// Whether the engine's state was reported to its listeners
    /// (`notify()`, which renders the jungler again).
    pub fn notifies(&self) -> bool {
        matches!(self, Self::Spoken(_) | Self::Error(_))
    }
}

/// `createSpeech`: the alerts already handled and the engine's state.
#[derive(Clone, Debug)]
pub struct Callouts {
    available: bool,
    state: Speech,
    seen: VecDeque<String>,
}

impl Callouts {
    /// A speech output whose engine is there or missing. A missing one stays
    /// missing.
    pub fn new(available: bool) -> Self {
        Self {
            available,
            state: if available {
                Speech::Ready
            } else {
                Speech::Unavailable
            },
            seen: VecDeque::new(),
        }
    }

    /// `getState()`.
    pub fn state(&self) -> &Speech {
        &self.state
    }

    /// `consider(snapshot, { source, allowed })` with the language
    /// `I18N.getLang()` returns and `Date.now()`. `speak` is
    /// `speechSynthesis.speak`: an error is what it throws.
    pub fn consider(
        &mut self,
        snapshot: Option<&Value>,
        source: Source,
        allowed: bool,
        lang: &str,
        wall_ms: f64,
        speak: impl FnOnce(&Utterance) -> Result<(), String>,
    ) -> Outcome {
        let Some(snapshot) = snapshot else {
            return Outcome::None;
        };
        let sighting = &snapshot["sighting"];
        // `!snapshot.sessionKey`: null and the empty string are no session.
        let session = snapshot["sessionKey"]
            .as_str()
            .filter(|key| !key.is_empty());
        let (false, Some(session)) = (sighting.is_null(), session) else {
            return Outcome::None;
        };
        let stamp = sighting["timestamp"].as_f64().unwrap_or(0.0);
        // `String(number)`: the shortest text that reads back as the same
        // number, negative zero as `0`.
        let key = format!("{session}|{}", js_number(stamp));
        if self.seen.contains(&key) {
            return Outcome::Duplicate;
        }
        self.seen.push_back(key);
        if self.seen.len() > MEMORY {
            self.seen.pop_front();
        }
        if source != Source::Event {
            return Outcome::Hydrated;
        }
        if sighting["reason"].as_str() != Some("appeared") {
            return Outcome::Silent;
        }
        let config = &snapshot["config"];
        let on = |name: &str| config[name] == Value::Bool(true);
        if !allowed || !on("enabled") || !on("calloutsEnabled") {
            return Outcome::Disabled;
        }
        if wall_ms - stamp * 1000.0 > MAX_AGE_MS {
            return Outcome::Stale;
        }
        if !self.available {
            return Outcome::Unavailable;
        }
        let location = sighting["location"].as_str().unwrap_or("");
        let utterance = Utterance {
            text: speech_text(location, lang),
            lang: lang_tag(lang),
            volume: VOLUME,
        };
        match speak(&utterance) {
            Ok(()) => {
                self.state = Speech::Ready;
                Outcome::Spoken(utterance)
            }
            Err(error) => {
                self.state = Speech::Failed(error.clone());
                Outcome::Error(error)
            }
        }
    }

    /// `utterance.onerror(event)` with `event.error`. An utterance that was
    /// cancelled or interrupted did not fail. Returns whether the state was
    /// reported (and the jungler renders again).
    pub fn engine_error(&mut self, reason: Option<&str>) -> bool {
        if matches!(reason, Some("canceled" | "interrupted")) {
            return false;
        }
        let reason = reason
            .filter(|reason| !reason.is_empty())
            .unwrap_or(NO_REASON);
        self.state = Speech::Failed(reason.to_owned());
        true
    }
}

/// The spoken languages: `SPEECH.templates` has these three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spoken {
    En,
    Es,
    Fr,
}

impl Spoken {
    /// `SPEECH.templates[lang] ? lang : "en"`.
    fn of(lang: &str) -> Self {
        match lang {
            "es" => Self::Es,
            "fr" => Self::Fr,
            _ => Self::En,
        }
    }

    fn template(self) -> &'static str {
        match self {
            Self::En => "Enemy jungler spotted, {location}.",
            Self::Es => "Jungla enemigo visto en {location}.",
            Self::Fr => "Jungler ennemi repéré, {location}.",
        }
    }
}

/// `SPEECH.langTags` of the language the text is spoken in.
pub fn lang_tag(lang: &str) -> &'static str {
    match Spoken::of(lang) {
        Spoken::En => "en-US",
        Spoken::Es => "es-ES",
        Spoken::Fr => "fr-FR",
    }
}

/// `speechText(location, lang)`: the place in the language, its English name
/// where the language has none, the place as it came where nobody knows it.
pub fn speech_text(location: &str, lang: &str) -> String {
    let spoken = Spoken::of(lang);
    let entry = LOCATIONS.iter().find(|entry| entry.0 == location);
    let label = entry
        .map(|&(_, en, es, fr)| match spoken {
            Spoken::En => en,
            Spoken::Es => es,
            Spoken::Fr => fr,
        })
        .filter(|label| !label.is_empty())
        .or(entry.map(|entry| entry.1).filter(|label| !label.is_empty()))
        .unwrap_or(location);
    spoken.template().replace("{location}", label)
}

/// Every place the tracker names, as `SPEECH.locations` speaks it: the key,
/// then English, Spanish and French.
const LOCATIONS: [(&str, &str, &str, &str); 61] = [
    (
        "Dragon Pit",
        "dragon pit",
        "el foso del dragón",
        "la fosse du dragon",
    ),
    (
        "Baron Pit",
        "baron pit",
        "el foso de Barón",
        "la fosse du Baron",
    ),
    (
        "Blue Red Buff",
        "blue side red buff",
        "el rojo del lado azul",
        "le buff rouge du côté bleu",
    ),
    (
        "Blue Blue Buff",
        "blue side blue buff",
        "el azul del lado azul",
        "le buff bleu du côté bleu",
    ),
    (
        "Red Red Buff",
        "red side red buff",
        "el rojo del lado rojo",
        "le buff rouge du côté rouge",
    ),
    (
        "Red Blue Buff",
        "red side blue buff",
        "el azul del lado rojo",
        "le buff bleu du côté rouge",
    ),
    (
        "Blue Raptors",
        "blue side raptors",
        "las rapaces del lado azul",
        "les corbins du côté bleu",
    ),
    (
        "Blue Wolves",
        "blue side wolves",
        "los lobos del lado azul",
        "les loups du côté bleu",
    ),
    (
        "Blue Gromp",
        "blue side gromp",
        "el gromp del lado azul",
        "le gromp du côté bleu",
    ),
    (
        "Blue Krugs",
        "blue side krugs",
        "los krugs del lado azul",
        "les krugs du côté bleu",
    ),
    (
        "Red Raptors",
        "red side raptors",
        "las rapaces del lado rojo",
        "les corbins du côté rouge",
    ),
    (
        "Red Wolves",
        "red side wolves",
        "los lobos del lado rojo",
        "les loups du côté rouge",
    ),
    (
        "Red Gromp",
        "red side gromp",
        "el gromp del lado rojo",
        "le gromp du côté rouge",
    ),
    (
        "Red Krugs",
        "red side krugs",
        "los krugs del lado rojo",
        "les krugs du côté rouge",
    ),
    (
        "Top Scuttler",
        "top scuttle crab",
        "el cangrejo de arriba",
        "le carapateur du haut",
    ),
    (
        "Bot Scuttler",
        "bot scuttle crab",
        "el cangrejo de abajo",
        "le carapateur du bas",
    ),
    (
        "Top River",
        "top river",
        "el río de arriba",
        "la rivière du haut",
    ),
    (
        "Bot River",
        "bot river",
        "el río de abajo",
        "la rivière du bas",
    ),
    (
        "Top Tri-bush",
        "top tribush",
        "el tribush de arriba",
        "le triple buisson du haut",
    ),
    (
        "Bot Tri-bush",
        "bot tribush",
        "el tribush de abajo",
        "le triple buisson du bas",
    ),
    (
        "Top Lane Bush",
        "top lane bush",
        "el arbusto de top",
        "le buisson de la top lane",
    ),
    (
        "Mid Top Bush",
        "mid lane, top side bush",
        "el arbusto de mid, lado de arriba",
        "le buisson de la mid lane, côté haut",
    ),
    (
        "Mid Bot Bush",
        "mid lane, bot side bush",
        "el arbusto de mid, lado de abajo",
        "le buisson de la mid lane, côté bas",
    ),
    (
        "Bot Lane Bush",
        "bot lane bush",
        "el arbusto de bot",
        "le buisson de la bot lane",
    ),
    (
        "Top Alcove",
        "top alcove",
        "la alcoba de top",
        "l'alcôve du haut",
    ),
    (
        "Bot Alcove",
        "bot alcove",
        "la alcoba de bot",
        "l'alcôve du bas",
    ),
    (
        "Blue Top Outer Turret",
        "blue top outer turret",
        "la torre exterior de top del lado azul",
        "la tourelle extérieure de la top lane du côté bleu",
    ),
    (
        "Blue Top Inner Turret",
        "blue top inner turret",
        "la torre interior de top del lado azul",
        "la tourelle intérieure de la top lane du côté bleu",
    ),
    (
        "Blue Mid Outer Turret",
        "blue mid outer turret",
        "la torre exterior de mid del lado azul",
        "la tourelle extérieure de la mid lane du côté bleu",
    ),
    (
        "Blue Mid Inner Turret",
        "blue mid inner turret",
        "la torre interior de mid del lado azul",
        "la tourelle intérieure de la mid lane du côté bleu",
    ),
    (
        "Blue Bot Outer Turret",
        "blue bot outer turret",
        "la torre exterior de bot del lado azul",
        "la tourelle extérieure de la bot lane du côté bleu",
    ),
    (
        "Blue Bot Inner Turret",
        "blue bot inner turret",
        "la torre interior de bot del lado azul",
        "la tourelle intérieure de la bot lane du côté bleu",
    ),
    (
        "Red Top Outer Turret",
        "red top outer turret",
        "la torre exterior de top del lado rojo",
        "la tourelle extérieure de la top lane du côté rouge",
    ),
    (
        "Red Top Inner Turret",
        "red top inner turret",
        "la torre interior de top del lado rojo",
        "la tourelle intérieure de la top lane du côté rouge",
    ),
    (
        "Red Mid Outer Turret",
        "red mid outer turret",
        "la torre exterior de mid del lado rojo",
        "la tourelle extérieure de la mid lane du côté rouge",
    ),
    (
        "Red Mid Inner Turret",
        "red mid inner turret",
        "la torre interior de mid del lado rojo",
        "la tourelle intérieure de la mid lane du côté rouge",
    ),
    (
        "Red Bot Outer Turret",
        "red bot outer turret",
        "la torre exterior de bot del lado rojo",
        "la tourelle extérieure de la bot lane du côté rouge",
    ),
    (
        "Red Bot Inner Turret",
        "red bot inner turret",
        "la torre interior de bot del lado rojo",
        "la tourelle intérieure de la bot lane du côté rouge",
    ),
    (
        "Blue Top Lane (outer-inner)",
        "blue top lane, between the outer and inner turrets",
        "top, entre torres del lado azul",
        "la top lane, entre les tourelles du côté bleu",
    ),
    (
        "Blue Mid Lane (outer-inner)",
        "blue mid lane, between the outer and inner turrets",
        "mid, entre torres del lado azul",
        "la mid lane, entre les tourelles du côté bleu",
    ),
    (
        "Blue Bot Lane (outer-inner)",
        "blue bot lane, between the outer and inner turrets",
        "bot, entre torres del lado azul",
        "la bot lane, entre les tourelles du côté bleu",
    ),
    (
        "Red Top Lane (outer-inner)",
        "red top lane, between the outer and inner turrets",
        "top, entre torres del lado rojo",
        "la top lane, entre les tourelles du côté rouge",
    ),
    (
        "Red Mid Lane (outer-inner)",
        "red mid lane, between the outer and inner turrets",
        "mid, entre torres del lado rojo",
        "la mid lane, entre les tourelles du côté rouge",
    ),
    (
        "Red Bot Lane (outer-inner)",
        "red bot lane, between the outer and inner turrets",
        "bot, entre torres del lado rojo",
        "la bot lane, entre les tourelles du côté rouge",
    ),
    (
        "Blue Top Lane (inner-inhib)",
        "blue top lane, inner turret to inhibitor",
        "top, de la torre interior al inhibidor, lado azul",
        "la top lane, devant l'inhibiteur bleu",
    ),
    (
        "Blue Mid Lane (inner-inhib)",
        "blue mid lane, inner turret to inhibitor",
        "mid, de la torre interior al inhibidor, lado azul",
        "la mid lane, devant l'inhibiteur bleu",
    ),
    (
        "Blue Bot Lane (inner-inhib)",
        "blue bot lane, inner turret to inhibitor",
        "bot, de la torre interior al inhibidor, lado azul",
        "la bot lane, devant l'inhibiteur bleu",
    ),
    (
        "Red Top Lane (inner-inhib)",
        "red top lane, inner turret to inhibitor",
        "top, de la torre interior al inhibidor, lado rojo",
        "la top lane, devant l'inhibiteur rouge",
    ),
    (
        "Red Mid Lane (inner-inhib)",
        "red mid lane, inner turret to inhibitor",
        "mid, de la torre interior al inhibidor, lado rojo",
        "la mid lane, devant l'inhibiteur rouge",
    ),
    (
        "Red Bot Lane (inner-inhib)",
        "red bot lane, inner turret to inhibitor",
        "bot, de la torre interior al inhibidor, lado rojo",
        "la bot lane, devant l'inhibiteur rouge",
    ),
    (
        "Blue Top Inhibitor",
        "blue top inhibitor",
        "el inhibidor de top del lado azul",
        "l'inhibiteur de la top lane du côté bleu",
    ),
    (
        "Blue Mid Inhibitor",
        "blue mid inhibitor",
        "el inhibidor de mid del lado azul",
        "l'inhibiteur de la mid lane du côté bleu",
    ),
    (
        "Blue Bot Inhibitor",
        "blue bot inhibitor",
        "el inhibidor de bot del lado azul",
        "l'inhibiteur de la bot lane du côté bleu",
    ),
    (
        "Red Top Inhibitor",
        "red top inhibitor",
        "el inhibidor de top del lado rojo",
        "l'inhibiteur de la top lane du côté rouge",
    ),
    (
        "Red Mid Inhibitor",
        "red mid inhibitor",
        "el inhibidor de mid del lado rojo",
        "l'inhibiteur de la mid lane du côté rouge",
    ),
    (
        "Red Bot Inhibitor",
        "red bot inhibitor",
        "el inhibidor de bot del lado rojo",
        "l'inhibiteur de la bot lane du côté rouge",
    ),
    (
        "Top Lane Center",
        "top lane center",
        "el centro de top",
        "le centre de la top lane",
    ),
    (
        "Mid Lane Center",
        "mid lane center",
        "el centro de mid",
        "le centre de la mid lane",
    ),
    (
        "Bot Lane Center",
        "bot lane center",
        "el centro de bot",
        "le centre de la bot lane",
    ),
    ("Blue Nexus", "blue nexus", "el nexo azul", "le nexus bleu"),
    ("Red Nexus", "red nexus", "el nexo rojo", "le nexus rouge"),
];

// ---------------------------------------------------------------------------
// The voice. The page names only a language; the overlay picks the voice: a
// voice with the utterance's exact tag first, else the first voice of its
// language; with neither, the user's UI language by the same rule, else the
// first voice. With none, the platform's default speaks.

/// The UI language when the lookup fails or names no tag.
const FALLBACK_UI_LANGUAGE: &str = "en-US";

/// The language and the region of a BCP 47 tag (`base::i18n::LanguageTag`),
/// `None` for something that is no tag.
fn language_tag(tag: &str) -> Option<(String, String)> {
    let mut parts = tag.split(['-', '_']);
    let language = parts.next()?;
    if !(2..=8).contains(&language.len()) || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut region = String::new();
    for part in parts {
        let script = part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic());
        if script {
            continue;
        }
        let letters = part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic());
        let digits = part.len() == 3 && part.chars().all(|c| c.is_ascii_digit());
        if letters || digits {
            region = part.to_ascii_uppercase();
        }
        break;
    }
    Some((language.to_ascii_lowercase(), region))
}

/// The first voice with exactly `target`'s language and region, else the
/// first with its language.
fn voice_for(target: &str, voices: &[Option<(String, String)>]) -> Option<usize> {
    let target = language_tag(target)?;
    voices
        .iter()
        .position(|voice| voice.as_ref() == Some(&target))
        .or_else(|| {
            voices
                .iter()
                .position(|voice| voice.as_ref().is_some_and(|voice| voice.0 == target.0))
        })
}

/// The user's default UI language as the voice rule's fallback: the name
/// Windows looked up (`LCIDToLocaleName(GetUserDefaultUILanguage(), …)`),
/// trimmed; a lookup that failed, or a name that is no tag, is `en-US`.
pub fn app_locale(looked_up: Option<&str>) -> String {
    looked_up
        .map(str::trim)
        .filter(|name| language_tag(name).is_some())
        .unwrap_or(FALLBACK_UI_LANGUAGE)
        .to_owned()
}

/// The voice an utterance in `lang` is spoken with: an index into `voices`
/// (their language tags, in the platform's order), `None` without any voice.
/// `app_locale` is the user's UI language ([`app_locale`]), used only when no
/// voice speaks `lang`'s language.
pub fn matching_voice(lang: &str, app_locale: &str, voices: &[&str]) -> Option<usize> {
    if voices.is_empty() {
        return None;
    }
    let tags: Vec<_> = voices.iter().map(|voice| language_tag(voice)).collect();
    voice_for(lang, &tags)
        .or_else(|| voice_for(app_locale, &tags))
        .or(Some(0))
}
