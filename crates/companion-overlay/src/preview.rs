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
//!
//! The round is not played while the window is being built. Both clocks and
//! the receipt start at the first frame, the moment the page can paint. The
//! CLI plays that one round and then stands still: it is the browser preview
//! with `&liveFrozen` / `&jungleFrozen`, not the mock's one-second ticks. The
//! 1.2 s evidence lifetime and the 3.5 s heatmap lifetime are therefore
//! measured from that first frame. A later frame only reads them. No timer,
//! thread or renewed evidence is added for the preview.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use companion_core::overlay::jungle_route::{RouteRequest, Side};
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::overlay::skills::ChampionTable;
use companion_ipc::commands::{GetJungleRouteArgs, JungleRouteSide};
use companion_ipc::events::{AppEvent, EventName};
use serde_json::Value;

use crate::app::{apply_event, OverlayApp, Shell};
use crate::catalog::ItemCatalog;
use crate::store::{OverlayState, PageClock, WallClock};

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
    /// and side, `unavailable` for every other champion. Every answer is its
    /// own value, so a caller that mutates one does not change the next.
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
            None => unavailable_route(),
        }
    }

    /// The typed command the preview answers. A champion key or a side the
    /// wire type rejects never reaches the fixture; every string that does,
    /// known or not, gets its own copy of an answer.
    pub fn answer_jungle_route(&self, args: &GetJungleRouteArgs) -> Value {
        let side = match args.side {
            JungleRouteSide::Blue => Side::Blue,
            JungleRouteSide::Red => Side::Red,
        };
        self.jungle_route(&args.champion_key, side)
    }

    /// Plays the first round of `name` into `state`: the storage and the master
    /// switch the page booted with, every event in the order the mock emitted
    /// it, received at `now`, and the jungle routes the round asked for,
    /// answered from this runtime. `catalog` is the table already installed
    /// on the shell; the round does not build another.
    pub fn play_into(
        &self,
        name: &str,
        state: &mut OverlayState,
        catalog: &ItemCatalog,
        now: Duration,
    ) -> Result<Vec<RouteRequest>, String> {
        let scenario = self
            .scenario(name)
            .ok_or_else(|| format!("{RUNTIME_FILE} has no scenario {name}"))?;
        state.apply_storage_snapshot(scenario.storage.iter().cloned());
        state.apply_control_snapshot(&scenario.overlay_control);
        let items = catalog.get();
        let asks = Asks::default();
        for event in &scenario.events {
            apply_event(state, event, now, items.as_deref(), &asks);
        }
        // The mock answers after the round, before anything else happens.
        // The returned list is the one `Asks` collected, so the count, the
        // champion and the side are this round's and not a second play.
        Ok(asks.take_answered(self, state))
    }
}

/// The fixture's answer when the champion has no recorded route.
fn unavailable_route() -> Value {
    serde_json::json!({
        "status": "unavailable", "source": "blitz-junglePaths",
        "fetchedAtUnixMs": null, "steps": [],
    })
}

/// The host of a played round: nothing is sent while the events are applied;
/// the routes the round asks for are kept, and the runtime answers them
/// afterwards. The count is this list's length, not a second counter: a
/// replay that asked twice would answer twice.
#[derive(Default)]
struct Asks {
    routes: std::sync::Mutex<Vec<RouteRequest>>,
}

