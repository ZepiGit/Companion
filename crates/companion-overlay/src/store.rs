//! Overlay state built from the events contract.md section 3 lists.
//!
//! `apply` is pure: the caller hands in the event and the receipt time, and
//! the store records both; the receipt time is read off
//! [`OverlayState::evidence_now`]. The one thing it times itself is the
//! loadscreen page's render, see [`PageClock`]. Storage values live in the `PrefStore`
//! from `companion_core::prefs`; the master switch follows the revision rule of
//! `companion_core::overlay_control`.

use std::collections::BTreeSet;
use std::fmt;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use companion_core::items::ItemDb;
use companion_core::overlay::augments::Controller;
use companion_core::overlay::callouts::Callouts;
use companion_core::overlay::jungle_route::{
    Controller as RouteController, Gates as RouteGates, RequestId, RouteRequest,
    Snapshot as RouteSnapshot,
};
use companion_core::overlay::jungler_page::{
    Clocks as JunglerClocks, Env as JunglerEnv, HydrationId, IconLookup, Page as JunglerPage,
    Source as JunglerSource, CLOCK_RESOLUTION_MS,
};
use companion_core::overlay::loadscreen::{
    Calibration, Controller as LoadscreenController, Env as LoadscreenEnv, FieldSwitches,
};
use companion_core::overlay::minimap_layer::{
    BridgePublisher, Calibrations, MinimapController, Origin,
};
use companion_core::overlay::minimap_tool::{CalibrationTool, DURATION_KEY};
use companion_core::overlay::next_buy::press_build_hotkey;
use companion_core::overlay::profiles::{
    EffectiveLayout, LiveContextRef, ProfileSession, ProfileSessionUpdate, ProfileTarget,
    Resolution, PROFILES_KEY,
};
use companion_core::overlay::timeline::clock_ran_backwards;
use companion_core::overlay::wards::{self, WardState, WardTick};
use companion_core::overlay_control::OverlayControl;
use companion_core::prefs::{keys, Mutation, OverlayHold, PrefStore, RemoteChange, WriteTicket};
use companion_ipc::events::{AppEvent, EventName};
use companion_ipc::payloads::{GlobalKeyPayload, LocalePayload, MoveModePayload};
use serde::Deserialize;
use serde_json::Value;

use crate::gate::{self, Panel};
use crate::hydration::Snapshot;
use crate::speech::{Silent, Speaker, SpeakerHandle};
use crate::window::LOADSCREEN_INITIAL_SIZE;

/// A moment at which the page drew: on the monotonic clock, which orders draws,
/// and the wall clock read at that moment, which rates the cards. The wall
/// clock can step back, so it never orders anything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RedrawStamp {
    pub at: Duration,
    pub wall_ms: f64,
}

/// One received event plus the time the caller says it arrived, on the line
/// of [`OverlayState::evidence_now`].
#[derive(Clone, Debug, PartialEq)]
pub struct Received<T> {
    pub value: T,
    pub received_at: Duration,
}

impl<T> Received<T> {
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn received_at(&self) -> Duration {
        self.received_at
    }
}

/// A payload the shell keeps as JSON only: the panels read their own views
/// out of [`Parsed::raw`], and there is no typed copy next to it.
#[derive(Clone, Debug, PartialEq)]
pub struct RawPayload;

/// Typed view of an event the shell itself reads. A payload that does not
/// match the type stays `None` in the fields; `raw` always holds what arrived.
/// The typed payload is read once while parsing and not kept: the fields
/// above are the only view the shell reads, so storing a second copy next
/// to `raw` would only duplicate what arrived.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed<T> {
    pub raw: Arc<Value>,
    pub locale: Option<String>,
    pub on: Option<bool>,
    marker: PhantomData<T>,
}

impl<T> Parsed<T> {
    fn blank(raw: Value) -> Self {
        Self {
            raw: Arc::new(raw),
            locale: None,
            on: None,
            marker: PhantomData,
        }
    }
}

impl Parsed<LocalePayload> {
    fn parse(raw: Value) -> Self {
        let mut parsed = Self::blank(raw);
        parsed.locale = LocalePayload::deserialize(parsed.raw.as_ref())
            .ok()
            .map(|payload| payload.locale);
        parsed
    }
}

impl Parsed<MoveModePayload> {
    fn parse(raw: Value) -> Self {
        let mut parsed = Self::blank(raw);
        parsed.on = MoveModePayload::deserialize(parsed.raw.as_ref())
            .ok()
            .map(|payload| payload.on);
        parsed
    }
}

impl Parsed<RawPayload> {
    fn parse(raw: Value) -> Self {
        Self::blank(raw)
    }
}

/// One origin for both preview clocks. The first read, from either clock,
/// samples `now` into the cell; every later read is seconds after that
/// sample. Building the pair does not read it, so the seconds spent opening
/// the window are not part of an evidence lifetime.
///
/// The source is injectable. Production reads `Instant::now`; a harness
/// reads a clock it moves by hand, including across the gap between
/// construction and the first frame. The cell stays a `OnceLock` because
/// the sample is that first read, not a value known when the anchor is built.
#[derive(Clone)]
pub struct FrameAnchor {
    now: Arc<dyn Fn() -> Instant + Send + Sync>,
    origin: Arc<OnceLock<Instant>>,
}

impl FrameAnchor {
    /// An anchor whose first read samples `now`.
    pub fn new(now: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        Self {
            now: Arc::new(now),
            origin: Arc::new(OnceLock::new()),
        }
    }

    /// Seconds since the first read. That read is the origin of both clocks
    /// that share this anchor; a source that moved backwards reports zero.
    fn elapsed_secs(&self) -> f64 {
        let origin = *self.origin.get_or_init(|| (self.now)());
        (self.now)().saturating_duration_since(origin).as_secs_f64()
    }
}

/// The monotonic clock of the overlay process: seconds on one line that both
/// the thread applying events (the loadscreen page renders there, receipts are
/// stamped there) and the frame painting the window read. Neither the Unix
/// epoch nor egui's `input.time` (seconds since its own start) is that line,
/// and the fly-in has to be measured from the render to the paint just as the
/// age of evidence from its receipt to the frame.
#[derive(Clone)]
pub struct PageClock(Arc<dyn Fn() -> f64 + Send + Sync>);

impl PageClock {
    /// Seconds since the first read of this clock in the process. Pipe thread
    /// and frame share that one origin; a fresh anchor per store would make
    /// a receipt and the frame that judges it disagree.
    pub fn monotonic() -> Self {
        static START: OnceLock<Instant> = OnceLock::new();
        Self::from_fn(|| START.get_or_init(Instant::now).elapsed().as_secs_f64())
    }

    /// Seconds since the anchor's origin. The wall clock of the same anchor
    /// starts at that same read.
    pub fn anchored(anchor: FrameAnchor) -> Self {
        Self::from_fn(move || anchor.elapsed_secs())
    }

    /// Any source of seconds; tests use it to move time by hand.
    pub fn from_fn(now: impl Fn() -> f64 + Send + Sync + 'static) -> Self {
        Self(Arc::new(now))
    }

    pub fn now(&self) -> f64 {
        (self.0)()
    }
}

impl fmt::Debug for PageClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PageClock")
    }
}

/// `Date.now()` in milliseconds: the wall clock the Unix half of the evidence
/// check reads (ui/overlay.js:954). A payload's `observedAtUnixMs` is on this
/// line; the monotonic age never is, so the two are kept apart.
#[derive(Clone)]
pub struct WallClock(Arc<dyn Fn() -> f64 + Send + Sync>);

impl WallClock {
    /// Milliseconds since the Unix epoch, from the system clock.
    pub fn system() -> Self {
        Self::from_fn(unix_now_ms)
    }

    /// Milliseconds on the same first read as `anchor`'s monotonic line.
    /// `baseline` is sampled once, on that read, and later reads add the
    /// anchor's elapsed seconds. A wall clock stepped between construction and
    /// the first frame therefore does not move the evidence stamps.
    pub fn anchored(
        anchor: FrameAnchor,
        baseline: impl Fn() -> f64 + Send + Sync + 'static,
    ) -> Self {
        let baseline = Arc::new(baseline);
        let taken = Arc::new(OnceLock::new());
        Self::from_fn(move || {
            let elapsed = anchor.elapsed_secs();
            let base = *taken.get_or_init(|| baseline());
            base + elapsed * 1000.0
        })
    }

    /// Any source of milliseconds; tests use it to move time by hand.
    pub fn from_fn(now: impl Fn() -> f64 + Send + Sync + 'static) -> Self {
        Self(Arc::new(now))
    }

    pub fn now_ms(&self) -> f64 {
        (self.0)()
    }
}

impl fmt::Debug for WallClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WallClock")
    }
}

pub(crate) fn unix_now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_millis() as f64)
}

/// A number no state of this process had before. Every new state and every
/// change of one takes the next, so two states with the same revision are
/// copies of each other and a frame may keep the copy it already has.
fn next_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A stored pref read as a typed value. It is parsed again only when the
/// stored text differs from the one of the last read: a frame asks the gate
/// of every panel, and each of them reads the hold config.
/// The stored text of the last read and its parsed value.
type CachedParse<T> = Option<(Option<String>, Arc<T>)>;

#[derive(Clone)]
struct PrefCache<T> {
    // Shared between a state and its frame copies: the cached parse is a
    // pure function of the stored text, so a copy may reuse it instead of
    // locking and cloning the slot for every cache on every clone.
    slot: Arc<Mutex<CachedParse<T>>>,
}

impl<T> PrefCache<T> {
    fn new() -> Self {
        Self {
            slot: Arc::new(Mutex::new(None)),
        }
    }

    /// The value of `raw`, the text stored now. `parse` runs for a text the
    /// cache has not seen last.
    fn get(&self, raw: Option<&str>, parse: impl FnOnce() -> T) -> Arc<T> {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((text, value)) = &*slot {
            if text.as_deref() == raw {
                return Arc::clone(value);
            }
        }
        let value = Arc::new(parse());
        *slot = Some((raw.map(str::to_owned), Arc::clone(&value)));
        value
    }
}

impl<T> fmt::Debug for PrefCache<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrefCache")
    }
}

