//! Whether a panel may paint. Pure: the shell reads the store and asks here.
//!
//! The combinations are the ones `ui/overlay.js` distinguishes: master switch
//! (`overlaysAllowed`), the panel's own storage switch, evidence freshness
//! (`evidenceRemainingMs`, TTL from overlay.js:18), hold-to-show
//! (`panelHoldVisible`) and move mode, which forces the grabbable panels
//! visible past the other gates. Which panels ask for fresh evidence, and by
//! which rule, is [`Panel::freshness`].

use std::collections::BTreeSet;
use std::time::Duration;

use companion_core::overlay::panels::MOVABLE_PANEL_IDS;
use companion_core::overlay_cards::registry::read_switch;
use companion_core::prefs::{hold_config_for, HoldConfig, HoldMode, OverlayHold};

/// Evidence older than this is not fresh.
///
/// ui/overlay.js:18 — `const EVIDENCE_TTL_MS = 1200`. Where the boundary
/// lies depends on the panel, see [`Bound`]: `evidenceRemainingMs`
/// (overlay.js:955, `monotonic <= EVIDENCE_TTL_MS`) keeps an age of exactly
/// 1200 ms fresh.
const EVIDENCE_TTL: Duration = Duration::from_millis(1_200);

/// One panel the shell asks about. The ids match the DOM ids in
/// `ui/overlay.html` and the hold registry in `ui/shared.js`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    /// `#panel`, the item-progress plate.
    Items,
    /// `#skills`.
    Skills,
    /// `#itemdiff`.
    ItemDiff,
    /// `#wards`.
    Wards,
    /// `#timers`, the shared timeline.
    Timers,
    /// Inhibitor rows and the `#inhibitor-timers` layer. Not movable.
    Inhibitors,
    /// `#jungler`.
    Jungler,
    /// `#jungle-route`.
    JungleRoute,
    /// `#augment-badges`.
    Augments,
    /// `#minimap-timers`. Follows the timer switch.
    Minimap,
    /// The live evidence stream itself (item progress, timers, route).
    Live,
    /// Heal relics. Their opt-in is the backend-owned tracker config.
    Relics,
}

impl Panel {
    pub const ALL: [Panel; 12] = [
        Self::Items,
        Self::Skills,
        Self::ItemDiff,
        Self::Wards,
        Self::Timers,
        Self::Inhibitors,
        Self::Jungler,
        Self::JungleRoute,
        Self::Augments,
        Self::Minimap,
        Self::Live,
        Self::Relics,
    ];

    /// Panels `body.moving` forces visible (ui/overlay.html:74-80, and
    /// `#jungler` by ui/jungle-tracker.css:18), in the z-order the shell
    /// paints and hit-tests them. The list is derived from core's movable
    /// ids ([`MOVABLE_PANEL_IDS`]) — the one list the editor and this shell
    /// share — never re-listed here.
    pub const MOVABLE: [Panel; 6] = movable_panels();

    /// The panel behind a core movable id (`panel` is [`Panel::Items`]),
    /// `None` for every id that may not move. The reverse of
    /// [`Panel::MOVABLE`]'s derivation, for the profile order seeding.
    pub fn from_movable_id(id: &str) -> Option<Panel> {
        Panel::MOVABLE
            .iter()
            .find(|panel| panel.hold_id() == id)
            .copied()
    }