impl Asks {
    /// Answers the requests this round collected, oldest first, and returns
    /// that list. Nothing stays behind to be answered a second time.
    fn take_answered(
        &self,
        runtime: &PreviewRuntime,
        state: &mut OverlayState,
    ) -> Vec<RouteRequest> {
        let requests = std::mem::take(
            &mut *self
                .routes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for request in &requests {
            let answer = runtime.jungle_route(&request.champion_key, request.side);
            state.commit_jungle_route(request.id, Ok(answer));
        }
        requests
    }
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

/// One round waiting for the first frame: the scenario file, or the recorded
/// browser round, plus the clock source the first frame samples. Playing it
/// while the window is built would start both clocks and the evidence
/// lifetime before anything can be painted.
pub(crate) struct PendingRound {
    kind: PendingKind,
    monotonic: Box<dyn Fn() -> Instant + Send + Sync>,
    wall_ms: Box<dyn Fn() -> f64 + Send + Sync>,
}

enum PendingKind {
    /// The browser preview's recorded round of this scenario.
    Runtime {
        runtime: Arc<PreviewRuntime>,
        name: String,
    },
    /// A name the runtime does not know, read from its scenario file.
    File(Scenario),
}

/// The preview of `name`, ready for the window but not yet played. The
/// catalog of a recorded round is installed; the round itself, both clocks
/// and the receipt wait for the first frame. A name the runtime does not know
/// is held as its scenario file, the way the preview did before the runtime
/// was recorded.
pub fn preview_app(
    dir: &FixturesDir,
    runtime: Option<&PreviewRuntime>,
    name: &str,
    state: OverlayState,
) -> Result<OverlayApp, String> {
    preview_app_at(dir, runtime, name, state, Instant::now)
}

/// [`preview_app`] on a monotonic source the caller moves. The source is not
/// read while the window is built. The first frame samples it, and that
/// sample is the origin of the page clock, the wall clock and the receipt.
/// A harness can advance the source by two seconds between this call and the
/// first frame and still see both clocks at that frame's origin.
///
/// The wall origin is not injectable. A recorded runtime already carries
/// historical Unix stamps, so its origin is `runtime.wall_clock_ms()` at the
/// first frame; the system clock would expire that evidence immediately. A
/// scenario file has no such stamps: its events are stamped from the system
/// clock at the first frame, which is the contract `play_into` already had.
pub fn preview_app_at<M>(
    dir: &FixturesDir,
    runtime: Option<&PreviewRuntime>,
    name: &str,
    state: OverlayState,
    monotonic: M,
) -> Result<OverlayApp, String>
where
    M: Fn() -> Instant + Send + Sync + 'static,
{
    let known = runtime.filter(|runtime| runtime.scenario(name).is_some());
    let (kind, wall_ms) = match known {
        Some(runtime) => {
            let baseline = runtime.wall_clock_ms();
            (
                PendingKind::Runtime {
                    runtime: Arc::new(runtime.clone()),
                    name: name.to_owned(),
                },
                Box::new(move || baseline) as Box<dyn Fn() -> f64 + Send + Sync>,
            )
        }
        None => (
            PendingKind::File(Scenario::load(dir, name)?),
            Box::new(system_wall_ms) as Box<dyn Fn() -> f64 + Send + Sync>,
        ),
    };
    // Clocks already on `state` are replaced at the first frame. Installing
    // them here would start the evidence lifetime while the window is built.
    let mut app = OverlayApp::new(state, true).with_pending_round(PendingRound {
        kind,
        monotonic: Box::new(monotonic),
        wall_ms,
    });
    if let Some(runtime) = known {
        app = app
            .with_catalog(runtime.catalog()?)
            .with_inline_loadscreen();
    } else if name == "loadscreen" {
        app = app.with_inline_loadscreen();
    }
    Ok(app)
}

/// Installs both clocks from the round's source and plays the round. The
/// first frame calls this before it paints. The anchor's first sample is
/// that call, so a delay between building the window and the frame is not
/// part of either clock, and the receipt shares the sample.
pub(crate) fn begin_preview_round(
    app: &mut OverlayApp,
    pending: PendingRound,
) -> Result<(), String> {
    let PendingRound {
        kind,
        monotonic,
        wall_ms,
    } = pending;
    let anchor = crate::store::FrameAnchor::new(monotonic);
    app.state_mut().set_clocks(
        PageClock::anchored(anchor.clone()),
        WallClock::anchored(anchor, wall_ms),
    );
    let now = app.state().evidence_now();
    match kind {
        PendingKind::Runtime { runtime, name } => {
            let catalog = app.catalog().clone();
            // The first frame's own asks. The preview answers them and does
            // not ask again; the count is what this call collected.
            let _asks = runtime.play_into(&name, app.state_mut(), &catalog, now)?;
        }
        PendingKind::File(scenario) => {
            let state = app.state_mut();
            if scenario.name == "loadscreen" {
                state.apply_control_snapshot(&serde_json::json!({"enabled": true, "revision": 0}));
            }
            scenario.play_into(state, now);
        }
    }
    Ok(())
}

/// Milliseconds since the Unix epoch. The preview binary uses this when a
/// scenario has no recorded runtime wall time.
pub fn system_wall_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_millis() as f64)
}