/// The overlay's view of the world. One field per event the overlay window
/// consumes, each carrying the receipt time of the last accepted event.
#[derive(Clone, Debug)]
pub struct OverlayState {
    /// See [`revision`](Self::revision).
    revision: u64,
    live: Option<Received<Parsed<RawPayload>>>,
    locale: Option<Received<Parsed<LocalePayload>>>,
    relic_timers: Option<Received<Parsed<RawPayload>>>,
    /// Highest `relic-timers` revision accepted so far (`relicHighwater`).
    relic_highwater: Option<u64>,
    /// The number of the newest `get_relic_timers_snapshot` call once the
    /// relic consumer listens (`relicHydration`); only its answer counts.
    relic_hydration: Option<u64>,
    /// The snapshot calls the consumers want sent, oldest first.
    snapshot_requests: Vec<Snapshot>,
    scoreboard_geometry: Option<crate::panels::item_diff_scoreboard::Geometry>,
    jungle_tracker: Option<Received<Parsed<RawPayload>>>,
    /// The latest snapshot the augment consumer accepted, with its receipt.
    /// One it dropped (an older revision, an ended generation) leaves both
    /// as they were, like the deadlines the script keeps.
    augment_selection: Option<Received<Parsed<RawPayload>>>,
    /// How long that snapshot was in transit before it was received: zero
    /// for an event, the time the call took for the answer of
    /// `get_augment_selection_snapshot`. Its lifetimes are shorter by it.
    augment_transport: Duration,
    /// The consumer of that stream: the offer on screen and its ratings.
    augments: Arc<Controller>,
    /// The last event after which the page draws the augment plates again.
    /// The page rates the cards when it draws, so a frame between two draws
    /// keeps the decision of the last.
    augment_redraw: Option<RedrawStamp>,
    /// Whether the overlay window is shown (the host's `Window` messages).
    window_visible: bool,
    repaint_context: Option<egui::Context>,
    /// The host pipe reached EOF. The frame closes the window.
    host_eof: bool,
    move_mode: Option<Received<Parsed<MoveModePayload>>>,
    /// Whether the latest `live` payload carried a game clock that ran
    /// backwards against the one before it. The page decides this when the
    /// event arrives, so it is kept with the payload and not recomputed from
    /// whatever two payloads a frame happens to see.
    live_clock_backwards: bool,
    /// Shared with the frame copies; written through `Arc::make_mut`.
    prefs: Arc<PrefStore>,
    control: OverlayControl,
    /// The loadscreen page: generation/revision rule, last accepted snapshot
    /// and the renders its events cause.
    loadscreen: Arc<LoadscreenController>,
    /// The window's size as a frame last saw it; none until the first frame.
    loadscreen_view: Option<(f64, f64)>,
    /// Whether the host shows the loadscreen window (its `Window` messages).
    /// It starts hidden and the host's first message decides.
    loadscreen_shown: bool,
    /// The one monotonic line of the process. The loadscreen page renders on
    /// it, event receipts are stamped on it ([`evidence_now`](Self::evidence_now))
    /// and the frame judges evidence age on it.
    page_clock: PageClock,
    wall_clock: WallClock,
    down_keys: BTreeSet<String>,
    /// The control ward counter, folded from every `live` tick when it
    /// arrives (ui/overlay.js:749): a tick between two frames still counts.
    wards: WardState,
    /// The minimap marker controller, which observes every `live` payload
    /// when it arrives (ui/overlay.js:750) and keeps the manual camps.
    minimap: MinimapController,
    /// The calibration tool; its draft follows the layout key of each `live`
    /// payload as it arrives.
    minimap_tool: CalibrationTool,
    /// The last bridge frame that went out (`lastNativeMinimapFrame`).
    minimap_publisher: BridgePublisher,
    /// When the next render of the minimap view is due without an event:
    /// the expiry of the live or relic evidence (`scheduleEvidenceExpiry`).
    minimap_expiry: Option<Duration>,
    /// The static jungle route: asked for once per session, observed at every
    /// `live` tick, whatever the window shows.
    jungle_route: Arc<RouteController>,
    /// Routes the controller wants from the host and nobody has taken yet.
    route_requests: Vec<RouteRequest>,
    /// The enemy jungler: the tracker's snapshots, the card and the layer
    /// the page keeps, rendered at the page's own moments.
    jungler: Arc<JunglerPage>,
    /// Where the window sits on the desktop, as the frames report it.
    window_origin: Option<Origin>,
    /// The system asks for reduced motion.
    system_reduced_motion: bool,
    /// The voice callouts (`createSpeech`): the alerts already handled and
    /// the engine's state.
    callouts: Callouts,
    /// The engine that speaks them; none where the system has none.
    speaker: Option<SpeakerHandle>,
    /// The catalogue's champion icons, as the page asks for them when it
    /// builds the card.
    icon_lookup: IconLookup,
    /// The prefs the shell reads several times a frame, parsed once per
    /// stored value.
    hold: PrefCache<OverlayHold>,
    relic_switch: PrefCache<Option<bool>>,
    panel_positions: PrefCache<serde_json::Map<String, Value>>,
    calibrations: PrefCache<Calibrations>,
    /// The adaptive-profile guard: accepts each live snapshot with the
    /// stored `overlayProfiles_v1` document and caches the resolution per
    /// `(sessionKey, contextGeneration, mode, role, document)`.
    profile_session: ProfileSession,
    /// The resolution the shell paints from: the session's last accepted
    /// one, frozen while move mode runs.
    profile_resolution: Resolution,
    /// The move-mode freeze: the profile target and the document string as
    /// they stood when the mode began. Kept until the shell ends any held drag.
    move_freeze: Option<MoveFreeze>,
    /// A live snapshot broke the session (or changed target) while a drag
    /// ran: the shell discards the drag instead of saving it.
    drag_invalidated: bool,
    /// Revision issued by our one pending drop. A conflict stays pending
    /// until the winning value is known, not just until rollback.
    pending_profile_revision: Option<u64>,
    /// Only the pipe owns subscriptions. Replays explicitly drive their controllers.
    consumers: Option<Consumers>,
    mode: String,
    jungler_switch: PrefCache<bool>,
    augment_request: Option<Duration>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Consumers {
    jungler: bool,
    relics: bool,
    augments: bool,
    route: bool,
    wards: bool,
    minimap: bool,
}

/// What a native drop may write, frozen when move mode began.
#[derive(Clone, Debug, PartialEq)]
struct MoveFreeze {
    /// Successful drops update only this context, even if a new live
    /// snapshot arrived while waiting for the host.
    context: LiveContextRef,
    target: Option<ProfileTarget>,
    /// The stored document at move-mode start, the revision the freeze
    /// was resolved from.
    document_raw: Option<String>,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayState {
    /// Empty state. The pref store uses the overlay window's source id, so an
    /// echo of its own `storage_set` is ignored the way `ui/storage.js` ignores it.
    pub fn new() -> Self {
        Self {
            revision: next_revision(),
            live: None,
            locale: None,
            relic_timers: None,
            relic_highwater: None,
            relic_hydration: None,
            snapshot_requests: Vec::new(),
            scoreboard_geometry: None,
            jungle_tracker: None,
            augment_selection: None,
            augment_transport: Duration::ZERO,
            // `create({ enabled: overlaysAllowed() })` before the master
            // switch is known (ui/overlay.js:807).
            augments: Arc::new(Controller::new(false)),
            augment_redraw: None,
            window_visible: true,
            repaint_context: None,
            host_eof: false,
            move_mode: None,
            live_clock_backwards: false,
            prefs: Arc::new(PrefStore::new("overlay")),
            control: OverlayControl::new(),
            loadscreen: Arc::new(LoadscreenController::new()),
            loadscreen_view: None,
            loadscreen_shown: false,
            page_clock: PageClock::monotonic(),
            wall_clock: WallClock::system(),
            down_keys: BTreeSet::new(),
            wards: WardState::default(),
            minimap: MinimapController::new(),
            minimap_tool: CalibrationTool::new(),
            minimap_publisher: BridgePublisher::default(),
            minimap_expiry: None,
            jungle_route: Arc::new(RouteController::new()),
            route_requests: Vec::new(),
            jungler: Arc::new(JunglerPage::new()),
            window_origin: None,
            system_reduced_motion: false,
            callouts: Callouts::new(true),
            speaker: Some(SpeakerHandle(Arc::new(Silent))),
            icon_lookup: IconLookup::default(),
            hold: PrefCache::new(),
            relic_switch: PrefCache::new(),
            panel_positions: PrefCache::new(),
            calibrations: PrefCache::new(),
            profile_session: ProfileSession::new(),
            profile_resolution: Resolution::base(),
            move_freeze: None,
            drag_invalidated: false,
            pending_profile_revision: None,
            consumers: None,
            mode: String::new(),
            jungler_switch: PrefCache::new(),
            augment_request: None,
        }
    }

    /// Changes whenever the state may have changed, and differs between states
    /// built apart; a clone keeps it. A frame that already holds a copy with
    /// this revision has nothing to copy. Every method that takes `&mut self`
    /// moves it on, those a frame calls without anything to do excepted.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        self.revision = next_revision();
    }

    /// Replaces the monotonic clock: the one the loadscreen page renders on
    /// and evidence age is judged on.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_page_clock(mut self, clock: PageClock) -> Self {
        self.touch();
        self.page_clock = clock;
        self
    }