    /// Storage key of the panel switch, byte-identical to contract.md.
    pub fn switch_key(self) -> &'static str {
        use companion_core::prefs::keys;
        match self {
            // #panel reads itemProgress_v1 (overlay.js:357).
            Self::Items | Self::Live => keys::ITEM_PROGRESS_V1,
            Self::Skills => keys::SKILLS_V1,
            Self::ItemDiff => keys::ITEMDIFF_V1,
            Self::Wards => keys::WARDS_V1,
            // The minimap timer layer follows timers_v1 (overlay.js:1114).
            Self::Timers | Self::Minimap => keys::TIMERS_V1,
            Self::Inhibitors => keys::INHIBITORS_V1,
            Self::Jungler => keys::JUNGLE_TRACKER_V1,
            Self::JungleRoute => keys::JUNGLE_ROUTE_V1,
            Self::Augments => keys::MAYHEM_TIER_V1,
            Self::Relics => keys::RELIC_TRACKER_V1,
        }
    }

    /// DOM id, also the key inside `overlayHold_v1`.
    pub fn hold_id(self) -> &'static str {
        match self {
            Self::Items | Self::Live => "panel",
            Self::Skills => "skills",
            Self::ItemDiff => "itemdiff",
            Self::Wards => "wards",
            Self::Timers | Self::Minimap => "timers",
            Self::Inhibitors => "inhibitors",
            Self::Jungler => "jungler",
            Self::JungleRoute => "jungle-route",
            Self::Augments => "augment-badges",
            Self::Relics => "timers",
        }
    }

    /// Which of the freshness checks of the JS this panel is decided by.
    ///
    /// Only the panels the JS ties to `evidenceRemainingMs` (overlay.js:952)
    /// or to a TTL of their own carry an age; the rest paint whatever the
    /// last event said, so an old observation must never hide them.
    pub(crate) fn freshness(self) -> Freshness {
        match self {
            // Next buy (`render`, overlay.js:356), item diff, skills, wards,
            // the objective and death rows of the timeline (`renderTimers`
            // without the inhibitor rows) and the jungler panel never ask for
            // evidence age. The jungler's tracker snapshot has windows of its
            // own (the game counts as over 15 s after its clock stopped, a
            // probability frame lives 3.5 s from its arrival, a sighting
            // strip 180 s); `companion_core::overlay::jungler_page` keeps
            // them on the store's monotonic clock.
            Self::Items
            | Self::Skills
            | Self::ItemDiff
            | Self::Wards
            | Self::Timers
            | Self::Jungler => Freshness::None,
            // The augment cards run on the lifetimes their snapshot leaves
            // when it arrives; the payload carries no wall-clock observation.
            Self::Augments => Freshness::Remaining,
            // `liveEvidenceAllowed` (inhibitor rows and layer, jungle route)
            // and the live stream itself.
            Self::Inhibitors | Self::JungleRoute | Self::Live => Freshness::Both(Bound::Inclusive),
            // The marker frame of `MinimapTimers.create().fresh`
            // (minimap-timers.js:116) compares with `<`, not `<=`.
            Self::Minimap => Freshness::Both(Bound::Exclusive),
            // The heal layer needs `liveEvidenceAllowed` (overlay.js:1074)
            // and `relicRemainingMs` (:1084).
            Self::Relics => Freshness::LiveAndOwn,
        }
    }
}