#[cfg(test)]
mod route_contract {
    use super::*;

    use companion_core::overlay::jungle_route::Status;

    /// Keys `runtime-contract.spec.js` requires on the active live payload.
    const LIVE_KEYS: [&str; 17] = [
        "inGame",
        "mode",
        "gameMode",
        "queueId",
        "mapId",
        "mapNumber",
        "mapTerrain",
        "gameId",
        "sessionKey",
        "gameTime",
        "players",
        "events",
        "observedAtUnixMs",
        "evidenceBinding",
        "hud",
        "abilities",
        "inventory",
    ];

    fn fixtures() -> FixturesDir {
        FixturesDir::new(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../companion-core/tests/fixtures/scenarios"),
        )
    }

    /// The production first round: one `play_into`, which is what the first
    /// frame calls. The requests are the ones that call collected and answered.
    fn first_round(runtime: &PreviewRuntime, name: &str) -> (OverlayState, Vec<RouteRequest>) {
        let catalog = runtime.catalog().expect("preview catalog");
        let wall_ms = runtime.wall_clock_ms();
        let mut state = OverlayState::new()
            .with_page_clock(PageClock::from_fn(|| 1.0))
            .with_wall_clock(WallClock::from_fn(move || wall_ms));
        let requests = runtime
            .play_into(name, &mut state, &catalog, Duration::from_millis(1_000))
            .expect("the first round plays");
        (state, requests)
    }

    #[test]
    fn one_route_preview_asks_once_for_the_local_player() {
        let runtime = PreviewRuntime::load(&fixtures()).expect("recorded runtime");
        for (name, side, camps) in [
            ("ingame-jungle-route", Side::Blue, [4_i32, 3, 13]),
            ("ingame-jungle-route-red", Side::Red, [10, 9, 14]),
        ] {
            let (state, requests) = first_round(&runtime, name);
            let event = runtime
                .scenario(name)
                .expect("recorded scenario")
                .events()
                .iter()
                .find(|event| event.name == EventName::Live)
                .expect("recorded live event");
            let live: Value =
                serde_json::from_str(event.payload.get()).expect("recorded live payload");
            assert_eq!(
                requests.len(),
                1,
                "{name} asked more than once: {requests:?}"
            );
            let request = &requests[0];
            assert_eq!(request.champion_key, "LeeSin", "{name}");
            assert_eq!(request.side, side, "{name}");

            let snapshot = state.jungle_route(Duration::from_millis(1_000));
            assert_eq!(snapshot.status, Status::Ready, "{name}");
            assert_eq!(
                snapshot
                    .steps
                    .iter()
                    .map(|step| step.camp_id)
                    .collect::<Vec<_>>(),
                camps,
                "{name}"
            );

            for key in LIVE_KEYS {
                assert!(live.get(key).is_some(), "{name} live missing {key}");
            }
            assert_eq!(live["mapNumber"], 11, "{name}");
            assert_eq!(live["mapId"], 11, "{name}");
            let local = live["players"]
                .as_array()
                .expect("players")
                .iter()
                .filter(|player| player["isMe"] == true)
                .collect::<Vec<_>>();
            assert_eq!(local.len(), 1, "{name}");
            assert_eq!(local[0]["championKey"], "LeeSin", "{name}");
            assert_eq!(
                local[0]["team"],
                if side == Side::Blue { "ORDER" } else { "CHAOS" }
            );
        }
    }
}
