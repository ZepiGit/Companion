//! `--preview <scenario>`: run the overlay without the main process.
//!
//! The scenario files are the ones the core crate records
//! (`crates/companion-core/tests/fixtures/scenarios/<name>.json`). Each file is
//! a list of `[event-name, payload]` pairs. The preview plays them into the
//! store at one receipt time and the shell paints the result in a normal,
//! opaque window.
//!
//! The scenario files keep the payloads the fixtures write as values; the
//! ones the browser preview builds when it sends them (the tracker, the relic
//! snapshots) are `null` there. [`PreviewRuntime`] holds the round the browser
//! preview really sends, with the storage and the master switch the page
//! boots with, so the overlay scenarios show what the page shows.

use std::path::{Path, PathBuf};
use std::time::Duration;

use companion_core::overlay::jungle_route::{RouteRequest, Side};
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::overlay::skills::ChampionTable;
use companion_ipc::events::{AppEvent, EventName};
use serde_json::Value;

use crate::app::{apply_event, OverlayApp, Shell};
use crate::catalog::ItemCatalog;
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

/// The file the browser preview's runtime is recorded in, next to the
/// scenario folder (`tools/oracle/export-preview-runtime.mjs`).
pub const RUNTIME_FILE: &str = "preview-runtime.json";

/// The backend's item table of the preview catalog, next to the runtime file.
pub const ITEM_DB_FILE: &str = "item-db-preview-16.18.1.json";

/// What the browser preview hands the overlay page of one scenario: the
/// storage it boots with, the master switch, the first round of events its
/// mock emits, and which surfaces the real page shows after that round.
#[derive(Clone, Debug)]
pub struct PreviewScenario {
    storage: Vec<(String, String)>,
    overlay_control: Value,
    events: Vec<AppEvent>,
    visible: Vec<String>,
    loadscreen_tracks: Option<usize>,
}

impl PreviewScenario {
    /// The hosts of `ui/overlay.html` the page shows after the round, by id,
    /// sorted (`panel`, `itemdiff`, `inhibitor-timers`, …).
    pub fn visible(&self) -> &[String] {
        &self.visible
    }

    /// How many tracks the loadscreen page paints, for a scenario that
    /// carries a loading screen.
    pub fn loadscreen_tracks(&self) -> Option<usize> {
        self.loadscreen_tracks
    }

    pub fn events(&self) -> &[AppEvent] {
        &self.events
    }

    /// The `storage_initialize` answer the page boots with.
    pub fn storage(&self) -> &[(String, String)] {
        &self.storage
    }

    /// The `get_overlay_control` answer the page boots with.
    pub fn overlay_control(&self) -> &Value {
        &self.overlay_control
    }
}

/// The browser preview's runtime, as the overlay page meets it
/// (`tools/preview/mock-bootstrap.js` with `tools/preview/fixtures.js`): the
/// scenarios' boot state and events, the static meta and the jungle routes it
/// answers, and the item table of the preview catalog. `--preview` plays a
/// scenario from it, so the native overlay shows what the page shows.
#[derive(Clone, Debug)]
pub struct PreviewRuntime {
    wall_clock_ms: f64,
    static_meta: Value,
    jungle_routes: Value,
    item_db: Value,
    scenarios: std::collections::BTreeMap<String, PreviewScenario>,
}

impl PreviewRuntime {
    /// Reads the runtime and the item table that lie next to the scenario
    /// folder `dir`.
    pub fn load(dir: &FixturesDir) -> Result<Self, String> {
        let root = dir.0.parent().unwrap_or(&dir.0);
        let read = |name: &str| {
            let path = root.join(name);
            std::fs::read_to_string(&path)
                .map_err(|error| format!("reading {}: {error}", path.display()))
        };
        Self::parse(&read(RUNTIME_FILE)?, &read(ITEM_DB_FILE)?)
    }

    pub fn parse(runtime: &str, item_db: &str) -> Result<Self, String> {
        let runtime: Value =
            serde_json::from_str(runtime).map_err(|error| format!("{RUNTIME_FILE}: {error}"))?;
        let item_db: Value =
            serde_json::from_str(item_db).map_err(|error| format!("{ITEM_DB_FILE}: {error}"))?;
        let wall_clock_ms = runtime["wallClockMs"]
            .as_f64()
            .ok_or_else(|| format!("{RUNTIME_FILE} has no wallClockMs"))?;
        let mut scenarios = std::collections::BTreeMap::new();
        let entries = runtime["scenarios"]
            .as_object()
            .ok_or_else(|| format!("{RUNTIME_FILE} has no scenarios"))?;
        for (name, scenario) in entries {
            let storage = scenario["storage"]
                .as_object()
                .ok_or_else(|| format!("{name}: no storage"))?
                .iter()
                .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
                .collect();
            let pairs = scenario["events"]
                .as_array()
                .ok_or_else(|| format!("{name}: no events"))?;
            let events = pairs
                .iter()
                .enumerate()
                .map(|(index, pair)| parse_pair(name, index, pair))
                .collect::<Result<_, _>>()?;
            let visible = scenario["visible"]
                .as_array()
                .ok_or_else(|| format!("{name}: no visible list"))?
                .iter()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect();
            scenarios.insert(
                name.clone(),
                PreviewScenario {
                    storage,
                    overlay_control: scenario["overlayControl"].clone(),
                    events,
                    visible,
                    loadscreen_tracks: scenario["loadscreenTracks"]
                        .as_u64()
                        .map(|tracks| tracks as usize),
                },
            );
        }
        Ok(Self {
            wall_clock_ms,
            static_meta: runtime["staticMeta"].clone(),
            jungle_routes: runtime["jungleRoutes"].clone(),
            item_db,
            scenarios,
        })
    }