/// Byte-wise equality for the const derivation below (`str` comparison is
/// not a const operation).
const fn const_str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut index = 0;
    while index < a.len() {
        if a[index] != b[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// The panel behind a core movable id. This is only the id translation; which
/// ids are movable at all is answered by core ([`MOVABLE_PANEL_IDS`]).
const fn panel_of_movable_id(id: &str) -> Panel {
    if const_str_eq(id, "panel") {
        Panel::Items
    } else if const_str_eq(id, "skills") {
        Panel::Skills
    } else if const_str_eq(id, "wards") {
        Panel::Wards
    } else if const_str_eq(id, "timers") {
        Panel::Timers
    } else if const_str_eq(id, "jungler") {
        Panel::Jungler
    } else if const_str_eq(id, "jungle-route") {
        Panel::JungleRoute
    } else {
        Panel::Live
    }
}

/// [`Panel::MOVABLE`], mapped out of core's id list in its order.
const fn movable_panels() -> [Panel; 6] {
    let mut panels = [Panel::Live; 6];
    let mut index = 0;
    while index < MOVABLE_PANEL_IDS.len() {
        panels[index] = panel_of_movable_id(MOVABLE_PANEL_IDS[index]);
        index += 1;
    }
    panels
}

/// Whether an age of exactly the TTL still counts as fresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// `age <= TTL`, as `evidenceRemainingMs` compares.
    Inclusive,
    /// `age < TTL`, as the minimap marker frame compares.
    Exclusive,
}

impl Bound {
    /// What an age on the monotonic clock leaves of the TTL; `None` once the
    /// age is past the boundary. The one place that knows where the boundary
    /// lies, so the freshness check and the expiry cannot disagree: a rest of
    /// zero is the boundary itself, fresh when inclusive and gone when not.
    fn left(self, age: Duration) -> Option<Duration> {
        let left = EVIDENCE_TTL.checked_sub(age)?;
        match self {
            Self::Inclusive => Some(left),
            Self::Exclusive => (!left.is_zero()).then_some(left),
        }
    }

    /// [`left`](Self::left) for an age in Unix milliseconds. An age that is
    /// NaN, negative (a future time) or past the TTL leaves nothing, like the
    /// JS comparison chain.
    fn left_ms(self, age_ms: f64) -> Option<Duration> {
        let left_ms = EVIDENCE_TTL.as_millis() as f64 - age_ms;
        let within = age_ms >= 0.0
            && match self {
                Self::Inclusive => left_ms >= 0.0,
                Self::Exclusive => left_ms > 0.0,
            };
        within.then(|| Duration::from_secs_f64(left_ms / 1000.0))
    }
}

/// How the age of a panel's evidence is judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freshness {
    /// No age check: the panel paints from the last event whatever its age.
    None,
    /// The time since the receipt is below both lifetimes the payload left at
    /// its arrival ([`Deadlines`]).
    Remaining,
    /// The monotonic half and the Unix half of `evidenceRemainingMs`: the
    /// payload has to carry a finite observation time, and receipt and
    /// observation are both within the TTL.
    Both(Bound),
    /// The panel's own stream and the live stream each pass both halves, each
    /// kept by its own stamps: one stream renewing does not renew the other.
    LiveAndOwn,
}

/// The wall-clock half of the evidence check: when the payload says it was
/// observed and what the wall clock says now, both in Unix milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallObservation {
    pub observed_ms: f64,
    pub now_ms: f64,
}

impl WallObservation {
    pub(crate) fn age_ms(self) -> f64 {
        self.now_ms - self.observed_ms
    }
}

/// The stamps of one evidence stream: when it arrived, on the clock of
/// [`GateInput::now`], and what its payload says about its observation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    pub received_at: Duration,
    /// `None` when the payload carries no finite `observedAtUnixMs`; a check
    /// of the Unix half then finds no evidence.
    pub observed: Option<WallObservation>,
}

/// How long a snapshot stays usable after its arrival, measured from the
/// receipt on the monotonic clock. The payload reports how old its content
/// already was when it was sent (augment-selection.js:237-254): the TTL the
/// payload names, capped at the shell's own, minus those ages and the time
/// the transfer took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deadlines {
    /// `ttl - freshnessAgeMs - transportAge`, floored at zero.
    pub evidence: Duration,
    /// `ttl - max(visibilityAgeMs, identityAgeMs) - transportAge`, floored at
    /// zero. `None` when the payload lacks either age: the JS then has no
    /// visibility deadline and never shows the cards.
    pub visibility: Option<Duration>,
}

