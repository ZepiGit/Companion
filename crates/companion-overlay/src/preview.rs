//! `--preview <scenario>`: run the overlay without the main process.
//!
//! The scenario files are the ones the core crate records
//! (`crates/companion-core/tests/fixtures/scenarios/<name>.json`). Each file is
//! a list of `[event-name, payload]` pairs. The preview plays them into the
//! store at one receipt time and the shell paints the result in a normal,
//! opaque window.

use std::path::{Path, PathBuf};
use std::time::Duration;

use companion_ipc::events::{AppEvent, EventName};
use serde_json::Value;

use crate::store::OverlayState;

/// Where the scenario files live. The binary passes this from `--fixtures`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixturesDir(PathBuf);

impl FixturesDir {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    pub fn scenario_path(&self, name: &str) -> PathBuf {
        self.0.join(format!("{name}.json"))
    }
}

/// One scenario, parsed and ready to play.
#[derive(Clone, Debug)]
pub struct Scenario {
    pub name: String,
    events: Vec<AppEvent>,
}

impl Scenario {
    /// Reads `<dir>/<name>.json`. A missing file or a pair that is not
    /// `[name, payload]` is an error the binary prints and exits on.
    pub fn load(dir: &FixturesDir, name: &str) -> Result<Self, String> {
        let path = dir.scenario_path(name);
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("reading {}: {error}", path.display()))?;
        Self::parse(name, &text)
    }

    pub fn parse(name: &str, text: &str) -> Result<Self, String> {
        let pairs: Vec<Value> = serde_json::from_str(text)
            .map_err(|error| format!("scenario {name} is not JSON: {error}"))?;
        let mut events = Vec::with_capacity(pairs.len());
        for (index, pair) in pairs.iter().enumerate() {
            events.push(parse_pair(name, index, pair)?);
        }
        Ok(Self {
            name: name.to_owned(),
            events,
        })
    }

    pub fn events(&self) -> &[AppEvent] {
        &self.events
    }

    /// Plays every event into `state` at `now`. Events the overlay does not
    /// consume are skipped by the store, so a scenario may carry main-window
    /// events without the preview having to filter them.
    ///
    /// The recorded `live` and `relic-timers` payloads carry no usable
    /// `observedAtUnixMs`, and a payload without one is no evidence. The JS
    /// preview builds its scenario payloads when it sends them, with the wall
    /// clock of that moment; the same stamp is set here, on the copy that is
    /// played, so the gate itself stays as strict as in the live process.
    pub fn play_into(&self, state: &mut OverlayState, now: Duration) {
        let observed_at = state.wall_now_ms();
        for event in &self.events {
            state.apply(&observed_now(event, observed_at), now);
        }
    }
}

/// `event` with `observedAtUnixMs` set to `observed_at` when it is one of the
/// two evidence streams that carry the field and its payload is an object.
fn observed_now(event: &AppEvent, observed_at: f64) -> AppEvent {
    if !matches!(event.name, EventName::Live | EventName::RelicTimers) {
        return event.clone();
    }
    let Ok(Value::Object(mut payload)) = serde_json::from_str::<Value>(event.payload.get()) else {
        return event.clone();
    };
    // Whole milliseconds, as the host writes the field.
    payload.insert(
        "observedAtUnixMs".to_owned(),
        Value::from(observed_at as u64),
    );
    match serde_json::value::to_raw_value(&Value::Object(payload)) {
        Ok(payload) => AppEvent {
            name: event.name,
            payload,
        },
        Err(_) => event.clone(),
    }
}

fn parse_pair(name: &str, index: usize, pair: &Value) -> Result<AppEvent, String> {
    let entries = pair
        .as_array()
        .filter(|entries| entries.len() == 2)
        .ok_or_else(|| format!("scenario {name} entry {index} is not a [name, payload] pair"))?;
    let event_name = entries[0]
        .as_str()
        .ok_or_else(|| format!("scenario {name} entry {index} has no event name"))?;
    let name_parsed = event_name.parse::<EventName>().map_err(|_| {
        format!("scenario {name} entry {index} names an unknown event {event_name:?}")
    })?;
    let payload = serde_json::value::to_raw_value(&entries[1])
        .map_err(|error| format!("scenario {name} entry {index} payload: {error}"))?;
    Ok(AppEvent {
        name: name_parsed,
        payload,
    })
}

/// Resolves the fixtures directory the binary should read.
///
/// `--fixtures <dir>` wins. Without it the preview looks next to the
/// executable's crate, which is where the core tests keep the files.
pub fn fixtures_dir(flag: Option<&Path>, manifest_relative: &Path) -> FixturesDir {
    FixturesDir::new(flag.unwrap_or(manifest_relative))
}
