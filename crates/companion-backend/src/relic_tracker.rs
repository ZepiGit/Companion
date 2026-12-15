//! Separate opt-in observer for visible Map 12 relics. It uses only the public
//! API and does not start itself.
use crate::augment_vision::Rect;
use crate::host::{Handle, RelicReset};
use crate::jungle_tracker::{read_value, ObserverSlot};
use crate::lock_ext::LockExt;
use crate::relic_vision::{self, finite, Observation, RelicGeometry, RELIC_IDS};
use crate::state::OverlayControl;
use companion_ipc::EventName;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const EVENT: EventName = EventName::RelicTimers;
const CONFIG_KEY: &str = companion_core::prefs::keys::RELIC_TRACKER_V1;
const CALIBRATION_KEY: &str = companion_core::prefs::keys::MINIMAP_CALIBRATION_V1;
const LIVE_TTL_MS: u64 = crate::live_client::TRACKER_LIVE_TTL.as_millis() as u64;
const FRAME_TTL_MS: u64 = 1200;
const CLOCK_TTL_MS: u64 = 15000;
const POLL_INTERVAL_MS: u64 = 200;
const CONFIRM_FRAMES: u8 = 3;
const MAX_SAFE_INTEGER: u64 = (1u64 << 53) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RelicState {
    Present,
    Absent,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RelicStatus {
    Off,
    Waiting,
    NeedsCalibration,
    Tracking,
    Unavailable,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelicTimer {
    pub id: &'static str,
    pub state: RelicState,
    pub pickup_game_time: Option<f64>,
    pub next_spawn_game_time: Option<f64>,
    pub assumption: Option<&'static str>,
}
impl RelicTimer {
    fn unknown(id: &'static str) -> Self {
        Self {
            id,
            state: RelicState::Unknown,
            pickup_game_time: None,
            next_spawn_game_time: None,
            assumption: None,
        }
    }
    fn clear_times(&mut self) {
        self.pickup_game_time = None;
        self.next_spawn_game_time = None;
        self.assumption = None;
    }
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelicTimersSnapshot {
    pub schema_version: u8,
    pub session_key: Option<String>,
    pub revision: u64,
    pub status: RelicStatus,
    pub reason: Option<String>,
    pub relics: [RelicTimer; 4],
    pub observed_at_unix_ms: Option<u64>,
}
impl Default for RelicTimersSnapshot {
    fn default() -> Self {
        Self {
            schema_version: 1,
            session_key: None,
            revision: 0,
            status: RelicStatus::Off,
            reason: None,
            relics: RELIC_IDS.map(RelicTimer::unknown),
            observed_at_unix_ms: None,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    pub(crate) enabled: bool,
}
#[derive(Clone, Copy, Debug, Default)]
struct Evidence {
    candidate: Option<Observation>,
    count: u8,
    first_game_time: Option<f64>,
}

fn apply_observation(
    timer: &mut RelicTimer,
    evidence: &mut Evidence,
    observation: Observation,
    time: f64,
) {
    // An unreadable frame says nothing about the relic. Mostly it is a champion
    // icon on the minimap, about as wide as the relic with its reference ring, so
    // whoever picks a relic up covers it at that moment. It breaks a run of
    // confirming frames, but the confirmed state and a running countdown stay:
    // clearing them would let every icon crossing the spot cancel a countdown,
    // and a pickup under the icon could never start one.
    if observation == Observation::Unknown {
        *evidence = Evidence::default();
        return;
    }
    if evidence.candidate != Some(observation) {
        *evidence = Evidence {
            candidate: Some(observation),
            count: 0,
            first_game_time: Some(time),
        };
    }
    evidence.count = evidence.count.saturating_add(1).min(CONFIRM_FRAMES);
    if evidence.count < CONFIRM_FRAMES {
        return;
    }
    match observation {
        Observation::Present => {
            timer.state = RelicState::Present;
            timer.clear_times();
        }
        Observation::Absent => {
            if timer.state == RelicState::Present {
                // Only the observed icon edge counts. The 2.5 s until the beam
                // comes from the LoL wiki and is not measured in the image. The
                // assumption stays visible in the snapshot.
                timer.pickup_game_time = evidence.first_game_time;
                timer.next_spawn_game_time =
                    evidence.first_game_time.map(|pickup| pickup + 2.5 + 90.0);
                timer.assumption = Some(companion_core::overlay::relics::ASSUMPTION);
            }
            timer.state = RelicState::Absent;
        }
        Observation::Unknown => {}
    }
}
fn expire_deadlines(snapshot: &mut RelicTimersSnapshot, game_time: f64) -> bool {
    let mut changed = false;
    for timer in &mut snapshot.relics {
        if timer
            .next_spawn_game_time
            .is_some_and(|deadline| deadline <= game_time)
        {
            timer.clear_times();
            changed = true;
        }
    }
    changed
}

#[derive(Clone, Debug)]
struct Clock {
    session: String,
    game_id: u64,
    game_time: f64,
    changed: Instant,
}
#[derive(Clone, Debug)]
struct Live {
    session: String,
    game_id: u64,
    game_time: f64,
    master_revision: u64,
    client: Rect,
    geometry: RelicGeometry,
    received: Instant,
    clock_changed: Instant,
}
struct Admission {
    session: String,
    game_id: u64,
    game_time: f64,
    master_revision: u64,
    client: Rect,
}
#[derive(Default)]
struct Inner {
    config: Config,
    initialized: bool,
    generation: u64,
    live: Option<Arc<Live>>,
    clock: Option<Clock>,
    evidence: [Evidence; 4],
    snapshot: RelicTimersSnapshot,
}
impl Inner {
    fn clear_observations(&mut self) {
        self.snapshot.relics = RELIC_IDS.map(RelicTimer::unknown);
        self.snapshot.observed_at_unix_ms = None;
        self.evidence = [Evidence::default(); 4];
    }
    fn reset_binding(&mut self, status: RelicStatus, reason: Option<&str>) {
        self.generation = self.generation.saturating_add(1);
        self.live = None;
        self.snapshot.session_key = None;
        self.snapshot.status = if self.config.enabled {
            status
        } else {
            RelicStatus::Off
        };
        self.snapshot.reason = if self.config.enabled {
            reason.map(str::to_owned)
        } else {
            None
        };
        self.clear_observations();
    }
    fn advance(&mut self) {
        if self.snapshot.revision >= MAX_SAFE_INTEGER - 1 {
            self.reset_binding(RelicStatus::Unavailable, Some("revision_exhausted"));
            self.snapshot.revision = MAX_SAFE_INTEGER;
        } else {
            self.snapshot.revision += 1;
        }
    }
    fn apply_config(&mut self, config: Config) -> RelicTimersSnapshot {
        self.initialized = true;
        if self.config != config {
            self.config = config;
            self.clear_clock_and_reset(RelicStatus::Waiting, None);
        }
        self.snapshot.clone()
    }
    fn clear_clock_and_reset(&mut self, status: RelicStatus, reason: Option<&str>) {
        self.clock = None;
        self.reset_binding(status, reason);
        self.advance();
    }
    fn accepts(&self, ticket: u64) -> bool {
        self.config.enabled
            && self.generation == ticket
            && self.snapshot.revision < MAX_SAFE_INTEGER
    }
    fn fail(
        &mut self,
        ticket: u64,
        status: RelicStatus,
        reason: &str,
    ) -> Option<RelicTimersSnapshot> {
        if !self.accepts(ticket) {
            return None;
        }
        // The same failure again with nothing bound would change only the
        // revision: every live poll of a game the tracker does not cover lands
        // here once per second. Like `relic_reset_settled`, publish the first
        // transition only. The judged failure still ends every ticket in
        // flight, as the published one does.
        if self.live.is_none()
            && self.snapshot.session_key.is_none()
            && self.snapshot.status == status
            && self.snapshot.reason.as_deref() == Some(reason)
        {
            self.generation = self.generation.saturating_add(1);
            return None;
        }
        self.reset_binding(status, Some(reason));
        self.advance();
        Some(self.snapshot.clone())
    }
    fn admit(
        &mut self,
        ticket: u64,
        admission: Admission,
        geometry: RelicGeometry,
        received: Instant,
        now: Instant,
    ) -> Option<RelicTimersSnapshot> {
        if !self.accepts(ticket) {
            return None;
        }
        // SQLite and lock wait time count toward the response age, not as a new clock sample.
        if now.saturating_duration_since(received) > Duration::from_millis(LIVE_TTL_MS) {
            return self.fail(ticket, RelicStatus::Unavailable, "stale_live");
        }
        let clock_reset = self.clock.as_ref().is_none_or(|clock| {
            clock.session != admission.session
                || clock.game_id != admission.game_id
                || admission.game_time < clock.game_time
        });
        let clock_changed = match &self.clock {
            Some(clock) if !clock_reset && clock.game_time == admission.game_time => clock.changed,
            _ => received,
        };
        self.clock = Some(Clock {
            session: admission.session.clone(),
            game_id: admission.game_id,
            game_time: admission.game_time,
            changed: clock_changed,
        });
        if now.saturating_duration_since(clock_changed) > Duration::from_millis(CLOCK_TTL_MS) {
            return self.fail(ticket, RelicStatus::Unavailable, "clock_stalled");
        }
        let changed = clock_reset
            || self.live.as_ref().is_none_or(|old| {
                old.session != admission.session
                    || old.game_id != admission.game_id
                    || old.master_revision != admission.master_revision
                    || old.client != admission.client
                    || old.geometry != geometry
            });
        let stale = self.live.as_ref().is_some_and(|old| {
            now.saturating_duration_since(old.received) > Duration::from_millis(LIVE_TTL_MS)
        });
        if changed || stale {
            self.reset_binding(RelicStatus::Waiting, None);
        }
        self.snapshot.session_key = Some(admission.session.clone());
        self.live = Some(Arc::new(Live {
            session: admission.session,
            game_id: admission.game_id,
            game_time: admission.game_time,
            master_revision: admission.master_revision,
            client: admission.client,
            geometry,
            received,
            clock_changed,
        }));
        let expired = expire_deadlines(&mut self.snapshot, admission.game_time);
        if changed || stale || expired {
            self.advance();
            Some(self.snapshot.clone())
        } else {
            None
        }
    }
    // Receive and commit times stay separate arguments on purpose, to keep the freshness contract.
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        ticket: u64,
        live: &Live,
        observations: [Observation; 4],
        received: Instant,
        now: Instant,
        observed_at: Option<u64>,
        master: OverlayControl,
    ) -> Option<RelicTimersSnapshot> {
        if !self.accepts(ticket) || !binding_owned(self, live, master) {
            return None;
        }
        // Check ownership first, so a late worker cannot delete a newer generation.
        // Then check both ages at commit time, before hysteresis and deadlines change state.
        let current = self.live.as_ref()?;
        if let Some(reason) = stale_reason(current, now) {
            return self.fail(ticket, RelicStatus::Unavailable, reason);
        }
        if frame_stale(received, now) {
            return self.fail(ticket, RelicStatus::Unavailable, "stale_frame");
        }
        // A live response renewed during analysis is authoritative. Never add
        // wall-clock time, and never report the older worker copy as the more precise clock.
        let game_time = current.game_time;
        for (index, observation) in observations.into_iter().enumerate() {
            apply_observation(
                &mut self.snapshot.relics[index],
                &mut self.evidence[index],
                observation,
                game_time,
            );
        }
        expire_deadlines(&mut self.snapshot, game_time);
        self.snapshot.status = RelicStatus::Tracking;
        self.snapshot.reason = None;
        self.snapshot.observed_at_unix_ms = observed_at;
        self.advance();
        Some(self.snapshot.clone())
    }
}

pub struct RelicTracker {
    inner: Mutex<Inner>,
    // Persist before updating the runtime. The tracker lock is not held across SQLite or the storage event.
    config_write: Mutex<()>,
    /// The capture worker exists only while a live binding needs it.
    observer: ObserverSlot,
}
impl Default for RelicTracker {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            config_write: Mutex::new(()),
            observer: ObserverSlot::default(),
        }
    }
}
fn parse_config(value: Option<Value>) -> Result<Config, String> {
    value
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| error.to_string())
        .map(Option::unwrap_or_default)
}
pub fn load_config(app: &Handle) -> Result<RelicTimersSnapshot, String> {
    let tracker = app.backend().relic_tracker;
    let _write = tracker.config_write.lock_recover();
    {
        let inner = tracker.inner.lock_recover();
        if inner.initialized {
            return Ok(inner.snapshot.clone());
        }
    }
    let config = parse_config(read_value(app.backend().storage, CONFIG_KEY)?)?;
    Ok(tracker.inner.lock_recover().apply_config(config))
}
pub fn get_snapshot(tracker: &RelicTracker) -> RelicTimersSnapshot {
    tracker.inner.lock_recover().snapshot.clone()
}
pub fn set_enabled(app: &Handle, enabled: bool) -> Result<RelicTimersSnapshot, String> {
    let tracker = app.backend().relic_tracker;
    let _write = tracker.config_write.lock_recover();
    let config = Config { enabled };
    let text = serde_json::to_string(&config).map_err(|error| error.to_string())?;
    // set_owned publishes `app-storage-changed` on the event bus; the
    // forwarder in main.rs mirrors it to the webviews.
    app.backend()
        .storage
        .set_owned(app.backend().events, CONFIG_KEY, &text)?;
    Ok(tracker.inner.lock_recover().apply_config(config))
}
pub fn generation(tracker: &RelicTracker) -> u64 {
    tracker.inner.lock_recover().generation
}
fn reset_tracker(
    tracker: &RelicTracker,
    status: RelicStatus,
    reason: Option<&str>,
) -> RelicTimersSnapshot {
    let mut inner = tracker.inner.lock_recover();
    inner.clear_clock_and_reset(status, reason);
    inner.snapshot.clone()
}
pub(crate) fn on_game_end(tracker: &RelicTracker) -> RelicTimersSnapshot {
    reset_tracker(tracker, RelicStatus::Waiting, None)
}
pub fn invalidate(tracker: &RelicTracker, reason: &str) -> RelicTimersSnapshot {
    reset_tracker(tracker, RelicStatus::Unavailable, Some(reason))
}
fn safe_integer(value: &Value) -> Option<u64> {
    finite(value)
        .filter(|value| *value >= 0.0 && value.fract() == 0.0 && *value <= MAX_SAFE_INTEGER as f64)
        .map(|value| value as u64)
}
fn client_rect(value: &Value) -> Option<Rect> {
    let x = finite(&value["x"])?;
    let y = finite(&value["y"])?;
    let width = finite(&value["width"])?;
    let height = finite(&value["height"])?;
    if [x, y, width, height]
        .iter()
        .any(|value| value.fract() != 0.0)
        || x < f64::from(i32::MIN)
        || x > f64::from(i32::MAX)
        || y < f64::from(i32::MIN)
        || y > f64::from(i32::MAX)
        || width < 640.0
        || height < 480.0
        || width > f64::from(u32::MAX)
        || height > f64::from(u32::MAX)
    {
        return None;
    }
    Some(Rect {
        x: x as i32,
        y: y as i32,
        width: width as u32,
        height: height as u32,
    })
}
fn admission(raw: &Value, context: &Value, master: OverlayControl) -> Option<Admission> {
    // mapNumber must stay real numeric raw evidence. Neither null, a string, nor
    // a resolved 11/12 mismatch may admit a capture or release a timer.
    let map_number = finite(&context["mapNumber"])?;
    if !master.enabled
        || map_number != 12.0
        || finite(&context["mapId"])? != map_number
        || finite(&raw["gameData"]["mapNumber"])? != map_number
        || !matches!(raw["gameData"]["gameMode"].as_str(), Some("ARAM" | "KIWI"))
        || !matches!(
            safe_integer(&context["queueId"]),
            Some(450 | 720 | 2400 | 3270)
        )
        || context["mapTerrain"].as_str() != Some("Default")
        || raw["gameData"]["mapTerrain"].as_str() != Some("Default")
        || safe_integer(&context["overlayRevision"])? != master.revision
    {
        return None;
    }
    let game_id = safe_integer(&context["gameId"]).filter(|id| *id > 0)?;
    let session = context["sessionKey"]
        .as_str()
        .filter(|session| !session.trim().is_empty())?;
    let game_time = finite(&raw["gameData"]["gameTime"])
        .filter(|time| *time > 0.0 && (*time + 92.5).is_finite())?;
    Some(Admission {
        session: session.to_string(),
        game_id,
        game_time,
        master_revision: master.revision,
        client: client_rect(&context["hud"]["gameClientRectPx"])?,
    })
}
pub(crate) fn on_live(
    app: &Handle,
    raw: &Arc<Value>,
    context: &Value,
    request_generation: u64,
) -> Option<RelicTimersSnapshot> {
    let received = Instant::now();
    let tracker = app.backend().relic_tracker;
    if !tracker.inner.lock_recover().accepts(request_generation) {
        return None;
    }
    let master = app.backend().state.overlay_snapshot();
    let prepared = admission(raw, context, master);
    // Do not prepare geometry or capture even when the evidence is invalid.
    let result = match prepared {
        None => Err((RelicStatus::Unavailable, "unsupported_context")),
        Some(prepared) => match read_value(app.backend().storage, CALIBRATION_KEY) {
            Err(_) => Err((RelicStatus::Unavailable, "calibration_read_failed")),
            Ok(calibrations) => relic_vision::resolve_geometry(context, calibrations.as_ref())
                .filter(|geometry| geometry.anchors.iter().any(Option::is_some))
                .filter(|geometry| relic_vision::capture_bounds(geometry).is_some())
                .map(|geometry| (prepared, geometry))
                .ok_or((RelicStatus::NeedsCalibration, "missing_geometry")),
        },
    };
    let current_master = app.backend().state.overlay_snapshot();
    let mut inner = tracker.inner.lock_recover();
    let now = Instant::now();
    if !inner.accepts(request_generation) {
        return None;
    }
    if current_master != master {
        return inner.fail(
            request_generation,
            RelicStatus::Unavailable,
            "unsupported_context",
        );
    }
    if now.saturating_duration_since(received) > Duration::from_millis(LIVE_TTL_MS) {
        return inner.fail(request_generation, RelicStatus::Unavailable, "stale_live");
    }
    match result {
        Ok((prepared, geometry)) => {
            inner.admit(request_generation, prepared, geometry, received, now)
        }
        Err((status, reason)) => inner.fail(request_generation, status, reason),
    }
}
fn stale_reason(live: &Live, now: Instant) -> Option<&'static str> {
    if now.saturating_duration_since(live.received) > Duration::from_millis(LIVE_TTL_MS) {
        Some("stale_live")
    } else if now.saturating_duration_since(live.clock_changed)
        > Duration::from_millis(CLOCK_TTL_MS)
    {
        Some("clock_stalled")
    } else {
        None
    }
}
fn binding_owned(inner: &Inner, live: &Live, master: OverlayControl) -> bool {
    master.enabled
        && master.revision == live.master_revision
        && inner.live.as_ref().is_some_and(|current| {
            current.session == live.session
                && current.game_id == live.game_id
                && current.master_revision == live.master_revision
                && current.client == live.client
                && current.geometry == live.geometry
        })
}
fn binding_matches(inner: &Inner, live: &Live, master: OverlayControl, now: Instant) -> bool {
    binding_owned(inner, live, master)
        && stale_reason(live, now).is_none()
        && inner
            .live
            .as_ref()
            .is_some_and(|current| stale_reason(current, now).is_none())
}
fn current(app: &Handle, ticket: u64, live: &Live) -> bool {
    let master = app.backend().state.overlay_snapshot();
    let tracker = app.backend().relic_tracker;
    let inner = tracker.inner.lock_recover();
    inner.accepts(ticket) && binding_matches(&inner, live, master, Instant::now())
}
fn publish_checked(app: &Handle, ticket: u64, snapshot: &RelicTimersSnapshot) {
    let tracker = app.backend().relic_tracker;
    // Only a short read lock. The sink and any AppStorage work run afterwards.
    let valid = {
        let inner = tracker.inner.lock_recover();
        inner.generation == ticket && inner.snapshot.revision == snapshot.revision
    };
    if valid {
        publish_relic_snapshot(app, snapshot);
    }
}
fn fail_worker(app: &Handle, ticket: u64, reason: &str) {
    let update = {
        let tracker = app.backend().relic_tracker;
        let mut inner = tracker.inner.lock_recover();
        inner
            .fail(ticket, RelicStatus::Unavailable, reason)
            .map(|snapshot| (inner.generation, snapshot))
    };
    if let Some((generation, snapshot)) = update {
        publish_checked(app, generation, &snapshot);
    }
}
fn unix_ms() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .filter(|millis| *millis <= MAX_SAFE_INTEGER)
}
fn frame_stale(last: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last) > Duration::from_millis(FRAME_TTL_MS)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CaptureBinding {
    hwnd: usize,
    pid: u32,
    frame: Rect,
    client: Rect,
    dpi: u32,
}
fn capture_compatible(
    client: Rect,
    previous: Option<CaptureBinding>,
    actual: CaptureBinding,
) -> bool {
    actual.client == client && previous.is_none_or(|previous| previous == actual)
}
#[cfg(windows)]
fn capture_binding(
    window: crate::augment_capture::GameWindow,
    geometry: crate::augment_capture::WindowGeometry,
) -> CaptureBinding {
    CaptureBinding {
        hwnd: window.hwnd.0 as usize,
        pid: window.pid,
        frame: geometry.frame,
        client: geometry.client,
        dpi: geometry.dpi,
    }
}