    /// Replaces the wall clock the Unix half of the evidence check reads.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_wall_clock(mut self, clock: WallClock) -> Self {
        self.touch();
        self.wall_clock = clock;
        self
    }

    /// Starts both clocks at the sources the first frame brings. The preview
    /// calls this once, at that frame, so a receipt and both evidence ages
    /// share the moment the window can paint.
    pub fn set_clocks(&mut self, page: PageClock, wall: WallClock) {
        self.touch();
        self.page_clock = page;
        self.wall_clock = wall;
    }

    /// Now on the line that receipts are stamped on and evidence age is
    /// compared on. A pipe thread and the frame read the same clock, which
    /// neither the Unix epoch nor egui's `input.time` (seconds since its own
    /// start) is for both.
    pub fn evidence_now(&self) -> Duration {
        Duration::try_from_secs_f64(self.page_clock.now()).unwrap_or_default()
    }

    /// Now on the wall clock, in Unix milliseconds.
    pub fn wall_now_ms(&self) -> f64 {
        self.wall_clock.now_ms()
    }

    /// Records `event` as received at `now`. Events the overlay does not
    /// consume are ignored. Same inputs, same store, up to the page clock.
    ///
    /// No item table is known here, so a build hotkey does nothing, as in the
    /// JS before `LolData.items` exists. The pipe loop uses
    /// [`apply_with`](Self::apply_with).
    pub fn apply(&mut self, event: &AppEvent, now: Duration) {
        // Without a table no press writes anything, so nothing is dropped here.
        let _ = self.apply_with(event, now, None);
    }

    /// [`apply`](Self::apply) with the item table of this moment, for the
    /// events in the order they arrive. A `global-key` press runs the build
    /// hotkey of ui/main.js:5886 right here, against the live payload, the
    /// stored bindings and the target exactly as the events before it left
    /// them: the JS handler runs at the event, not at the next frame. The
    /// target and mode it sets are in the prefs when this returns, so the next
    /// event sees them; the returned mutations are what the caller hands to
    /// its write chain, in order, under the lock that guards this store.
    #[must_use = "the returned writes still have to leave through the write chain"]
    pub fn apply_with(
        &mut self,
        event: &AppEvent,
        now: Duration,
        items: Option<&ItemDb>,
    ) -> Vec<Mutation> {
        if let Some(active) = self.consumers {
            let needed = match event.name {
                EventName::JungleTracker => active.jungler,
                EventName::RelicTimers => active.relics,
                EventName::AugmentSelection => active.augments,
                EventName::ScoreboardGeometry => self.panel_demand(Panel::ItemDiff),
                _ => true,
            };
            if !needed {
                return Vec::new();
            }
        }
        self.touch();
        let raw = serde_json::from_str::<Value>(event.payload.get()).unwrap_or(Value::Null);
        let mut writes = Vec::new();
        match event.name {
            EventName::Live => {
                // ui/overlay.js:746 — judged against the payload this one
                // replaces, before it is replaced.
                self.live_clock_backwards = clock_ran_backwards(
                    self.live.as_ref().map(|live| live.value.raw.as_ref()),
                    Some(&raw),
                );
                let session_changed = self.live.as_ref().is_some_and(|last| {
                    last.value.raw["sessionKey"] != raw["sessionKey"]
                        || last.value.raw["gameId"] != raw["gameId"]
                });
                self.accept_profiles(&raw);
                if !self.managed() {
                    self.observe_wards(&raw);
                    self.observe_minimap(&raw);
                }
                self.live = Some(received(Parsed::<RawPayload>::parse(raw), now));
                if self.managed() {
                    self.sync_consumers(true, session_changed);
                } else {
                    self.observe_jungle_route(now);
                }
                // `renderAllPanels`, which a hidden window skips
                // (ui/overlay.js:766).
                if self.window_visible {
                    self.render_jungler(now);
                }
            }
            EventName::ScoreboardGeometry => {
                self.scoreboard_geometry = serde_json::from_value(raw).ok();
            }
            EventName::Locale => {
                self.locale = Some(received(Parsed::<LocalePayload>::parse(raw), now))
            }
            EventName::RelicTimers => self.apply_relic_timers(raw, now),
            EventName::JungleTracker => {
                // The controller takes a snapshot of a newer revision and the
                // page renders for it (`controller.onChange(renderJungle)`).
                let env = self.jungler_env();
                let clocks = self.jungler_clocks(now);
                if Arc::make_mut(&mut self.jungler).accept(&raw, &env, clocks) {
                    // `controller.onSnapshot`: the speech considers every
                    // snapshot the controller takes.
                    self.consider_callout(JunglerSource::Event, now);
                }
                self.jungle_tracker = Some(received(Parsed::<RawPayload>::parse(raw), now));
            }
            EventName::AugmentSelection => {
                // ui/overlay.js:901 — the listener hands the event to the
                // consumer, which keeps the offer and its own deadlines; its
                // receipt is only renewed by a snapshot the consumer takes.
                if Arc::make_mut(&mut self.augments).accept(&raw, millis(now), 0.0) {
                    self.augment_selection = Some(received(Parsed::<RawPayload>::parse(raw), now));
                    self.augment_transport = Duration::ZERO;
                    self.redraw_augments();
                }
            }
            EventName::MoveMode => {
                // Move mode freezes the profile target and document
                // revision it began with: a drop writes into that target
                // only, and a context change meanwhile discards the drag
                // instead of switching underneath it.
                let was_moving = self.moving();
                self.move_mode = Some(received(Parsed::<MoveModePayload>::parse(raw), now));
                if self.moving() && !was_moving {
                    // A second entry before the next frame cannot inherit a press.
                    self.drag_invalidated |= self.move_freeze.is_some();
                    self.move_freeze = Some(MoveFreeze {
                        context: self.profile_context(),
                        target: self.profile_resolution.active_target,
                        document_raw: self.prefs.get(PROFILES_KEY).map(str::to_owned),
                    });
                }
                // Keep the frozen target through the first frame after exit so
                // an open drag resolves against the document it started from.
                // The shell clears it after the explicit end-drag step.
                self.sync_consumers(self.moving() && !was_moving, false);
                // The handler re-reads the window's origin, which draws.
                self.redraw_augments();
                // Entering the mode renders the jungler once, which hides the
                // layer and stops the card's timers; leaving it renders
                // every panel again (ui/overlay.js:244-277).
                self.render_jungler(now);
            }
            EventName::OverlayControl => self.apply_overlay_control(raw),
            EventName::GlobalKey => writes = self.apply_global_key(raw, now, items),
            EventName::LoadingScreen => {
                // The revision rule decides what the window paints. An
                // accepted snapshot is rendered now, as `receive` does in
                // the page, and not when the window next paints.
                if Arc::make_mut(&mut self.loadscreen).receive(&raw) {
                    self.render_loadscreen();
                }
            }
            EventName::AppStorageChanged => self.apply_storage(raw, now),
            // status, gameflow, summoner and the rest go to the main window.
            _ => {}
        }
        writes
    }

    /// Applies the `get_overlay_control` reply through the revision rule, so a
    /// stale snapshot cannot override an event that arrived first.
    pub fn apply_control_snapshot(&mut self, value: &Value) {
        self.touch();
        let _ = self.accept_control(value);
    }

    /// `overlayControl.accept` plus the page's `onChange(render)`: every
    /// notification renders the page, even one that leaves the switch as it
    /// was.
    fn accept_control(&mut self, value: &Value) -> bool {
        let notifications = self.control.emissions();
        let accepted = self.control.accept(value);
        if self.control.emissions() != notifications {
            // ui/overlay.js:913-916 — a notification that leaves the overlays
            // off ends move mode and forgets the held keys; switching back on
            // starts with neither, until a new edge or move-mode event.
            if !self.control.is_enabled() {
                self.down_keys.clear();
                if let Some(mode) = &mut self.move_mode {
                    mode.value.on = Some(false);
                }
            }
            self.render_loadscreen();
            // ui/overlay.js:910-922 — every notification of the master switch
            // tells the augment consumer; only a known state is authoritative.
            Arc::make_mut(&mut self.augments)
                .set_enabled(self.control.is_enabled(), self.control.get().is_some());
            // A master change clears the route and its generation at once;
            // switching on starts without a live tick (ui/overlay.js:923).
            if self.managed() {
                self.sync_consumers(false, false);
            } else {
                self.observe_jungle_route(self.evidence_now());
            }
            // `renderAllPanels` and `applyHoldVisibility` of the handler.
            self.render_jungler(self.evidence_now());
            self.redraw_augments();
        }
        accepted
    }

    /// What the page reads when it renders the jungler: the master switch,
    /// the panel's hold (`data-holdhidden`), move mode, the window's origin,
    /// whether animations run and the speech engine.
    fn jungler_env(&self) -> JunglerEnv {
        let config = gate::hold_for(&self.hold(), Panel::Jungler);
        JunglerEnv {
            lang: companion_core::i18n::ui_lang(&self.prefs),
            allowed: self.overlays_allowed(),
            hold_open: gate::hold_allows(&config, &self.down_keys),
            moving: self.moving(),
            origin: self.window_origin,
            animates: self.animates(),
            speech: self.callouts.state().clone(),
            icon: self.icon_lookup.clone(),
        }
    }

    /// Whether animations run: `html.no-anim` is not set (`uiAnim_v1` is not
    /// `"0"`) and the system does not ask for reduced motion.
    pub fn animates(&self) -> bool {
        self.prefs.get(keys::UI_ANIM_V1) != Some("0") && !self.system_reduced_motion
    }

    fn jungler_clocks(&self, now: Duration) -> JunglerClocks {
        JunglerClocks {
            wall_ms: self.wall_now_ms(),
            mono_ms: millis(now),
        }
    }

    /// `renderJungle()`: the card and the layer, as the page does at the
    /// events that render them.
    fn render_jungler(&mut self, now: Duration) {
        if self.consumers.is_some_and(|active| !active.jungler) {
            return;
        }
        let env = self.jungler_env();
        let clocks = self.jungler_clocks(now);
        Arc::make_mut(&mut self.jungler).render(&env, clocks);
    }

    /// `junglePanel.render()`, which `applyHoldVisibility` calls and the
    /// move-mode handler does not.
    fn render_jungler_panel(&mut self, now: Duration) {
        if self.consumers.is_some_and(|active| !active.jungler) {
            return;
        }
        let env = self.jungler_env();
        let clocks = self.jungler_clocks(now);
        Arc::make_mut(&mut self.jungler).render_panel(&env, clocks);
    }

    /// The enemy jungler as the page keeps it.
    pub fn jungler(&self) -> &JunglerPage {
        &self.jungler
    }

    /// A frame of the window: the timers of the card and the layer that are
    /// due run, each at its own moment, and a fade that is due draws. A frame
    /// with nothing due leaves the state as it is.
    pub fn run_jungler(&mut self, now: Duration) {
        if self.consumers.is_some_and(|active| !active.jungler) {
            return;
        }
        let clocks = self.jungler_clocks(now);
        let due = |at: Option<f64>| at.is_some_and(|at| at <= clocks.mono_ms + CLOCK_RESOLUTION_MS);
        if due(self.jungler.next_timer_ms()) {
            self.touch();
            let env = self.jungler_env();
            Arc::make_mut(&mut self.jungler).run_timers(&env, clocks);
        }
        if due(self.jungler.next_frame_ms(clocks.mono_ms)) {
            self.touch();
            Arc::make_mut(&mut self.jungler).frame(clocks.mono_ms);
        }
    }

    /// When the jungler next has something to do without an event. The frame
    /// is asked for a millisecond after the moment: a frame that lands a hair
    /// before it finds nothing due and would only ask again.
    pub fn jungler_wake(&self, now: Duration) -> Option<Duration> {
        let now_ms = millis(now);
        let timer = self.jungler.next_timer_ms();
        let frame = self.jungler.next_frame_ms(now_ms);
        let due = [timer, frame].into_iter().flatten().reduce(f64::min)?;
        Some(wake_after(due, now))
    }

    /// Snapshot retries still need the host while the window is hidden.
    pub(crate) fn jungler_retry_wake(&self, now: Duration) -> Option<Duration> {
        let due = self.jungler.next_retry_ms()?;
        Some(wake_after(due, now))
    }

    /// How the catalogue names the icon of a champion. The page asks when it
    /// builds the card, and the card keeps the answer until its next render
    /// (a catalogue that completes later does not render this panel).
    pub fn set_icon_lookup(&mut self, lookup: IconLookup) {
        if !self.icon_lookup.is_same(&lookup) {
            self.touch();
            self.icon_lookup = lookup;
        }
    }

    /// The tracker starts listening and wants its snapshot from the host.
    pub fn connect_jungler(&mut self) {
        self.touch();
        Arc::make_mut(&mut self.jungler).connect();
    }

    /// The snapshot requests the tracker wants sent, oldest first.
    #[must_use = "a request that is not sent leaves the tracker without a snapshot"]
    pub fn take_jungler_requests(&mut self) -> Vec<HydrationId> {
        if self.consumers.is_some_and(|active| !active.jungler) || !self.jungler.request_pending() {
            return Vec::new();
        }
        let requests: Vec<HydrationId> = Arc::make_mut(&mut self.jungler)
            .take_request()
            .into_iter()
            .collect();
        if !requests.is_empty() {
            self.touch();
        }
        requests
    }

    /// The host's answer to a snapshot request; an error text is a failed call.
    pub fn commit_jungler_snapshot(&mut self, id: HydrationId, answer: Result<Value, String>) {
        if self.consumers.is_some_and(|active| !active.jungler) {
            return;
        }
        self.touch();
        let now = self.evidence_now();
        let env = self.jungler_env();
        let clocks = self.jungler_clocks(now);
        if Arc::make_mut(&mut self.jungler).hydrated(
            id,
            answer.as_ref().map_err(|_| ()),
            &env,
            clocks,
        ) {
            // The start snapshot is remembered and never spoken.
            self.consider_callout(JunglerSource::Snapshot, now);
        }
        if !self.window_visible {
            if let (Some(ctx), Some(wake)) = (&self.repaint_context, self.jungler_retry_wake(now)) {
                ctx.request_repaint_after(wake);
            }
        }
    }

    /// Hold keys only affect presentation: move mode needs the last rendered
    /// nodes, and a jungler callout or heatmap does not require the card key.
    pub(crate) fn panel_demand(&self, panel: Panel) -> bool {
        if !self.window_visible || !self.overlays_allowed() || self.moving() {
            return false;
        }
        let Some(live) = self.live.as_ref().map(|live| live.value.raw.as_ref()) else {
            return false;
        };
        if live["inGame"] != true
            || panel
                .profile_module_id()
                .is_some_and(|id| self.effective_layout().is_hidden(id))
        {
            return false;
        }
        let mode = live["gameMode"].as_str();
        let timed = matches!(mode, Some("CLASSIC" | "ARAM" | "KIWI"));
        let observed_map = || {
            live["gameId"].as_i64().is_some()
                && live
                    .as_object()
                    .is_some_and(companion_core::overlay::timeline::context_allowed)
        };
        let stored = self.prefs.get(panel.switch_key());
        match panel {
            Panel::Jungler => {
                self.mode == "RIFT"
                    && mode == Some("CLASSIC")
                    && live["mapId"] == 11
                    && *self.jungler_switch.get(stored, || {
                        self.prefs
                            .get_json::<Value>(keys::JUNGLE_TRACKER_V1)
                            .is_some_and(|config| config["enabled"] == true)
                    })
            }
            Panel::Relics => {
                live["mapId"] == 12 && observed_map() && self.relic_switch() == Some(true)
            }
            Panel::Live => true,
            _ => {
                gate::switch_on(panel, stored)
                    && match panel {
                        Panel::Wards => self.mode == "RIFT",
                        Panel::Augments => matches!(self.mode.as_str(), "ARENA" | "MAYHEM"),
                        // The route controller also verifies Smite and the unique local player.
                        Panel::JungleRoute => live["mapNumber"] == 11 && live["mapId"] == 11,
                        Panel::ItemDiff => timed,
                        Panel::Timers | Panel::Minimap => {
                            timed || (mode == Some("SWIFTPLAY") && live["mapId"] == 11)
                        }
                        Panel::Inhibitors => observed_map(),
                        _ => true,
                    }
            }
        }
    }

    pub(crate) fn managed(&self) -> bool {
        self.consumers.is_some()
    }

    /// Subscribe only after the pipe has taken the ordered event stream.
    pub fn start_consumers(&mut self) {
        self.touch();
        self.consumers.get_or_insert_with(Consumers::default);
        self.sync_consumers(false, false);
    }

    fn sync_consumers(&mut self, live_tick: bool, session_changed: bool) {
        let Some(old) = self.consumers else { return };
        let next = Consumers {
            jungler: self.panel_demand(Panel::Jungler),
            relics: self.panel_demand(Panel::Relics),
            augments: self.panel_demand(Panel::Augments),
            route: self.panel_demand(Panel::JungleRoute),
            wards: self.panel_demand(Panel::Wards),
            minimap: self.panel_demand(Panel::Minimap) || (self.window_visible && self.moving()),
        };
        self.consumers = Some(next);
        if old.jungler && (!next.jungler || session_changed) {
            let moving = self.moving();
            let now = millis(self.evidence_now());
            Arc::make_mut(&mut self.jungler).disconnect(moving, now);
            self.jungle_tracker = None;
        }
        if next.jungler && (!old.jungler || session_changed) {
            self.connect_jungler();
        }
        if old.augments && (!next.augments || session_changed) {
            self.snapshot_requests
                .retain(|call| !matches!(call, Snapshot::Augments(_)));
            // Keep the original receipt across a brief occlusion: an equal
            // revision cannot extend the controller's evidence lifetime.
            if session_changed || !self.overlays_allowed() {
                self.augment_selection = None;
            }
        }
        if next.augments && (!old.augments || session_changed) {
            self.connect_augments();
        }
        if old.relics && (!next.relics || session_changed) {
            self.snapshot_requests
                .retain(|call| !matches!(call, Snapshot::Relics(_)));
            self.relic_timers = None;
            self.relic_highwater = None;
        }
        if next.relics && (!old.relics || session_changed) {
            self.relic_hydration.get_or_insert(0);
            self.refresh_relics();
        }
        if old.route && (!next.route || session_changed) {
            self.route_requests.clear();
            let clocks = self.jungler_clocks(self.evidence_now());
            Arc::make_mut(&mut self.jungle_route).observe(
                None,
                RouteGates {
                    enabled: false,
                    master_enabled: false,
                },
                clocks,
            );
        }
        if next.route && (live_tick || !old.route || session_changed) {
            self.observe_jungle_route(self.evidence_now());
        }
        let wards = next.wards && (live_tick || !old.wards);
        let minimap = next.minimap && (live_tick || !old.minimap);
        if wards || minimap {
            if let Some(raw) = self.live.as_ref().map(|live| Arc::clone(&live.value.raw)) {
                if wards {
                    self.observe_wards(&raw);
                }
                if minimap {
                    self.observe_minimap(&raw);
                }
            }
        }
        if !self.panel_demand(Panel::ItemDiff) {
            self.scoreboard_geometry = None;
        }
        if !self.bridge_bound()
            && !next.minimap
            && !next.relics
            && !self.panel_demand(Panel::Inhibitors)
        {
            self.set_minimap_expiry(None);
        }
    }

    /// The relic consumer listens and asks the host for its snapshot
    /// (ui/overlay.js:1039-1046): the host replays no `relic-timers` event.
    pub fn connect_relics(&mut self) {
        self.touch();
        if self.relic_hydration.is_none() {
            self.relic_hydration = Some(0);
            self.refresh_relics();
        }
    }

    /// `refreshRelicSnapshot`: a new call, which outdates the answer of every
    /// earlier one. Nothing before the consumer listens.
    fn refresh_relics(&mut self) {
        if let Some(latest) = &mut self.relic_hydration {
            *latest += 1;
            self.snapshot_requests.push(Snapshot::Relics(*latest));
        }
    }

    /// The augment consumer listens and asks the host for the selection it
    /// holds (`augmentSelection.connect`, ui/overlay.js:901-904): the host
    /// replays no `augment-selection` event.
    pub fn connect_augments(&mut self) {
        self.touch();
        let mut sent = self.evidence_now();
        if self.managed() {
            // Distinguish two activations even on the same clock tick.
            if let Some(last) = self.augment_request {
                sent = sent.max(last + Duration::from_nanos(1));
            }
            self.augment_request = Some(sent);
        }
        self.snapshot_requests.push(Snapshot::Augments(sent));
    }

    /// The snapshot calls the consumers want sent, oldest first.
    #[must_use = "a request that is not sent leaves its consumer without a snapshot"]
    pub fn take_snapshot_requests(&mut self) -> Vec<Snapshot> {
        if self.snapshot_requests.is_empty() {
            return Vec::new();
        }
        self.touch();
        std::mem::take(&mut self.snapshot_requests)
    }

    /// The host's answer to a snapshot call; an error text is a failed call.
    /// The relic answer goes through the same acceptance as the event, if no
    /// later call outdated it; a failed call leaves the state unknown. The
    /// augment answer is taken with the time the call took as its transport
    /// age, and a failed one draws the plates once while nothing is known.
    pub fn commit_snapshot(&mut self, request: Snapshot, answer: Result<Value, String>) {
        if let Some(active) = self.consumers {
            match request {
                Snapshot::Relics(_) if !active.relics => return,
                Snapshot::Augments(sent)
                    if !active.augments || Some(sent) != self.augment_request =>
                {
                    return
                }
                _ => {}
            }
        }
        self.touch();
        let now = self.evidence_now();
        match request {
            Snapshot::Relics(call) => {
                if self.relic_hydration == Some(call) {
                    if let Ok(snapshot) = answer {
                        self.apply_relic_timers(snapshot, now);
                    }
                }
            }
            Snapshot::Augments(sent) => {
                let transport = now.saturating_sub(sent);
                match answer {
                    Ok(snapshot) => {
                        if Arc::make_mut(&mut self.augments).accept(
                            &snapshot,
                            millis(now),
                            millis(transport),
                        ) {
                            self.augment_selection =
                                Some(received(Parsed::<RawPayload>::parse(snapshot), now));
                            self.augment_transport = transport;
                            self.redraw_augments();
                        }
                    }
                    // `catch { if (!current) emit(); }`
                    Err(_) if self.augments.get(millis(now)).is_none() => self.redraw_augments(),
                    Err(_) => {}
                }
            }
        }
    }

    /// How long the accepted augment snapshot was in transit before it was
    /// received.
    pub fn augment_transport(&self) -> Duration {
        self.augment_transport
    }

    /// Records the canvas commands of the layer from now on, for tests.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn jungler_record(&mut self, on: bool) {
        self.touch();
        Arc::make_mut(&mut self.jungler).record(on);
    }

    /// The canvas commands recorded since the last call, oldest first.
    #[cfg(any(test, feature = "test-support"))]
    pub fn jungler_take_draws(&mut self) -> Vec<companion_core::overlay::jungler_page::Draw> {
        self.touch();
        Arc::make_mut(&mut self.jungler).take_draws()
    }

    /// The window moved or changed its scale: the page reads its origin again
    /// and renders (`refreshOverlayOrigin`, ui/overlay.js:811).
    pub fn set_window_origin(&mut self, origin: Option<Origin>) {
        let origin = origin.filter(Origin::valid);
        if self.window_origin != origin {
            self.touch();
            self.window_origin = origin;
            self.render_jungler(self.evidence_now());
        }
    }

    /// The system's reduced-motion preference.
    pub fn set_system_reduced_motion(&mut self, reduced: bool) {
        if self.system_reduced_motion != reduced {
            self.touch();
            self.system_reduced_motion = reduced;
        }
    }

    /// The system asks for reduced motion, as the frames last reported it.
    pub fn system_reduced_motion(&self) -> bool {
        self.system_reduced_motion
    }

    /// The engine the callouts speak through (`speechSynthesis`), `None`
    /// where the system has none. The speech output starts over with it, as
    /// the page's does when it loads; the card renders when that changes its
    /// state.
    pub fn set_speaker(&mut self, speaker: Option<Arc<dyn Speaker>>) {
        self.touch();
        let before = self.callouts.state().clone();
        self.callouts = Callouts::new(speaker.is_some());
        self.speaker = speaker.map(SpeakerHandle);
        if *self.callouts.state() != before {
            self.render_jungler(self.evidence_now());
        }
    }

    /// `createSpeech().consider(controller.get(), { source, allowed:
    /// overlaysAllowed() })` with the page's language and wall clock at this
    /// moment. The overlay settings are read here, so a change between two
    /// sightings applies to the next. When the engine's state was reported
    /// the jungler renders (`speech.onState(renderJungle)`).
    fn consider_callout(&mut self, source: JunglerSource, now: Duration) {
        // A profile that hides the jungler module silences its callouts too:
        // the voice belongs to the module, so hiding it must not leave an
        // announcer for a card and heatmap the player switched off.
        let allowed = self
            .effective_layout()
            .permits("jungler", self.overlays_allowed());
        let lang = companion_core::i18n::ui_lang(&self.prefs);
        let wall_ms = self.wall_now_ms();
        let speaker = self.speaker.clone();
        let outcome = self.callouts.consider(
            self.jungler.snapshot(),
            source,
            allowed,
            lang.code(),
            wall_ms,
            |utterance| match &speaker {
                Some(SpeakerHandle(speaker)) => {
                    speaker.say(&utterance.text, utterance.lang, utterance.volume)
                }
                None => Err("speechSynthesis unavailable".to_owned()),
            },
        );
        if outcome.notifies() {
            self.render_jungler(now);
        }
    }

    /// The engine failed an utterance it had taken (`utterance.onerror` with
    /// `event.error`). One that was cancelled or interrupted did not fail;
    /// any other failure is shown on the card until a callout succeeds.
    pub fn speech_error(&mut self, reason: Option<&str>) {
        self.touch();
        if self.callouts.engine_error(reason) {
            self.render_jungler(self.evidence_now());
        }
    }

    /// `jungleRoute.observe(lastLive, { enabled, masterEnabled })`
    /// (ui/overlay.js:47). A request the controller makes waits in the
    /// outbox for [`take_route_requests`](Self::take_route_requests).
    fn observe_jungle_route(&mut self, now: Duration) {
        let gates = RouteGates {
            enabled: self.prefs.get(keys::JUNGLE_ROUTE_V1) == Some("1"),
            master_enabled: self.overlays_allowed(),
        };
        let clocks = self.jungler_clocks(now);
        let live = self.live.as_ref().map(|live| live.value.raw.as_ref());
        if let Some(request) = Arc::make_mut(&mut self.jungle_route).observe(live, gates, clocks) {
            self.route_requests.push(request);
        }
    }

    /// The route requests `observe` made since the last call, oldest first.
    /// The caller sends each as `get_jungle_route` and reports the answer to
    /// [`commit_jungle_route`](Self::commit_jungle_route) under its id.
    #[must_use = "a request that is not sent leaves the route loading"]
    pub fn take_route_requests(&mut self) -> Vec<RouteRequest> {
        if self.route_requests.is_empty() {
            return Vec::new();
        }
        self.touch();
        std::mem::take(&mut self.route_requests)
    }

    /// The host's answer to a route request; an error text is a failed call.
    /// The controller drops an answer of a request that is no longer the
    /// newest, whichever way it went.
    pub fn commit_jungle_route(&mut self, id: RequestId, answer: Result<Value, String>) {
        if self.consumers.is_some_and(|active| !active.route) {
            return;
        }
        self.touch();
        let clocks = self.jungler_clocks(self.evidence_now());
        Arc::make_mut(&mut self.jungle_route).commit(id, answer.ok().as_ref(), clocks);
        if self.window_visible {
            self.request_event_repaint();
        }
    }

    /// `jungleRoute.get()` at `now`.
    pub fn jungle_route(&self, now: Duration) -> RouteSnapshot {
        self.jungle_route.get(self.jungler_clocks(now))
    }

    /// The page draws the augment plates now: the plates are rated as of this
    /// wall-clock moment until the next draw.
    fn redraw_augments(&mut self) {
        self.augment_redraw = Some(RedrawStamp {
            at: self.evidence_now(),
            wall_ms: self.wall_now_ms(),
        });
    }

    /// Replaces the pref map with the `storage_initialize` snapshot. Values are
    /// strings on the wire, exactly as `PrefStore::with_snapshot` expects.
    pub fn apply_storage_snapshot<I, K, V>(&mut self, snapshot: I)
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.touch();
        // Only the keys this process reads stay; the API keys and every other
        // main-window setting are dropped here (the host filters them too).
        let snapshot = snapshot
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .filter(|(key, _): &(String, String)| reads_storage_key(key));
        self.prefs = Arc::new(PrefStore::with_snapshot("overlay", snapshot));
        // The duration input takes the stored value once, when the view is
        // created after the storage is loaded (minimap-timers.js:184).
        self.minimap_tool
            .set_stored_duration(self.prefs.get(DURATION_KEY));
        // The snapshot carries the profile document (or its absence) in
        // full: resolve it against the last live snapshot right away.
        self.refresh_profiles_now();
    }

    /// `minimapController.observe(lastLive)` and the tool's layout check of
    /// the same render: the manual camps and the draft follow each payload
    /// in event order, whatever a frame later sees.
    fn observe_minimap(&mut self, raw: &Value) {
        self.minimap.observe(Some(raw));
        if self.managed() && !self.moving() {
            return;
        }
        let calibrations = self.minimap_calibrations();
        let lang = companion_core::i18n::ui_lang(&self.prefs);
        self.minimap_tool
            .observe_live(Some(raw), &calibrations, lang);
    }

    /// `minimapCalibration_v1` as the minimap reads it.
    pub fn minimap_calibrations(&self) -> Arc<Calibrations> {
        let raw = self.prefs.get(keys::MINIMAP_CALIBRATION_V1);
        self.calibrations.get(raw, || Calibrations::read(raw))
    }

    /// `overlayHold_v1` as the gates read it: every panel's hold config.
    pub fn hold(&self) -> Arc<OverlayHold> {
        self.hold.get(self.prefs.get(keys::OVERLAY_HOLD_V1), || {
            self.prefs
                .get_json(keys::OVERLAY_HOLD_V1)
                .unwrap_or_default()
        })
    }

    /// The relic switch: `enabled` of the backend's JSON config in
    /// `relicTracker_v1`, not the "1"/"0" spelling of the other switches.
    pub fn relic_switch(&self) -> Option<bool> {
        *self
            .relic_switch
            .get(self.prefs.get(keys::RELIC_TRACKER_V1), || {
                self.prefs
                    .get_json::<Value>(keys::RELIC_TRACKER_V1)
                    .and_then(|value| value.get("enabled")?.as_bool())
            })
    }

    fn profile_context(&self) -> LiveContextRef {
        LiveContextRef::from_live(
            self.live
                .as_ref()
                .map_or(&Value::Null, |live| &live.value.raw),
        )
    }

    fn accept_profiles(&mut self, live: &Value) {
        let context = LiveContextRef::from_live(live);
        if let Some(freeze) = &self.move_freeze {
            self.drag_invalidated |= !context.in_game || context != freeze.context;
        } else if !self.profile_write_in_flight() {
            let update =
                self.profile_session
                    .accept_context(self.prefs.get(PROFILES_KEY), &context, false);
            self.apply_profile_update(update);
        }
        self.mode = context.mode;
    }

    fn apply_profile_update(&mut self, update: ProfileSessionUpdate) {
        match update {
            ProfileSessionUpdate::Resolved(resolution)
            | ProfileSessionUpdate::OutOfGame(resolution) => {
                self.profile_resolution = resolution;
            }
            ProfileSessionUpdate::Unchanged(_) | ProfileSessionUpdate::Frozen { .. } => {}
        }
    }

    /// The preference mirror is optimistic; the native surface is not.
    fn refresh_profiles_now(&mut self) {
        if self.move_freeze.is_some() || self.profile_write_in_flight() {
            return;
        }
        let context = self.profile_context();
        let update =
            self.profile_session
                .accept_context(self.prefs.get(PROFILES_KEY), &context, false);
        self.apply_profile_update(update);
        self.sync_consumers(false, false);
    }

    /// The effective layout of the last accepted resolution: hidden visual
    /// modules, per-panel placements and the completed movable order.
    pub fn effective_layout(&self) -> &EffectiveLayout {
        &self.profile_resolution.effective
    }

    /// The last accepted profile resolution.
    pub fn profile_resolution(&self) -> &Resolution {
        &self.profile_resolution
    }

    pub(crate) fn has_move_freeze(&self) -> bool {
        self.move_freeze.is_some()
    }

    /// The profile target a native drop writes into: the one frozen when
    /// move mode began. A valid document without an active layer uses the default.
    pub(crate) fn move_freeze_target(&self) -> Option<ProfileTarget> {
        self.move_freeze.as_ref().and_then(|freeze| freeze.target)
    }

    /// The profile document string frozen when move mode began: the
    /// revision a drop may merge into and guard with. `None` outside move
    /// mode (or when no document was stored at freeze time).
    pub(crate) fn move_freeze_document_raw(&self) -> Option<&str> {
        self.move_freeze
            .as_ref()
            .and_then(|freeze| freeze.document_raw.as_deref())
    }

    pub(crate) fn can_drag_panel(&self) -> bool {
        !self.profile_write_in_flight()
            && !self.profile_resolution.rejected_document
            && self.prefs.get(PROFILES_KEY) == self.move_freeze_document_raw()
    }

    /// Drops the move-mode freeze after the shell has explicitly resolved any
    /// drag that was still open when the mode ended.
    pub(crate) fn clear_move_freeze(&mut self) {
        if !self.moving() && self.move_freeze.take().is_some() {
            self.touch();
            self.refresh_profiles_now();
        }
    }

    /// Consumes the drag-invalidation flag: a live snapshot broke the
    /// session while a drag ran, so the shell discards that drag.
    pub(crate) fn take_drag_invalidation(&mut self) -> bool {
        std::mem::replace(&mut self.drag_invalidated, false)
    }

    /// Whether a profile-document write is still with the host.
    pub(crate) fn profile_write_in_flight(&self) -> bool {
        self.pending_profile_revision.is_some()
    }

    pub(crate) fn mark_profile_write_pending(&mut self) {
        self.pending_profile_revision = Some(self.prefs.key_revision(PROFILES_KEY));
    }

    /// Settle the FIFO ticket under the store lock. A conflict returns the key
    /// revision against which the asynchronous winner read must be checked.
    pub fn finish_write(
        &mut self,
        ticket: &WriteTicket,
        outcome: &Result<Value, String>,
    ) -> Option<u64> {
        let key = ticket.key();
        let committed = match outcome {
            Ok(_) => {
                self.prefs_mut().write_succeeded(ticket);
                true
            }
            Err(error)
                if error.strip_prefix(companion_ipc::commands::STORAGE_CONFLICT_PREFIX)
                    == Some(key) =>
            {
                self.prefs_mut().write_conflict(ticket);
                return Some(self.prefs.key_revision(key));
            }
            Err(_) => {
                self.prefs_mut().write_failed(ticket);
                false
            }
        };
        if key == PROFILES_KEY {
            let issued = self.pending_profile_revision.take();
            if committed && issued == Some(self.prefs.key_revision(key)) {
                if let Some(freeze) = &mut self.move_freeze {
                    freeze.document_raw = self.prefs.get(key).map(str::to_owned);
                    let update = self.profile_session.accept_context(
                        freeze.document_raw.as_deref(),
                        &freeze.context,
                        false,
                    );
                    self.apply_profile_update(update);
                }
            }
            self.refresh_profiles_now();
            self.request_event_repaint();
        }
        None
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn adopt_conflict_value(
        &mut self,
        key: &str,
        revision: u64,
        snapshot: Option<Option<String>>,
    ) {
        self.touch();
        // A missing snapshot keeps the rollback; a missing key in a snapshot is a deletion.
        if let Some(value) = snapshot.filter(|_| self.prefs.key_revision(key) == revision) {
            Arc::make_mut(&mut self.prefs).apply_remote_change(&RemoteChange {
                key: key.to_owned(),
                value,
                source_id: "backend".to_owned(),
            });
        }
        if key == PROFILES_KEY {
            self.pending_profile_revision = None;
            self.refresh_profiles_now();
            self.request_event_repaint();
        }
    }

    /// `overlayPanelPos_v1`: the saved position of each movable panel, by its
    /// hold id.
    pub fn panel_positions(&self) -> Arc<serde_json::Map<String, Value>> {
        self.panel_positions
            .get(self.prefs.get(keys::OVERLAY_PANEL_POS_V1), || {
                self.prefs
                    .get_json(keys::OVERLAY_PANEL_POS_V1)
                    .unwrap_or_default()
            })
    }

    pub fn minimap(&self) -> &MinimapController {
        &self.minimap
    }

    pub fn minimap_mut(&mut self) -> &mut MinimapController {
        self.touch();
        &mut self.minimap
    }

    pub fn minimap_tool(&self) -> &CalibrationTool {
        &self.minimap_tool
    }

    pub fn minimap_tool_mut(&mut self) -> &mut CalibrationTool {
        self.touch();
        &mut self.minimap_tool
    }

    /// The tool and the controller together: a manual start changes both.
    pub fn minimap_parts_mut(&mut self) -> (&mut CalibrationTool, &mut MinimapController) {
        self.touch();
        (&mut self.minimap_tool, &mut self.minimap)
    }

    /// Whether the latest `live` payload carries a truthy `evidenceBinding`:
    /// the backend sets it only while the opt-in native bridge is connected.
    /// Without it a published frame is never built, so a hidden window has
    /// nothing to wake for on the bridge's behalf.
    pub fn bridge_bound(&self) -> bool {
        match self
            .live
            .as_ref()
            .and_then(|live| live.value.raw.get("evidenceBinding"))
        {
            None | Some(Value::Null) => false,
            Some(Value::Bool(on)) => *on,
            Some(Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
            Some(Value::String(text)) => !text.is_empty(),
            Some(_) => true,
        }
    }

    /// When the minimap view renders next without an event.
    pub(crate) fn minimap_layers_needed(&self) -> bool {
        self.window_visible
            && (!self.managed()
                || self.moving()
                || self.panel_demand(Panel::Minimap)
                || self.panel_demand(Panel::Inhibitors)
                || self.panel_demand(Panel::Relics)
                // Mayhem augment tiers share the minimap surface even when
                // the generic timer switch is off.
                || (self.mayhem_minimap() && self.panel_demand(Panel::Augments)))
    }

    pub fn minimap_expiry(&self) -> Option<Duration> {
        self.minimap_expiry
    }

    pub fn set_minimap_expiry(&mut self, at: Option<Duration>) {
        if self.minimap_expiry != at {
            self.touch();
            self.minimap_expiry = at;
            if let (Some(ctx), Some(at)) = (&self.repaint_context, at) {
                ctx.request_repaint_after(at.saturating_sub(self.evidence_now()));
            }
        }
    }

    /// The bridge frame memory; the host's refusal of a publish clears it.
    pub fn minimap_publisher_mut(&mut self) -> &mut BridgePublisher {
        self.touch();
        &mut self.minimap_publisher
    }

    /// `wardState = WardCounter.update(wardState, lastLive)`: observation runs
    /// before any gate, so the switch, the hold key and move mode never keep a
    /// tick out. A payload nobody can read is no tick and leaves the state as
    /// it was; a new `sessionKey` starts the state empty inside `update`.
    fn observe_wards(&mut self, raw: &Value) {
        // Read in place: the tick keeps a few fields, not a copy of the tree.
        let tick = WardTick::deserialize(raw).unwrap_or_default();
        self.wards = wards::update(std::mem::take(&mut self.wards), &tick);
    }

    /// ui/overlay.js:1022 `acceptRelicSnapshot`: a snapshot of the wrong shape
    /// or with a revision at or below the highwater is dropped, and a dropped
    /// one neither replaces the state nor renews the arrival stamp. The
    /// highwater is never lowered, as the JS keeps it for the life of the page
    /// and this store lives as long as the process.
    fn apply_relic_timers(&mut self, raw: Value, now: Duration) {
        let Some(revision) = accepted_relic_revision(&raw) else {
            return;
        };
        if self.relic_highwater.is_some_and(|seen| revision <= seen) {
            return;
        }
        self.relic_highwater = Some(revision);
        self.relic_timers = Some(received(Parsed::<RawPayload>::parse(raw), now));
    }

    fn apply_overlay_control(&mut self, raw: Value) {
        // The revision rule lives in companion_core; a stale reply is
        // dropped there.
        self.accept_control(&raw);
    }

    fn apply_global_key(
        &mut self,
        raw: Value,
        now: Duration,
        items: Option<&ItemDb>,
    ) -> Vec<Mutation> {
        let mut writes = Vec::new();
        // ui/overlay.js:214 — an edge without a key is ignored.
        if let Ok(GlobalKeyPayload { key, down }) = GlobalKeyPayload::deserialize(&raw) {
            if key.is_empty() {
                return writes;
            }
            if down {
                // The handler of ui/main.js:5886 reads `wasInGame`, the owned
                // items, the table and the stored target and bindings as they
                // are at this event, and saves before the next event is
                // handled; the live payload is the latest one received.
                writes = press_build_hotkey(
                    Arc::make_mut(&mut self.prefs),
                    items,
                    self.live.as_ref().map(|live| live.value.raw.as_ref()),
                    &key,
                );
                self.down_keys.insert(key);
            } else {
                self.down_keys.remove(&key);
            }
            // `applyHoldVisibility` renders the card (ui/overlay.js:219); it
            // does nothing while move mode is on.
            if !self.moving() {
                self.render_jungler_panel(now);
            }
        }
        writes
    }

    fn apply_storage(&mut self, raw: Value, now: Duration) {
        if let Ok(change) = RemoteChange::deserialize(&raw) {
            if !reads_storage_key(&change.key) {
                return;
            }
            // ui/overlay.js:223-227 — a hold-config change resets the poll,
            // and the backend reports the baseline "no keys held".
            let resets_keys = change.key == companion_core::prefs::keys::OVERLAY_HOLD_V1;
            // ui/loadscreen.js:171-173 — the page re-renders for every visible
            // change of these keys, whether or not the effective value moved.
            let changed = Arc::make_mut(&mut self.prefs).apply_remote_change(&change);
            let renders = changed
                .as_ref()
                .is_some_and(|changed| renders_loadscreen(&changed.key));
            if renders {
                self.render_loadscreen();
            }
            // ui/overlay.js:786 — the opt-in was confirmed in the main
            // window: observe first, then draw.
            if !self.managed()
                && changed
                    .as_ref()
                    .is_some_and(|changed| changed.key == keys::JUNGLE_ROUTE_V1)
            {
                self.observe_jungle_route(self.evidence_now());
            }
            // ui/overlay.js:789 — the backend owns this value; its change
            // only says that the snapshot is to be asked for again.
            if !self.managed()
                && changed
                    .as_ref()
                    .is_some_and(|changed| changed.key == keys::RELIC_TRACKER_V1)
            {
                self.refresh_relics();
            }
            // ui/overlay.js:905 and the language handler (`onI18nApply`):
            // the Mayhem switch and the UI language draw the plates again.
            if changed.as_ref().is_some_and(|changed| {
                matches!(
                    changed.key.as_str(),
                    keys::MAYHEM_TIER_V1 | keys::UI_LANG_V1
                )
            }) {
                self.redraw_augments();
            }
            if changed.as_ref().is_some_and(|changed| {
                matches!(
                    changed.key.as_str(),
                    keys::MAYHEM_TIER_V1
                        | keys::RELIC_TRACKER_V1
                        | keys::JUNGLE_TRACKER_V1
                        | keys::JUNGLE_ROUTE_V1
                        | keys::TIMERS_V1
                        | keys::INHIBITORS_V1
                        | keys::WARDS_V1
                        | keys::ITEMDIFF_V1
                )
            }) {
                self.sync_consumers(false, false);
            }
            if resets_keys {
                self.down_keys.clear();
                // ui/overlay.js:232-236 — and the hold gating is applied
                // again, which renders the card.
                if !self.moving() {
                    self.render_jungler_panel(now);
                }
            }
            // A profile-document change (foreign, imported or the echo of
            // the shell's own drop) re-resolves the effective layout from
            // the mirror; during move mode the freeze stands instead.
            if change.key == PROFILES_KEY {
                self.refresh_profiles_now();
            }
        }
    }

    pub fn live(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.live.as_ref()
    }

    /// The game clock of the latest `live` payload ran backwards within its
    /// session, so the payload is no evidence for the inhibitor rows.
    pub fn live_clock_backwards(&self) -> bool {
        self.live_clock_backwards
    }

    /// Mayhem's observed countdowns live on the minimap, not behind the Tab hold.
    pub(crate) fn mayhem_minimap(&self) -> bool {
        self.mode == "MAYHEM"
    }

    pub fn locale(&self) -> Option<&Received<Parsed<LocalePayload>>> {
        self.locale.as_ref()
    }

    pub fn relic_timers(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.relic_timers.as_ref()
    }

    pub fn scoreboard_client_rect(&self) -> Option<companion_core::scoreboard::RectPx> {
        let live = self.live.as_ref().and_then(|live| {
            serde_json::from_value(live.value.raw["hud"]["gameClientRectPx"].clone())
                .ok()
                .map(|rect| (live.received_at, rect))
        });
        let jungle = self.jungle_tracker.as_ref().and_then(|jungle| {
            serde_json::from_value(jungle.value.raw["geometry"]["gameClientRectPx"].clone())
                .ok()
                .map(|rect| (jungle.received_at, rect))
        });
        match (live, jungle) {
            (Some(live), Some(jungle)) => Some(if jungle.0 > live.0 { jungle.1 } else { live.1 }),
            (Some((_, rect)), None) | (None, Some((_, rect))) => Some(rect),
            (None, None) => None,
        }
    }

    pub fn scoreboard_geometry(&self) -> Option<&crate::panels::item_diff_scoreboard::Geometry> {
        let geometry = self.scoreboard_geometry.as_ref()?;
        let scale = self
            .live()
            .and_then(|live| live.value.raw["hud"]["globalScaleMilli"].as_u64());
        if scale.is_some() && geometry.global_scale_milli != scale {
            return None;
        }
        Some(geometry)
    }

    pub fn jungle_tracker(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.jungle_tracker.as_ref()
    }

    pub fn augment_selection(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.augment_selection.as_ref()
    }

    /// The last draw of the augment plates an event caused. `None` before the
    /// first one.
    pub fn augment_redraw(&self) -> Option<RedrawStamp> {
        self.augment_redraw
    }

    /// The host shows or hides the overlay window. A transition is the page's
    /// `visibilitychange`, which re-reads the origin and draws (ui/overlay.js:909);
    /// a message that repeats the state changes nothing.
    pub fn set_window_visible(&mut self, visible: bool) {
        if self.window_visible != visible {
            let repaint = visibility_repaint(self.window_visible, visible);
            self.touch();
            self.window_visible = visible;
            self.sync_consumers(false, false);
            if repaint {
                if let Some(ctx) = &self.repaint_context {
                    ctx.request_repaint();
                }
            }
            self.redraw_augments();
            // The page renders every panel when it shows again and renders
            // the jungler once the origin has been read, shown or hidden
            // (ui/overlay.js:772, 909).
            self.render_jungler(self.evidence_now());
        }
    }

    pub(crate) fn request_event_repaint(&self) {
        if let Some(ctx) = &self.repaint_context {
            ctx.request_repaint();
        }
    }

    #[cfg(windows)]
    pub(crate) fn first_frame_seen(&self) -> bool {
        self.repaint_context.is_some()
    }

    pub(crate) fn set_repaint_context(&mut self, ctx: &egui::Context) {
        self.repaint_context = Some(ctx.clone());
    }

    pub fn window_visible(&self) -> bool {
        self.window_visible
    }

    /// The host pipe closed. The frame thread reads this and closes the window.
    pub fn note_host_eof(&mut self) {
        self.touch();
        self.host_eof = true;
        if let Some(ctx) = &self.repaint_context {
            ctx.request_repaint();
        }
    }

    pub fn host_eof(&self) -> bool {
        self.host_eof
    }

    /// The augment consumer: the offer the badges are drawn for.
    pub fn augments(&self) -> &Controller {
        &self.augments
    }

    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn move_mode(&self) -> Option<&Received<Parsed<MoveModePayload>>> {
        self.move_mode.as_ref()
    }

    /// The control ward counter the panel draws from.
    pub fn wards(&self) -> &WardState {
        &self.wards
    }

    /// The loadscreen state the window renders from.
    pub fn loadscreen(&self) -> &LoadscreenController {
        &self.loadscreen
    }

    /// Seconds on the clock the loadscreen page renders on.
    pub fn page_now(&self) -> f64 {
        self.page_clock.now()
    }

    /// Everything the loadscreen page reads at render time besides the
    /// snapshot: the `lsField_*` switches, `loadingCalibration_v1` and the
    /// master switch, for a window of `width` x `height` CSS px.
    pub fn loadscreen_env(&self, width: f64, height: f64) -> LoadscreenEnv {
        LoadscreenEnv {
            width,
            height,
            calibration: Calibration::from_pref(self.prefs.get(keys::LOADING_CALIBRATION_V1)),
            fields: FieldSwitches::from_lookup(|key| self.prefs.get(key)),
            enabled: self.overlays_allowed(),
        }
    }

    /// The window's size as the last frame reported it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn loadscreen_view(&self) -> Option<(f64, f64)> {
        self.loadscreen_view
    }

    /// A frame reports the window's size. The first report only tells the page
    /// how big its window has been all along; a later, different size is the
    /// page's `resize` event and renders. The frame reports before it paints,
    /// so the frame already shows the page after the render.
    pub fn set_loadscreen_view(&mut self, width: f64, height: f64) {
        if self.loadscreen_view == Some((width, height)) {
            return;
        }
        self.touch();
        let resized = self.loadscreen_view.is_some();
        self.loadscreen_view = Some((width, height));
        if resized {
            self.render_loadscreen();
        }
    }

    /// Whether the host shows the loadscreen window. A hidden one is not
    /// painted; see `LoadscreenWindow::show`.
    pub fn loadscreen_shown(&self) -> bool {
        self.loadscreen_shown
    }

    /// The host showed or hid the loadscreen window (a `Window` message for
    /// it). The page draws nothing for it: its render follows the events and
    /// the window's size, and a hidden window keeps its size.
    pub fn set_loadscreen_shown(&mut self, shown: bool) {
        if self.loadscreen_shown != shown {
            self.touch();
            self.loadscreen_shown = shown;
        }
    }

    /// The page's `render()` for the event that just happened, at the size the
    /// window is known to have: the viewport's initial size before a frame has
    /// reported one.
    fn render_loadscreen(&mut self) {
        let (width, height) = self.loadscreen_view.unwrap_or((
            f64::from(LOADSCREEN_INITIAL_SIZE.0),
            f64::from(LOADSCREEN_INITIAL_SIZE.1),
        ));
        let env = self.loadscreen_env(width, height);
        let now = self.page_clock.now();
        Arc::make_mut(&mut self.loadscreen).render_event(&env, now);
    }

    pub fn prefs(&self) -> &PrefStore {
        &self.prefs
    }

    /// Mutable access for the shell's own writes (`AppStorage.setItem` of
    /// overlay.js:185-189). An echo of the overlay's own `storage_set` is
    /// ignored by the pref store, so a drag's position write must go through
    /// here instead of waiting for the event. The caller reports the returned
    /// mutation's ticket with `write_succeeded`/`write_failed`.
    pub fn prefs_mut(&mut self) -> &mut PrefStore {
        self.touch();
        Arc::make_mut(&mut self.prefs)
    }

    pub fn down_keys(&self) -> &BTreeSet<String> {
        &self.down_keys
    }

    /// `window.overlayControl.isEnabled()`: unknown until the first snapshot,
    /// then the accepted revision's flag.
    pub fn overlays_allowed(&self) -> bool {
        self.control.is_enabled()
    }

    /// ui/overlay.js:236 — move mode is on only while the master switch allows
    /// overlays and the last `move-mode` event said so.
    pub fn moving(&self) -> bool {
        self.overlays_allowed()
            && self
                .move_mode
                .as_ref()
                .and_then(|mode| mode.value.on)
                .unwrap_or(false)
    }

    /// Language the panels should render in: `I18N.getLang()` of
    /// ui/i18n.js:22, the stored `uiLang_v1` while it is one of the language
    /// codes and English otherwise. The `locale` event is the game client's
    /// language; it only decides which item catalog is loaded and never
    /// becomes the UI language.
    pub fn language(&self) -> String {
        companion_core::i18n::ui_lang(&self.prefs).code().to_owned()
    }

    /// The validated language itself, for readers that need the `Lang`
    /// instead of the code string [`language`](Self::language) carries.
    pub fn language_lang(&self) -> companion_core::i18n::Lang {
        companion_core::i18n::ui_lang(&self.prefs)
    }
}

