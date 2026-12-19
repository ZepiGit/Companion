//! Opt-in, read-only Jungle Tracker runtime. Frames stay in memory on the
//! dedicated observer thread; only public champion reference PNGs are cached.
use crate::augment_vision::Rect;
use crate::host::Handle;
use crate::jungle_estimator::{Estimator, Input, JunglerFacts, ProbabilityFrame, Sighting};
use crate::jungle_vision::{Detector, Template};
use crate::lock_ext::{LockExt, RwLockExt};
use crate::storage::Storage;
use companion_ipc::EventName;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const EVENT: EventName = EventName::JungleTracker;
const CONFIG_KEY: &str = companion_core::prefs::keys::JUNGLE_TRACKER_V1;
const LIVE_TTL: Duration = crate::live_client::TRACKER_LIVE_TTL;
const FRAME_TTL: Duration = Duration::from_millis(3500);
const CLOCK_TTL: Duration = Duration::from_secs(15);
const CV_TICK: Duration = Duration::from_nanos(166_666_667);
const MIN_CLIENT_WIDTH: u32 = 640;
const MIN_CLIENT_HEIGHT: u32 = 480;
const ITEM_CATALOG_MAX_BYTES: usize = 4_000_000;
const PNG_MAX_BYTES: usize = 2_000_000;
const HUD_LISTING_MAX_BYTES: usize = 1_000_000;
const VERSIONS_MAX_BYTES: usize = 1_000_000;
const ASSET_RETRY_DELAY: Duration = Duration::from_secs(15);
const REF_TOO_LARGE: &str = "Öffentliche Referenzdatei ist zu groß";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureOutcome {
    None,
    Frame,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureAction {
    Keep,
    Start,
    Drop,
    Idle,
}

#[derive(Default)]
struct CaptureLifecycle {
    active: bool,
    foreground_lost: Option<Instant>,
    frame_watchdog: Option<Instant>,
    retry_at: Option<Instant>,
    delay_seconds: u64,
}

impl CaptureLifecycle {
    fn step(
        &mut self,
        now: Instant,
        wanted: bool,
        foreground: bool,
        last: CaptureOutcome,
    ) -> CaptureAction {
        if !wanted {
            let active = self.active;
            *self = Self::default();
            return if active {
                CaptureAction::Drop
            } else {
                CaptureAction::Idle
            };
        }
        match last {
            CaptureOutcome::Failed => {
                self.active = false;
                self.foreground_lost = None;
                self.frame_watchdog = None;
                self.delay_seconds = if self.delay_seconds == 0 {
                    1
                } else {
                    (self.delay_seconds * 2).min(15)
                };
                self.retry_at = Some(now + Duration::from_secs(self.delay_seconds));
                return CaptureAction::Drop;
            }
            CaptureOutcome::Frame => {
                self.frame_watchdog = Some(now);
                self.delay_seconds = 0;
                self.retry_at = None;
            }
            CaptureOutcome::None => {}
        }
        if !foreground {
            self.frame_watchdog = None;
            let lost = *self.foreground_lost.get_or_insert(now);
            if self.active && now.saturating_duration_since(lost) >= Duration::from_secs(10) {
                self.active = false;
                return CaptureAction::Drop;
            }
            return if self.active {
                CaptureAction::Keep
            } else {
                CaptureAction::Idle
            };
        }
        self.foreground_lost = None;
        if self.active {
            self.frame_watchdog.get_or_insert(now);
            CaptureAction::Keep
        } else if self.retry_at.is_none_or(|retry| now >= retry) {
            self.active = true;
            self.frame_watchdog = Some(now);
            CaptureAction::Start
        } else {
            CaptureAction::Idle
        }
    }

    fn observe_frame(&mut self, now: Instant, fresh: bool) -> Result<bool, String> {
        if fresh {
            self.frame_watchdog = Some(now);
        } else if self
            .frame_watchdog
            .is_some_and(|last| now.saturating_duration_since(last) >= FRAME_TTL)
        {
            return Err("Aufnahme liefert seit 3,5 Sekunden kein frisches Bild".into());
        }
        Ok(fresh)
    }

    fn finish_tick(
        &mut self,
        now: Instant,
        result: Result<CaptureOutcome, String>,
    ) -> Result<(), String> {
        // A frame only resets the backoff after analysis and publication checks succeeded.
        match &result {
            Ok(CaptureOutcome::None) => {}
            Ok(outcome) => {
                self.step(now, true, true, *outcome);
            }
            Err(_) => {
                self.step(now, true, true, CaptureOutcome::Failed);
            }
        }
        result.map(|_| ())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub enabled: bool,
    pub heatmap_enabled: bool,
    pub callouts_enabled: bool,
    pub lost_after_seconds: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_until_minute: Option<u16>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            heatmap_enabled: true,
            callouts_enabled: true,
            lost_after_seconds: 15,
            active_until_minute: None,
        }
    }
}
impl Config {
    fn validate(&self) -> Result<(), String> {
        if !companion_core::overlay::jungler::LOST_AFTER_RANGE.contains(&self.lost_after_seconds) {
            return Err("lostAfterSeconds muss zwischen 10 und 300 liegen".into());
        }
        if self.active_until_minute.is_some_and(|minute| {
            !companion_core::overlay::jungler::ACTIVE_UNTIL_RANGE.contains(&minute)
        }) {
            return Err("activeUntilMinute muss zwischen 5 und 60 liegen".into());
        }
        Ok(())
    }
}

fn tracker_active(game_time_s: f64, until_min: Option<u16>) -> bool {
    until_min.is_none_or(|minute| game_time_s < f64::from(minute) * 60.0)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    pub game_client_rect_px: Rect,
    pub minimap_rect_px: Rect,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Jungler {
    pub champion: String,
    pub champion_id: i64,
    pub is_dead: bool,
    pub respawn_seconds: Option<f64>,
    pub location: Option<String>,
    pub region: Option<String>,
    pub last_known_location: Option<String>,
    pub mia_duration: f64,
    pub is_mia: bool,
    pub last_seen_at_game_time: Option<f64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SightingAlert {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub champion: String,
    pub location: String,
    pub region: String,
    pub unseen_s: f64,
    pub game_time: f64,
    pub timestamp: f64,
    pub reason: &'static str,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema_version: u8,
    pub revision: u64,
    pub session_key: Option<String>,
    pub game_time: Option<f64>,
    pub status: &'static str,
    pub reason: Option<String>,
    pub config: Config,
    pub observed_at_unix_ms: u64,
    pub geometry: Option<Geometry>,
    pub jungler: Option<Jungler>,
    pub probability: Option<ProbabilityFrame>,
    pub sighting: Option<SightingAlert>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            schema_version: 1,
            revision: 0,
            session_key: None,
            game_time: None,
            status: "disabled",
            reason: None,
            config: Config::default(),
            observed_at_unix_ms: unix_ms(),
            geometry: None,
            jungler: None,
            probability: None,
            sighting: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Identity {
    id: i64,
    name: String,
}
#[derive(Clone)]
struct Live {
    key: String,
    epoch: u64,
    game_time: f64,
    received: Instant,
    clock_changed: Instant,
    client: Rect,
    minimap: Rect,
    layout: String,
    roster: Vec<Identity>,
    jungler: Identity,
    raw: Arc<Value>,
    patch: Option<String>,
    jungler_index: usize,
    master_revision: u64,
}
#[derive(Clone)]
struct CalibrationContext {
    key: String,
    layout: String,
    client: Rect,
    flip: bool,
    scale: f64,
    game_time: f64,
    received: Instant,
    clock_changed: Instant,
    generation: u64,
    master_revision: u64,
}
struct Inner {
    clock: Option<(String, f64, Instant)>,
    calibration: Option<CalibrationContext>,
    initialized: bool,
    generation: u64,
    live: Option<Arc<Live>>,
    snapshot: Snapshot,
}
pub struct JungleTracker {
    inner: Mutex<Inner>,
    /// Serializes config writes (SQLite and runtime) without holding the
    /// tracker state during persistence.
    config_write: Mutex<()>,
    /// The capture worker exists only while a live binding needs it.
    observer: ObserverSlot,
}
impl Default for JungleTracker {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                clock: None,
                calibration: None,
                initialized: false,
                generation: 0,
                live: None,
                snapshot: Snapshot::default(),
            }),
            config_write: Mutex::new(()),
            observer: ObserverSlot::default(),
        }
    }
}

/// Single-flight slot of an on-demand worker thread, shared by the capture
/// observers (jungle, relic, augment badges). A worker is claimed when its
/// feature gets work and releases the slot itself once nothing wants it.
///
/// The release decision runs under the slot lock, and a waker publishes the
/// work it created (live binding, active session) before it claims: either the
/// exiting worker still sees that work and stays, or the waker sees the freed
/// slot and starts a new worker. A wake can therefore never be lost. Lock
/// order is slot, then the feature's own state: nobody may claim while holding
/// that state.
#[derive(Default)]
pub(crate) struct ObserverSlot {
    running: Mutex<bool>,
    #[cfg(test)]
    claims: std::sync::atomic::AtomicU64,
}
impl ObserverSlot {
    /// `true` when the caller must start the worker; `false` when one runs.
    pub(crate) fn claim(&self) -> bool {
        let mut running = self.running.lock_recover();
        if *running {
            return false;
        }
        *running = true;
        #[cfg(test)]
        self.claims.fetch_add(1, Ordering::Relaxed);
        true
    }
    /// Frees the slot unless `wanted` still holds. `true` means the worker
    /// must return now.
    pub(crate) fn release_unless(&self, wanted: impl FnOnce() -> bool) -> bool {
        let mut running = self.running.lock_recover();
        if wanted() {
            return false;
        }
        *running = false;
        true
    }
    /// Frees the slot of a worker that never ran or died abnormally.
    pub(crate) fn release(&self) {
        *self.running.lock_recover() = false;
    }
    /// Frees the slot when the worker unwinds or returns early; a clean exit
    /// through `release_unless` disarms it.
    pub(crate) fn guard(&self) -> SlotGuard<'_> {
        SlotGuard {
            slot: self,
            armed: true,
        }
    }
    #[cfg(test)]
    pub(crate) fn claims(&self) -> u64 {
        self.claims.load(Ordering::Relaxed)
    }
    #[cfg(test)]
    pub(crate) fn running(&self) -> bool {
        *self.running.lock_recover()
    }
    /// Test helper: waits until the worker has released the slot itself.
    #[cfg(test)]
    pub(crate) fn wait_idle(&self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.running() {
            assert!(Instant::now() < deadline, "the worker did not stop in time");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
pub(crate) struct SlotGuard<'a> {
    slot: &'a ObserverSlot,
    armed: bool,
}
impl SlotGuard<'_> {
    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}
impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.slot.release();
        }
    }
}
impl Inner {
    fn clear(&mut self, status: &'static str, reason: Option<String>) -> Snapshot {
        self.generation = self.generation.wrapping_add(1);
        self.live = None;
        self.calibration = None;
        self.snapshot = Snapshot {
            revision: self.snapshot.revision.wrapping_add(1),
            config: self.snapshot.config.clone(),
            status,
            reason,
            ..Snapshot::default()
        };
        self.snapshot.clone()
    }
    fn apply_time_limit(&mut self) -> bool {
        if self
            .snapshot
            .game_time
            .is_none_or(|time| tracker_active(time, self.snapshot.config.active_until_minute))
        {
            return false;
        }
        let changed = self.snapshot.status != "time_limit"
            || self.snapshot.reason.is_some()
            || self.snapshot.probability.is_some()
            || self.snapshot.sighting.is_some()
            || self.snapshot.jungler.is_some();
        self.snapshot.status = "time_limit";
        self.snapshot.reason = None;
        self.snapshot.probability = None;
        self.snapshot.sighting = None;
        self.snapshot.jungler = None;
        changed
    }
    fn next(&mut self) -> Snapshot {
        self.snapshot.revision = self.snapshot.revision.wrapping_add(1);
        self.snapshot.observed_at_unix_ms = unix_ms();
        self.snapshot.clone()
    }
    /// Whether `clear(status, None)` would leave everything a reader can see as it
    /// is: no live binding, no calibration context, and the snapshot already the
    /// cleared one for `status`.
    fn cleared(&self, status: &str) -> bool {
        let snapshot = &self.snapshot;
        self.live.is_none()
            && self.calibration.is_none()
            && snapshot.status == status
            && snapshot.reason.is_none()
            && snapshot.session_key.is_none()
            && snapshot.game_time.is_none()
            && snapshot.geometry.is_none()
            && snapshot.jungler.is_none()
            && snapshot.probability.is_none()
            && snapshot.sighting.is_none()
    }
}
pub(crate) fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}
pub(crate) fn read_value(storage: &Storage, key: &str) -> Result<Option<Value>, String> {
    let text = storage.raw_app_value(key)?;
    text.map(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
        .transpose()
}

/// Status of a tracker with no live binding: waiting for a game when enabled.
fn idle_status(enabled: bool) -> &'static str {
    if enabled {
        "waiting_game"
    } else {
        "disabled"
    }
}
pub fn load_config(app: &Handle) -> Result<(), String> {
    let tracker = app.backend().jungle_tracker;
    if tracker.inner.lock_recover().initialized {
        return Ok(());
    }
    // Read and validate before taking the tracker lock: the SQLite read and
    // JSON parse must not block the observer behind the state mutex.
    let config = read_value(app.backend().storage, CONFIG_KEY)?
        .map(serde_json::from_value::<Config>)
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    config.validate()?;
    let snapshot = {
        let mut inner = tracker.inner.lock_recover();
        if inner.initialized {
            return Ok(());
        }
        inner.initialized = true;
        inner.snapshot.config = config;
        let status = idle_status(inner.snapshot.config.enabled);
        inner.clear(status, None)
    };
    // No worker here: the capture observer starts with the first live
    // binding (`on_live`), so an enabled but idle tracker costs no thread.
    let _ = app.backend().events.publish_sync(EVENT, snapshot);
    Ok(())
}
pub fn get_jungle_tracker_snapshot(tracker: &JungleTracker) -> Snapshot {
    tracker.inner.lock_recover().snapshot.clone()
}
pub fn set_jungle_tracker_config(app: Handle, config: Config) -> Result<Snapshot, String> {
    config.validate()?;
    let tracker = app.backend().jungle_tracker;
    // Dedicated write lock instead of the tracker mutex: SQLite (busy_timeout 5 s)
    // must not block the observer before its capture is released.
    // Persistence and runtime ordering stay the same under this lock;
    // `set_owned` also mirrors the value into every AppStorage copy.
    let write = tracker.config_write.lock_recover();
    let text = serde_json::to_string(&config).map_err(|error| error.to_string())?;
    // set_owned publishes `app-storage-changed` on the event bus (ticket 40);
    // the forwarder in main.rs mirrors it to the webviews.
    app.backend()
        .storage
        .set_owned(app.backend().events, CONFIG_KEY, &text)?;
    let snapshot = {
        let mut inner = tracker.inner.lock_recover();
        inner.initialized = true;
        let changed_enable = inner.snapshot.config.enabled != config.enabled;
        inner.snapshot.config = config;
        if changed_enable || !inner.snapshot.config.enabled {
            let status = idle_status(inner.snapshot.config.enabled);
            inner.clear(status, None)
        } else {
            inner.next()
        }
    };
    drop(write);
    // Saved and applied. The response carries the state anyway, so a failed
    // event must not report the command as rejected.
    if let Err(error) = app.backend().events.publish_sync(EVENT, &snapshot) {
        tracing::warn!("Jungle Tracker Event nicht gesendet: {error}");
    }
    Ok(snapshot)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationProposal {
    layout_key: String,
    rect: Rect,
    confidence: f64,
}
fn calibration_current(app: &Handle, expected: &CalibrationContext) -> bool {
    let control = app.backend().state.overlay_snapshot();
    if !control.enabled || control.revision != expected.master_revision {
        return false;
    }
    let tracker = app.backend().jungle_tracker;
    let inner = tracker.inner.lock_recover();
    inner.snapshot.config.enabled
        && inner.generation == expected.generation
        && inner.calibration.as_ref().is_some_and(|current| {
            current.key == expected.key
                && current.client == expected.client
                && current.layout == expected.layout
                && current.master_revision == expected.master_revision
                && current.received.elapsed() <= LIVE_TTL
                && current.clock_changed.elapsed() <= CLOCK_TTL
                && tracker_active(current.game_time, inner.snapshot.config.active_until_minute)
        })
}
/// Returns only a proposal. Saving it remains an explicit user confirmation
/// through the existing minimap-calibration editor/storage path.
pub async fn detect_jungle_tracker_calibration(app: Handle) -> Result<CalibrationProposal, String> {
    let context = {
        let tracker = app.backend().jungle_tracker;
        let inner = tracker.inner.lock_recover();
        inner
            .calibration
            .clone()
            .ok_or("Keine aktuelle Partie für Minimap-Erkennung")?
    };
    if !calibration_current(&app, &context) {
        return Err("Kalibrierungskontext ist nicht mehr aktuell".into());
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let worker_app = app.clone();
    std::thread::Builder::new()
        .name("jungle-calibration".into())
        .spawn(move || {
            let _ = sender.send(calibrate_once(&worker_app, &context));
        })
        .map_err(|error| error.to_string())?;
    receiver.await.map_err(|error| error.to_string())?
}
#[cfg(windows)]
fn calibrate_once(
    app: &Handle,
    context: &CalibrationContext,
) -> Result<CalibrationProposal, String> {
    use crate::augment_capture as capture;
    capture::per_monitor_dpi_thread();
    let _winrt = capture::WinRt::init()?;
    if !calibration_current(app, context) {
        return Err("Kalibrierungskontext ist nicht mehr aktuell".into());
    }
    let (window, geometry) = capture::locate()?;
    if geometry.client != context.client || !capture::is_foreground(window) {
        return Err(
            "Spielfenster ist nicht im Vordergrund oder seine Geometrie hat sich geändert".into(),
        );
    }
    let local_client = Rect {
        x: 0,
        y: 0,
        width: context.client.width,
        height: context.client.height,
    };
    let candidate =
        crate::jungle_capture::compute_bounds(local_client, context.scale, context.flip)
            .ok_or("Keine gültige Minimap-Geometrie für Kantenerkennung")?;
    let roi = crate::jungle_capture::capture_roi(geometry.frame, geometry.client, local_client)
        .ok_or("Clientbereich liegt außerhalb des Capture-Rahmens")?;
    let mut capture =
        capture::Capture::start_with(&mut capture::CaptureDevice::default(), window, geometry)?;
    let mut pixels = Vec::new();
    let started = Instant::now();
    loop {
        if !calibration_current(app, context)
            || !capture::is_foreground(window)
            || capture::geometry(window)? != geometry
        {
            return Err("Kalibrierung während der Aufnahme ungültig geworden".into());
        }
        if capture.latest(roi, &mut pixels)? {
            break;
        }
        if started.elapsed() > Duration::from_secs(2) {
            return Err("Keine frische Fensteraufnahme für Kalibrierung".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let proposal = crate::jungle_capture::detect_calibration(
        &pixels,
        local_client.width as usize,
        local_client.height as usize,
        candidate,
    )
    .ok_or("Keine Minimap-Kanten erkannt")?;
    if !proposal.confidence.is_finite() || !valid_minimap(proposal.rect, context.client) {
        return Err("Erkannte Minimap-Geometrie ist ungültig".into());
    }
    if !calibration_current(app, context)
        || !capture::is_foreground(window)
        || capture::geometry(window)? != geometry
    {
        return Err("Kalibrierung nach Kantenerkennung nicht mehr aktuell".into());
    }
    Ok(CalibrationProposal {
        layout_key: context.layout.clone(),
        rect: proposal.rect,
        confidence: proposal.confidence,
    })
}
#[cfg(not(windows))]
fn calibrate_once(
    _app: &Handle,
    _context: &CalibrationContext,
) -> Result<CalibrationProposal, String> {
    Err("Windows Graphics Capture ist auf diesem System nicht verfügbar".into())
}

/// Invalidation can happen inside the serialized master-toggle transition;
/// callers emit only after releasing their settings lock.
pub fn stop(app: &Handle) -> Snapshot {
    let tracker = app.backend().jungle_tracker;
    let mut inner = tracker.inner.lock_recover();
    let status = idle_status(inner.snapshot.config.enabled);
    inner.clear(status, None)
}
pub fn on_game_end(app: &Handle) {
    let snapshot = {
        let tracker = app.backend().jungle_tracker;
        let mut inner = tracker.inner.lock_recover();
        // `clock` is kept: transport or decode errors do not prove a session
        // change. A new session key or a moving game clock replaces it in
        // `on_live` anyway. Otherwise one failed poll would re-arm a clock that
        // has already been stalled for 15 s.
        let status = idle_status(inner.snapshot.config.enabled);
        // Without a game every live poll fails and lands here, every 1-5 s and at
        // 4 Hz while the clock stands at 0 during load-in. A tracker that is
        // already cleared publishes nothing, or each failure would wake every
        // listener with a new revision of the same state.
        if inner.cleared(status) {
            return;
        }
        inner.clear(status, None)
    };
    let _ = app.backend().events.publish_sync(EVENT, snapshot);
}

pub fn poll_ticket(app: &Handle) -> u64 {
    app.backend().jungle_tracker.inner.lock_recover().generation
}

pub fn on_live(app: &Handle, raw: &Arc<Value>, context: &Value) {
    let tracker = app.backend().jungle_tracker;
    if !tracker.inner.lock_recover().snapshot.config.enabled {
        return;
    }
    let control = app.backend().state.overlay_snapshot();
    if !control.enabled || context["overlayRevision"].as_u64() != Some(control.revision) {
        return;
    }
    // Header and HUD geometry are evaluated once and feed both paths. The
    // live path keeps its own error order: header, roster, then geometry.
    let (calibration, prepared) = match rift_header(raw, context) {
        Err(error) => (None, Err(error)),
        Ok(header) => {
            let geometry = hud_geometry(raw, context);
            let calibration = geometry
                .as_ref()
                .ok()
                .and_then(|geometry| prepare_calibration(header, geometry, context).ok());
            (
                calibration,
                prepare_live(app, raw, context, header, geometry),
            )
        }
    };
    // Set once a live binding is stored: the capture worker is woken after
    // the tracker lock is released (slot lock before state lock, never back).
    let mut bound = false;
    let snapshot = {
        let mut inner = tracker.inner.lock_recover();
        if !inner.snapshot.config.enabled
            || app.backend().state.overlay_snapshot() != control
            || context["jungleTicket"].as_u64() != Some(inner.generation)
        {
            return;
        }
        let clock_key = context["sessionKey"].as_str().unwrap_or("");
        let clock_time = raw["gameData"]["gameTime"].as_f64().unwrap_or(0.0);
        let now = Instant::now();
        let clock_changed = inner
            .clock
            .as_ref()
            .filter(|(key, time, _)| key == clock_key && *time == clock_time)
            .map_or(now, |(_, _, changed)| *changed);
        inner.clock = Some((clock_key.to_string(), clock_time, clock_changed));
        if clock_changed.elapsed() > CLOCK_TTL
            && tracker_active(clock_time, inner.snapshot.config.active_until_minute)
        {
            let snapshot = inner.clear(
                "unavailable",
                Some("Spieluhr seit 15 Sekunden unverändert".into()),
            );
            drop(inner);
            let _ = app.backend().events.publish_sync(EVENT, snapshot);
            return;
        }
        match prepared {
            Err((status, reason)) => {
                let previous = inner.calibration.clone();
                let same_calibration = inner.live.is_none()
                    && status == "needs_calibration"
                    && calibration.as_ref().is_some_and(|new| {
                        previous.as_ref().is_some_and(|old| {
                            old.key == new.key
                                && old.layout == new.layout
                                && old.client == new.client
                                && old.game_time <= new.game_time
                                && old.master_revision == new.master_revision
                        })
                    });
                if same_calibration {
                    inner.snapshot.status = status;
                    inner.snapshot.reason = Some(reason);
                } else {
                    inner.clear(status, Some(reason));
                }
                if status == "needs_calibration" {
                    inner.calibration = calibration.map(|mut calibration| {
                        calibration.generation = inner.generation;
                        calibration.clock_changed = clock_changed;
                        if let Some(old) = previous.filter(|old| {
                            old.key == calibration.key
                                && old.layout == calibration.layout
                                && old.game_time == calibration.game_time
                                && old.client == calibration.client
                        }) {
                            calibration.clock_changed = old.clock_changed;
                        }
                        calibration
                    });
                }
                if let Some(key) = inner
                    .calibration
                    .as_ref()
                    .map(|calibration| calibration.key.clone())
                {
                    inner.snapshot.session_key = Some(key);
                }
                inner.snapshot.game_time = Some(clock_time);
                inner.apply_time_limit();
                Some(inner.next())
            }
            Ok(mut live) => {
                let previous = inner.live.as_ref();
                let changed = previous.is_none_or(|old| {
                    old.key != live.key
                        || old.game_time > live.game_time
                        || old.client != live.client
                        || old.minimap != live.minimap
                        || old.layout != live.layout
                        || old.roster != live.roster
                        || old.jungler != live.jungler
                        || old.patch != live.patch
                });
                live.clock_changed = clock_changed;
                if changed {
                    let status = if tracker_active(
                        live.game_time,
                        inner.snapshot.config.active_until_minute,
                    ) {
                        "loading_icons"
                    } else {
                        "time_limit"
                    };
                    inner.clear(status, None);
                }
                live.epoch = inner.generation;
                inner.calibration = calibration.map(|mut calibration| {
                    calibration.generation = inner.generation;
                    calibration.clock_changed = live.clock_changed;
                    calibration
                });
                inner.snapshot.session_key = Some(live.key.clone());
                inner.snapshot.game_time = Some(live.game_time);
                inner.snapshot.geometry = Some(Geometry {
                    game_client_rect_px: live.client,
                    minimap_rect_px: live.minimap,
                });
                inner.live = Some(Arc::new(live));
                let limited = inner.apply_time_limit();
                // Past the minute limit capture has nothing to do either.
                bound = current_without_lock(&inner);
                (changed || limited).then(|| inner.next())
            }
        }
    };
    if let Some(snapshot) = snapshot {
        let _ = app.backend().events.publish_sync(EVENT, snapshot);
    }
    if bound {
        wake_observer(app);
    }
}

fn prepare_live(
    app: &Handle,
    raw: &Arc<Value>,
    context: &Value,
    (key, game_time): (&str, f64),
    geometry: Result<HudGeometry, (&'static str, String)>,
) -> Result<Live, (&'static str, String)> {
    let unavailable = |reason: &str| ("unavailable", reason.to_string());
    let own_team = crate::live_client::active_player(raw)
        .and_then(|player| player["team"].as_str())
        .filter(|team| matches!(*team, "ORDER" | "CHAOS"))
        .ok_or_else(|| unavailable("Eigenes Team ist nicht eindeutig"))?;
    let enemy_team = if own_team == "ORDER" {
        "CHAOS"
    } else {
        "ORDER"
    };
    let players = raw["allPlayers"]
        .as_array()
        .ok_or_else(|| unavailable("Live-Roster fehlt"))?;
    let enemies: Vec<_> = players
        .iter()
        .enumerate()
        .filter(|(_, player)| player["team"].as_str() == Some(enemy_team))
        .collect();
    if enemies.len() != 5 {
        return Err(unavailable("Gegner-Roster unvollständig"));
    }
    let junglers: Vec<_> = enemies
        .iter()
        .enumerate()
        .filter(|(_, (_, player))| player["position"].as_str() == Some("JUNGLE"))
        .map(|(index, _)| index)
        .collect();
    if junglers.len() != 1 {
        return Err(unavailable("Gegnerischer Jungler ist nicht eindeutig"));
    }
    let map = app.backend().champions;
    let map = map.read_recover();
    let jungler_index = enemies[junglers[0]].0;
    let mut roster = Vec::with_capacity(enemies.len());
    for (_, player) in enemies {
        let id = crate::live_client::champion_id(player, &map)
            .ok_or_else(|| unavailable("Championidentität fehlt"))?;
        let info = map
            .get(&id)
            .ok_or_else(|| unavailable("Championkatalog wird geladen"))?;
        if info.slug.is_empty() || !info.slug.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(unavailable("Champion Asset-Key ist ungültig"));
        }
        if roster.iter().any(|identity: &Identity| identity.id == id) {
            return Err(unavailable("Doppelte Championidentität"));
        }
        roster.push(Identity {
            id,
            name: info.slug.clone(),
        });
    }
    let jungler = roster[junglers[0]].clone();
    drop(map);
    let (client, layout, _, _) = geometry?;
    let calibrations = read_value(
        app.backend().storage,
        companion_core::prefs::keys::MINIMAP_CALIBRATION_V1,
    )
    .map_err(|error| ("needs_calibration", error))?;
    let minimap = calibrations
        .as_ref()
        .and_then(|value| value.get(&layout))
        .and_then(|value| parse_rect(&value["rect"]))
        .filter(|rect| valid_minimap(*rect, client))
        .ok_or_else(|| {
            (
                "needs_calibration",
                "Passende gespeicherte Minimap-Kalibrierung fehlt".into(),
            )
        })?;
    let now = Instant::now();
    Ok(Live {
        key: key.to_string(),
        epoch: 0,
        game_time,
        received: now,
        clock_changed: now,
        client,
        minimap,
        layout,
        roster,
        jungler,
        raw: Arc::clone(raw),
        patch: context["gamePatch"].as_str().map(str::to_owned),
        jungler_index,
        master_revision: context["overlayRevision"]
            .as_u64()
            .ok_or_else(|| unavailable("Master-Freigabe fehlt"))?,
    })
}
/// Mode, session and clock checks shared by the live and calibration paths.
/// The error keeps `prepare_live`'s status mapping; the calibration caller
/// only keeps the reason.
fn rift_header<'a>(
    raw: &'a Value,
    context: &'a Value,
) -> Result<(&'a str, f64), (&'static str, String)> {
    if context["mode"].as_str() != Some("RIFT")
        || context["mapId"].as_i64() != Some(11)
        || raw["gameData"]["gameMode"].as_str() != Some("CLASSIC")
    {
        return Err((
            "unsupported",
            "Nur klassisches Summoner's Rift ist belegt".into(),
        ));
    }
    let key = context["sessionKey"]
        .as_str()
        .filter(|key| !key.is_empty())
        .ok_or_else(|| ("unavailable", "Sitzungsidentität fehlt".to_string()))?;
    let game_time = raw["gameData"]["gameTime"]
        .as_f64()
        .filter(|time| time.is_finite() && *time > 0.0)
        .ok_or_else(|| ("unavailable", "Spieluhr fehlt".to_string()))?;
    if raw["events"]["Events"]
        .as_array()
        .is_some_and(|events| events.iter().any(|event| event["EventName"] == "GameEnd"))
    {
        return Err(("waiting_game", "Spiel beendet".into()));
    }
    Ok((key, game_time))
}

/// HUD geometry and layout key shared by the live and calibration paths.
/// Returns `(client, layout, minimap_scale_milli, flip)`; the global scale
/// only enters the layout key.
fn hud_geometry(raw: &Value, context: &Value) -> Result<HudGeometry, (&'static str, String)> {
    let unavailable = |reason: &str| ("unavailable", reason.to_string());
    let hud = &context["hud"];
    let client = parse_rect(&hud["gameClientRectPx"])
        .ok_or_else(|| unavailable("Physische Clientgeometrie fehlt"))?;
    if client.width < MIN_CLIENT_WIDTH || client.height < MIN_CLIENT_HEIGHT {
        return Err(unavailable("Clientgeometrie ist ungültig"));
    }
    let terrain = raw["gameData"]["mapTerrain"]
        .as_str()
        .filter(|terrain| !terrain.is_empty() && terrain.len() <= 64)
        .ok_or_else(|| unavailable("Kartenterrain fehlt"))?;
    let minimap_scale = hud["minimapScaleMilli"]
        .as_u64()
        .filter(|scale| *scale > 0)
        .ok_or_else(|| unavailable("MinimapScale fehlt"))?;
    let global_scale = hud["globalScaleMilli"]
        .as_u64()
        .filter(|scale| *scale > 0)
        .ok_or_else(|| unavailable("GlobalScale fehlt"))?;
    let flip = hud["flipMinimap"]
        .as_bool()
        .ok_or_else(|| unavailable("FlipMiniMap fehlt"))?;
    let layout = format!(
        "11:{terrain}:{}:{}:{minimap_scale}:{global_scale}:{}",
        client.width,
        client.height,
        u8::from(flip)
    );
    Ok((client, layout, minimap_scale, flip))
}
fn prepare_calibration(
    (key, game_time): (&str, f64),
    (client, layout, minimap_scale, flip): &HudGeometry,
    context: &Value,
) -> Result<CalibrationContext, String> {
    let now = Instant::now();
    Ok(CalibrationContext {
        key: key.into(),
        layout: layout.clone(),
        client: *client,
        flip: *flip,
        scale: *minimap_scale as f64 / 1000.0,
        game_time,
        received: now,
        clock_changed: now,
        generation: 0,
        master_revision: context["overlayRevision"]
            .as_u64()
            .ok_or("Master-Freigabe fehlt")?,
    })
}
fn parse_rect(value: &Value) -> Option<Rect> {
    let number = |key: &str| {
        value[key]
            .as_f64()
            .filter(|value| value.is_finite())
            .map(f64::round_ties_even)
    };
    let x = number("x")?;
    let y = number("y")?;
    let width = number("width")?;
    let height = number("height")?;
    if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&x)
        || !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&y)
        || !(0.0..=f64::from(u32::MAX)).contains(&width)
        || !(0.0..=f64::from(u32::MAX)).contains(&height)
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
fn valid_minimap(rect: Rect, client: Rect) -> bool {
    rect.x >= 0
        && rect.y >= 0
        && (64..=1200).contains(&rect.width)
        && (64..=1200).contains(&rect.height)
        && u64::try_from(rect.x)
            .ok()
            .and_then(|x| x.checked_add(u64::from(rect.width)))
            .is_some_and(|right| right <= u64::from(client.width))
        && u64::try_from(rect.y)
            .ok()
            .and_then(|y| y.checked_add(u64::from(rect.height)))
            .is_some_and(|bottom| bottom <= u64::from(client.height))
}

/// What the observer needs before it can read a frame: item prices by id
/// and the detector built from the champion templates.
type Assets = (std::collections::HashMap<i64, i64>, Detector);

/// `(client, layout, minimap_scale_milli, global_scale_milli, flip)`.
type HudGeometry = (Rect, String, u64, bool);

#[derive(Clone)]
struct AssetCancellation(Arc<std::sync::atomic::AtomicBool>);

impl AssetCancellation {
    fn new() -> Self {
        Self(Arc::new(std::sync::atomic::AtomicBool::new(false)))
    }

    fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

struct PendingAssets {
    task: tokio::task::JoinHandle<()>,
    receiver: std::sync::mpsc::Receiver<Result<Assets, String>>,
    cancellation: AssetCancellation,
}

impl Drop for PendingAssets {
    fn drop(&mut self) {
        self.cancellation.cancel();
        self.task.abort();
    }
}

fn start_assets(app: &Handle, live: &Live) -> PendingAssets {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let roster = live.roster.clone();
    let patch = live.patch.clone();
    let dimensions = (live.minimap.width as usize, live.minimap.height as usize);
    let cache = app.app_cache_dir().map(|path| path.join("jungle-icons"));
    let cancellation = AssetCancellation::new();
    let task_cancellation = cancellation.clone();
    let task = app.runtime().spawn(async move {
        let result = match cache {
            Ok(cache) => download_assets(roster, patch, cache, dimensions, task_cancellation).await,
            Err(error) => Err(error),
        };
        let _ = sender.send(result);
    });
    PendingAssets {
        task,
        receiver,
        cancellation,
    }
}

async fn download_assets(
    roster: Vec<Identity>,
    patch: Option<String>,
    cache: std::path::PathBuf,
    dimensions: (usize, usize),
    cancellation: AssetCancellation,
) -> Result<Assets, String> {
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    let http = crate::http::anonymous_with(
        Duration::from_secs(8),
        Duration::from_secs(3),
        reqwest::redirect::Policy::none(),
    )
    .map_err(|error| error.to_string())?;
    let response = http
        .get("https://ddragon.leagueoflegends.com/api/versions.json")
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let bytes = match crate::http::read_bounded(response, VERSIONS_MAX_BYTES).await {
        Ok(bytes) => bytes,
        Err(crate::http::BodyError::TooLarge) => return Err(REF_TOO_LARGE.into()),
        Err(crate::http::BodyError::Transport(error)) => return Err(error.to_string()),
    };
    let versions: Vec<String> =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    let prefix = patch
        .as_deref()
        .map(|patch| patch.split('.').take(2).collect::<Vec<_>>().join("."));
    let version = if let Some(prefix) = prefix {
        versions
            .iter()
            .find(|version| version.starts_with(&format!("{prefix}.")))
    } else {
        versions.first()
    }
    .filter(|version| {
        !version.is_empty()
            && version
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
    })
    .ok_or("Kein passender öffentlicher Champion-Asset-Patch")?
    .clone();
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    tokio::fs::create_dir_all(&cache)
        .await
        .map_err(|error| error.to_string())?;
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    let item_prices = fetch_item_prices(&http, &cache, &version, &cancellation).await?;
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    let mut portraits = Vec::with_capacity(roster.len());
    for identity in roster {
        if cancellation.is_cancelled() {
            return Err("Jungle-Assets abgebrochen".into());
        }
        let square_url = format!(
            "https://ddragon.leagueoflegends.com/cdn/{version}/img/champion/{}.png",
            identity.name
        );
        let square = fetch_optional_png(
            &http,
            &cache,
            &format!("dd-{version}-{}", identity.name),
            &square_url,
            &cancellation,
        )
        .await?
        .ok_or_else(|| format!("Pflicht-Championreferenz fehlt oder ist ungültig: {square_url}"))?;
        let character = identity.name.to_ascii_lowercase();
        let hud_name = match character.as_str() {
            "anivia" => "cryophoenix_circle.png".into(),
            "blitzcrank" => "steamgolem_circle.png".into(),
            "chogath" => "greenterror_circle.png".into(),
            "orianna" => "oriana_circle.png".into(),
            "rammus" => "armordillo_circle.png".into(),
            "shaco" => "jester_circle.png".into(),
            "xinzhao" => "xinzhaorework_circle_0.png".into(),
            "zilean" => "chronokeeper_circle.png".into(),
            _ => format!("{character}_circle_0.png"),
        };
        let circle_url = |filename: &str| {
            format!("https://raw.communitydragon.org/latest/game/assets/characters/{character}/hud/{filename}")
        };
        let mut circle = fetch_optional_png(
            &http,
            &cache,
            &version,
            &circle_url(&hud_name),
            &cancellation,
        )
        .await?;
        if circle.is_none() && hud_name == format!("{character}_circle_0.png") {
            circle = fetch_optional_png(
                &http,
                &cache,
                &version,
                &circle_url(&format!("{character}_circle.png")),
                &cancellation,
            )
            .await?;
        }
        if circle.is_none() {
            let directory = format!(
                "https://raw.communitydragon.org/latest/game/assets/characters/{character}/hud/"
            );
            if let Some(listing) =
                fetch_optional_bytes(&http, &directory, HUD_LISTING_MAX_BYTES, &cancellation)
                    .await?
                    .and_then(|listing| String::from_utf8(listing).ok())
            {
                for name in hud_listing_names(&listing) {
                    circle = fetch_optional_png(
                        &http,
                        &cache,
                        &version,
                        &circle_url(&name),
                        &cancellation,
                    )
                    .await?;
                    if circle.is_some() {
                        break;
                    }
                }
            }
        }
        let mut variants = circle.into_iter().collect::<Vec<_>>();
        if character == "kayn" {
            for filename in ["kayn_slay_circle.png", "kayn_ass_circle.png"] {
                if let Some(bytes) = fetch_optional_png(
                    &http,
                    &cache,
                    &version,
                    &circle_url(filename),
                    &cancellation,
                )
                .await?
                {
                    variants.push(bytes);
                }
            }
        }
        portraits.push((identity, square, variants));
    }
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    tokio::task::spawn_blocking(move || {
        let size = crate::jungle_capture::derive_icon_size(dimensions.0 as u32);
        let mut templates = Vec::with_capacity(portraits.len());
        for (identity, primary, variants) in portraits {
            let mut template = Template::from_png(identity.name, &primary, size)?;
            // As in Scoutr: missing or invalid extra variants are skipped. Only an
            // invalid required reference blocks the detector.
            for variant in variants {
                if let Err(error) = template.add_variant_png(&variant) {
                    tracing::warn!("Jungle Tracker: Zusatzvariante übersprungen: {error}");
                }
            }
            templates.push(template);
        }
        let detector = Detector::new(dimensions.0, dimensions.1, templates)?;
        Ok((item_prices, detector))
    })
    .await
    .map_err(|error| error.to_string())?
}
/// Cache key for a versioned reference: hex SHA-256 of `version` and URL.
fn cache_digest(version: &str, url: &str) -> String {
    use sha2::{Digest, Sha256};
    format!(
        "{:x}",
        Sha256::digest(format!("{version}\n{url}").as_bytes())
    )
}
/// Atomic cache write via a process-unique temp file, then rename.
async fn store_cache(
    cache: &std::path::Path,
    path: &std::path::Path,
    bytes: &[u8],
) -> Result<(), String> {
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let file_name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("cache");
    let temp = cache.join(format!(
        "{file_name}-{}-{}.tmp",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    tokio::fs::write(&temp, bytes)
        .await
        .map_err(|error| error.to_string())?;
    if let Err(error) = tokio::fs::rename(&temp, path).await {
        let _ = tokio::fs::remove_file(&temp).await;
        return Err(error.to_string());
    }
    Ok(())
}
async fn fetch_item_prices(
    http: &reqwest::Client,
    cache: &std::path::Path,
    version: &str,
    cancellation: &AssetCancellation,
) -> Result<std::collections::HashMap<i64, i64>, String> {
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    let url = format!("https://ddragon.leagueoflegends.com/cdn/{version}/data/en_US/item.json");
    let digest = cache_digest(version, &url);
    let path = cache.join(format!("{digest}.json"));
    if let Ok(bytes) = tokio::fs::read(&path).await {
        if cancellation.is_cancelled() {
            return Err("Jungle-Assets abgebrochen".into());
        }
        if bytes.len() <= ITEM_CATALOG_MAX_BYTES {
            if let Ok(index) = parse_item_prices(&bytes, version) {
                return Ok(index);
            }
        }
    }
    let bytes = fetch_optional_bytes(http, &url, ITEM_CATALOG_MAX_BYTES, cancellation)
        .await?
        .ok_or("Passender Data-Dragon-Itemkatalog fehlt")?;
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    let index = parse_item_prices(&bytes, version)?;
    store_cache(cache, &path, &bytes).await?;
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    Ok(index)
}
fn parse_item_prices(
    bytes: &[u8],
    version: &str,
) -> Result<std::collections::HashMap<i64, i64>, String> {
    let catalog: Value = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if catalog["version"].as_str() != Some(version) {
        return Err("Data-Dragon-Itemkatalog hat einen fremden Patch".into());
    }
    let data = catalog["data"]
        .as_object()
        .ok_or("Data-Dragon-Itemkatalog ist ungültig")?;
    let mut index = std::collections::HashMap::with_capacity(data.len());
    for (id, item) in data {
        if let (Ok(id), Some(price)) = (
            id.parse::<i64>(),
            item["gold"]["total"].as_i64().filter(|price| *price >= 0),
        ) {
            index.insert(id, price);
        }
    }
    if index.is_empty() {
        return Err("Data-Dragon-Itemkatalog enthält keine gültigen Itemwerte".into());
    }
    Ok(index)
}
fn catalog_item_gold(items: &[Value], prices: &std::collections::HashMap<i64, i64>) -> Option<i64> {
    items.iter().try_fold(0i64, |total, item| {
        let id = item["itemID"].as_i64()?;
        let price = prices.get(&id)?;
        let count = match item.get("count") {
            Some(count) => count.as_i64().filter(|count| *count >= 0)?,
            None => 1,
        };
        total.checked_add(price.checked_mul(count)?)
    })
}

fn hud_listing_names(listing: &str) -> Vec<String> {
    listing
        .split("href=\"")
        .skip(1)
        .filter_map(|part| {
            let name = part.split('"').next()?;
            let stem = name
                .strip_suffix("_circle_0.png")
                .or_else(|| name.strip_suffix("_circle.png"))?;
            (!stem.is_empty()
                && stem
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'))
            .then(|| name.to_string())
        })
        .collect()
}
fn png_decodes(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n") && crate::jungle_vision::png_is_valid(bytes)
}
async fn fetch_optional_png(
    http: &reqwest::Client,
    cache: &std::path::Path,
    version: &str,
    url: &str,
    cancellation: &AssetCancellation,
) -> Result<Option<Vec<u8>>, String> {
    let digest = cache_digest(version, url);
    let path = cache.join(format!("{digest}.png"));
    if let Ok(bytes) = tokio::fs::read(&path).await {
        if bytes.len() <= PNG_MAX_BYTES && png_decodes(&bytes) {
            return Ok(Some(bytes));
        }
        // Corrupt cache entry: discard it so the refetch runs.
        let _ = tokio::fs::remove_file(&path).await;
    }
    let Some(bytes) = fetch_optional_bytes(http, url, PNG_MAX_BYTES, cancellation).await? else {
        return Ok(None);
    };
    // Undecodable means unavailable. Scoutr skips invalid extra references;
    // the required square reference still turns that into an error at its
    // caller. Nothing from this path is cached.
    if !png_decodes(&bytes) {
        tracing::warn!("Jungle Tracker: ungültige PNG-Referenz ignoriert: {url}");
        return Ok(None);
    }
    store_cache(cache, &path, &bytes).await?;
    Ok(Some(bytes))
}
async fn fetch_optional_bytes(
    http: &reqwest::Client,
    url: &str,
    max_bytes: usize,
    cancellation: &AssetCancellation,
) -> Result<Option<Vec<u8>>, String> {
    if cancellation.is_cancelled() {
        return Err("Jungle-Assets abgebrochen".into());
    }
    let mut response = http
        .get(url)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    response = response
        .error_for_status()
        .map_err(|error| error.to_string())?;
    match crate::http::read_bounded(response, max_bytes).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(crate::http::BodyError::TooLarge) => Err(REF_TOO_LARGE.into()),
        Err(crate::http::BodyError::Transport(error)) => Err(error.to_string()),
    }
}

/// Starts the capture worker for a stored live binding, unless one runs. The
/// worker lives only while `observer_wanted` holds and ends itself after that;
/// the next live binding starts it again.
fn wake_observer(app: &Handle) {
    let tracker = app.backend().jungle_tracker;
    if !tracker.observer.claim() {
        return;
    }
    let worker_app = app.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("jungle-tracker".into())
        .spawn(move || observe_loop(worker_app))
    {
        tracker.observer.release();
        tracing::error!("Jungle Tracker Beobachtung: {error}");
    }
}

/// Whether capture has any work: opt-in on, master on, and a live binding of
/// the current master revision that is neither stale nor past its minute limit.
fn observer_wanted(app: &Handle) -> bool {
    let control = app.backend().state.overlay_snapshot();
    let tracker = app.backend().jungle_tracker;
    let inner = tracker.inner.lock_recover();
    control.enabled
        && inner.snapshot.config.enabled
        && inner
            .live
            .as_ref()
            .is_some_and(|live| live.master_revision == control.revision)
        && current_without_lock(&inner)
}

#[derive(Default)]
struct Observations {
    last: Option<(Sighting, f64)>,
    last_alert: Option<f64>,
    alert: Option<SightingAlert>,
}
impl Observations {
    fn record(&mut self, sighting: Sighting, game_time: f64, rearm: u16) {
        let location = crate::jungle_map::nearest(sighting.x, sighting.y);
        let gap = self
            .last
            .as_ref()
            .map(|(last, _)| (sighting.timestamp - last.timestamp).max(0.0));
        let changed_region = self.last.as_ref().is_some_and(|(last, _)| {
            crate::jungle_map::nearest(last.x, last.y).region != location.region
        });
        let appeared = gap.is_none_or(|gap| gap >= f64::from(rearm));
        let moved = changed_region
            && self
                .last_alert
                .as_ref()
                .is_none_or(|time| sighting.timestamp - time >= 3.0);
        if appeared || moved {
            self.alert = Some(SightingAlert {
                kind: "jungler_sighting",
                champion: sighting.champion.clone(),
                location: location.name.into(),
                region: location.region.into(),
                unseen_s: gap.unwrap_or(game_time),
                game_time,
                timestamp: sighting.timestamp,
                reason: if appeared { "appeared" } else { "moved" },
            });
            self.last_alert = Some(sighting.timestamp);
        }
        self.last = Some((sighting, game_time));
    }
    fn status(
        &self,
        live: &Live,
        facts: &JunglerFacts,
        lost_after: u16,
        timestamp: f64,
    ) -> Jungler {
        let last = self.last.as_ref();
        let age = last.map_or(0.0, |(sighting, _)| {
            (timestamp - sighting.timestamp).max(0.0)
        });
        let nearest = last.map(|(sighting, _)| crate::jungle_map::nearest(sighting.x, sighting.y));
        // The classifier may hold its last assignment for two seconds, but
        // that held position is never fed back as new sensor evidence.
        let visible = !facts.is_dead && last.is_some() && age <= 2.0;
        Jungler {
            champion: live.jungler.name.clone(),
            champion_id: live.jungler.id,
            is_dead: facts.is_dead,
            respawn_seconds: (facts.is_dead && facts.respawn_timer.is_finite())
                .then_some(facts.respawn_timer.max(0.0)),
            location: visible
                .then(|| nearest.map(|location| location.name.to_string()))
                .flatten(),
            region: visible
                .then(|| nearest.map(|location| location.region.to_string()))
                .flatten(),
            last_known_location: nearest.map(|location| location.name.to_string()),
            mia_duration: if visible || facts.is_dead { 0.0 } else { age },
            is_mia: !visible && !facts.is_dead && last.is_some() && age >= f64::from(lost_after),
            last_seen_at_game_time: last.map(|(_, game_time)| *game_time),
        }
    }
}
fn facts(
    live: &Live,
    item_prices: &std::collections::HashMap<i64, i64>,
) -> Result<JunglerFacts, String> {
    let player = live.raw["allPlayers"]
        .as_array()
        .and_then(|players| players.get(live.jungler_index))
        .ok_or("Gegnerische Jungler-Fakten fehlen")?;
    let side = player["team"]
        .as_str()
        .filter(|side| matches!(*side, "ORDER" | "CHAOS"))
        .ok_or("Gegnerseite fehlt")?;
    let respawn_timer = player["respawnTimer"]
        .as_f64()
        .filter(|time| time.is_finite() && *time >= 0.0)
        .ok_or("Respawn-Fakt fehlt")?;
    let is_dead = player["isDead"].as_bool().unwrap_or(respawn_timer > 0.0);
    let items = player["items"].as_array();
    let item_gold = items.and_then(|items| catalog_item_gold(items, item_prices));
    let objectives = crate::jungle_objectives::derive(&live.raw, live.game_time);
    Ok(JunglerFacts {
        enemy_side: side.to_string(),
        is_dead,
        respawn_timer,
        cs: player["scores"]["creepScore"]
            .as_i64()
            .filter(|cs| *cs >= 0),
        level: player["level"].as_i64().filter(|level| *level > 0),
        item_gold,
        item_count: items.and_then(|items| i64::try_from(items.len()).ok()),
        tracked: true,
        ..JunglerFacts::from(objectives)
    })
}

#[cfg(windows)]
struct View {
    window: crate::augment_capture::GameWindow,
    geometry: crate::augment_capture::WindowGeometry,
    roi: Rect,
    capture: crate::augment_capture::Capture,
    pixels: Vec<u8>,
}
#[cfg(windows)]
impl View {
    fn start(
        window: crate::augment_capture::GameWindow,
        geometry: crate::augment_capture::WindowGeometry,
        minimap: Rect,
        device: &mut crate::augment_capture::CaptureDevice,
    ) -> Result<Self, String> {
        let roi = crate::jungle_capture::capture_roi(geometry.frame, geometry.client, minimap)
            .ok_or("Kalibrierte ROI liegt außerhalb des Capture-Rahmens")?;
        let capture = crate::augment_capture::Capture::start_with(device, window, geometry)
            .inspect_err(|error| tracing::warn!(error, "Jungle-Aufnahme nicht gestartet"))?;
        tracing::info!(
            client_width = geometry.client.width,
            client_height = geometry.client.height,
            roi_x = roi.x,
            roi_y = roi.y,
            roi_width = roi.width,
            roi_height = roi.height,
            "Jungle-Aufnahme gestartet"
        );
        Ok(Self {
            window,
            geometry,
            roi,
            capture,
            pixels: Vec::new(),
        })
    }
}

fn set_status(app: &Handle, generation: u64, status: &'static str, reason: Option<String>) {
    let snapshot = {
        let tracker = app.backend().jungle_tracker;
        let mut inner = tracker.inner.lock_recover();
        if inner.generation != generation || inner.live.is_none() {
            return;
        }
        if inner.snapshot.status == status && inner.snapshot.reason == reason {
            return;
        }
        inner.snapshot.status = status;
        inner.snapshot.reason = reason;
        inner.snapshot.probability = None;
        inner.snapshot.sighting = None;
        inner.snapshot.jungler = None;
        inner.next()
    };
    let _ = app.backend().events.publish_sync(EVENT, snapshot);
}
fn current(app: &Handle, generation: u64) -> bool {
    let control = app.backend().state.overlay_snapshot();
    if !control.enabled {
        return false;
    }
    let tracker = app.backend().jungle_tracker;
    let inner = tracker.inner.lock_recover();
    inner.snapshot.config.enabled
        && inner.generation == generation
        && inner
            .live
            .as_ref()
            .is_some_and(|live| live.master_revision == control.revision)
        && current_without_lock(&inner)
}

fn update_time_limit(app: &Handle) {
    let snapshot = {
        let tracker = app.backend().jungle_tracker;
        let mut inner = tracker.inner.lock_recover();
        inner.apply_time_limit().then(|| inner.next())
    };
    if let Some(snapshot) = snapshot {
        let _ = app.backend().events.publish_sync(EVENT, snapshot);
    }
}

#[cfg(windows)]
fn capture_status(
    previous: &mut Option<(&'static str, Option<String>)>,
    status: &'static str,
    reason: Option<&str>,
) {
    if previous
        .as_ref()
        .is_some_and(|(old, detail)| *old == status && detail.as_deref() == reason)
    {
        return;
    }
    tracing::info!(status, reason, "Jungle-Aufnahmeentscheidung");
    *previous = Some((status, reason.map(str::to_owned)));
}

#[cfg(windows)]
fn stop_capture(view: &mut Option<View>, reason: &str) {
    if view.take().is_some() {
        tracing::info!(reason, "Jungle-Aufnahme gestoppt");
    }
}

/// Clears the estimator and the per-frame publication state after an
/// interruption; the caller reports the interruption itself via `set_status`.
#[cfg(windows)]
fn reset_pipeline(
    estimator: &mut Estimator,
    observations: &mut Observations,
    probability: &mut Option<ProbabilityFrame>,
    frame_at: &mut Option<Instant>,
) {
    let _ = estimator.clear();
    *observations = Observations::default();
    *probability = None;
    *frame_at = None;
}

#[cfg(windows)]
fn observe_loop(app: Handle) {
    use crate::augment_capture as capture;
    let jungle = app.backend().jungle_tracker;
    let tracker_slot = &jungle.observer;
    let mut slot_guard = tracker_slot.guard();
    capture::per_monitor_dpi_thread();
    let mut winrt = None;
    let mut device = capture::CaptureDevice::default();
    let mut lifecycle = CaptureLifecycle::default();
    let mut logged_status = None;
    let origin = Instant::now();
    let mut generation = None;
    let mut pending: Option<PendingAssets> = None;
    // The price catalog and the detector are loaded, kept and dropped together.
    let mut assets: Option<Assets> = None;
    let mut view: Option<View> = None;
    let mut estimator = Estimator::new(0.0);
    let mut observations = Observations::default();
    let mut probability: Option<ProbabilityFrame> = None;
    let mut frame_at: Option<Instant> = None;
    let mut last_acquired: Option<f64> = None;
    let mut facts_cache: Option<(Arc<Live>, JunglerFacts)> = None;
    let mut last_emit = Instant::now();
    let mut next_retry = Instant::now();
    loop {
        let started = Instant::now();
        update_time_limit(&app);
        let active = {
            let tracker = app.backend().jungle_tracker;
            let inner = tracker.inner.lock_recover();
            inner
                .snapshot
                .config
                .enabled
                .then(|| {
                    inner
                        .live
                        .clone()
                        .map(|live| (live, inner.snapshot.config.clone()))
                })
                .flatten()
        };
        let Some((live, config)) = active.filter(|(live, _)| current(&app, live.epoch)) else {
            lifecycle.step(started, false, false, CaptureOutcome::None);
            stop_capture(&mut view, "Beobachtung nicht angefordert");
            assets = None;
            pending = None;
            device = capture::CaptureDevice::default();
            winrt = None;
            generation = None;
            facts_cache = None;
            reset_pipeline(
                &mut estimator,
                &mut observations,
                &mut probability,
                &mut frame_at,
            );
            let stale = {
                let tracker = app.backend().jungle_tracker;
                let mut inner = tracker.inner.lock_recover();
                if inner.live.as_ref().is_some_and(|live| {
                    live.received.elapsed() > LIVE_TTL
                        || (live.clock_changed.elapsed() > CLOCK_TTL
                            && tracker_active(
                                live.game_time,
                                inner.snapshot.config.active_until_minute,
                            ))
                }) {
                    Some(inner.clear(
                        "waiting_game",
                        Some("Live-Daten sind nicht mehr aktuell".into()),
                    ))
                } else {
                    None
                }
            };
            if let Some(snapshot) = stale {
                let _ = app.backend().events.publish_sync(EVENT, snapshot);
            }
            {
                let tracker = app.backend().jungle_tracker;
                let inner = tracker.inner.lock_recover();
                let status =
                    if !inner.snapshot.config.enabled || !app.backend().state.overlays_enabled() {
                        "off"
                    } else {
                        inner.snapshot.status
                    };
                capture_status(&mut logged_status, status, inner.snapshot.reason.as_deref());
            }
            // Nothing to capture: the thread ends instead of polling. The slot
            // check and `on_live`'s wake are ordered by the slot lock, so a
            // binding stored meanwhile keeps this worker or starts a new one.
            if tracker_slot.release_unless(|| observer_wanted(&app)) {
                slot_guard.disarm();
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        if generation != Some(live.epoch) {
            lifecycle.step(started, false, false, CaptureOutcome::None);
            stop_capture(&mut view, "Live-Bindung geändert");
            assets = None;
            pending = None;
            estimator = Estimator::new(origin.elapsed().as_secs_f64());
            observations = Observations::default();
            probability = None;
            frame_at = None;
            generation = Some(live.epoch);
            next_retry = Instant::now();
        }
        if assets.is_none() && pending.is_none() && Instant::now() >= next_retry {
            pending = Some(start_assets(&app, &live));
            set_status(&app, live.epoch, "loading_icons", None);
        }
        if let Some(load) = &pending {
            match load.receiver.try_recv() {
                // The set depends only on this epoch's roster, patch and minimap
                // size, and `pending` never outlives its epoch. Whether the epoch
                // is still current is for the check at the top of the next tick,
                // which drops the set with everything else. A received set is never
                // left behind: the emptied channel would read as a failed load.
                Ok(Ok(ready)) => {
                    assets = Some(ready);
                    pending = None;
                }
                Ok(Err(error)) => {
                    pending = None;
                    next_retry = Instant::now() + ASSET_RETRY_DELAY;
                    set_status(&app, live.epoch, "unavailable", Some(error));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    pending = None;
                    next_retry = Instant::now() + ASSET_RETRY_DELAY;
                    set_status(
                        &app,
                        live.epoch,
                        "unavailable",
                        Some("Icon-Lader beendet".into()),
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut paused = false;
        let result = (|| -> Result<CaptureOutcome, String> {
            let Some((prices, detector)) = assets.as_mut() else {
                return Ok(CaptureOutcome::None);
            };
            if lifecycle
                .retry_at
                .is_some_and(|retry| Instant::now() < retry)
            {
                return Ok(CaptureOutcome::None);
            }
            let window = capture::find_game()?;
            if !capture::is_foreground(window) {
                paused = true;
                return Ok(CaptureOutcome::None);
            }
            let geometry = capture::geometry(window)?;
            if geometry.client != live.client {
                return Err(
                    "Clientgeometrie hat sich geändert; nächste Live-Bindung abwarten".into(),
                );
            }
            if view
                .as_ref()
                .is_some_and(|view| view.window != window || view.geometry != geometry)
            {
                return Err("Spielfenster oder Aufnahmegeometrie geändert".into());
            }
            if !current(&app, live.epoch) {
                return Ok(CaptureOutcome::None);
            }
            if lifecycle.step(Instant::now(), true, true, CaptureOutcome::None)
                == CaptureAction::Start
            {
                if winrt.is_none() {
                    winrt = Some(capture::WinRt::init()?);
                }
                view = Some(View::start(window, geometry, live.minimap, &mut device)?);
            }
            let Some(view) = view.as_mut() else {
                return Ok(CaptureOutcome::None);
            };
            if !current(&app, live.epoch) {
                return Ok(CaptureOutcome::None);
            }
            if !capture::is_foreground(window) {
                paused = true;
                return Ok(CaptureOutcome::None);
            }
            let fresh = view.capture.latest(view.roi, &mut view.pixels)?;
            let new_frame = lifecycle.observe_frame(Instant::now(), fresh)?;
            let timestamp = unix_ms() as f64 / 1000.0;
            // Any backward step of the wall clock against the previous frame (not
            // only before the last sighting) would shorten the hold and MIA age and
            // show an old sighting as seen again.
            if last_acquired.is_some_and(|last| timestamp < last) {
                last_acquired = None;
                return Err("Systemuhr rückwärts geändert; alte Sichtung verworfen".into());
            }
            last_acquired = Some(timestamp);
            // Facts depend only on the immutable live response and the price
            // catalog, so do not re-derive them on every ~6 Hz tick. Resolve them
            // before image detection so a dead jungler never spends CPU on CV.
            if !facts_cache
                .as_ref()
                .is_some_and(|(cached, _)| Arc::ptr_eq(cached, &live))
            {
                facts_cache = Some((live.clone(), facts(&live, prices)?));
            }
            let Some((_, facts)) = facts_cache.as_ref() else {
                return Ok(CaptureOutcome::None);
            };
            let mut sighting = None;
            if new_frame {
                frame_at = Some(Instant::now());
                if !facts.is_dead {
                    sighting = detector
                        .detect(&view.pixels, timestamp)
                        .into_iter()
                        .filter(|sighting| {
                            sighting.champion == live.jungler.name
                                && sighting.confidence.is_finite()
                                && sighting.confidence
                                    >= crate::jungle_vision::MIN_CLASSIFICATION_CONFIDENCE
                                && sighting.x.is_finite()
                                && sighting.y.is_finite()
                                && (0.0..=1.0).contains(&sighting.x)
                                && (0.0..=1.0).contains(&sighting.y)
                        })
                        .max_by(|a, b| a.confidence.total_cmp(&b.confidence));
                }
            }
            if let Some(sighting) = sighting.as_ref() {
                observations.record(sighting.clone(), live.game_time, config.lost_after_seconds);
            }
            if frame_at.is_none_or(|frame| frame.elapsed() > FRAME_TTL) {
                // Without a fresh frame, do not bring back an old sighting. It
                // would return later as a new alert.
                reset_pipeline(
                    &mut estimator,
                    &mut observations,
                    &mut probability,
                    &mut frame_at,
                );
                set_status(
                    &app,
                    live.epoch,
                    "unavailable",
                    Some("Keine frische Fensteraufnahme".into()),
                );
                return Ok(CaptureOutcome::None);
            }
            if let Some(frame) = estimator.update(Input {
                now: origin.elapsed().as_secs_f64(),
                timestamp,
                game_time: Some(live.game_time),
                game_epoch: live.epoch,
                champion: Some(&live.jungler.name),
                facts,
                sighting,
            }) {
                probability = Some(frame);
            }
            if probability
                .as_ref()
                .is_some_and(|frame| timestamp - frame.timestamp > FRAME_TTL.as_secs_f64())
            {
                probability = None;
            }
            if last_emit.elapsed() >= Duration::from_secs(1) {
                if !capture::is_foreground(window) {
                    paused = true;
                    return Ok(CaptureOutcome::None);
                }
                if capture::geometry(window)? != geometry {
                    return Err(
                        "Spielfenster nach Bildanalyse nicht mehr im beobachteten Zustand".into(),
                    );
                }
                let snapshot = {
                    let tracker = app.backend().jungle_tracker;
                    let mut inner = tracker.inner.lock_recover();
                    if inner.generation != live.epoch
                        || !inner.snapshot.config.enabled
                        || !current_without_lock(&inner)
                    {
                        return Ok(CaptureOutcome::None);
                    }
                    inner.snapshot.status = "tracking";
                    inner.snapshot.reason = None;
                    inner.snapshot.probability = probability.clone();
                    inner.snapshot.sighting = observations.alert.clone();
                    inner.snapshot.jungler = Some(observations.status(
                        &live,
                        facts,
                        inner.snapshot.config.lost_after_seconds,
                        timestamp,
                    ));
                    inner.next()
                };
                if !capture::is_foreground(window) {
                    paused = true;
                    return Ok(CaptureOutcome::None);
                }
                if capture::geometry(window)? != geometry {
                    return Err(
                        "Spielfenster vor Veröffentlichung nicht mehr im beobachteten Zustand"
                            .into(),
                    );
                }
                if current(&app, live.epoch) {
                    let _ = app.backend().events.publish_sync(EVENT, snapshot);
                }
                last_emit = Instant::now();
            }
            Ok(if new_frame {
                CaptureOutcome::Frame
            } else {
                CaptureOutcome::None
            })
        })();
        if paused {
            if lifecycle.step(Instant::now(), true, false, CaptureOutcome::None)
                == CaptureAction::Drop
            {
                stop_capture(&mut view, "Vordergrund seit zehn Sekunden verloren");
            }
            capture_status(&mut logged_status, "waiting_foreground", None);
            reset_pipeline(
                &mut estimator,
                &mut observations,
                &mut probability,
                &mut frame_at,
            );
            set_status(
                &app,
                live.epoch,
                "unavailable",
                Some("Spielfenster ist nicht im Vordergrund".into()),
            );
        } else {
            match lifecycle.finish_tick(Instant::now(), result) {
                Ok(_) => {
                    if view.is_some() {
                        capture_status(&mut logged_status, "capturing", None);
                    }
                }
                Err(error) => {
                    stop_capture(&mut view, &error);
                    let detail = format!("{error}; Wartezeit={} s", lifecycle.delay_seconds);
                    capture_status(&mut logged_status, "backoff", Some(&detail));
                    reset_pipeline(
                        &mut estimator,
                        &mut observations,
                        &mut probability,
                        &mut frame_at,
                    );
                    set_status(&app, live.epoch, "unavailable", Some(error));
                }
            }
        }
        if let Some(rest) = CV_TICK.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}
fn current_without_lock(inner: &Inner) -> bool {
    inner.live.as_ref().is_some_and(|live| {
        live.received.elapsed() <= LIVE_TTL
            && live.clock_changed.elapsed() <= CLOCK_TTL
            && tracker_active(live.game_time, inner.snapshot.config.active_until_minute)
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancelled_asset_download_stops_before_network_setup() {
        let cancellation = AssetCancellation::new();
        cancellation.cancel();
        let result = download_assets(
            Vec::new(),
            None,
            std::env::temp_dir().join("jungle-assets-cancelled-test"),
            (256, 256),
            cancellation,
        )
        .await;
        assert!(matches!(result, Err(message) if message == "Jungle-Assets abgebrochen"));
    }

    #[test]
    fn minute_limit_stops_capture_at_the_boundary_and_can_be_raised() {
        assert!(tracker_active(899.999, Some(15)));
        assert!(!tracker_active(900.0, Some(15)));
        assert!(!tracker_active(1200.0, Some(15)));
        assert!(tracker_active(900.0, Some(20)));
        assert!(tracker_active(1.0, Some(15)));
        assert!(tracker_active(7200.0, None));
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        assert_eq!(
            lifecycle.step(
                now,
                tracker_active(899.0, Some(15)),
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Start
        );
        assert_eq!(
            lifecycle.step(
                now,
                tracker_active(900.0, Some(15)),
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Drop
        );
        assert_eq!(
            lifecycle.step(
                now,
                tracker_active(901.0, Some(15)),
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Idle
        );
        assert_eq!(
            lifecycle.step(
                now,
                tracker_active(901.0, Some(20)),
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Start
        );
    }

    #[test]
    fn minute_config_accepts_legacy_and_rejects_invalid_values() {
        let legacy = serde_json::to_value(Config::default()).unwrap();
        assert_eq!(
            serde_json::from_value::<Config>(legacy.clone())
                .unwrap()
                .active_until_minute,
            None
        );
        for minute in [5, 60] {
            let mut raw = legacy.clone();
            raw["activeUntilMinute"] = serde_json::json!(minute);
            assert!(serde_json::from_value::<Config>(raw)
                .unwrap()
                .validate()
                .is_ok());
        }
        for value in [
            serde_json::json!(4),
            serde_json::json!(61),
            serde_json::json!(5.5),
        ] {
            let mut raw = legacy.clone();
            raw["activeUntilMinute"] = value;
            assert!(serde_json::from_value::<Config>(raw)
                .map_err(|error| error.to_string())
                .and_then(|config| config.validate())
                .is_err());
        }
    }

    #[test]
    fn capture_keeps_session_across_three_seconds_without_foreground() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        assert_eq!(
            lifecycle.step(now, true, true, CaptureOutcome::None),
            CaptureAction::Start
        );
        assert_eq!(
            lifecycle.step(now, true, false, CaptureOutcome::None),
            CaptureAction::Keep
        );
        assert_eq!(
            lifecycle.step(
                now + Duration::from_secs(3),
                true,
                false,
                CaptureOutcome::None
            ),
            CaptureAction::Keep
        );
        assert_eq!(
            lifecycle.step(
                now + Duration::from_secs(3),
                true,
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Keep
        );
    }

    #[test]
    fn capture_drops_at_ten_seconds_without_foreground() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        lifecycle.step(now, true, true, CaptureOutcome::None);
        lifecycle.step(now, true, false, CaptureOutcome::None);
        assert_eq!(
            lifecycle.step(
                now + Duration::from_millis(9999),
                true,
                false,
                CaptureOutcome::None
            ),
            CaptureAction::Keep
        );
        assert_eq!(
            lifecycle.step(
                now + Duration::from_secs(10),
                true,
                false,
                CaptureOutcome::None
            ),
            CaptureAction::Drop
        );
        assert_eq!(
            lifecycle.step(
                now + Duration::from_secs(11),
                true,
                false,
                CaptureOutcome::None
            ),
            CaptureAction::Idle
        );
        assert_eq!(
            lifecycle.step(
                now + Duration::from_secs(12),
                true,
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Start
        );
    }

    #[test]
    fn capture_failures_follow_backoff_ladder_and_cap() {
        let mut now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        assert_eq!(
            lifecycle.step(now, true, true, CaptureOutcome::None),
            CaptureAction::Start
        );
        for seconds in [1, 2, 4, 8, 15, 15, 15] {
            assert_eq!(
                lifecycle.step(now, true, true, CaptureOutcome::Failed),
                CaptureAction::Drop
            );
            let retry = now + Duration::from_secs(seconds);
            for tick in 0..seconds * 6 {
                assert_eq!(
                    lifecycle.step(
                        now + CV_TICK * tick as u32,
                        true,
                        true,
                        CaptureOutcome::None
                    ),
                    CaptureAction::Idle
                );
            }
            assert_eq!(
                lifecycle.step(
                    retry - Duration::from_nanos(1),
                    true,
                    true,
                    CaptureOutcome::None
                ),
                CaptureAction::Idle
            );
            assert_eq!(
                lifecycle.step(retry, true, true, CaptureOutcome::None),
                CaptureAction::Start
            );
            now = retry;
        }
    }

    #[test]
    fn successful_capture_frame_resets_failure_backoff() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        lifecycle.step(now, true, true, CaptureOutcome::None);
        lifecycle.step(now, true, true, CaptureOutcome::Failed);
        lifecycle.step(
            now + Duration::from_secs(1),
            true,
            true,
            CaptureOutcome::None,
        );
        lifecycle.step(
            now + Duration::from_secs(1),
            true,
            true,
            CaptureOutcome::Failed,
        );
        lifecycle.step(
            now + Duration::from_secs(3),
            true,
            true,
            CaptureOutcome::None,
        );
        assert_eq!(
            lifecycle.step(
                now + Duration::from_secs(3),
                true,
                true,
                CaptureOutcome::Frame
            ),
            CaptureAction::Keep
        );
        assert_eq!(
            lifecycle.step(
                now + Duration::from_secs(3),
                true,
                true,
                CaptureOutcome::Failed
            ),
            CaptureAction::Drop
        );
        assert_eq!(
            lifecycle.step(
                now + Duration::from_secs(4),
                true,
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Start
        );
    }

    #[test]
    fn foreground_frame_stall_drops_backs_off_and_restarts() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        assert_eq!(
            lifecycle.step(now, true, true, CaptureOutcome::None),
            CaptureAction::Start
        );
        assert_eq!(
            lifecycle.observe_frame(now + FRAME_TTL - Duration::from_nanos(1), false),
            Ok(false)
        );
        let stalled = now + FRAME_TTL;
        let error = lifecycle
            .observe_frame(stalled, false)
            .expect_err("a stalled capture must fail");
        assert!(error.contains("3,5 Sekunden"));
        assert_eq!(
            lifecycle.step(stalled, true, true, CaptureOutcome::Failed),
            CaptureAction::Drop
        );
        assert_eq!(lifecycle.delay_seconds, 1);
        let retry = stalled + Duration::from_secs(1);
        assert_eq!(
            lifecycle.step(
                retry - Duration::from_nanos(1),
                true,
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Idle
        );
        assert_eq!(
            lifecycle.step(retry, true, true, CaptureOutcome::None),
            CaptureAction::Start
        );
        assert_eq!(lifecycle.observe_frame(retry, false), Ok(false));
    }

    #[test]
    fn frame_watchdog_pauses_during_grace_and_restarts_on_foreground_return() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        lifecycle.step(now, true, true, CaptureOutcome::None);
        lifecycle.step(
            now + Duration::from_secs(3),
            true,
            false,
            CaptureOutcome::None,
        );
        let resumed = now + Duration::from_secs(12);
        assert_eq!(
            lifecycle.step(resumed, true, false, CaptureOutcome::None),
            CaptureAction::Keep
        );
        assert!(lifecycle.frame_watchdog.is_none());
        assert_eq!(lifecycle.observe_frame(resumed, false), Ok(false));
        assert_eq!(
            lifecycle.step(resumed, true, true, CaptureOutcome::None),
            CaptureAction::Keep
        );
        assert_eq!(
            lifecycle.observe_frame(resumed + FRAME_TTL - Duration::from_nanos(1), false),
            Ok(false)
        );
        assert!(lifecycle.observe_frame(resumed + FRAME_TTL, false).is_err());
    }

    #[test]
    fn a_fresh_frame_restarts_the_watchdog() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        lifecycle.step(now, true, true, CaptureOutcome::None);
        let frame = now + Duration::from_secs(3);
        assert_eq!(lifecycle.observe_frame(frame, true), Ok(true));
        assert_eq!(lifecycle.observe_frame(now + FRAME_TTL, false), Ok(false));
        assert_eq!(
            lifecycle.observe_frame(frame + FRAME_TTL - Duration::from_nanos(1), false),
            Ok(false)
        );
        assert!(lifecycle.observe_frame(frame + FRAME_TTL, false).is_err());
    }

    #[test]
    fn failure_during_foreground_grace_drops_and_backs_off() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        lifecycle.step(now, true, true, CaptureOutcome::None);
        lifecycle.step(now, true, false, CaptureOutcome::None);
        let failed = now + Duration::from_secs(2);
        assert_eq!(
            lifecycle.step(failed, true, false, CaptureOutcome::Failed),
            CaptureAction::Drop
        );
        assert!(!lifecycle.active);
        assert!(lifecycle.frame_watchdog.is_none());
        assert_eq!(
            lifecycle.step(
                failed + Duration::from_millis(500),
                true,
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Idle
        );
        assert_eq!(
            lifecycle.step(
                failed + Duration::from_secs(1),
                true,
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Start
        );
    }

    #[test]
    fn foreground_return_after_expired_grace_respects_existing_backoff() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        lifecycle.step(now, true, true, CaptureOutcome::None);
        lifecycle.step(now, true, false, CaptureOutcome::None);
        let expired = now + Duration::from_secs(10);
        assert_eq!(
            lifecycle.step(expired, true, false, CaptureOutcome::None),
            CaptureAction::Drop
        );
        assert_eq!(
            lifecycle.step(expired, true, false, CaptureOutcome::Failed),
            CaptureAction::Drop
        );
        assert_eq!(
            lifecycle.step(
                expired + Duration::from_millis(500),
                true,
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Idle
        );
        assert_eq!(
            lifecycle.step(
                expired + Duration::from_secs(1),
                true,
                true,
                CaptureOutcome::None
            ),
            CaptureAction::Start
        );
    }

    #[test]
    fn post_frame_tick_failures_keep_increasing_backoff() {
        let mut now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        lifecycle.step(now, true, true, CaptureOutcome::None);
        for seconds in [1, 2, 4, 8, 15] {
            assert_eq!(lifecycle.observe_frame(now, true), Ok(true));
            assert_eq!(
                lifecycle.finish_tick(now, Err("Respawn-Fakt fehlt".into())),
                Err("Respawn-Fakt fehlt".into())
            );
            assert!(!lifecycle.active);
            assert_eq!(lifecycle.delay_seconds, seconds);
            let retry = now + Duration::from_secs(seconds);
            assert_eq!(
                lifecycle.step(
                    retry - Duration::from_nanos(1),
                    true,
                    true,
                    CaptureOutcome::None
                ),
                CaptureAction::Idle
            );
            assert_eq!(
                lifecycle.step(retry, true, true, CaptureOutcome::None),
                CaptureAction::Start
            );
            now = retry;
        }
        assert_eq!(
            lifecycle.finish_tick(now, Ok(CaptureOutcome::Frame)),
            Ok(())
        );
        assert_eq!(lifecycle.delay_seconds, 0);
        assert!(lifecycle.retry_at.is_none());
    }

    #[test]
    fn incomplete_tick_does_not_start_capture_without_assets() {
        let mut lifecycle = CaptureLifecycle::default();
        assert_eq!(
            lifecycle.finish_tick(Instant::now(), Ok(CaptureOutcome::None)),
            Ok(())
        );
        assert!(!lifecycle.active);
        assert!(lifecycle.frame_watchdog.is_none());
    }

    #[test]
    fn unwanted_capture_drops_immediately_and_stays_parked() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        lifecycle.step(now, true, true, CaptureOutcome::None);
        assert_eq!(
            lifecycle.step(now, false, true, CaptureOutcome::None),
            CaptureAction::Drop
        );
        for seconds in 0..60 {
            assert_eq!(
                lifecycle.step(
                    now + Duration::from_secs(seconds),
                    false,
                    true,
                    CaptureOutcome::None
                ),
                CaptureAction::Idle
            );
        }
    }

    #[test]
    fn nine_foreground_losses_in_one_minute_start_only_once() {
        let now = Instant::now();
        let mut lifecycle = CaptureLifecycle::default();
        let mut starts = 0;
        let mut previous_foreground = true;
        let mut losses = 0;
        for tick in 0..360 {
            let elapsed = CV_TICK * tick;
            let seconds = elapsed.as_secs();
            let foreground = seconds >= 54 || seconds % 6 < 3;
            if previous_foreground && !foreground {
                losses += 1;
            }
            previous_foreground = foreground;
            match lifecycle.step(now + elapsed, true, foreground, CaptureOutcome::None) {
                CaptureAction::Start => starts += 1,
                CaptureAction::Drop => panic!("a short foreground loss must not rebuild capture"),
                CaptureAction::Keep | CaptureAction::Idle => {}
            }
        }
        assert_eq!(losses, 9);
        assert_eq!(starts, 1);
    }

    fn sighting(timestamp: f64, x: f64, y: f64) -> Sighting {
        Sighting {
            champion: "LeeSin".into(),
            x,
            y,
            confidence: 0.35,
            timestamp,
        }
    }
    fn live() -> Live {
        let now = Instant::now();
        let identity = Identity {
            id: 64,
            name: "LeeSin".into(),
        };
        Live {
            key: "fixture-session".into(),
            epoch: 1,
            game_time: 200.0,
            received: now,
            clock_changed: now,
            client: Rect {
                x: -1920,
                y: 0,
                width: 1920,
                height: 1080,
            },
            minimap: Rect {
                x: 1600,
                y: 760,
                width: 300,
                height: 300,
            },
            layout: "fixture-layout".into(),
            roster: vec![identity.clone()],
            jungler: identity,
            raw: Arc::new(Value::Null),
            patch: None,
            jungler_index: 0,
            master_revision: 1,
        }
    }
    #[test]
    fn status_never_invents_initial_mia_and_death_overrides_held_position() {
        let live = live();
        let mut observations = Observations::default();
        let mut facts = JunglerFacts::default();
        let unseen = observations.status(&live, &facts, 15, 100.0);
        assert!(!unseen.is_mia);
        assert_eq!(unseen.mia_duration, 0.0);
        assert!(unseen.location.is_none() && unseen.last_known_location.is_none());
        observations.record(sighting(100.0, 0.68, 0.693), 200.0, 15);
        let held = observations.status(&live, &facts, 15, 102.0);
        assert_eq!(
            held.location.as_deref(),
            Some(crate::jungle_map::nearest(0.68, 0.693).name)
        );
        let fading = observations.status(&live, &facts, 15, 102.001);
        assert!(fading.location.is_none() && !fading.is_mia);
        assert_eq!(fading.last_seen_at_game_time, Some(200.0));
        assert!(!observations.status(&live, &facts, 15, 114.999).is_mia);
        assert!(observations.status(&live, &facts, 15, 115.0).is_mia);
        facts.is_dead = true;
        facts.respawn_timer = 12.0;
        let dead = observations.status(&live, &facts, 15, 101.0);
        assert!(dead.is_dead && dead.location.is_none() && !dead.is_mia);
        assert_eq!(dead.respawn_seconds, Some(12.0));
    }
    #[test]
    fn reappearance_and_region_refire_use_inclusive_boundaries_without_queued_move() {
        let mut observations = Observations::default();
        observations.record(sighting(100.0, 0.68, 0.693), 200.0, 15);
        let first = observations.alert.clone().unwrap();
        assert_eq!(first.reason, "appeared");
        assert_eq!(first.unseen_s, 200.0);
        observations.record(sighting(101.0, 0.35, 0.32), 201.0, 15);
        assert_eq!(observations.alert.as_ref().unwrap().timestamp, 100.0);
        observations.record(sighting(103.0, 0.35, 0.32), 203.0, 15);
        assert_eq!(observations.alert.as_ref().unwrap().timestamp, 100.0);
        observations.record(sighting(104.0, 0.68, 0.693), 204.0, 15);
        assert_eq!(observations.alert.as_ref().unwrap().reason, "moved");
        assert_eq!(observations.alert.as_ref().unwrap().timestamp, 104.0);
        observations.record(sighting(119.0, 0.35, 0.32), 219.0, 15);
        let appeared = observations.alert.as_ref().unwrap();
        assert_eq!(appeared.reason, "appeared");
        assert_eq!(appeared.unseen_s, 15.0);
    }
    #[test]
    fn estimator_item_gold_uses_catalog_total_and_never_invents_unknown_item_zero() {
        let prices = std::collections::HashMap::from([(1001, 300), (2003, 50)]);
        let items = vec![
            serde_json::json!({"itemID":1001,"count":1,"price":999}),
            serde_json::json!({"itemID":2003,"count":3,"price":0}),
        ];
        assert_eq!(catalog_item_gold(&items, &prices), Some(450));
        assert_eq!(catalog_item_gold(&[], &prices), Some(0));
        assert_eq!(
            catalog_item_gold(
                &[serde_json::json!({"itemID":999999,"count":1,"price":0})],
                &prices
            ),
            None
        );
        assert_eq!(
            catalog_item_gold(&[serde_json::json!({"itemID":1001,"count":-1})], &prices),
            None
        );
        assert_eq!(
            catalog_item_gold(
                &[serde_json::json!({"itemID":1001,"count":i64::MAX})],
                &prices
            ),
            None
        );
        let mismatched = br#"{"version":"16.19.1","data":{"1001":{"gold":{"total":300}}}}"#;
        assert!(parse_item_prices(mismatched, "16.20.1").is_err());
    }
    #[test]
    fn item_price_and_hud_listing_parsers_keep_only_valid_entries() {
        let catalog = br#"{"version":"16.20.1","data":{"1001":{"gold":{"total":300}},"x":{"gold":{"total":1}},"2003":{"gold":{"total":-5}}}}"#;
        let prices = parse_item_prices(catalog, "16.20.1").unwrap();
        assert_eq!(prices, std::collections::HashMap::from([(1001, 300)]));
        let listing =
            r#"<a href="kayn_circle_0.png"><a href="Ahri_circle.png"><a href="notes.txt">"#;
        assert_eq!(
            hud_listing_names(listing),
            vec!["kayn_circle_0.png".to_string()]
        );
    }
    /// Without a game every failed live poll ends the game again. Only an end
    /// that clears something reaches the listeners; the repeats change nothing,
    /// not even the revision.
    #[tokio::test]
    async fn only_a_game_end_that_clears_something_is_published() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let seen = crate::host::fake::wire_shell(&app);
        let tracker = app.backend().jungle_tracker;
        on_game_end(&app);
        assert_eq!(get_jungle_tracker_snapshot(tracker).revision, 0);
        {
            let mut inner = tracker.inner.lock_recover();
            inner.snapshot.config.enabled = true;
            inner.clear("loading_icons", None);
            inner.snapshot.session_key = Some("fixture-session".into());
            inner.live = Some(Arc::new(live()));
        }
        for _ in 0..3 {
            on_game_end(&app);
        }
        crate::host::fake::settle().await;
        let published: Vec<Value> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|delivery| delivery.name == EVENT)
            .map(|delivery| serde_json::from_str(&delivery.payload).unwrap())
            .collect();
        assert_eq!(published.len(), 1, "one clear, then nothing: {published:?}");
        assert_eq!(published[0]["status"], "waiting_game");
        assert!(published[0]["sessionKey"].is_null());
        assert_eq!(get_jungle_tracker_snapshot(tracker).revision, 2);
        assert!(tracker.inner.lock_recover().live.is_none());
    }
    #[test]
    fn a_live_reply_one_poll_period_late_keeps_the_observer_bound() {
        let tracker = JungleTracker::default();
        let mut inner = tracker.inner.lock_recover();
        let aged = |age: Duration| {
            let mut reply = live();
            reply.received = Instant::now().checked_sub(age).unwrap();
            Some(Arc::new(reply))
        };
        // The poll starts a request every second counted from the previous
        // start; a reply that takes a whole second longer than the one before
        // arrives two seconds after it.
        inner.live = aged(Duration::from_secs(2));
        assert!(current_without_lock(&inner));
        inner.live = aged(LIVE_TTL + Duration::from_millis(1));
        assert!(!current_without_lock(&inner));
    }
    #[tokio::test]
    async fn minute_limit_gates_the_observer_publication_and_calibration() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let seen = crate::host::fake::wire_shell(&app);
        let control = app.backend().state.set_overlay_control(true);
        let tracker = app.backend().jungle_tracker;
        let generation = {
            let mut inner = tracker.inner.lock_recover();
            inner.snapshot.config.enabled = true;
            inner.snapshot.config.active_until_minute = Some(5);
            inner.snapshot.status = "tracking";
            let mut reply = live();
            reply.game_time = 300.0;
            reply.master_revision = control.revision;
            reply.epoch = inner.generation;
            inner.snapshot.game_time = Some(reply.game_time);
            inner.snapshot.session_key = Some(reply.key.clone());
            inner.calibration = Some(CalibrationContext {
                key: reply.key.clone(),
                layout: reply.layout.clone(),
                client: reply.client,
                flip: false,
                scale: 1.0,
                game_time: reply.game_time,
                received: reply.received,
                clock_changed: reply.clock_changed,
                generation: inner.generation,
                master_revision: control.revision,
            });
            inner.live = Some(Arc::new(reply));
            assert!(!current_without_lock(&inner));
            inner.generation
        };
        assert!(!current(&app, generation));
        let calibration = tracker.inner.lock_recover().calibration.clone().unwrap();
        assert!(!calibration_current(&app, &calibration));
        assert!(detect_jungle_tracker_calibration(app.clone())
            .await
            .is_err());
        update_time_limit(&app);
        update_time_limit(&app);
        crate::host::fake::settle().await;
        let snapshot = get_jungle_tracker_snapshot(tracker);
        assert_eq!(snapshot.status, "time_limit");
        assert!(
            snapshot.jungler.is_none()
                && snapshot.probability.is_none()
                && snapshot.sighting.is_none()
        );
        let published: Vec<Value> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|delivery| delivery.name == EVENT)
            .map(|delivery| serde_json::from_str(&delivery.payload).unwrap())
            .collect();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0]["status"], "time_limit");
        {
            let mut inner = tracker.inner.lock_recover();
            inner.snapshot.config.active_until_minute = Some(6);
            assert!(current_without_lock(&inner));
        }
        assert!(current(&app, generation));
        assert!(calibration_current(&app, &calibration));
        {
            let mut inner = tracker.inner.lock_recover();
            inner.snapshot.config.active_until_minute = None;
            Arc::make_mut(inner.live.as_mut().unwrap()).game_time = 7200.0;
            assert!(current_without_lock(&inner));
        }
        assert!(current(&app, generation));
    }

    #[tokio::test]
    async fn ingest_keeps_the_limit_status_even_when_the_clock_or_geometry_is_unavailable() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let control = app.backend().state.set_overlay_control(true);
        let tracker = app.backend().jungle_tracker;
        {
            let mut inner = tracker.inner.lock_recover();
            inner.snapshot.config.enabled = true;
            inner.snapshot.config.active_until_minute = Some(5);
            inner.clock = Some((
                "fixture-session".into(),
                300.0,
                Instant::now() - CLOCK_TTL - Duration::from_secs(1),
            ));
        }
        let raw = Arc::new(serde_json::json!({"gameData": {"gameTime": 300.0}}));
        for _ in 0..2 {
            let context = serde_json::json!({"sessionKey": "fixture-session", "overlayRevision": control.revision, "jungleTicket": poll_ticket(&app)});
            on_live(&app, &raw, &context);
            assert_eq!(get_jungle_tracker_snapshot(tracker).status, "time_limit");
        }
    }

    #[test]
    fn fractional_user_calibration_is_preserved_in_physical_pixel_rounding() {
        let rect =
            parse_rect(&serde_json::json!({"x":1600.5,"y":760.5,"width":300.5,"height":302.5}))
                .unwrap();
        assert_eq!(
            rect,
            Rect {
                x: 1600,
                y: 760,
                width: 300,
                height: 302
            }
        );
        assert!(valid_minimap(rect, live().client));
        assert!(
            parse_rect(&serde_json::json!({"x":1e100,"y":0,"width":300,"height":300})).is_none()
        );
    }

    #[test]
    fn observer_slot_is_single_flight_and_never_loses_a_wake() {
        let slot = ObserverSlot::default();
        assert!(slot.claim());
        assert!(!slot.claim(), "a running worker is not started twice");
        assert!(
            !slot.release_unless(|| true),
            "work that arrived before the exit check keeps the worker"
        );
        assert!(slot.running());
        assert!(slot.release_unless(|| false), "no work: the worker leaves");
        assert!(!slot.running());
        assert!(slot.claim(), "a later wake starts a fresh worker");
        {
            let _guard = slot.guard();
        }
        assert!(!slot.running(), "an abnormal exit frees the slot");
        assert!(slot.claim());
        slot.guard().disarm();
        assert!(
            slot.running(),
            "a disarmed guard leaves the slot to its owner"
        );
        assert_eq!(slot.claims(), 3);
    }

    /// Fixture of a complete live reply that binds the tracker: own team ORDER,
    /// five enemies with one jungler, a stored calibration for the layout.
    fn bindable(app: &Handle) -> (Arc<Value>, Value) {
        use serde_json::json;
        app.backend().storage.initialize_in_memory().unwrap();
        let layout = "11:Default:1920:1080:1000:1000:0";
        let calibration =
            json!({ layout: {"rect": {"x":1600,"y":760,"width":300,"height":300}} }).to_string();
        app.backend()
            .storage
            .with_connection(|connection| {
                connection
                    .execute(
                        "INSERT INTO app_state (key, value) VALUES (?1, ?2)",
                        [
                            companion_core::prefs::keys::MINIMAP_CALIBRATION_V1,
                            calibration.as_str(),
                        ],
                    )
                    .map_err(|error| error.to_string())?;
                Ok(())
            })
            .unwrap();
        let slugs = [
            "Ahri", "Lux", "Jinx", "Zed", "Ashe", "LeeSin", "Yone", "Vi", "Nami", "Teemo",
        ];
        {
            let mut map = app.backend().champions.write_recover();
            for (index, slug) in slugs.iter().enumerate() {
                map.insert(
                    index as i64 + 1,
                    crate::data_dragon::ChampInfo {
                        name: (*slug).into(),
                        slug: (*slug).into(),
                        ..Default::default()
                    },
                );
            }
        }
        let players: Vec<Value> = slugs
            .iter()
            .enumerate()
            .map(|(index, _)| {
                json!({
                    "riotId": format!("P{index}#EUW"),
                    "team": if index < 5 { "ORDER" } else { "CHAOS" },
                    "championId": index + 1,
                    "position": if index == 5 { "JUNGLE" } else { "MIDDLE" },
                    "respawnTimer": 0.0,
                    "isDead": false,
                    "items": [],
                    "scores": {"creepScore": 10},
                    "level": 5,
                })
            })
            .collect();
        let raw = Arc::new(json!({
            "activePlayer": {"riotId": "P0#EUW"},
            "allPlayers": players,
            "gameData": {"gameMode": "CLASSIC", "gameTime": 120.0, "mapTerrain": "Default"},
            "events": {"Events": []},
        }));
        let control = app.backend().state.overlay_snapshot();
        let context = json!({
            "mode": "RIFT", "mapId": 11, "sessionKey": "bind-1",
            "overlayRevision": control.revision,
            "jungleTicket": poll_ticket(app),
            "hud": {
                "gameClientRectPx": {"x":0,"y":0,"width":1920,"height":1080},
                "minimapScaleMilli": 1000, "globalScaleMilli": 1000, "flipMinimap": false,
            },
        });
        (raw, context)
    }

    #[tokio::test]
    async fn no_observer_starts_while_the_tracker_is_off_unbound_or_masked() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        app.backend().state.set_overlay_control(true);
        let (raw, context) = bindable(&app);
        let tracker = app.backend().jungle_tracker;
        // Opt-in off: the poll is ignored, nothing is claimed.
        on_live(&app, &raw, &context);
        assert_eq!(tracker.observer.claims(), 0, "opt-in off");
        // Loading the stored config and saving it with the opt-in on starts no
        // thread either; only a bound live reply does.
        tracker.inner.lock_recover().snapshot.config.enabled = true;
        let mut other_mode = context.clone();
        other_mode["mode"] = "ARAM".into();
        on_live(&app, &raw, &other_mode);
        assert_eq!(tracker.observer.claims(), 0, "unsupported mode never binds");
        let mut no_hud = context.clone();
        no_hud["hud"] = Value::Null;
        no_hud["jungleTicket"] = poll_ticket(&app).into();
        on_live(&app, &raw, &no_hud);
        assert_eq!(
            tracker.inner.lock_recover().snapshot.reason.as_deref(),
            Some("Physische Clientgeometrie fehlt"),
            "the reply was judged, not skipped by a stale ticket"
        );
        assert_eq!(
            tracker.observer.claims(),
            0,
            "without HUD data nothing binds"
        );
        // Master off: no wake even for a complete reply.
        let off = app.backend().state.set_overlay_control(false);
        let mut masked = context.clone();
        masked["overlayRevision"] = off.revision.into();
        on_live(&app, &raw, &masked);
        assert_eq!(tracker.observer.claims(), 0, "master off");
        assert!(!tracker.observer.running());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn the_observer_follows_the_live_binding_stops_and_wakes_again() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        app.backend().state.set_overlay_control(true);
        let (raw, context) = bindable(&app);
        let tracker = app.backend().jungle_tracker;
        tracker.inner.lock_recover().snapshot.config.enabled = true;
        on_live(&app, &raw, &context);
        assert!(
            tracker.inner.lock_recover().live.is_some(),
            "positive control: bound"
        );
        assert!(observer_wanted(&app));
        assert_eq!(tracker.observer.claims(), 1);
        // A second poll of the same binding reuses the worker.
        let mut again = context.clone();
        again["jungleTicket"] = poll_ticket(&app).into();
        on_live(&app, &raw, &again);
        assert_eq!(tracker.observer.claims(), 1, "single flight");
        // Stop (master off clears the binding): the thread ends itself.
        stop(&app);
        assert!(!observer_wanted(&app));
        tracker.observer.wait_idle();
        // Fast re-activation: the next bound poll starts a new worker.
        let mut next = context.clone();
        next["jungleTicket"] = poll_ticket(&app).into();
        on_live(&app, &raw, &next);
        assert_eq!(tracker.observer.claims(), 2, "woken again");
        stop(&app);
        tracker.observer.wait_idle();
    }

    #[tokio::test]
    async fn observer_demand_requires_master_opt_in_fresh_binding_and_no_minute_limit() {
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let control = app.backend().state.set_overlay_control(true);
        let tracker = app.backend().jungle_tracker;
        assert!(!observer_wanted(&app), "nothing bound");
        {
            let mut inner = tracker.inner.lock_recover();
            inner.snapshot.config.enabled = true;
            let mut reply = live();
            reply.master_revision = control.revision;
            inner.live = Some(Arc::new(reply));
        }
        assert!(observer_wanted(&app), "positive control");
        tracker
            .inner
            .lock_recover()
            .snapshot
            .config
            .active_until_minute = Some(5);
        assert!(observer_wanted(&app), "200 s is inside a five minute limit");
        tracker
            .inner
            .lock_recover()
            .snapshot
            .config
            .active_until_minute = Some(3);
        assert!(!observer_wanted(&app), "200 s is past a three minute limit");
        tracker
            .inner
            .lock_recover()
            .snapshot
            .config
            .active_until_minute = None;
        app.backend().state.set_overlay_control(false);
        assert!(!observer_wanted(&app), "master off");
        app.backend().state.set_overlay_control(true);
        assert!(
            !observer_wanted(&app),
            "a binding of the old master revision is not wanted"
        );
        tracker.inner.lock_recover().snapshot.config.enabled = false;
        assert!(!observer_wanted(&app), "opt-in off");
    }
}

#[cfg(not(windows))]
fn observe_loop(app: Handle) {
    let generation = app.backend().jungle_tracker.inner.lock_recover().generation;
    // The slot stays claimed: without capture there is nothing to retry, so
    // later bindings must not spawn this status-only thread again.
    set_status(
        &app,
        generation,
        "unavailable",
        Some("Windows Graphics Capture ist auf diesem System nicht verfügbar".into()),
    );
}