#[cfg(windows)]
struct View {
    window: crate::augment_capture::GameWindow,
    geometry: crate::augment_capture::WindowGeometry,
    roi: Rect,
    capture: crate::augment_capture::Capture,
    detector: relic_vision::Detector,
    pixels: Vec<u8>,
    last_frame: Instant,
    // Field order matters: the capture is dropped before RoUninitialize runs.
    _winrt: crate::augment_capture::WinRt,
}
#[cfg(windows)]
impl View {
    fn start(
        window: crate::augment_capture::GameWindow,
        geometry: crate::augment_capture::WindowGeometry,
        live: &Live,
    ) -> Result<Self, &'static str> {
        let minimap = relic_vision::capture_bounds(&live.geometry).ok_or("capture_error")?;
        let roi = crate::jungle_capture::capture_roi(geometry.frame, geometry.client, minimap)
            .ok_or("capture_error")?;
        let detector = relic_vision::Detector::new(&live.geometry).ok_or("capture_error")?;
        let winrt = crate::augment_capture::WinRt::init().map_err(|_| "capture_error")?;
        let capture = crate::augment_capture::Capture::start_with(
            &mut crate::augment_capture::CaptureDevice::default(),
            window,
            geometry,
        )
        .map_err(|_| "capture_error")?;
        Ok(Self {
            window,
            geometry,
            roi,
            capture,
            detector,
            pixels: Vec::new(),
            last_frame: Instant::now(),
            _winrt: winrt,
        })
    }
}
#[cfg(windows)]
fn capture_still_valid(
    window: crate::augment_capture::GameWindow,
    geometry: crate::augment_capture::WindowGeometry,
) -> Result<(), &'static str> {
    use crate::augment_capture as capture;
    if !capture::is_foreground(window) {
        return Err("not_foreground");
    }
    if capture::find_game().map_err(|_| "capture_error")? != window
        || capture::geometry(window).map_err(|_| "capture_error")? != geometry
    {
        return Err("capture_error");
    }
    Ok(())
}
#[cfg(windows)]
fn observe_loop(app: Handle) {
    use crate::augment_capture as capture;
    let tracker_slot = &app.backend().relic_tracker.observer;
    let mut slot_guard = tracker_slot.guard();
    capture::per_monitor_dpi_thread();
    let mut view: Option<View> = None;
    let mut view_generation = None;
    loop {
        let started = Instant::now();
        let active = {
            let tracker = app.backend().relic_tracker;
            let inner = tracker.inner.lock_recover();
            if inner.config.enabled {
                inner.live.clone().map(|live| (inner.generation, live))
            } else {
                None
            }
        };
        if let Some((ticket, live)) = active {
            if view_generation != Some(ticket) {
                view = None;
                view_generation = Some(ticket);
            }
            let mut expired = None;
            let result = (|| -> Result<(), &'static str> {
                if let Some(reason) = stale_reason(&live, Instant::now()) {
                    return Err(reason);
                }
                if !current(&app, ticket, &live) {
                    return Err("unsupported_context");
                }
                let (window, geometry) = capture::locate().map_err(|_| "capture_error")?;
                if !capture::is_foreground(window) {
                    return Err("not_foreground");
                }
                let previous = view
                    .as_ref()
                    .map(|view| capture_binding(view.window, view.geometry));
                if !capture_compatible(live.client, previous, capture_binding(window, geometry)) {
                    return Err("capture_error");
                }
                if !current(&app, ticket, &live) {
                    return Err("unsupported_context");
                }
                if view.is_none() {
                    view = Some(View::start(window, geometry, &live)?);
                }
                let view = view.as_mut().ok_or("capture_error")?;
                if frame_stale(view.last_frame, Instant::now()) {
                    return Err("stale_frame");
                }
                if !current(&app, ticket, &live) || !capture::is_foreground(window) {
                    return Err("not_foreground");
                }
                // latest(true) only receives a new frame locally. The primitive
                // provides no hardware timestamp and guarantees no sensor time.
                if !view
                    .capture
                    .latest(view.roi, &mut view.pixels)
                    .map_err(|_| "capture_error")?
                {
                    return Ok(());
                }
                let received = Instant::now();
                let width = usize::try_from(view.roi.width).map_err(|_| "capture_error")?;
                let height = usize::try_from(view.roi.height).map_err(|_| "capture_error")?;
                if width
                    .checked_mul(height)
                    .and_then(|pixels| pixels.checked_mul(4))
                    != Some(view.pixels.len())
                {
                    return Err("capture_error");
                }
                view.last_frame = received;
                let observations = view.detector.observe(&view.pixels, width, height);
                capture_still_valid(window, geometry)?;
                let master = app.backend().state.overlay_snapshot();
                let observed_at = unix_ms();
                let snapshot = {
                    let tracker = app.backend().relic_tracker;
                    let mut inner = tracker.inner.lock_recover();
                    inner
                        .frame(
                            ticket,
                            &live,
                            observations,
                            received,
                            Instant::now(),
                            observed_at,
                            master,
                        )
                        .map(|snapshot| (inner.generation, snapshot))
                };
                if let Some((committed_generation, snapshot)) = snapshot {
                    if snapshot.status == RelicStatus::Unavailable {
                        expired = Some((committed_generation, snapshot));
                        return Ok(());
                    }
                    capture_still_valid(window, geometry)?;
                    let control = app.backend().state.overlay_snapshot();
                    if control == master && current(&app, ticket, &live) {
                        publish_checked(&app, committed_generation, &snapshot);
                    }
                }
                Ok(())
            })();
            if let Some((generation, snapshot)) = expired {
                view = None;
                view_generation = None;
                publish_checked(&app, generation, &snapshot);
            }
            // A concurrent disable or session change must release the capture, even when
            // latest just returned false.
            if !current(&app, ticket, &live) {
                let last_frame = view.as_ref().map(|view| view.last_frame);
                view = None;
                view_generation = None;
                // Stale data found after the commit and publish check also clears the state.
                // The old worker copy alone must not delete a renewed binding.
                let control = app.backend().state.overlay_snapshot();
                let update = {
                    let tracker = app.backend().relic_tracker;
                    let mut inner = tracker.inner.lock_recover();
                    if inner.accepts(ticket) && binding_owned(&inner, &live, control) {
                        let now = Instant::now();
                        let reason = inner
                            .live
                            .as_ref()
                            .and_then(|live| stale_reason(live, now))
                            .or_else(|| {
                                last_frame
                                    .filter(|last| frame_stale(*last, now))
                                    .map(|_| "stale_frame")
                            });
                        reason
                            .and_then(|reason| inner.fail(ticket, RelicStatus::Unavailable, reason))
                            .map(|snapshot| (inner.generation, snapshot))
                    } else {
                        None
                    }
                };
                if let Some((generation, snapshot)) = update {
                    publish_checked(&app, generation, &snapshot);
                }
            }
            if let Err(reason) = result {
                // Release the capture, detector and WinRT first, then publish the state.
                view = None;
                view_generation = None;
                fail_worker(&app, ticket, reason);
            }
        } else {
            view = None;
            view_generation = None;
            // Opt-in off, master off or the binding gone: the thread ends
            // instead of idling. The slot lock orders this check against the
            // wake of `observe_relics`, so a binding admitted meanwhile keeps
            // this worker or starts a new one.
            if tracker_slot.release_unless(|| observer_wanted(&app)) {
                slot_guard.disarm();
                return;
            }
        }
        std::thread::sleep(
            Duration::from_millis(POLL_INTERVAL_MS).saturating_sub(started.elapsed()),
        );
    }
}
#[cfg(not(windows))]
fn observe_loop(app: Handle) {
    let tracker_slot = &app.backend().relic_tracker.observer;
    let mut slot_guard = tracker_slot.guard();
    loop {
        let active = {
            let tracker = app.backend().relic_tracker;
            let inner = tracker.inner.lock_recover();
            (inner.config.enabled && inner.live.is_some()).then_some(inner.generation)
        };
        if let Some(ticket) = active {
            fail_worker(&app, ticket, "unsupported_platform");
        } else if tracker_slot.release_unless(|| observer_wanted(&app)) {
            slot_guard.disarm();
            return;
        }
        std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
    }
}