impl Deadlines {
    /// The lifetimes of an `augment-selection` payload, or `None` when its
    /// timing fields are unusable (the JS treats such a snapshot as invalid
    /// and shows nothing). `transport_age` is how long the snapshot spent in
    /// transit before it was stamped: zero for an event, the request time for
    /// a hydration reply.
    ///
    /// Only the timing fields are read here; the rest of the snapshot's
    /// validity is not the gate's business. A TTL that is not a number, or
    /// is not above zero, is unusable (the JS would also accept a numeric
    /// string there through coercion).
    pub fn from_payload(raw: &serde_json::Value, transport_age: Duration) -> Option<Self> {
        let ttl_ms = EVIDENCE_TTL.as_millis() as f64;
        let ttl_ms = match raw.get("evidenceTtlMs") {
            None | Some(serde_json::Value::Null) => ttl_ms,
            Some(value) => value.as_f64()?.min(ttl_ms),
        };
        if ttl_ms <= 0.0 {
            return None;
        }
        let transport_ms = transport_age.as_secs_f64() * 1000.0;
        let remaining = |age_ms: f64| {
            Duration::from_secs_f64((ttl_ms - age_ms - transport_ms).max(0.0) / 1000.0)
        };
        let evidence = remaining(age_ms(raw, "freshnessAgeMs")?);
        let visibility = age_ms(raw, "visibilityAgeMs")
            .zip(age_ms(raw, "identityAgeMs"))
            .map(|(visibility, identity)| remaining(visibility.max(identity)));
        Some(Self {
            evidence,
            visibility,
        })
    }
}

/// An age field the JS accepts: a non-negative safe integer
/// (augment-selection.js:5, `integer`).
fn age_ms(raw: &serde_json::Value, key: &str) -> Option<f64> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    raw.get(key)?
        .as_f64()
        .filter(|age| age.fract() == 0.0 && (0.0..=MAX_SAFE_INTEGER).contains(age))
}

/// Everything `visible` reads. The shell fills it from the store; the gate
/// does not reach into the store itself, so the tests can build any case.
#[derive(Clone, Debug)]
pub struct GateInput {
    pub master_enabled: bool,
    pub switch_on: bool,
    /// Receipt time of the evidence the panel paints from, on the same clock
    /// as `now`. `None` means nothing has arrived.
    pub received_at: Option<Duration>,
    /// The wall-clock observation of that evidence. `None` when the payload
    /// carries no finite `observedAtUnixMs`; a panel that asks for both
    /// halves then has no evidence.
    pub observed: Option<WallObservation>,
    /// The live stream's stamps, whichever stream the panel paints from. Only
    /// a panel that needs the live evidence next to its own reads them.
    pub live: Option<Stamp>,
    /// The lifetimes the panel's payload left at its arrival, for a panel
    /// judged by [`Freshness::Remaining`]. `None` when its timing is unusable.
    pub deadlines: Option<Deadlines>,
    pub now: Duration,
    pub hold_mode: HoldMode,
    pub hold_key: String,
    pub down_keys: BTreeSet<String>,
    pub moving: bool,
    pub window_hidden: bool,
    /// The adaptive-profile mask for this panel: `false` when the
    /// effective profile layout hides the visual module this panel
    /// belongs to ([`VISUAL_MODULES`](companion_core::overlay::profiles::VISUAL_MODULES)
    /// maps gate panels to modules). A profile can only ever AND this
    /// away; it never grants what the other inputs deny.
    pub profile_permits: bool,
}

/// What a panel shows while move mode is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveView {
    /// Nothing: the master switch is off, the window is hidden, or the panel
    /// is not grabbable.
    Hidden,
    /// The panel has nothing to show; its name stands in as the thing to grab.
    Placeholder,
    /// The panel keeps what it shows outside move mode.
    Content,
}

/// The decision. Stateless; the TTL lives in [`EVIDENCE_TTL`].
#[derive(Clone, Copy, Debug, Default)]
pub struct PanelGate;

impl PanelGate {
    pub fn new() -> Self {
        Self
    }

    /// Whether `panel` may paint for this input.
    pub fn visible(self, panel: Panel, input: &GateInput) -> bool {
        // The master switch wins over move mode: overlay.js only sets
        // `moving` while overlays are allowed.
        if !input.master_enabled {
            return false;
        }
        // A hidden window skips renderAllPanels entirely (overlay.js:757).
        if input.window_hidden {
            return false;
        }
        // Move mode forces the grabbable panels visible past hold, switch
        // and evidence (ui/overlay.html, `body.moving`).
        if input.moving && Panel::MOVABLE.contains(&panel) {
            return true;
        }
        // The profile mask hides output past every other gate (move mode
        // above still shows the grabbable panels so they stay movable);
        // it can never show what switch, hold or freshness deny.
        if !input.profile_permits {
            return false;
        }
        if !input.switch_on {
            return false;
        }
        if panel == Panel::ItemDiff {
            return !input.moving && input.down_keys.contains(&input.hold_key);
        }
        if !self.hold_open(input) {
            return false;
        }
        self.fresh(panel.freshness(), input)
    }