/// Every storage key the overlay process reads: its own reads (store, app,
/// gate switches, panels) and those of the core helpers it hands its
/// `PrefStore` to (`ui_lang`, `NextBuyModel`, `press_build_hotkey`,
/// `SkillsModel`, `ItemDiffView`, the minimap tool and the loadscreen field
/// switches). The other settings, the API keys among them, stay in the main
/// process: the host sends only these, and the store keeps only these.
/// `tests/storage_keys.rs` scans the readers so a new read cannot be missed.
pub const READ_STORAGE_KEYS: [&str; 28] = [
    // Panel switches (`Panel::switch_key`).
    keys::ITEM_PROGRESS_V1,
    keys::SKILLS_V1,
    keys::ITEMDIFF_V1,
    keys::WARDS_V1,
    keys::TIMERS_V1,
    keys::INHIBITORS_V1,
    keys::JUNGLE_TRACKER_V1,
    keys::JUNGLE_ROUTE_V1,
    keys::MAYHEM_TIER_V1,
    keys::RELIC_TRACKER_V1,
    // Shell, gates and positions.
    keys::OVERLAY_OPACITY_V1,
    keys::OVERLAY_HOLD_V1,
    keys::OVERLAY_ITEM_MODE_V1,
    keys::OVERLAY_PANEL_POS_V1,
    // The adaptive profile document: layout, module mask and placements.
    keys::OVERLAY_PROFILES_V1,
    "overlayBackground_v1",
    keys::UI_LANG_V1,
    keys::UI_ANIM_V1,
    // Minimap and loadscreen calibration.
    keys::MINIMAP_CALIBRATION_V1,
    keys::MINIMAP_DURATION_V1,
    keys::LOADING_CALIBRATION_V1,
    // The build the next-buy card and the build hotkey follow.
    keys::BUILDS_V2,
    keys::CURRENT_CHAMP,
    keys::SKIPS_V1,
    keys::FLEX_TARGET_V1,
    keys::TARGET_MODE_V1,
    keys::BUILD_HOTKEYS_V1,
    keys::SKILL_ORDER_V1,
];