/// Whether capture has any work: opt-in on and a live binding admitted.
fn observer_wanted(app: &Handle) -> bool {
    let tracker = app.backend().relic_tracker;
    let inner = tracker.inner.lock_recover();
    inner.config.enabled && inner.live.is_some()
}

/// Starts the capture worker for an admitted binding, unless one runs.
fn wake_observer(app: &Handle) {
    let tracker = app.backend().relic_tracker;
    if !tracker.observer.claim() {
        return;
    }
    let worker_app = app.clone();
    if std::thread::Builder::new()
        .name("relic-observer".into())
        .spawn(move || observe_loop(worker_app))
        .is_err()
    {
        tracker.observer.release();
        let ticket = generation(tracker);
        fail_worker(app, ticket, "capture_error");
    }
}

/// Single sink for relic snapshots (commands, live hook, worker). Callers pass a
/// cloned snapshot. No lock is held here.
pub fn publish_relic_snapshot(app: &Handle, snapshot: &RelicTimersSnapshot) {
    let _ = app.backend().events.publish_sync(EVENT, snapshot);
}

/// A reset with no bound session has nothing to clear, so it is skipped. Idle
/// polls (no game, clock at 0 on the loading screen) return the same invalid
/// evidence every second. Without this check, each poll would bump the revision
/// and generation and emit an identical `relic-timers` event. A tracker already at
/// `waiting|off` without a session (for example after a confirmed game end) must
/// not be turned into `unavailable` by later transport errors.
fn relic_reset_settled(snapshot: &RelicTimersSnapshot, reset: RelicReset) -> bool {
    snapshot.session_key.is_none()
        && (matches!(snapshot.status, RelicStatus::Off | RelicStatus::Waiting)
            || matches!(reset, RelicReset::Invalidate(reason)
                if snapshot.status == RelicStatus::Unavailable
                    && snapshot.reason.as_deref() == Some(reason)))
}

