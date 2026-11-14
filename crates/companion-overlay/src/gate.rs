//! Whether a panel may paint. Pure: the shell reads the store and asks here.
//!
//! The combinations are the ones `ui/overlay.js` distinguishes: master switch
//! (`overlaysAllowed`), the panel's own storage switch, evidence freshness
//! (`evidenceRemainingMs`, TTL from overlay.js:18), hold-to-show
//! (`panelHoldVisible`) and move mode, which forces the grabbable panels
//! visible past the other gates.

use std::collections::BTreeSet;
use std::time::Duration;

use companion_core::prefs::{hold_config_for, HoldConfig, HoldMode, OverlayHold};

/// Evidence older than this is not fresh.
///
/// ui/overlay.js:18 — `const EVIDENCE_TTL_MS = 1200`. The boundary is
/// inclusive: an age of exactly 1200 ms is still fresh (overlay.js:946,
/// `monotonic <= EVIDENCE_TTL_MS`).
pub const EVIDENCE_TTL: Duration = Duration::from_millis(1_200);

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

    /// Panels `body.moving` forces visible (ui/overlay.html:74-75).
    pub const MOVABLE: [Panel; 7] = [
        Self::Items,
        Self::Skills,
        Self::ItemDiff,
        Self::Wards,
        Self::Timers,
        Self::Jungler,
        Self::JungleRoute,
    ];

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

    /// Whether this panel consults the 1200 ms evidence TTL.
    ///
    /// Skills, wards and the jungler panel render off their own snapshot,
    /// which carries no `evidenceRemainingMs` check in overlay.js. The
    /// dragon, baron and death rows of the timeline are the same: they render
    /// off the last payload until one says the game is over, and only the
    /// inhibitor rows (`liveEvidenceAllowed`, overlay.js:995) age out.
    fn needs_evidence(self) -> bool {
        matches!(
            self,
            Self::Items
                | Self::ItemDiff
                | Self::Inhibitors
                | Self::JungleRoute
                | Self::Augments
                | Self::Minimap
                | Self::Live
                | Self::Relics
        )
    }
}

/// Everything `visible` reads. The shell fills it from the store; the gate
/// does not reach into the store itself, so the tests can build any case.
#[derive(Clone, Debug)]
pub struct GateInput {
    pub master_enabled: bool,
    pub switch_on: bool,
    /// Receipt time of the evidence the panel paints from. `None` means
    /// nothing has arrived.
    pub received_at: Option<Duration>,
    pub now: Duration,
    pub hold_mode: HoldMode,
    pub hold_key: String,
    pub down_keys: BTreeSet<String>,
    pub moving: bool,
    pub window_hidden: bool,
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
        if !input.switch_on {
            return false;
        }
        if !self.hold_open(input) {
            return false;
        }
        if panel.needs_evidence() && !self.fresh(input) {
            return false;
        }
        true
    }

    /// `#timers` opens when either row group may paint (overlay.js:201-204
    /// and the combined switch check at overlay.js:533).
    pub fn timers_visible(self, timers: &GateInput, inhibitors: &GateInput) -> bool {
        self.visible(Panel::Timers, timers) || self.visible(Panel::Inhibitors, inhibitors)
    }

    /// The panel switch as `ui/shared.js` reads it.
    ///
    /// Default-on panels are off only at the literal `"0"`. Opt-in panels are
    /// on only at the literal `"1"`. The jungler and relic switches are owned
    /// by the backend; absent means off, same as the other opt-ins.
    pub fn switch_on(self, panel: Panel, stored: Option<&str>) -> bool {
        match panel {
            Panel::Wards
            | Panel::JungleRoute
            | Panel::Augments
            | Panel::Jungler
            | Panel::Relics => stored == Some("1"),
            _ => stored != Some("0"),
        }
    }

    /// Hold config for a panel, via the shared default (hold on Tab).
    pub fn hold_for(hold: &OverlayHold, panel: Panel) -> HoldConfig {
        hold_config_for(hold, panel.hold_id())
    }

    fn hold_open(self, input: &GateInput) -> bool {
        // ui/shared.js:938 — "always", or the panel's key is held.
        input.hold_mode == HoldMode::Always || input.down_keys.contains(&input.hold_key)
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
        if !panel.needs_evidence() || !self.visible(panel, input) {
            return None;
        }
        if input.moving && Panel::MOVABLE.contains(&panel) {
            return None;
        }
        self.remaining(input)
    }

    /// What is left of [`EVIDENCE_TTL`] for the evidence in `input`; `None`
    /// when it is not fresh. The one place that knows the freshness boundary,
    /// so `fresh` and the expiry cannot disagree.
    fn remaining(self, input: &GateInput) -> Option<Duration> {
        let received_at = input.received_at?;
        // A receipt in the future is not evidence (monotonic >= 0 fails).
        let age = input.now.checked_sub(received_at)?;
        EVIDENCE_TTL.checked_sub(age)
    }

    /// ui/overlay.js:943-948, monotonic half. The Unix half needs a wall clock
    /// the payload carries; the shell passes the tighter of the two ages as
    /// `received_at` when it has both.
    fn fresh(self, input: &GateInput) -> bool {
        self.remaining(input).is_some()
    }
}