/// Whether the overlay reads `key`: one of [`READ_STORAGE_KEYS`] or a
/// loadscreen field switch (`lsField_<field>`).
pub fn reads_storage_key(key: &str) -> bool {
    key.starts_with("lsField_") || READ_STORAGE_KEYS.contains(&key)
}

/// The keys the page's storage listener answers with a render.
fn renders_loadscreen(key: &str) -> bool {
    key.starts_with("lsField_") || key == keys::UI_LANG_V1 || key == keys::LOADING_CALIBRATION_V1
}

fn received<T>(value: T, received_at: Duration) -> Received<T> {
    Received { value, received_at }
}

/// The wake a deadline at `due_ms` asks the shell for: the moment itself,
/// at least now, plus the expiry margin.
fn wake_after(due_ms: f64, now: Duration) -> Duration {
    Duration::from_secs_f64((due_ms - millis(now)).max(0.0) / 1000.0) + crate::app::EXPIRY_MARGIN
}

fn visibility_repaint(was_visible: bool, visible: bool) -> bool {
    !was_visible && visible
}

/// A point on the monotonic clock in the milliseconds the augment consumer
/// counts in.
pub fn millis(at: Duration) -> f64 {
    at.as_secs_f64() * 1000.0
}

const RELIC_KEYS: [&str; 7] = [
    "schemaVersion",
    "sessionKey",
    "revision",
    "status",
    "reason",
    "relics",
    "observedAtUnixMs",
];
const RELIC_ROW_KEYS: [&str; 5] = [
    "id",
    "state",
    "pickupGameTime",
    "nextSpawnGameTime",
    "assumption",
];
const RELIC_STATUSES: [&str; 5] = [
    "off",
    "waiting",
    "needs_calibration",
    "tracking",
    "unavailable",
];
const RELIC_STATES: [&str; 3] = ["present", "absent", "unknown"];