/// Runs a lifecycle reset. The snapshot is published only after the tracker lock
/// is released (`on_game_end` and `invalidate` return a clone).
pub fn reset_relic_tracker(app: &Handle, reset: RelicReset) {
    let tracker = app.backend().relic_tracker;
    if relic_reset_settled(&get_snapshot(tracker), reset) {
        return;
    }
    let snapshot = match reset {
        RelicReset::GameEnd => on_game_end(tracker),
        RelicReset::Invalidate(reason) => invalidate(tracker, reason),
    };
    publish_relic_snapshot(app, &snapshot);
}

/// The worker starts only when relic_tracker has accepted this reply as a binding (master,
/// raw Map12 = mapId, ARAM or KIWI, queue, terrain, session, positive clock, geometry).
/// There is no second, different gate here.
fn relic_worker_bound(snapshot: &RelicTimersSnapshot, context: &Value) -> bool {
    snapshot.session_key.as_deref().is_some_and(|session| {
        !session.trim().is_empty() && context["sessionKey"].as_str() == Some(session)
    })
}

pub(crate) fn observe_relics(app: &Handle, raw: &Arc<Value>, context: &Value, ticket: u64) {
    if let Some(snapshot) = on_live(app, raw, context, ticket) {
        publish_relic_snapshot(app, &snapshot);
    }
    let tracker = app.backend().relic_tracker;
    if app.backend().state.overlay_snapshot().enabled
        && relic_worker_bound(&get_snapshot(tracker), context)
    {
        // The slot owns the singleton guard; the worker ends itself when the binding is gone.
        wake_observer(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Storage;
    use serde_json::json;

    fn master() -> OverlayControl {
        OverlayControl {
            enabled: true,
            revision: 7,
        }
    }
    fn context() -> Value {
        json!({"mapNumber":12,"mapId":12,"mapTerrain":"Default","queueId":450,
            "sessionKey":"A","gameId":123,"overlayRevision":7,"hud":{
            "gameClientRectPx":{"x":0,"y":0,"width":2560,"height":1440},
            "minimapScaleMilli":1470,"globalScaleMilli":550,"flipMinimap":false}})
    }
    fn raw(time: f64) -> Value {
        json!({"gameData":{"gameTime":time,"mapNumber":12,"gameMode":"ARAM","mapTerrain":"Default"}})
    }
    fn bound(now: Instant) -> Inner {
        let mut inner = Inner::default();
        inner.apply_config(Config { enabled: true });
        let c = context();
        let ticket = inner.generation;
        inner.admit(
            ticket,
            admission(&raw(100.0), &c, master()).unwrap(),
            relic_vision::resolve_geometry(&c, None).unwrap(),
            now,
            now,
        );
        inner
    }
    fn series(inner: &mut Inner, observation: Observation, times: &[f64]) {
        for time in times {
            apply_observation(
                &mut inner.snapshot.relics[0],
                &mut inner.evidence[0],
                observation,
                *time,
            );
        }
    }
    fn pickup(inner: &mut Inner) {
        series(inner, Observation::Present, &[100.0, 100.2, 100.4]);
        series(inner, Observation::Absent, &[110.0, 110.2, 110.4]);
    }
    fn assert_unknown(inner: &Inner) {
        assert!(inner
            .snapshot
            .relics
            .iter()
            .all(|timer| timer.state == RelicState::Unknown
                && timer.pickup_game_time.is_none()
                && timer.next_spawn_game_time.is_none()
                && timer.assumption.is_none()));
        assert!(inner.snapshot.observed_at_unix_ms.is_none());
        assert!(inner
            .evidence
            .iter()
            .all(|evidence| evidence.candidate.is_none()
                && evidence.count == 0
                && evidence.first_game_time.is_none()));
    }
    #[test]
    fn relic_hysteresis_pickup() {
        let mut i = bound(Instant::now());
        series(&mut i, Observation::Present, &[100.0, 100.2, 100.4]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Present);
        series(&mut i, Observation::Absent, &[110.0, 110.2]);
        assert!(i.snapshot.relics[0].next_spawn_game_time.is_none());
        series(&mut i, Observation::Absent, &[110.4]);
        assert_eq!(i.snapshot.relics[0].pickup_game_time, Some(110.0));
        assert_eq!(i.snapshot.relics[0].next_spawn_game_time, Some(202.5));
        assert_eq!(i.snapshot.relics[0].assumption, Some("wiki-beam-2.5s"));
        series(&mut i, Observation::Absent, &[111.0, 120.0, 190.0]);
        assert_eq!(i.snapshot.relics[0].next_spawn_game_time, Some(202.5));
    }
    /// The overlay re-validates every timer against its own spawn offset
    /// (`pickup + 92.5`) and id list and drops any row that differs. This pins
    /// the backend's producer to the core validator: a one-sided edit of the
    /// offset or of `RELIC_IDS` makes the heal timers vanish here.
    #[test]
    fn a_tracked_pickup_survives_the_core_relic_model() {
        use companion_core::overlay::relics::{model, HealLive, RelicSnapshot};
        let mut i = bound(Instant::now());
        for index in 0..RELIC_IDS.len() {
            for (observation, time) in [
                (Observation::Present, 100.0),
                (Observation::Present, 100.2),
                (Observation::Present, 100.4),
                (Observation::Absent, 110.0),
                (Observation::Absent, 110.2),
                (Observation::Absent, 110.4),
            ] {
                apply_observation(
                    &mut i.snapshot.relics[index],
                    &mut i.evidence[index],
                    observation,
                    time,
                );
            }
        }
        // `frame` sets this on every committed frame.
        i.snapshot.status = RelicStatus::Tracking;
        let wire = serde_json::to_value(&i.snapshot).unwrap();
        let snapshot: RelicSnapshot = serde_json::from_value(wire).unwrap();
        let live = HealLive {
            in_game: Some(true),
            map_number: Some(12.0),
            map_id: Some(12.0),
            session_key: i.snapshot.session_key.clone(),
            game_time: Some(150.0),
        };
        let timers = model(&snapshot, &live);
        let ids: Vec<&str> = timers.iter().map(|timer| timer.id.as_str()).collect();
        assert_eq!(ids, RELIC_IDS);
        assert!(timers
            .iter()
            .all(|timer| timer.next_spawn_game_time == 202.5 && timer.seconds == 53.0));
    }
    #[test]
    fn a_repeated_failure_with_nothing_bound_is_published_once() {
        let mut i = bound(Instant::now());
        let first = i
            .fail(
                i.generation,
                RelicStatus::Unavailable,
                "unsupported_context",
            )
            .unwrap();
        let generation = i.generation;
        assert!(i
            .fail(generation, RelicStatus::Unavailable, "unsupported_context")
            .is_none());
        assert_eq!(
            i.generation,
            generation + 1,
            "the repeat still ends the tickets in flight"
        );
        assert!(!i.accepts(generation));
        assert_eq!(i.snapshot.revision, first.revision);
        let generation = i.generation;
        let other = i
            .fail(
                generation,
                RelicStatus::NeedsCalibration,
                "missing_geometry",
            )
            .unwrap();
        assert!(other.revision > first.revision);
        assert_eq!(other.reason.as_deref(), Some("missing_geometry"));
    }
    #[test]
    fn relic_hysteresis_reappearance() {
        let mut i = bound(Instant::now());
        pickup(&mut i);
        series(&mut i, Observation::Present, &[150.0, 150.2]);
        assert_eq!(i.snapshot.relics[0].next_spawn_game_time, Some(202.5));
        series(&mut i, Observation::Present, &[150.4]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Present);
        assert!(i.snapshot.relics[0].assumption.is_none());
        series(&mut i, Observation::Absent, &[200.0, 200.2, 200.4]);
        assert_eq!(i.snapshot.relics[0].next_spawn_game_time, Some(292.5));
        let mut old = bound(Instant::now());
        pickup(&mut old);
        assert!(expire_deadlines(&mut old.snapshot, 202.5));
        assert_eq!(old.snapshot.relics[0].state, RelicState::Absent);
        series(&mut old, Observation::Absent, &[210.0, 220.0, 300.0]);
        assert!(old.snapshot.relics[0].next_spawn_game_time.is_none());
    }
    #[test]
    fn relic_unknown_no_initial_spawn() {
        let mut i = bound(Instant::now());
        series(&mut i, Observation::Unknown, &[101.0]);
        series(&mut i, Observation::Absent, &[105.0, 150.0, 500.0]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Absent);
        assert!(i.snapshot.relics[0].next_spawn_game_time.is_none());
        // An unreadable frame breaks a run: two readings, one Unknown and one
        // more reading confirm nothing; three in a row after it do.
        series(&mut i, Observation::Present, &[505.0, 505.2]);
        series(&mut i, Observation::Unknown, &[505.4]);
        series(&mut i, Observation::Present, &[505.6]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Absent);
        series(&mut i, Observation::Present, &[505.8, 506.0]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Present);
        series(&mut i, Observation::Absent, &[510.0, 510.2]);
        series(&mut i, Observation::Unknown, &[510.4]);
        series(&mut i, Observation::Absent, &[510.6]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Present);
        assert!(i.snapshot.relics[0].next_spawn_game_time.is_none());
    }
    #[test]
    fn relic_occlusion_keeps_confirmed_state_and_countdown() {
        let mut i = bound(Instant::now());
        series(&mut i, Observation::Present, &[100.0, 100.2, 100.4]);
        // A champion icon covers the relic, picks it up and moves on: the relic
        // stays present while covered, and the countdown starts with the first
        // readable frame without it.
        series(&mut i, Observation::Unknown, &[104.0, 104.2, 104.4, 104.6]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Present);
        assert!(i.snapshot.relics[0].pickup_game_time.is_none());
        series(&mut i, Observation::Absent, &[105.0, 105.2, 105.4]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Absent);
        assert_eq!(i.snapshot.relics[0].pickup_game_time, Some(105.0));
        assert_eq!(i.snapshot.relics[0].next_spawn_game_time, Some(197.5));
        assert_eq!(i.snapshot.relics[0].assumption, Some("wiki-beam-2.5s"));
        // Icons crossing the empty spot neither cancel nor restart the countdown.
        let running = i.snapshot.relics[0].clone();
        series(&mut i, Observation::Unknown, &[150.0]);
        assert_eq!(i.snapshot.relics[0], running);
        series(&mut i, Observation::Absent, &[151.0, 151.2, 151.4]);
        assert_eq!(i.snapshot.relics[0], running);
        // Only a confirmed reappearance ends it.
        series(&mut i, Observation::Unknown, &[190.0]);
        series(&mut i, Observation::Present, &[197.6, 197.8, 198.0]);
        assert_eq!(i.snapshot.relics[0].state, RelicState::Present);
        assert!(i.snapshot.relics[0].next_spawn_game_time.is_none());
    }
    #[test]
    fn relic_raw_map_admission() {
        let r = raw(100.0);
        let c = context();
        assert!(admission(&r, &c, master()).is_some());
        for (number, id) in [
            (Value::Null, json!(12)),
            (json!("12"), json!(12)),
            (json!(11), json!(12)),
            (json!(12), json!(11)),
        ] {
            let mut c = c.clone();
            c["mapNumber"] = number;
            c["mapId"] = id;
            assert!(admission(&r, &c, master()).is_none());
            assert!(relic_vision::resolve_geometry(&c, None).is_none());
            let mut i = bound(Instant::now());
            pickup(&mut i);
            let ticket = i.generation;
            assert!(i
                .fail(ticket, RelicStatus::Unavailable, "unsupported_context")
                .is_some());
            assert_unknown(&i);
            assert!(i.live.is_none());
            let received = Instant::now();
            assert!(i
                .admit(
                    ticket,
                    admission(&r, &context(), master()).unwrap(),
                    relic_vision::resolve_geometry(&context(), None).unwrap(),
                    received,
                    received
                )
                .is_none());
        }
        let mut missing = c.clone();
        missing.as_object_mut().unwrap().remove("mapNumber");
        assert!(admission(&r, &missing, master()).is_none());
        for number in [Value::Null, json!("12"), json!(11)] {
            let mut r = r.clone();
            r["gameData"]["mapNumber"] = number;
            assert!(admission(&r, &c, master()).is_none());
        }
        for (field, value) in [
            ("queueId", json!(420)),
            ("gameId", json!(0)),
            ("gameId", json!(9007199254740992u64)),
            ("sessionKey", json!("")),
            ("overlayRevision", json!(6)),
        ] {
            let mut c = c.clone();
            c[field] = value;
            assert!(admission(&r, &c, master()).is_none());
        }
        for mode in ["ARAM", "KIWI"] {
            for queue in [450, 720, 2400, 3270] {
                let mut r = r.clone();
                r["gameData"]["gameMode"] = json!(mode);
                let mut c = c.clone();
                c["queueId"] = json!(queue);
                assert!(admission(&r, &c, master()).is_some());
            }
        }
        assert!(admission(
            &r,
            &c,
            OverlayControl {
                enabled: false,
                revision: 7
            }
        )
        .is_none());
    }
    #[test]
    fn relic_binding_reset() {
        let now = Instant::now();
        for change in 0..7 {
            let mut i = bound(now);
            pickup(&mut i);
            let old_ticket = i.generation;
            let old_live = i.live.clone().unwrap();
            let mut c = context();
            let time = if change == 1 { 99.0 } else { 101.0 };
            match change {
                0 => c["sessionKey"] = json!("B"),
                2 => c["hud"]["gameClientRectPx"]["x"] = json!(-1920),
                3 => c["overlayRevision"] = json!(8),
                4 => c["gameId"] = json!(124),
                _ => {}
            }
            let mut control = master();
            if change == 3 {
                control.revision = 8;
            }
            let prepared = admission(&raw(time), &c, control).unwrap();
            let mut g = relic_vision::resolve_geometry(&c, None).unwrap();
            if change == 5 {
                g.anchors[0].as_mut().unwrap().x += 0.001;
            }
            if change == 6 {
                g.rect.width -= 0.5;
            }
            let received = now + Duration::from_millis(200);
            assert!(i
                .admit(old_ticket, prepared, g, received, received)
                .is_some());
            assert_unknown(&i);
            assert_ne!(i.generation, old_ticket);
            assert!(i
                .frame(
                    old_ticket,
                    &old_live,
                    [Observation::Absent; 4],
                    now,
                    now,
                    Some(3),
                    master()
                )
                .is_none());
        }
        for reason in [
            "capture_error",
            "not_foreground",
            "stale_frame",
            "stale_live",
        ] {
            let mut i = bound(now);
            pickup(&mut i);
            let ticket = i.generation;
            i.fail(ticket, RelicStatus::Unavailable, reason).unwrap();
            assert_unknown(&i);
            assert_eq!(i.snapshot.reason.as_deref(), Some(reason));
            let c = context();
            let token = i.generation;
            i.admit(
                token,
                admission(&raw(111.0), &c, master()).unwrap(),
                relic_vision::resolve_geometry(&c, None).unwrap(),
                now,
                now,
            );
            series(&mut i, Observation::Absent, &[112.0, 112.0, 112.0]);
            assert!(i.snapshot.relics[0].next_spawn_game_time.is_none());
        }
        let client = context()["hud"]["gameClientRectPx"].clone();
        let client = client_rect(&client).unwrap();
        let baseline = CaptureBinding {
            hwnd: 10,
            pid: 20,
            frame: Rect {
                x: -8,
                y: -8,
                width: 2576,
                height: 1456,
            },
            client,
            dpi: 96,
        };
        assert!(capture_compatible(client, Some(baseline), baseline));
        for changed in [
            CaptureBinding {
                hwnd: 11,
                ..baseline
            },
            CaptureBinding {
                pid: 21,
                ..baseline
            },
            CaptureBinding {
                frame: Rect {
                    x: -9,
                    ..baseline.frame
                },
                ..baseline
            },
            CaptureBinding {
                dpi: 144,
                ..baseline
            },
            CaptureBinding {
                client: Rect {
                    width: 1920,
                    ..client
                },
                ..baseline
            },
        ] {
            let mut i = bound(now);
            pickup(&mut i);
            let ticket = i.generation;
            assert!(!capture_compatible(client, Some(baseline), changed));
            i.fail(ticket, RelicStatus::Unavailable, "capture_error")
                .unwrap();
            assert_unknown(&i);
            assert_ne!(i.generation, ticket);
        }
        let tracker = RelicTracker::default();
        {
            let mut i = tracker.inner.lock_recover();
            *i = bound(now);
            pickup(&mut i);
        }
        assert_eq!(on_game_end(&tracker).status, RelicStatus::Waiting);
        assert_unknown(&tracker.inner.lock_recover());
        assert_eq!(
            invalidate(&tracker, "master_disabled").status,
            RelicStatus::Unavailable
        );
        tracker
            .inner
            .lock_recover()
            .apply_config(Config { enabled: false });
        assert_eq!(get_snapshot(&tracker).status, RelicStatus::Off);
        assert_eq!(on_game_end(&tracker).status, RelicStatus::Off);
        assert_unknown(&tracker.inner.lock_recover());
    }
    #[test]
    fn relic_freshness_boundaries() {
        let now = Instant::now();
        let mut i = bound(now);
        let live = i.live.clone().unwrap();
        assert_eq!(
            stale_reason(&live, now + Duration::from_millis(LIVE_TTL_MS)),
            None
        );
        assert_eq!(
            stale_reason(&live, now + Duration::from_millis(LIVE_TTL_MS + 1)),
            Some("stale_live")
        );
        assert!(!frame_stale(now, now + Duration::from_millis(1200)));
        assert!(frame_stale(now, now + Duration::from_millis(1201)));
        let mut clock = (*live).clone();
        clock.received = now + Duration::from_millis(15001);
        assert_eq!(
            stale_reason(&clock, now + Duration::from_millis(15000)),
            None
        );
        assert_eq!(
            stale_reason(&clock, now + Duration::from_millis(15001)),
            Some("clock_stalled")
        );
        pickup(&mut i);
        let ticket = i.generation;
        let c = context();
        let received = now + Duration::from_millis(15001);
        i.admit(
            ticket,
            admission(&raw(100.0), &c, master()).unwrap(),
            relic_vision::resolve_geometry(&c, None).unwrap(),
            received,
            received,
        );
        assert_eq!(i.snapshot.reason.as_deref(), Some("clock_stalled"));
        assert_unknown(&i);
    }
    #[test]
    fn relic_slow_live_reply_keeps_running_countdown() {
        let now = Instant::now();
        let mut i = bound(now);
        pickup(&mut i);
        let running = i.snapshot.relics.clone();
        let ticket = i.generation;
        let c = context();
        // The live poll counts its period from one request start to the next, so
        // a reply that takes a whole period longer than the one before lands two
        // seconds after it.
        let late = now + Duration::from_millis(2000);
        assert!(i
            .admit(
                ticket,
                admission(&raw(112.0), &c, master()).unwrap(),
                relic_vision::resolve_geometry(&c, None).unwrap(),
                late,
                late
            )
            .is_none());
        assert_eq!(i.generation, ticket);
        assert_eq!(i.snapshot.relics, running);
        assert_eq!(i.snapshot.relics[0].next_spawn_game_time, Some(202.5));
    }
    #[test]
    fn relic_frame_delayed_commit_accepts_ttl_boundary() {
        let received = Instant::now();
        let mut inner = bound(received);
        series(&mut inner, Observation::Present, &[100.0, 100.2]);
        let ticket = inner.generation;
        let worker = inner.live.clone().unwrap();
        let snapshot = inner
            .frame(
                ticket,
                &worker,
                [Observation::Present; 4],
                received,
                received + Duration::from_millis(FRAME_TTL_MS),
                Some(42),
                master(),
            )
            .unwrap();
        assert_eq!(snapshot.status, RelicStatus::Tracking);
        assert_eq!(snapshot.reason, None);
        assert_eq!(snapshot.relics[0].state, RelicState::Present);
        assert_eq!(snapshot.observed_at_unix_ms, Some(42));
        assert_eq!(inner.generation, ticket);
    }
    #[test]
    fn relic_frame_delayed_commit_resets_stale_live() {
        let received = Instant::now();
        let mut inner = bound(received);
        pickup(&mut inner);
        series(&mut inner, Observation::Present, &[120.0, 120.2]);
        let ticket = inner.generation;
        let worker = inner.live.clone().unwrap();
        let snapshot = inner
            .frame(
                ticket,
                &worker,
                [Observation::Present; 4],
                received,
                received + Duration::from_millis(LIVE_TTL_MS + 1),
                Some(42),
                master(),
            )
            .unwrap();
        assert_eq!(snapshot, inner.snapshot);
        assert_eq!(snapshot.status, RelicStatus::Unavailable);
        assert_eq!(snapshot.reason.as_deref(), Some("stale_live"));
        assert_ne!(inner.generation, ticket);
        assert!(inner.live.is_none());
        assert_unknown(&inner);
    }
    #[test]
    fn relic_frame_delayed_commit_resets_stale_frame() {
        let received = Instant::now();
        let mut inner = bound(received);
        pickup(&mut inner);
        series(&mut inner, Observation::Present, &[120.0, 120.2]);
        let ticket = inner.generation;
        let worker = inner.live.clone().unwrap();
        let context = context();
        let refreshed = received + Duration::from_millis(200);
        // A fresh live response for the same binding arrives during image analysis.
        assert!(inner
            .admit(
                ticket,
                admission(&raw(120.0), &context, master()).unwrap(),
                relic_vision::resolve_geometry(&context, None).unwrap(),
                refreshed,
                refreshed
            )
            .is_none());
        let committed = received + Duration::from_millis(FRAME_TTL_MS + 1);
        assert_eq!(stale_reason(inner.live.as_ref().unwrap(), committed), None);
        let snapshot = inner
            .frame(
                ticket,
                &worker,
                [Observation::Present; 4],
                received,
                committed,
                Some(42),
                master(),
            )
            .unwrap();
        assert_eq!(snapshot, inner.snapshot);
        assert_eq!(snapshot.status, RelicStatus::Unavailable);
        assert_eq!(snapshot.reason.as_deref(), Some("stale_frame"));
        assert_ne!(inner.generation, ticket);
        assert!(inner.live.is_none());
        assert_unknown(&inner);
    }
    #[test]
    fn relic_frame_delayed_commit_preserves_new_generation() {
        let received = Instant::now();
        let mut inner = bound(received);
        let ticket = inner.generation;
        let worker = inner.live.clone().unwrap();
        let mut context = context();
        context["sessionKey"] = json!("B");
        let refreshed = received + Duration::from_millis(200);
        inner
            .admit(
                ticket,
                admission(&raw(120.0), &context, master()).unwrap(),
                relic_vision::resolve_geometry(&context, None).unwrap(),
                refreshed,
                refreshed,
            )
            .unwrap();
        pickup(&mut inner);
        let before = inner.snapshot.clone();
        let generation = inner.generation;
        let count = inner.evidence[0].count;
        assert!(inner
            .frame(
                ticket,
                &worker,
                [Observation::Present; 4],
                received,
                received + Duration::from_millis(FRAME_TTL_MS + 1),
                Some(42),
                master()
            )
            .is_none());
        assert_eq!(inner.snapshot, before);
        assert_eq!(inner.generation, generation);
        assert_eq!(inner.evidence[0].count, count);
        assert_eq!(inner.live.as_ref().unwrap().session, "B");
    }
    #[test]
    fn relic_live_preparation_preserves_receipt_and_clock() {
        let received = Instant::now();
        let mut inner = Inner::default();
        inner.apply_config(Config { enabled: true });
        let context = context();
        let prepared = admission(&raw(100.0), &context, master()).unwrap();
        let geometry = relic_vision::resolve_geometry(&context, None).unwrap();
        let ticket = inner.generation;
        // Separate timestamps simulate SQLite and lock wait time without sleeping.
        inner
            .admit(
                ticket,
                prepared,
                geometry.clone(),
                received,
                received + Duration::from_millis(LIVE_TTL_MS),
            )
            .unwrap();
        let live = inner.live.as_ref().unwrap();
        assert_eq!(live.received, received);
        assert_eq!(live.clock_changed, received);
        assert_eq!(inner.clock.as_ref().unwrap().changed, received);
        assert_eq!(
            stale_reason(live, received + Duration::from_millis(LIVE_TTL_MS + 1)),
            Some("stale_live")
        );
        let ticket = inner.generation;
        inner
            .admit(
                ticket,
                admission(&raw(100.0), &context, master()).unwrap(),
                geometry,
                received + Duration::from_millis(CLOCK_TTL_MS - 100),
                received + Duration::from_millis(CLOCK_TTL_MS + 1),
            )
            .unwrap();
        assert_eq!(inner.snapshot.reason.as_deref(), Some("clock_stalled"));
        assert_unknown(&inner);
    }
    #[test]
    fn relic_live_delayed_preparation_resets_expired_request() {
        let received = Instant::now();
        for existing in [false, true] {
            let mut inner = if existing {
                bound(received)
            } else {
                Inner::default()
            };
            inner.apply_config(Config { enabled: true });
            if existing {
                pickup(&mut inner);
            }
            let context = context();
            let prepared = admission(&raw(120.0), &context, master()).unwrap();
            let geometry = relic_vision::resolve_geometry(&context, None).unwrap();
            let ticket = inner.generation;
            let snapshot = inner
                .admit(
                    ticket,
                    prepared,
                    geometry,
                    received,
                    received + Duration::from_millis(LIVE_TTL_MS + 1),
                )
                .unwrap();
            assert_eq!(snapshot, inner.snapshot);
            assert_eq!(snapshot.status, RelicStatus::Unavailable);
            assert_eq!(snapshot.reason.as_deref(), Some("stale_live"));
            assert_ne!(inner.generation, ticket);
            assert!(inner.live.is_none());
            assert_unknown(&inner);
        }
    }
    #[test]
    fn relic_live_delayed_preparation_preserves_new_generation() {
        let received = Instant::now();
        let mut inner = bound(received);
        let context = context();
        let prepared = admission(&raw(120.0), &context, master()).unwrap();
        let geometry = relic_vision::resolve_geometry(&context, None).unwrap();
        let ticket = inner.generation;
        let mut next = context.clone();
        next["sessionKey"] = json!("B");
        let refreshed = received + Duration::from_millis(200);
        inner
            .admit(
                ticket,
                admission(&raw(130.0), &next, master()).unwrap(),
                geometry.clone(),
                refreshed,
                refreshed,
            )
            .unwrap();
        pickup(&mut inner);
        let before = inner.snapshot.clone();
        let generation = inner.generation;
        let count = inner.evidence[0].count;
        assert!(inner
            .admit(
                ticket,
                prepared,
                geometry,
                received,
                received + Duration::from_millis(LIVE_TTL_MS + 1)
            )
            .is_none());
        assert_eq!(inner.snapshot, before);
        assert_eq!(inner.generation, generation);
        assert_eq!(inner.evidence[0].count, count);
        assert_eq!(inner.live.as_ref().unwrap().session, "B");
    }
    #[test]
    fn relic_snapshot_contract() {
        let expected = json!({"schemaVersion":1,"sessionKey":null,"revision":0,"status":"off","reason":null,
            "relics":RELIC_IDS.map(|id|json!({"id":id,"state":"unknown","pickupGameTime":null,"nextSpawnGameTime":null,"assumption":null})),"observedAtUnixMs":null});
        assert_eq!(
            serde_json::to_value(RelicTimersSnapshot::default()).unwrap(),
            expected
        );
        for (status, name) in [
            (RelicStatus::Waiting, "waiting"),
            (RelicStatus::NeedsCalibration, "needs_calibration"),
            (RelicStatus::Tracking, "tracking"),
            (RelicStatus::Unavailable, "unavailable"),
        ] {
            assert_eq!(serde_json::to_value(status).unwrap(), json!(name));
        }
        assert!(!parse_config(None).unwrap().enabled);
        for value in [
            Value::Null,
            json!({}),
            json!({"enabled":"true"}),
            json!({"enabled":true,"extra":0}),
        ] {
            assert!(parse_config(Some(value)).is_err());
        }
        assert_eq!(
            serde_json::to_string(&parse_config(Some(json!({"enabled":true}))).unwrap()).unwrap(),
            "{\"enabled\":true}"
        );
        let now = Instant::now();
        let mut i = bound(now);
        pickup(&mut i);
        let before = i.snapshot.clone();
        let ticket = i.generation;
        assert_eq!(i.snapshot, before);
        assert_eq!(i.generation, ticket);
        let live = i.live.clone().unwrap();
        let old_revision = i.snapshot.revision;
        i.frame(
            ticket,
            &live,
            [Observation::Unknown; 4],
            now,
            now,
            Some(42),
            master(),
        )
        .unwrap();
        assert!(i.snapshot.revision > old_revision);
        assert_eq!(i.snapshot.observed_at_unix_ms, Some(42));
        i.snapshot.revision = MAX_SAFE_INTEGER - 1;
        i.advance();
        assert_eq!(i.snapshot.revision, MAX_SAFE_INTEGER);
        assert_eq!(i.snapshot.reason.as_deref(), Some("revision_exhausted"));
        assert!(i.live.is_none());
        assert_unknown(&i);
        i.advance();
        assert_eq!(i.snapshot.revision, MAX_SAFE_INTEGER);
    }
    #[test]
    fn relic_capture_coordinates() {
        let frame = Rect {
            x: -1928,
            y: 92,
            width: 1936,
            height: 1120,
        };
        let client = Rect {
            x: -1920,
            y: 100,
            width: 1920,
            height: 1080,
        };
        let mut g = relic_vision::resolve_geometry(&context(), None).unwrap();
        g.rect = relic_vision::FloatRect {
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 200.0,
        };
        g.anchors = [
            Some(relic_vision::Point { x: 0.25, y: 0.75 }),
            None,
            None,
            None,
        ];
        let local = relic_vision::capture_bounds(&g).unwrap();
        assert_eq!(
            crate::jungle_capture::capture_roi(frame, client, local),
            Some(Rect {
                x: 108,
                y: 108,
                width: 200,
                height: 200
            })
        );
        let p = g.anchors[0].unwrap();
        assert_eq!(
            (
                g.rect.x + p.x * g.rect.width - f64::from(local.x),
                g.rect.y + p.y * g.rect.height - f64::from(local.y)
            ),
            (50.0, 150.0)
        );
        let bad = Rect {
            width: 250,
            ..client
        };
        assert!(crate::jungle_capture::capture_roi(frame, bad, local).is_none());
        let mut i = bound(Instant::now());
        let live = i.live.clone().unwrap();
        i.live = Some(Arc::new(Live {
            client: Rect {
                width: 1920,
                ..live.client
            },
            ..(*live).clone()
        }));
        assert!(!binding_matches(&i, &live, master(), Instant::now()));
    }
    #[test]
    fn relic_frame_latest_live_clock() {
        let now = Instant::now();
        let mut i = bound(now);
        let ticket = i.generation;
        let worker = i.live.clone().unwrap();
        for _ in 0..3 {
            i.frame(
                ticket,
                &worker,
                [Observation::Present; 4],
                now,
                now,
                Some(1),
                master(),
            )
            .unwrap();
        }
        let c = context();
        assert!(i
            .admit(
                ticket,
                admission(&raw(110.0), &c, master()).unwrap(),
                relic_vision::resolve_geometry(&c, None).unwrap(),
                now,
                now
            )
            .is_none());
        for _ in 0..3 {
            i.frame(
                ticket,
                &worker,
                [Observation::Absent; 4],
                now,
                now,
                Some(2),
                master(),
            )
            .unwrap();
        }
        assert!(i
            .snapshot
            .relics
            .iter()
            .all(|timer| timer.pickup_game_time == Some(110.0)
                && timer.next_spawn_game_time == Some(202.5)));
        let stale = i
            .frame(
                ticket,
                &worker,
                [Observation::Absent; 4],
                now,
                now + Duration::from_millis(LIVE_TTL_MS + 1),
                Some(3),
                master(),
            )
            .unwrap();
        assert_eq!(stale.reason.as_deref(), Some("stale_live"));
        assert_unknown(&i);
        assert!(i
            .frame(
                ticket,
                &worker,
                [Observation::Absent; 4],
                now,
                now,
                Some(3),
                OverlayControl {
                    enabled: false,
                    revision: 8
                }
            )
            .is_none());
    }
    #[test]
    fn relic_invalid_image_never_pickup() {
        let now = Instant::now();
        let mut i = bound(now);
        let mut g = relic_vision::resolve_geometry(&context(), None).unwrap();
        g.rect = relic_vision::FloatRect {
            x: 0.0,
            y: 0.0,
            width: 280.0,
            height: 280.0,
        };
        g.anchors = [
            Some(relic_vision::Point { x: 0.5, y: 0.5 }),
            None,
            None,
            None,
        ];
        let mut frame = vec![0u8; 280 * 280 * 4];
        for y in 0..280 {
            for x in 0..280 {
                let color = if (x + y) % 2 == 0 {
                    [40, 55, 50, 255]
                } else {
                    [65, 70, 68, 255]
                };
                frame[(y * 280 + x) * 4..(y * 280 + x + 1) * 4].copy_from_slice(&color);
            }
        }
        let empty = frame.clone();
        for y in 139..142 {
            for x in 139..142 {
                frame[(y * 280 + x) * 4..(y * 280 + x + 1) * 4]
                    .copy_from_slice(&[40, 180, 70, 255]);
            }
        }
        for invalid in [vec![0u8; frame.len()], vec![255u8; frame.len()], {
            let mut changed = empty.clone();
            for pixel in changed.as_chunks_mut::<4>().0 {
                for channel in &mut pixel[..3] {
                    *channel += 13;
                }
            }
            changed
        }] {
            let mut d = relic_vision::Detector::new(&g).unwrap();
            for _ in 0..3 {
                let observation = d.observe(&frame, 280, 280)[0];
                assert_eq!(observation, Observation::Present);
                series(&mut i, observation, &[100.0]);
            }
            let observation = d.observe(&invalid, 280, 280)[0];
            assert_eq!(observation, Observation::Unknown);
            series(&mut i, observation, &[110.0]);
            // The unreadable frame is no pickup: the relic stays confirmed.
            assert_eq!(i.snapshot.relics[0].state, RelicState::Present);
            assert!(i.snapshot.relics[0].pickup_game_time.is_none());
            for _ in 0..3 {
                let observation = d.observe(&empty, 280, 280)[0];
                assert_eq!(observation, Observation::Absent);
                series(&mut i, observation, &[111.0]);
            }
            // The countdown starts at the first readable frame without the relic.
            assert_eq!(i.snapshot.relics[0].pickup_game_time, Some(111.0));
            assert_eq!(i.snapshot.relics[0].next_spawn_game_time, Some(203.5));
        }
    }
    #[test]
    fn relic_storage_decode_contract() {
        let storage = Storage::default();
        storage.initialize_in_memory().unwrap();
        assert_eq!(read_value(&storage, CALIBRATION_KEY).unwrap(), None);
        storage
            .with_connection(|connection| {
                connection
                    .execute(
                        "INSERT INTO app_state (key,value) VALUES (?1,?2)",
                        [CONFIG_KEY, "{\"enabled\":true}"],
                    )
                    .map_err(|error| error.to_string())?;
                Ok(())
            })
            .unwrap();
        assert!(
            parse_config(read_value(&storage, CONFIG_KEY).unwrap())
                .unwrap()
                .enabled
        );
        storage
            .with_connection(|connection| {
                connection
                    .execute(
                        "UPDATE app_state SET value = ?1 WHERE key = ?2",
                        ["broken", CONFIG_KEY],
                    )
                    .map_err(|error| error.to_string())?;
                Ok(())
            })
            .unwrap();
        assert!(read_value(&storage, CONFIG_KEY).is_err());
    }

    #[tokio::test]
    async fn the_relic_worker_runs_only_for_an_enabled_binding_and_wakes_again() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let tracker = app.backend().relic_tracker;
        assert!(!observer_wanted(&app), "fresh tracker: off and unbound");
        *tracker.inner.lock_recover() = bound(Instant::now());
        assert!(observer_wanted(&app), "positive control: enabled and bound");
        // A bound tracker with the opt-in off wants nothing.
        tracker.inner.lock_recover().config.enabled = false;
        assert!(!observer_wanted(&app));
        tracker.inner.lock_recover().config.enabled = true;
        // Wake: a worker starts; once the binding is gone it leaves by itself.
        wake_observer(&app);
        assert_eq!(tracker.observer.claims(), 1);
        tracker.inner.lock_recover().config.enabled = false;
        tracker.observer.wait_idle();
        // Fast re-activation starts a new worker.
        *tracker.inner.lock_recover() = bound(Instant::now());
        wake_observer(&app);
        assert_eq!(tracker.observer.claims(), 2, "woken again");
        tracker.inner.lock_recover().config.enabled = false;
        tracker.observer.wait_idle();
    }

    #[tokio::test]
    async fn an_unbound_or_off_reply_never_starts_a_relic_worker() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let tracker = app.backend().relic_tracker;
        let raw = Arc::new(raw(100.0));
        let context = context();
        // Master and opt-in off: the reply binds nothing, no thread.
        observe_relics(&app, &raw, &context, generation(tracker));
        assert_eq!(tracker.observer.claims(), 0, "opt-in and master off");
        // Opt-in on, master off: still nothing.
        app.backend().state.set_overlay_control(false);
        tracker
            .inner
            .lock_recover()
            .apply_config(Config { enabled: true });
        observe_relics(&app, &raw, &context, generation(tracker));
        assert_eq!(tracker.observer.claims(), 0, "master off");
        // A reply of another map is rejected even with both switches on.
        let master = app.backend().state.set_overlay_control(true);
        let mut live = context.clone();
        live["overlayRevision"] = json!(master.revision);
        let mut other_map = live.clone();
        other_map["mapNumber"] = json!(11);
        observe_relics(&app, &raw, &other_map, generation(tracker));
        assert_eq!(tracker.observer.claims(), 0, "wrong map binds nothing");
        // Positive control: the same reply with the right map binds and wakes
        // exactly one worker, which leaves once the opt-in is switched off.
        app.backend().storage.initialize_in_memory().unwrap();
        observe_relics(&app, &raw, &live, generation(tracker));
        assert_eq!(
            tracker.observer.claims(),
            1,
            "admitted binding wakes the worker"
        );
        tracker
            .inner
            .lock_recover()
            .apply_config(Config { enabled: false });
        tracker.observer.wait_idle();
    }

    #[test]
    fn relic_worker_requires_tracker_binding_of_this_session() {
        let mut snapshot = RelicTimersSnapshot::default();
        let context = json!({"sessionKey":"live:3"});
        assert!(!relic_worker_bound(&snapshot, &context));
        snapshot.session_key = Some("live:2".into());
        assert!(!relic_worker_bound(&snapshot, &context));
        snapshot.session_key = Some("live:3".into());
        assert!(relic_worker_bound(&snapshot, &context));
        assert!(!relic_worker_bound(&snapshot, &json!({"sessionKey":null})));
        snapshot.session_key = Some(" ".into());
        assert!(!relic_worker_bound(&snapshot, &json!({"sessionKey":" "})));
    }

    #[test]
    fn relic_reset_classification_skips_only_settled_states() {
        let mut snapshot = RelicTimersSnapshot::default();
        // Default off: neither a game end nor an invalidation changes anything.
        assert!(relic_reset_settled(&snapshot, RelicReset::GameEnd));
        assert!(relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("live_unavailable")
        ));
        snapshot.status = RelicStatus::Waiting;
        assert!(relic_reset_settled(&snapshot, RelicReset::GameEnd));
        assert!(relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("live_unavailable")
        ));
        snapshot.status = RelicStatus::NeedsCalibration;
        snapshot.reason = Some("missing_geometry".into());
        assert!(!relic_reset_settled(&snapshot, RelicReset::GameEnd));
        assert!(!relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("live_unavailable")
        ));
        snapshot.status = RelicStatus::Unavailable;
        snapshot.reason = Some("live_unavailable".into());
        assert!(relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("live_unavailable")
        ));
        assert!(!relic_reset_settled(
            &snapshot,
            RelicReset::Invalidate("invalid_live_clock")
        ));
        assert!(!relic_reset_settled(&snapshot, RelicReset::GameEnd));
        // A bound session is always reset.
        for status in [
            RelicStatus::Tracking,
            RelicStatus::Waiting,
            RelicStatus::Off,
        ] {
            snapshot.status = status;
            snapshot.session_key = Some("live:1".into());
            assert!(!relic_reset_settled(&snapshot, RelicReset::GameEnd));
            assert!(!relic_reset_settled(
                &snapshot,
                RelicReset::Invalidate("live_unavailable")
            ));
        }
        // The real reset paths produce exactly the states classified as settled.
        let tracker = RelicTracker::default();
        assert!(relic_reset_settled(
            &on_game_end(&tracker),
            RelicReset::GameEnd
        ));
        assert!(relic_reset_settled(
            &invalidate(&tracker, "invalid_live_clock"),
            RelicReset::Invalidate("invalid_live_clock")
        ));
    }
}