    /// The wall clock the page ran on when the runtime was recorded, in Unix
    /// milliseconds. The events carry stamps of that clock, so a store that
    /// plays them runs its own wall clock from here.
    pub fn wall_clock_ms(&self) -> f64 {
        self.wall_clock_ms
    }

    pub fn scenario(&self, name: &str) -> Option<&PreviewScenario> {
        self.scenarios.get(name)
    }

    pub fn scenario_names(&self) -> impl Iterator<Item = &str> {
        self.scenarios.keys().map(String::as_str)
    }

    /// The item table and the champions of the preview catalog, as the host
    /// would install them from `get_item_db` and `get_static_meta`.
    pub fn catalog(&self) -> Result<ItemCatalog, String> {
        let catalog = ItemCatalog::new();
        let db = item_db_from_replies(&self.item_db, Some(&self.static_meta))
            .ok_or_else(|| format!("{ITEM_DB_FILE} is no item table"))?
            .with_meta_version(self.static_meta["version"].as_str().map(str::to_owned));
        catalog.set(db);
        let champions = ChampionTable::from_meta(&self.static_meta)
            .ok_or_else(|| format!("{RUNTIME_FILE}: the static meta has no champions"))?;
        catalog.set_champions(champions);
        Ok(catalog)
    }

    /// `get_jungle_route` of the mock: the fixture's route for the champion
    /// and side, `unavailable` for every other champion.
    pub fn jungle_route(&self, champion_key: &str, side: Side) -> Value {
        let side = match side {
            Side::Blue => "blue",
            Side::Red => "red",
        };
        match self
            .jungle_routes
            .get(champion_key)
            .and_then(|routes| routes.get(side))
        {
            Some(route) => route.clone(),
            None => serde_json::json!({
                "status": "unavailable", "source": "blitz-junglePaths",
                "fetchedAtUnixMs": null, "steps": [],
            }),
        }
    }

    /// The store of the page after the first round of `name`: the storage
    /// and the master switch it booted with, every event in the order the
    /// mock emitted it, received at `now`, and the jungle routes the round
    /// asked for, answered. `state` brings the clocks.
    pub fn play(
        &self,
        name: &str,
        mut state: OverlayState,
        catalog: &ItemCatalog,
        now: Duration,
    ) -> Result<OverlayState, String> {
        let scenario = self
            .scenario(name)
            .ok_or_else(|| format!("{RUNTIME_FILE} has no scenario {name}"))?;
        state.apply_storage_snapshot(scenario.storage.iter().cloned());
        state.apply_control_snapshot(&scenario.overlay_control);
        let items = catalog.get();
        let asks = Asks::default();
        for event in &scenario.events {
            apply_event(&mut state, event, now, items.as_deref(), &asks);
        }
        // The mock answers after the round, before anything else happens.
        let requests = std::mem::take(
            &mut *asks
                .routes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for request in requests {
            let answer = self.jungle_route(&request.champion_key, request.side);
            state.commit_jungle_route(request.id, Ok(answer));
        }
        Ok(state)
    }
}

/// The host of a played round: nothing is sent while the events are applied;
/// the routes the round asks for are kept, and the runtime answers them
/// afterwards.
#[derive(Default)]
struct Asks {
    routes: std::sync::Mutex<Vec<RouteRequest>>,
}

impl Shell for Asks {
    fn save_panel_pos(&self, _mutation: companion_core::prefs::Mutation) {}

    fn finish_move_mode(&self) {}

    fn fetch_jungle_route(&self, request: RouteRequest) {
        self.routes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request);
    }
}

/// The preview of `name`: the runtime's round played into `state`, the
/// catalog installed, painted in a normal window. A name the runtime does not
/// know is played from its scenario file alone, the way the preview did
/// before the runtime was recorded.
pub fn preview_app(
    dir: &FixturesDir,
    runtime: Option<&PreviewRuntime>,
    name: &str,
    state: OverlayState,
) -> Result<OverlayApp, String> {
    let now = state.evidence_now();
    match runtime.filter(|runtime| runtime.scenario(name).is_some()) {
        Some(runtime) => {
            let catalog = runtime.catalog()?;
            let state = runtime.play(name, state, &catalog, now)?;
            Ok(OverlayApp::new(state, true)
                .with_catalog(catalog)
                .with_inline_loadscreen())
        }
        None => {
            let mut state = state;
            Scenario::load(dir, name)?.play_into(&mut state, now);
            Ok(OverlayApp::new(state, true))
        }
    }
}