/// `validRelicSnapshot` (ui/overlay.js:1008): the revision of a snapshot that
/// has exactly the shape the overlay accepts, nothing for any other.
fn accepted_relic_revision(snapshot: &Value) -> Option<u64> {
    let object = snapshot.as_object()?;
    let has_exactly = |object: &serde_json::Map<String, Value>, keys: &[&str]| {
        object.len() == keys.len() && keys.iter().all(|key| object.contains_key(*key))
    };
    if !has_exactly(object, &RELIC_KEYS) {
        return None;
    }
    let revision = object["revision"].as_f64().filter(|revision| {
        revision.fract() == 0.0 && (0.0..=gate::MAX_SAFE_INTEGER).contains(revision)
    })?;
    let nullable_number = |value: &Value| value.is_null() || value.as_f64().is_some();
    let nullable_string = |value: &Value| value.is_null() || value.is_string();
    let status_known = object["status"]
        .as_str()
        .is_some_and(|status| RELIC_STATUSES.contains(&status));
    let rows = object["relics"].as_array().filter(|rows| rows.len() == 4)?;
    let rows_valid = rows.iter().enumerate().all(|(index, row)| {
        row.as_object().is_some_and(|row| {
            has_exactly(row, &RELIC_ROW_KEYS)
                && row["id"].as_str() == Some(format!("heal:{}", index + 1).as_str())
                && row["state"]
                    .as_str()
                    .is_some_and(|state| RELIC_STATES.contains(&state))
                && nullable_number(&row["pickupGameTime"])
                && nullable_number(&row["nextSpawnGameTime"])
                && (row["assumption"].is_null()
                    || row["assumption"].as_str() == Some("wiki-beam-2.5s"))
        })
    });
    let valid = object["schemaVersion"].as_f64() == Some(1.0)
        && status_known
        && nullable_string(&object["sessionKey"])
        && nullable_string(&object["reason"])
        && nullable_number(&object["observedAtUnixMs"])
        && rows_valid;
    valid.then_some(revision as u64)
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn frame_snapshot_shares_raw_and_immutable_controllers() {
        let mut state = OverlayState::new();
        let event = AppEvent {
            name: EventName::Live,
            payload: serde_json::value::to_raw_value(&serde_json::json!({
                "inGame": false,
                "allPlayers": [{"items": [1001, 2003]}]
            }))
            .expect("fixture JSON"),
        };
        state.apply(&event, Duration::ZERO);
        let revision = state.revision();
        state.apply_control_snapshot(&serde_json::json!({"enabled": true, "revision": 1}));
        assert_ne!(state.revision(), revision);
        let snapshot = state.clone();
        assert!(Arc::ptr_eq(
            &state.live().expect("live").value.raw,
            &snapshot.live().expect("live").value.raw
        ));
        assert!(Arc::ptr_eq(&state.jungle_route, &snapshot.jungle_route));
        assert!(Arc::ptr_eq(&state.augments, &snapshot.augments));
        assert!(Arc::ptr_eq(&state.loadscreen, &snapshot.loadscreen));
        // The app storage and the jungler page are copied on write only.
        assert!(Arc::ptr_eq(&state.prefs, &snapshot.prefs));
        assert!(Arc::ptr_eq(&state.jungler, &snapshot.jungler));
        state.prefs_mut();
        assert!(!Arc::ptr_eq(&state.prefs, &snapshot.prefs));
        assert_eq!(
            state.prefs().get(keys::UI_LANG_V1),
            snapshot.prefs().get(keys::UI_LANG_V1)
        );
        state.apply(&event, Duration::from_millis(100));
        assert!(!Arc::ptr_eq(
            &state.live().expect("live").value.raw,
            &snapshot.live().expect("live").value.raw
        ));
    }

    fn repaint_counter() -> (egui::Context, Arc<AtomicUsize>) {
        let ctx = egui::Context::default();
        // Finish egui's startup repaints before observing store requests.
        for _ in 0..3 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
            output.textures_delta.clear();
        }
        let requests = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&requests);
        ctx.set_request_repaint_callback(move |_| {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        (ctx, requests)
    }

    #[test]
    fn showing_the_window_requests_exactly_one_repaint() {
        let (ctx, requests) = repaint_counter();
        let mut state = OverlayState::new();
        state.set_repaint_context(&ctx);
        state.set_window_visible(false);
        state.set_window_visible(false);
        assert_eq!(requests.load(Ordering::Relaxed), 0);
        state.set_window_visible(true);
        assert_eq!(requests.load(Ordering::Relaxed), 1);
        state.set_window_visible(true);
        state.set_window_visible(false);
        assert_eq!(requests.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn failed_snapshot_schedules_a_hidden_retry_wake() {
        let ctx = egui::Context::default();
        for _ in 0..3 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
            output.textures_delta.clear();
        }
        let delays = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&delays);
        ctx.set_request_repaint_callback(move |request| {
            recorded
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request.delay);
        });
        let mut state = OverlayState::new().with_page_clock(PageClock::from_fn(|| 0.0));
        state.set_window_visible(false);
        state.set_repaint_context(&ctx);
        state.connect_jungler();
        let requests = state.take_jungler_requests();
        assert_eq!(requests.len(), 1);
        state.commit_jungler_snapshot(requests[0], Err("offline".into()));
        assert_eq!(
            *delays.lock().unwrap_or_else(PoisonError::into_inner),
            vec![Duration::from_millis(5001)]
        );
    }

    #[test]
    fn host_eof_wakes_a_hidden_window() {
        let (ctx, requests) = repaint_counter();
        let mut state = OverlayState::new();
        state.set_window_visible(false);
        state.set_repaint_context(&ctx);
        state.note_host_eof();
        assert!(state.host_eof());
        assert_eq!(requests.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_delayed_conflict_snapshot_cannot_replace_a_newer_profile_event() {
        let mut state = OverlayState::new();
        let ticket = state
            .prefs_mut()
            .set_item(PROFILES_KEY, "{}")
            .expect("queued")
            .ticket;
        state.mark_profile_write_pending();
        let conflict = format!(
            "{}{}",
            companion_ipc::commands::STORAGE_CONFLICT_PREFIX,
            PROFILES_KEY
        );
        let revision = state
            .finish_write(&ticket, &Err(conflict))
            .expect("conflict");
        let latest = r#"{"defaultLayout":{"hidden":["jungler"]}}"#;
        state.apply_storage(
            serde_json::json!({"key": PROFILES_KEY, "sourceId": "main", "value": latest}),
            Duration::ZERO,
        );
        state.adopt_conflict_value(PROFILES_KEY, revision, Some(Some("{}".to_owned())));
        assert_eq!(state.prefs().get(PROFILES_KEY), Some(latest));
        assert!(state.effective_layout().is_hidden("jungler"));
        assert!(!state.profile_write_in_flight());
    }

    #[test]
    fn a_conflict_release_keeps_rollback_and_unblocks_profiles() {
        let base = r#"{"version":1,"defaultLayout":{"hidden":[]}}"#;
        let ours = r#"{"version":1,"defaultLayout":{"hidden":["skills"]}}"#;
        let mut state = OverlayState::new();
        state.apply_storage_snapshot([(PROFILES_KEY, base)]);
        let mutation = state
            .prefs_mut()
            .set_item(PROFILES_KEY, ours)
            .expect("our guarded write is queued");
        let ticket = mutation.ticket;
        state.mark_profile_write_pending();
        let conflict = format!(
            "{}{}",
            companion_ipc::commands::STORAGE_CONFLICT_PREFIX,
            PROFILES_KEY
        );
        let revision = state
            .finish_write(&ticket, &Err(conflict))
            .expect("conflict");
        assert!(state.profile_write_in_flight());
        state.adopt_conflict_value(PROFILES_KEY, revision, None);
        assert!(!state.profile_write_in_flight());
        assert_eq!(state.prefs().get(PROFILES_KEY), Some(base));
        assert!(!state.effective_layout().is_hidden("skills"));
        state.apply_storage(
            serde_json::json!({"key": PROFILES_KEY, "sourceId": "main", "value": ours}),
            Duration::ZERO,
        );
        assert!(state.effective_layout().is_hidden("skills"));
    }

    #[test]
    fn a_conflict_snapshot_without_the_key_removes_the_rolled_back_document() {
        let mut state = OverlayState::new();
        state.apply_storage_snapshot([(PROFILES_KEY, r#"{"defaultLayout":{"hidden":["wards"]}}"#)]);
        assert!(state.effective_layout().is_hidden("wards"));
        let revision = state.prefs().key_revision(PROFILES_KEY);
        state.adopt_conflict_value(PROFILES_KEY, revision, Some(None));
        assert_eq!(state.prefs().get(PROFILES_KEY), None);
        assert!(!state.effective_layout().is_hidden("wards"));
    }

    #[test]
    fn a_conflict_loser_adopts_the_winners_value_without_a_write_failure() {
        // The host's stored document moved past our guarded write's
        // `expected`: the winner's echo arrived while our ticket was
        // pending and was dropped, the ticket rolls back without
        // recording a failure, and the winner's value is adopted from
        // the fresh snapshot — no retry of the losing write.
        let base = r#"{"version":1,"defaultLayout":{"hidden":[]}}"#;
        let ours = r#"{"version":1,"defaultLayout":{"hidden":["skills"]}}"#;
        let winner = r#"{"version":1,"defaultLayout":{"hidden":["wards"]}}"#;
        let mut state = OverlayState::new();
        state.apply_storage_snapshot([(PROFILES_KEY, base)]);

        let mutation = state
            .prefs_mut()
            .set_item(PROFILES_KEY, ours)
            .expect("our guarded write is queued");
        let ticket = mutation.ticket;
        // The winner's echo lands while our write is pending: dropped.
        let dropped = state.prefs_mut().apply_remote_change(&RemoteChange {
            key: PROFILES_KEY.to_owned(),
            value: Some(winner.to_owned()),
            source_id: "main".to_owned(),
        });
        assert!(
            dropped.is_none(),
            "foreign echo loses against the pending write"
        );

        state.mark_profile_write_pending();
        let conflict = format!(
            "{}{}",
            companion_ipc::commands::STORAGE_CONFLICT_PREFIX,
            PROFILES_KEY
        );
        let revision = state
            .finish_write(&ticket, &Err(conflict))
            .expect("conflict");
        assert!(state.profile_write_in_flight());
        state.adopt_conflict_value(PROFILES_KEY, revision, Some(Some(winner.to_owned())));

        assert!(!state.profile_write_in_flight());
        assert_eq!(state.prefs().get(PROFILES_KEY), Some(winner));
        assert!(
            state.prefs_mut().take_write_errors().is_empty(),
            "a conflict is the other writer winning, not a write failure"
        );
        assert!(
            state.effective_layout().is_hidden("wards"),
            "the resolution follows the winner's document"
        );
        assert!(!state.effective_layout().is_hidden("skills"));
    }
}