#[cfg(test)]
mod setter_publishes {
    use super::*;

    /// The opt-in setter answers with exactly the snapshot it publishes. The
    /// preview contract reads the answer and the pushed `relic-timers` event
    /// as the same state, so a second, different snapshot on the bus must not
    /// exist. The default of a fresh tracker is off, and a rejected write
    /// publishes nothing.
    #[tokio::test]
    async fn the_enabled_setter_answers_with_the_snapshot_it_publishes() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        app.backend()
            .storage
            .initialize_in_memory()
            .expect("in-memory storage");
        let seen = crate::host::fake::wire_shell(&app);

        let before = get_snapshot(app.backend().relic_tracker);
        assert_eq!(before.status, RelicStatus::Off, "the default is off");
        assert_eq!(before.revision, 0, "nothing was published yet");

        let enabled = crate::shell_commands::set_relic_tracker_enabled(&app, true)
            .expect("enabling persists");
        assert_eq!(enabled.status, RelicStatus::Waiting);
        let disabled = crate::shell_commands::set_relic_tracker_enabled(&app, false)
            .expect("disabling persists");
        assert_eq!(disabled.status, RelicStatus::Off);

        crate::host::fake::settle().await;
        let published: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|delivery| delivery.name == EVENT)
            .map(|delivery| delivery.payload.clone())
            .collect();
        assert_eq!(
            published,
            vec![
                serde_json::to_string(&enabled).unwrap(),
                serde_json::to_string(&disabled).unwrap(),
            ],
            "each answer is the one published event, byte for byte, in call order"
        );
    }
}