    /// Whether the renderer of `panel` builds its content in this state: the
    /// panel's own gates (master switch, its switch, evidence age) as outside
    /// move mode, without the hold, which only hides what was built, and for
    /// a shown window (a hidden one does not render at all, overlay.js:766).
    pub fn renders(self, panel: Panel, input: &GateInput) -> bool {
        let mut outside = input.clone();
        outside.moving = false;
        outside.window_hidden = false;
        outside.hold_mode = HoldMode::Always;
        self.visible(panel, &outside)
    }

    /// What `panel` shows when move mode starts. `has_model` says whether the
    /// panel's node holds content then: what its renderer built last and did
    /// not empty since (`move_mode::Retained`, filled by the shell from
    /// [`renders`](Self::renders) and `move_mode::panel_render`).
    ///
    /// The page forces every grabbable panel on screen (ui/overlay.html:74-80,
    /// ui/jungle-tracker.css:18) and leaves the children in it; the renderers
    /// only stop at the mode's start (overlay.js:357 and the likes). So a
    /// panel a hold hides keeps its content, one the switch emptied or that
    /// never had any gets the name, and whether the window shows is the only
    /// thing the gate still decides live.
    pub fn move_view(self, panel: Panel, input: &GateInput, has_model: bool) -> MoveView {
        // A panel is grabbable only while overlays are allowed and the page is
        // shown; `visible` owns both conditions.
        if !self.visible(panel, input) || !Panel::MOVABLE.contains(&panel) {
            return MoveView::Hidden;
        }
        // overlay.js:248-250 — the real route is cleared before the
        // placeholder is added.
        if panel != Panel::JungleRoute && has_model {
            MoveView::Content
        } else {
            MoveView::Placeholder
        }
    }

    /// The panel switch as `ui/shared.js` reads it.
    ///
    /// Default-on panels are off only at the literal `"0"`. Opt-in panels are
    /// on only at the literal `"1"`. The jungler and relic switches are owned
    /// by the backend; absent means off, same as the other opt-ins.
    pub fn switch_on(self, panel: Panel, stored: Option<&str>) -> bool {
        let default_on = !matches!(
            panel,
            Panel::Wards | Panel::JungleRoute | Panel::Augments | Panel::Jungler | Panel::Relics
        );
        read_switch(stored, default_on)
    }

    /// Hold config for a panel, via the shared default (hold on Tab).
    pub fn hold_for(hold: &OverlayHold, panel: Panel) -> HoldConfig {
        hold_config_for(hold, panel.hold_id())
    }

    /// Whether the evidence in `input` is fresh by `panel`'s rule, with the
    /// switch, hold and move-mode decisions left to the caller. The minimap
    /// layer combines the pieces the way `renderObservedMinimapLayers` does.
    pub fn evidence_fresh(self, panel: Panel, input: &GateInput) -> bool {
        self.fresh(panel.freshness(), input)
    }

    /// How long the evidence in `input` stays fresh by `rule`, from
    /// `input.now`; `None` when it is not fresh now. The minimap layer plans
    /// its expiry render on it, the way `scheduleEvidenceExpiry` reads
    /// `evidenceRemainingMs` of both streams.
    pub fn evidence_left(self, rule: Freshness, input: &GateInput) -> Option<Duration> {
        self.remaining(rule, input)
    }

    /// `panelHoldVisible` for the hold in `input`.
    pub fn hold_visible(self, input: &GateInput) -> bool {
        self.hold_open(input)
    }

    fn hold_open(self, input: &GateInput) -> bool {
        // ui/shared.js:938 — "always", or the panel's key is held.
        input.hold_mode == HoldMode::Always || input.down_keys.contains(&input.hold_key)
    }

    /// `panelHoldVisible` for a hold config and the keys that are down.
    pub fn hold_allows(config: &HoldConfig, down_keys: &BTreeSet<String>) -> bool {
        config.mode == HoldMode::Always || down_keys.contains(&config.key)
    }

    /// How long until the panel leaves the screen because its evidence ages
    /// out, for a panel that is on screen now by that evidence. `None` when
    /// nothing is pending: the panel is hidden already, carries no TTL, or
    /// stays visible past it (move mode forces the movable panels).
    ///
    /// The shell draws again at this time plus a millisecond, the way
    /// `scheduleEvidenceExpiry` (overlay.js:966-976) re-renders at
    /// `floor(remaining) + 1`; without it a frame only comes with the next
    /// event or the idle tick.
    pub fn next_expiry(self, panel: Panel, input: &GateInput) -> Option<Duration> {
        if input.moving && Panel::MOVABLE.contains(&panel) {
            return None;
        }
        if !self.visible(panel, input) {
            return None;
        }
        self.remaining(panel.freshness(), input)
    }

    /// Whether the evidence in `input` is fresh under `rule`. A panel without
    /// an age check is always fresh; for the others the answer is whether
    /// anything is [left](Self::remaining).
    fn fresh(self, rule: Freshness, input: &GateInput) -> bool {
        rule == Freshness::None || self.remaining(rule, input).is_some()
    }

    /// How long the evidence in `input` stays fresh under `rule`, measured from
    /// `input.now`. `None` when it is not fresh now, and for a panel that has
    /// no age check, which has no expiry to plan for.
    fn remaining(self, rule: Freshness, input: &GateInput) -> Option<Duration> {
        match rule {
            Freshness::None => None,
            Freshness::Remaining => Self::lifetimes_left(input),
            Freshness::Both(bound) => {
                Self::stream_left(input.received_at, input.observed, bound, input.now)
            }
            Freshness::LiveAndOwn => {
                let live = Self::stream_left(
                    input.live.map(|live| live.received_at),
                    input.live.and_then(|live| live.observed),
                    Bound::Inclusive,
                    input.now,
                )?;
                let own = Self::stream_left(
                    input.received_at,
                    input.observed,
                    Bound::Inclusive,
                    input.now,
                )?;
                Some(live.min(own))
            }
        }
    }

    /// Both halves of `evidenceRemainingMs` (ui/overlay.js:952-956) for one
    /// stream's stamps: what the nearer of the two leaves.
    fn stream_left(
        received_at: Option<Duration>,
        observed: Option<WallObservation>,
        bound: Bound,
        now: Duration,
    ) -> Option<Duration> {
        // Monotonic half. Nothing received, or a receipt in the future
        // (`monotonic >= 0` fails), is no evidence.
        let received = received_at
            .and_then(|received_at| now.checked_sub(received_at))
            .and_then(|age| bound.left(age))?;
        // Unix half. No observation is no evidence, like a payload whose
        // `observedAtUnixMs` is not a finite number.
        let observed = observed.and_then(|wall| bound.left_ms(wall.age_ms()))?;
        Some(received.min(observed))
    }

    /// augment-selection.js:209 — `now() < deadline && now() < visibilityDeadline`,
    /// both measured from the receipt on the monotonic clock. The comparisons
    /// are strict, so the smaller lifetime minus the age leaves nothing at zero.
    fn lifetimes_left(input: &GateInput) -> Option<Duration> {
        let (received_at, deadlines) = (input.received_at?, input.deadlines?);
        // A receipt in the future is not evidence.
        let age = input.now.checked_sub(received_at)?;
        // Without a visibility lifetime the JS never shows the cards.
        let lifetime = deadlines.evidence.min(deadlines.visibility?);
        lifetime.checked_sub(age).filter(|left| !left.is_zero())
    }
}
