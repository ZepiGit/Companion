//! The eframe app. Each frame reads the store, asks `PanelGate` and calls the
//! panels; the shell decides which of them may paint.
//!
//! Panels sit absolutely positioned like the JS ones: the start position per
//! panel comes from `layout` (anchors, saved `overlayPanelPos_v1`, stack).
//! In move mode every movable panel keeps the content it has and gets the
//! dashed outline on top, an empty one shows its name instead
//! (`PanelGate::move_view`, ui/overlay.html:73-87). The panels drag through
//! `drag`, and a "Fertig" button ends the mode. Hold panels stay hidden
//! until their key is down: the gate resolves each panel's `overlayHold_v1`
//! entry through `PanelGate::hold_for` and only opens while the `global-key`
//! set has it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::i18n::{t as tr, Lang};
use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::{AssetVersions, ItemDiffView};
use companion_core::overlay::jungle_route::{RouteRequest, RouteView};
use companion_core::overlay::jungler_page::{Content as JunglerContent, HydrationId, IconLookup};
use companion_core::overlay::next_buy::NextBuyModel;
use companion_core::overlay::panels::{
    clamp_panel_scale, placement_from_position, read_panel_pos, scaled_panel_size, PanelPlacement,
    PanelPos, DEFAULT_PANEL_SCALE,
};
use companion_core::overlay::profiles::{
    update_placement, Placement as ProfilePlacement, ProfileMutation, PROFILES_KEY,
};
use companion_core::overlay::skills::{ChampionTable, SkillsModel};
use companion_core::overlay::timeline::{self, Timeline, TimelineInput};
use companion_core::overlay::wards::WardsModel;
use companion_core::overlay_cards::registry::OVERLAY_PANELS;
use companion_core::prefs::{keys, HoldMode, Mutation};
use companion_ipc::events::AppEvent;
use egui::Color32;

use crate::catalog::ItemCatalog;
use crate::drag::PanelDrag;
use crate::gate::{Deadlines, GateInput, MoveView, Panel, PanelGate, Stamp, WallObservation};
use crate::gesture::{self, Step};
use crate::hydration::Snapshot;
use crate::icons::{Icon, IconCache};
use crate::jungle_route::{self, RingClock};
use crate::jungler::{PulseClock, PULSE_FRAME};
use crate::layout;
use crate::move_mode;
use crate::panels::augment_badges;
use crate::panels::heatmap::{self, HeatTexture};
use crate::panels::item_diff_scoreboard;
use crate::panels::jungle_route as route_panel;
use crate::panels::jungler as jungler_panel;
use crate::panels::next_buy;
use crate::panels::skills;
use crate::panels::timers;
use crate::panels::wards;
use crate::panels::{self, PanelCtx};
use crate::store::{OverlayState, Parsed, RawPayload, Received};
use crate::theme::{css_color, mono_bold, Theme};

/// Default of the opacity slider when the key is absent (ui/overlay.js:70).
pub const DEFAULT_OPACITY_PERCENT: f64 = companion_core::overlay::next_buy::DEFAULT_OPACITY_PERCENT;

/// The frame interval while nothing is due earlier.
const IDLE_REPAINT: Duration = Duration::from_millis(250);

/// Added to the whole milliseconds left of the evidence: the boundary itself
/// is still fresh, so the frame has to land after it (`+ 1` of
/// ui/overlay.js:976).
pub(crate) const EXPIRY_MARGIN: Duration = Duration::from_millis(1);

/// `duration` rounded down to whole milliseconds, the `Math.floor` of
/// ui/overlay.js:976. Down plus the margin still lands after the boundary
/// (199.5 ms left asks for 200 ms); rounding up first would ask for 201 ms.
pub(crate) fn whole_ms(duration: Duration) -> Duration {
    Duration::from_millis(duration.as_millis() as u64)
}

/// What the shell needs from its host process: the two things
/// `ui/overlay.js` invokes that the overlay process must send itself. The
/// pipe side implements it over the session; preview and the test harness
/// pass `None`, exactly like the pages before a backend exists.
pub trait Shell: Send + Sync {
    /// `AppStorage.setItem(POS_KEY, …)` (overlay.js:185-189): the queue's
    /// write goes out as `storage_set`, and the pref-store ticket is
    /// confirmed or rolled back once the host answered. Preview and the
    /// tests that record nothing save nowhere.
    fn save_panel_pos(&self, _mutation: Mutation) {}
    /// Any other `AppStorage.setItem` the shell makes (the build target a
    /// hotkey sets, see [`apply_event`]). It leaves through the same FIFO write
    /// chain as the position, so hosts only know the one chain and the default
    /// forwards.
    fn save_pref(&self, mutation: Mutation) {
        self.save_panel_pos(mutation);
    }
    /// A guarded write: the mutation carries the optimistic mirror value,
    /// `expected` the stored value it was decided from (the profile
    /// document a drop merges into). The host refuses with a storage
    /// conflict when its value moved on. Hosts without the guard forward
    /// to the plain write, exactly like the writers before the contract.
    fn save_pref_with_expected(&self, mutation: Mutation, _expected: Option<String>) {
        self.save_pref(mutation);
    }
    /// The "Fertig" button of move mode (ui/overlay.js:1127). Preview and
    /// the tests that record nothing relay it nowhere.
    fn finish_move_mode(&self) {}
    /// `invoke("publish_native_overlay_minimap", { frame })`
    /// (ui/overlay.js:1138). A host that refuses it clears the store's
    /// bridge memory, so the same frame goes out again at the next render.
    /// Preview and the tests that do not look at the bridge send nothing.
    fn publish_minimap(&self, _frame: serde_json::Value) {}
    /// `invoke("get_jungle_route", { championKey, side })`
    /// (ui/overlay.js:38). The host answers later through
    /// `OverlayState::commit_jungle_route` under the request's id, a failed
    /// call included. Preview and the tests that do not look at the route
    /// ask nobody, so the route stays loading, as before a backend exists.
    fn fetch_jungle_route(&self, _request: RouteRequest) {}
    /// `invoke("get_jungle_tracker_snapshot")` of the tracker's `connect`
    /// (ui/jungle-tracker.js:991). The host answers later through
    /// `OverlayState::commit_jungler_snapshot` under the request's id, a
    /// failed call included. Preview and the tests that do not look at the
    /// tracker ask nobody.
    fn fetch_jungler_snapshot(&self, _id: HydrationId) {}
    /// `invoke("get_relic_timers_snapshot")` (ui/overlay.js:1035) or
    /// `invoke("get_augment_selection_snapshot")` (ui/overlay.js:903). The
    /// host answers later through [`commit_snapshot`], a failed call
    /// included. Preview and the tests that do not look at it ask nobody.
    fn fetch_snapshot(&self, _request: Snapshot) {}
}

/// `OVERLAY_PANELS`' nameKey per panel (ui/shared.js:900-911), for the
/// move-mode hint. Only the movable panels carry a name; the layer panels
/// render inside others and have none.
fn name_key(panel: Panel) -> Option<&'static str> {
    if !Panel::MOVABLE.contains(&panel) {
        return None;
    }
    OVERLAY_PANELS
        .iter()
        .find(|entry| entry.id == panel.hold_id())
        .map(|entry| entry.name_key)
}

/// `observedAtUnixMs` of an evidence payload (ui/overlay.js:953). Anything but
/// a finite number is no observation, and a panel that asks for the wall-clock
/// half then has no evidence, exactly as `evidenceRemainingMs` returns null.
fn observed_at_unix_ms(raw: &serde_json::Value) -> Option<f64> {
    raw.get("observedAtUnixMs")?
        .as_f64()
        .filter(|observed| observed.is_finite())
}

/// The language of a panel string. `OverlayState::language` already holds a
/// validated code; anything else is English, exactly as `I18N.getLang()` falls
/// back (a regional code such as `de_DE` is no language code).
pub(crate) fn lang_of(language: &str) -> Lang {
    Lang::from_code(language).unwrap_or(Lang::En)
}

/// The shell. `state` is replaced wholesale by whoever feeds it (the pipe
/// reader, or the preview loader); the app only reads it.
pub struct OverlayApp {
    state: OverlayState,
    theme: Theme,
    /// Preview runs in a normal opaque window. The live overlay stays
    /// transparent so the game shows through.
    opaque: bool,
    /// Set by the pipe reader. The frame copies it in; preview leaves it empty.
    shared: Option<Arc<Mutex<OverlayState>>>,
    /// Host commands; the pipe side installs one, preview runs without.
    shell: Option<Arc<dyn Shell>>,
    /// The one drag at a time the JS pointer handlers allow.
    drag: PanelDrag,
    /// The loadscreen viewport; only the live process, which has a host to
    /// place it, opens one.
    loadscreen: Option<panels::loadscreen::LoadscreenWindow>,
    /// The item table the next-buy panel prices with; the host fills it late.
    catalog: ItemCatalog,
    /// Item icons the panels draw; the host fills them late as well.
    icons: IconCache,
    /// The size each panel had when it was last painted, in CSS px. The JS
    /// positions and clamps with the measured `offsetWidth`/`offsetHeight`;
    /// a panel that was never painted falls back to the default size.
    sizes: HashMap<Panel, (f64, f64)>,
    /// The normalized placements this session stands on, by panel: a drop
    /// lands here (with the shares it was dropped at) so the panel's scale
    /// and remaining-space shares survive the next frames and a viewport
    /// change. Until the shared profile document is wired in, this map is
    /// the in-process stand-in for it; the legacy `{x, y}` write below it is
    /// unchanged.
    panel_placements: HashMap<Panel, PanelPlacement>,
    /// The profile placements the last seeding applied, and whether a
    /// document seeded at all: a frame whose effective layout moved
    /// reseeds `panel_placements` from it, a shell without a document
    /// keeps whatever the test/build seams seeded by hand.
    profile_seed: HashMap<Panel, PanelPlacement>,
    profile_seeded: bool,
    /// The viewport of the last frame, for turning a drop back into shares.
    last_view: (f64, f64),
    /// The window as the frames saw it, for the draws it causes.
    augment_window: augment_badges::WindowWatch,
    /// When the jungle route's ring began its animation.
    route_ring: RingClock,
    /// When the enemy jungler card's animations began.
    jungler_pulse: PulseClock,
    /// The texture of the probability layer's canvas.
    heat_texture: HeatTexture,
    /// The system's reduced-motion preference, when something other than the
    /// window system decides it (preview and the test harness).
    reduced_motion: Option<bool>,
    /// The panels shown in move mode at the last frame, with their boxes.
    boxes: Vec<(Panel, egui::Rect)>,
    /// What the node of each panel holds: the last content its renderer built
    /// that nothing emptied since.
    retained: RetainedNodes,
    /// The presented state of move mode, from the frame it began until it ends.
    frozen: Option<Frozen>,
    /// The preview paints the loadscreen's tracks into its own window: there
    /// is no host to show the loadscreen viewport.
    inline_loadscreen: bool,
    /// A `--preview` round waiting for the first frame. Playing it while the
    /// window is built would start both clocks before anything is painted.
    /// The round carries the monotonic source; the first `ui` samples it.
    pending_round: Option<crate::preview::PendingRound>,
    /// The host pipe reached EOF. The next frame closes the window.
    host_eof: bool,
    /// The surfaces the last frame painted something on, by the id of their
    /// host in `ui/overlay.html` (`panel`, `inhibitor-timers`, …), and
    /// `loadscreen` for the tracks of the loadscreen.
    painted: std::collections::BTreeSet<&'static str>,
    /// The revision of the shared store that `state` is a copy of; `None`
    /// when `state` has to be copied again whatever the store says.
    copied: Option<u64>,
    /// The catalogue's champion icons, built once: the frame hands the same
    /// lookup to the store each time, which the store does not count as a
    /// change.
    icon_lookup: IconLookup,
    /// The egui theme the overlay's style was installed for. egui keeps it
    /// until the theme switches.
    styled: Option<egui::Theme>,
    /// The panel models of the last frame and what they were built from.
    panel_models: Option<PanelModels>,
    /// The timeline of the last frame and what it was built from.
    timeline_memo: Option<(TimelineKey, Timeline)>,
}

/// What a drop's profile save decided: the document write went out (or
/// already stood), an earlier write is still with the host, the frozen
/// revision no longer matches the stored document so the drag is
/// discarded outright, or no profile target applies and the legacy
/// position write is the whole save.
enum ProfileDrop {
    Saved,
    Pending,
    Discard,
    Legacy,
}

impl OverlayApp {
    pub fn new(state: OverlayState, opaque: bool) -> Self {
        let catalog = ItemCatalog::new();
        Self {
            state,
            theme: Theme::overlay(),
            opaque,
            shared: None,
            shell: None,
            drag: PanelDrag::new(),
            loadscreen: None,
            icon_lookup: catalog.champion_icon_lookup(),
            catalog,
            icons: IconCache::detached(),
            sizes: HashMap::new(),
            panel_placements: HashMap::new(),
            profile_seed: HashMap::new(),
            profile_seeded: false,
            last_view: (0.0, 0.0),
            augment_window: augment_badges::WindowWatch::default(),
            route_ring: RingClock::default(),
            jungler_pulse: PulseClock::default(),
            heat_texture: HeatTexture::default(),
            reduced_motion: None,
            boxes: Vec::new(),
            retained: RetainedNodes::default(),
            frozen: None,
            inline_loadscreen: false,
            pending_round: None,
            host_eof: false,
            painted: std::collections::BTreeSet::new(),
            copied: None,
            styled: None,
            panel_models: None,
            timeline_memo: None,
        }
    }

    /// Paints the loadscreen's tracks into this window, at rest, instead of a
    /// viewport of their own: the preview has no host that would show one.
    pub fn with_inline_loadscreen(mut self) -> Self {
        self.inline_loadscreen = true;
        self
    }

    /// Keeps `round` until the first frame. The frame starts both clocks and
    /// plays it before it paints, so the receipt and the evidence lifetime
    /// begin at the moment the window can show something.
    pub(crate) fn with_pending_round(mut self, round: crate::preview::PendingRound) -> Self {
        self.pending_round = Some(round);
        self
    }

    /// The surfaces the last frame painted something on, by the id of their
    /// host in `ui/overlay.html`, and `loadscreen` for the loadscreen's
    /// tracks. A surface whose gate is closed, or whose model has nothing to
    /// show, is not among them.
    #[cfg(any(test, feature = "test-support"))]
    pub fn painted(&self) -> &std::collections::BTreeSet<&'static str> {
        &self.painted
    }

    /// The panels as they are when move mode begins: the content each node
    /// holds (what its renderer built last, not what the data says now), the
    /// choice between content and name, and the box of what is shown.
    fn freeze(&self, ui: &egui::Ui, now: Duration, language: &str) -> Frozen {
        // The card's children are whatever the page last built; it renders
        // nothing while the mode is on, so they stand as they are.
        let jungler = self.state.jungler().node().content.clone();
        let mut frozen = Frozen {
            next_buy: self.retained.next_buy.get().cloned(),
            skills: self.retained.skills.get().cloned(),
            wards: self.retained.wards.get().cloned(),
            timeline: self.retained.timeline.get().cloned(),
            jungler,
            pulse: jungler_panel::Pulse::STILL,
            language: language.to_owned(),
            opacity_percent: self.opacity_percent(),
            panels: HashMap::new(),
        };
        let models = frozen.models();
        let mut panels = HashMap::new();
        for panel in Panel::MOVABLE {
            let measured = models.measure(ui, panel, &self.icons, &self.theme);
            // A hidden window at the start must not take the panels away for
            // the whole mode; whether the window shows is looked at per frame.
            let mut input = self.gate_input(panel, now);
            input.window_hidden = false;
            let view = PanelGate::new().move_view(panel, &input, measured.is_some());
            let size = match (view, measured) {
                (MoveView::Content, Some(measured)) => move_mode::content_size(panel, measured),
                (MoveView::Placeholder, _) => {
                    move_mode::placeholder_size(panel, hint_width(ui, &self.theme, panel, language))
                }
                _ => layout::DEFAULT_PANEL_SIZE,
            };
            panels.insert(panel, (view, size));
        }
        frozen.panels = panels;
        frozen
    }

    /// One run of the renderers of the panel, for a shown window: what its
    /// node holds afterwards. `has_model` says whether the panel has anything
    /// to draw (the item plate decides by its own view).
    fn render_node(&mut self, panel: Panel, has_model: bool, models: &Models<'_>, now: Duration) {
        let input = self.gate_input(panel, now);
        let render = move_mode::panel_render(PanelGate::new().renders(panel, &input), has_model);
        match panel {
            Panel::Items => {
                if let Some(model) = models.next_buy {
                    let render =
                        move_mode::next_buy_render(input.master_enabled, input.switch_on, model);
                    self.retained.next_buy.update(render, Some(model));
                }
            }
            Panel::Skills => self.retained.skills.update(render, models.skills),
            Panel::Wards => self.retained.wards.update(render, models.wards),
            // The rows passed their own gates when the timeline was built.
            Panel::Timers => self
                .retained
                .timeline
                .update(move_mode::panel_render(true, has_model), models.timeline),
            _ => {}
        }
    }

    /// The panels shown in move mode at the last frame and the box each
    /// occupies (the `getBoundingClientRect` the page positions and clamps
    /// with); empty outside move mode.
    #[cfg(any(test, feature = "test-support"))]
    pub fn panel_boxes(&self) -> &[(Panel, egui::Rect)] {
        &self.boxes
    }

    /// Decides the reduced-motion preference instead of asking the window
    /// system, which a test harness has none to ask.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion = Some(reduced);
        self
    }

    /// Seeds the normalized placement a panel stands on, as the stored
    /// profile document will one day feed it: the panel is then drawn at the
    /// placement's shares and scale instead of its legacy position.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_panel_placement(mut self, panel: Panel, placement: PanelPlacement) -> Self {
        self.panel_placements.insert(panel, placement);
        self
    }

    /// Seeds the session placements (and with them each panel's scale)
    /// from the effective profile layout whenever it moved. Without a
    /// stored document nothing is seeded, so hand-seeded placements stand;
    /// once a document seeded, its removal clears the seed again. Never
    /// reseeds during move mode — the frozen layout stands until it ends.
    fn seed_profile_placements(&mut self) {
        if self.state.moving() {
            return;
        }
        let present = self.state.profiles_document_present();
        if !present && !self.profile_seeded {
            return;
        }
        let mut desired: HashMap<Panel, PanelPlacement> = HashMap::new();
        if present {
            for (id, placement) in self.state.effective_layout().placements {
                if let Some(panel) = Panel::from_movable_id(&id) {
                    desired.insert(
                        panel,
                        PanelPlacement {
                            u: placement.u,
                            v: placement.v,
                            scale: placement.scale,
                            extra: placement.extra,
                        },
                    );
                }
            }
        }
        if desired != self.profile_seed {
            self.panel_placements = desired.clone();
            self.profile_seed = desired;
        }
        self.profile_seeded = present;
    }

    /// The movable panels in the effective layout's stacking order (back
    /// to front): the paint loop and the hit-test read this one order, so
    /// the front panel takes a press that lands on several. Panels the
    /// order misses rejoin at the front in default order.
    fn movable_order(&self) -> Vec<Panel> {
        let mut order: Vec<Panel> = Vec::with_capacity(Panel::MOVABLE.len());
        for id in &self.state.effective_layout().order {
            if let Some(panel) = Panel::from_movable_id(id) {
                if !order.contains(&panel) {
                    order.push(panel);
                }
            }
        }
        for panel in Panel::MOVABLE {
            if !order.contains(&panel) {
                order.push(panel);
            }
        }
        order
    }

    /// Consumes a drag invalidation from the store (shared when there is
    /// one, the frame's copy otherwise): a live snapshot broke the
    /// session under the drag, so the shell discards it unsaved.
    fn consume_drag_invalidation(&mut self) -> bool {
        match &self.shared {
            Some(shared) => shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take_drag_invalidation(),
            None => self.state.take_drag_invalidation(),
        }
    }

    /// The scale `panel` currently stands at: its placement's, or the
    /// default when it has none.
    fn panel_scale(&self, panel: Panel) -> f64 {
        self.panel_placements
            .get(&panel)
            .map_or(DEFAULT_PANEL_SCALE, |placement| placement.scale)
    }

    /// The item table the panels price with. The preview round reads the one
    /// installed at construction instead of building a second.
    pub(crate) fn catalog(&self) -> &ItemCatalog {
        &self.catalog
    }

    /// The item table the host loads after the shell is up.
    pub fn with_catalog(mut self, catalog: ItemCatalog) -> Self {
        self.icon_lookup = catalog.champion_icon_lookup();
        self.state.set_icon_lookup(self.icon_lookup.clone());
        self.catalog = catalog;
        self
    }

    /// Opens the loadscreen viewport next to the overlay window.
    // Only the Windows pipe shell opens it.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn with_loadscreen_window(mut self) -> Self {
        self.loadscreen = Some(panels::loadscreen::LoadscreenWindow::new());
        self
    }

    /// The icon cache the host's fetch task fills.
    pub fn with_icons(mut self, icons: IconCache) -> Self {
        self.icons = icons;
        self
    }

    /// The pipe thread writes here; each frame copies the latest state in.
    pub fn with_shared(mut self, shared: Arc<Mutex<OverlayState>>) -> Self {
        self.shared = Some(shared);
        self
    }

    /// The host command plumbing the pipe side installs.
    pub fn with_shell(mut self, shell: Arc<dyn Shell>) -> Self {
        self.shell = Some(shell);
        self
    }

    pub fn state(&self) -> &OverlayState {
        &self.state
    }

    /// The frame's copy of the store. With a shared store an edit here lasts
    /// until the next frame, which copies the shared store again.
    pub(crate) fn state_mut(&mut self) -> &mut OverlayState {
        self.copied = None;
        &mut self.state
    }

    /// Opacity percent from `overlayOpacity_v1`, falling back to 55.
    pub(crate) fn opacity_percent(&self) -> f64 {
        self.state
            .prefs()
            .get_number(keys::OVERLAY_OPACITY_V1)
            .unwrap_or(DEFAULT_OPACITY_PERCENT)
    }

    /// Clear colour for this frame: the plate at the slider opacity when the
    /// window is opaque (preview), fully transparent otherwise.
    pub(crate) fn clear(&self) -> [f32; 4] {
        if self.opaque {
            let plate = self.theme.plate(self.opacity_percent());
            let [r, g, b, a] = plate.to_array();
            [
                r as f32 / 255.0,
                g as f32 / 255.0,
                b as f32 / 255.0,
                a as f32 / 255.0,
            ]
        } else {
            [0.0; 4]
        }
    }

    fn gate_input(&self, panel: Panel, now: Duration) -> GateInput {
        gate_input_for(&self.state, panel, now)
    }

    /// The timeline of one frame. The two row groups open by their own gate:
    /// the timer rows by `timers_v1` and the timers hold, the inhibitor rows
    /// by `inhibitors_v1`, the inhibitors hold and the age of the evidence.
    /// Move mode opens neither; the shell draws the placeholder frame then.
    #[cfg(any(test, feature = "test-support"))]
    pub fn timeline(&self, now: Duration, view_height: f64) -> Timeline {
        self.build_timeline(self.timeline_key(now, view_height))
    }

    /// Everything the timeline of this frame depends on: the store, the two
    /// row groups' gates and the window height. Only the gates move with the
    /// clock (the inhibitor evidence ages).
    fn timeline_key(&self, now: Duration, view_height: f64) -> TimelineKey {
        let open = |panel: Panel| {
            let mut input = self.gate_input(panel, now);
            input.moving = false;
            PanelGate::new().visible(panel, &input)
        };
        TimelineKey {
            revision: self.state.revision(),
            timers_open: open(Panel::Timers),
            inhibitors_open: open(Panel::Inhibitors),
            view_height: view_height.to_bits(),
        }
    }

    fn build_timeline(&self, key: TimelineKey) -> Timeline {
        timeline::build(&TimelineInput {
            live: self.state.live().map(|live| live.value.raw.as_ref()),
            timers_open: key.timers_open,
            inhibitors_open: key.inhibitors_open,
            clock_backwards: self.state.live_clock_backwards(),
            lang: self.state.language_lang(),
            view_height: f64::from_bits(key.view_height),
        })
    }

    /// When the next frame is due although no event arrives. The pipe reader
    /// pushes state from another thread and requests its own repaint for it;
    /// the idle tick only keeps the window current until then. A panel whose
    /// evidence runs out earlier brings the frame forward to a millisecond
    /// after that moment, so its rows are gone in the frame that follows. The
    /// gate owns the freshness rule; this only asks it for every panel.
    pub fn repaint_after(&self, now: Duration) -> Duration {
        // Hidden windows keep snapshot retries, bridge-expiry publishes and pipe/event
        // notifications: they serve the host, not pixels. Speech follows tracker events;
        // pulse, fade, visual expiry and idle ticks do not wake a hidden window.
        if !self.state.window_visible() {
            return [
                self.state.jungler_retry_wake(now),
                self.state.minimap_expiry().map(|at| at.saturating_sub(now)),
            ]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(Duration::MAX);
        }
        let due = Panel::ALL
            .into_iter()
            .filter_map(|panel| PanelGate::new().next_expiry(panel, &self.gate_input(panel, now)))
            .map(|left| whole_ms(left) + EXPIRY_MARGIN)
            .fold(IDLE_REPAINT, Duration::min);
        // The minimap view renders when its evidence runs out, whether a
        // layer shows or not (its frame goes to the bridge as well).
        let due = match self.state.minimap_expiry() {
            Some(at) => due.min(at.saturating_sub(now)),
            None => due,
        };
        // The jungler's timers and the draws of a fade that is running.
        match self.state.jungler_wake(now) {
            Some(wake) => due.min(wake),
            None => due,
        }
    }

    /// The loadscreen window has this size. The frame already told its local
    /// copy of the state; the shared store, which the next frame copies back
    /// and the pipe thread renders events on, has to learn it too. A size it
    /// already knows changes nothing there.
    pub fn report_loadscreen_view(&mut self, width: f64, height: f64) {
        if let Some(shared) = &self.shared {
            let mut state = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.set_loadscreen_view(width, height);
        }
    }

    /// `AppStorage.setItem(POS_KEY, …)` (overlay.js:185-189): read the map,
    /// set the panel's entry, save. The write goes through the shared store,
    /// because an echo of the overlay's own `storage_set` is ignored and
    /// would never reach it; the shell's `Shell::save_panel_pos` carries the
    /// queued write out to the host.
    fn save_panel_pos(&mut self, panel: Panel, pos: PanelPos) {
        let Some(shared) = &self.shared else {
            return;
        };
        let mut state = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut saved = state.panel_positions().as_ref().clone();
        saved.insert(
            panel.hold_id().to_owned(),
            serde_json::json!({ "x": pos.x, "y": pos.y }),
        );
        let value = serde_json::Value::Object(saved).to_string();
        if let Some(mutation) = state
            .prefs_mut()
            .set_item(keys::OVERLAY_PANEL_POS_V1, &value)
        {
            if let Some(shell) = &self.shell {
                shell.save_panel_pos(mutation);
            }
        }
    }

    /// The pointer handlers of overlay.js (:159-193): start on press, follow
    /// the pointer clamped to the viewport, save on release. `slots` are the
    /// panels on screen in move mode with the box each occupies, in DOM order
    /// (a later one lies above an earlier one); the clamp uses the size of
    /// the box like the JS `el.offsetWidth`/`offsetHeight` (overlay.js:174-175).
    /// The calibration frame and its targets, the tool panel and the finish
    /// button lie above the panels and keep the presses on them.
    ///
    /// The frame's input events are read in order ([`gesture::replay`]), like
    /// the page's listeners run: a press belongs to the panel under it at the
    /// press, so a whole gesture in one batch drags like a split one, and a
    /// press reads the boxes the gestures before it in the batch left
    /// (`getBoundingClientRect` at the press, overlay.js:164). A press that is
    /// never released ends where the next one starts or when focus is lost,
    /// and a pointer that leaves the window keeps its drag. Public so the
    /// oracle drives the exact pointer → shell wiring.
    pub fn wire_drag(
        &mut self,
        ui: &mut egui::Ui,
        slots: &[(Panel, egui::Rect)],
        view: (f64, f64),
    ) {
        let ui = &*ui;
        let mut reader = PanelGesture {
            app: self,
            ui,
            slots: slots.to_vec(),
            view,
        };
        gesture::replay(ui, egui::Id::unique("panel_press"), true, &mut reader);
    }

    /// Ends the drag in progress, if any, and saves where it stands
    /// (overlay.js `endDrag`, also for `pointercancel`). A panel that stands
    /// on a placement (or was dragged at a scale) also lands its drop shares
    /// in the session placements, at the scale it was dragged at — moving a
    /// panel must not reset its scale.
    ///
    /// Once a profile document is active, the drop writes its shares into
    /// the target frozen at move-mode start ([`save_profile_drop`]) and the
    /// legacy `{x, y}` write never runs — it would resurrect the old
    /// position under the new placement. Without an active target (no
    /// document, or none configured) the legacy write is the whole save,
    /// exactly as before profiles existed.
    fn end_drag(&mut self) {
        if let Some((panel, pos, scale, size)) = self.drag.end_scaled() {
            let size = if size == (0.0, 0.0) {
                self.sizes
                    .get(&panel)
                    .copied()
                    .unwrap_or(layout::DEFAULT_PANEL_SIZE)
            } else {
                size
            };
            let placement = placement_from_position(pos, size, self.last_view, scale);
            match self.save_profile_drop(panel, placement.clone()) {
                ProfileDrop::Saved | ProfileDrop::Pending => {
                    self.panel_placements.insert(panel, placement);
                    return;
                }
                // The stored document moved under the frozen drag (a
                // foreign revision landed since move mode began): the
                // drag is discarded — no profile write and no legacy
                // fallback, which would resurrect the old coordinates
                // under the new placement.
                ProfileDrop::Discard => return,
                ProfileDrop::Legacy => {}
            }
            if scale != DEFAULT_PANEL_SCALE || self.panel_placements.contains_key(&panel) {
                self.panel_placements.insert(panel, placement);
            }
            self.save_panel_pos(panel, pos);
        }
    }

    /// The profile-document save of one drop: merges exactly `u`/`v` (and
    /// the dragged scale) of `panel` into the target frozen at move-mode
    /// start, through the shared store's mirror and its own write ticket,
    /// guarded by the document revision frozen at move-mode start.
    ///
    /// The frozen revision is enforced, not just recorded: when the
    /// mirror no longer holds it (a foreign write landed during move
    /// mode) the drop is refused and discarded — merging into the newer
    /// document and guarding with that newer string would silently pass
    /// the backend check and overwrite the foreign revision's target.
    /// While a previous profile write is still with the host the drop
    /// saves nothing and waits for that ticket's answer; once the ticket
    /// succeeds the freeze advances to the committed document, so the
    /// next drop of the same move mode guards against it.
    fn save_profile_drop(&self, panel: Panel, placement: PanelPlacement) -> ProfileDrop {
        let Some(shared) = &self.shared else {
            return ProfileDrop::Legacy;
        };
        let mut state = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(target) = state.move_freeze_target() else {
            return ProfileDrop::Legacy;
        };
        if state.profile_write_in_flight() {
            return ProfileDrop::Pending;
        }
        let frozen_raw = state.move_freeze_document_raw().map(str::to_owned);
        let stored_raw = state.profiles_raw();
        if stored_raw != frozen_raw {
            return ProfileDrop::Discard;
        }
        let profile_placement = ProfilePlacement {
            u: placement.u,
            v: placement.v,
            scale: clamp_panel_scale(placement.scale),
            extra: placement.extra.clone(),
        };
        match update_placement(
            stored_raw.as_deref(),
            target,
            panel.hold_id(),
            profile_placement,
        ) {
            Ok(ProfileMutation::Changed { raw, .. }) => {
                match state.prefs_mut().set_item(PROFILES_KEY, &raw) {
                    Some(mutation) => {
                        state.mark_profile_write_pending();
                        if let Some(shell) = &self.shell {
                            shell.save_pref_with_expected(mutation, frozen_raw.clone());
                        }
                        ProfileDrop::Saved
                    }
                    // The mirror already holds the merged document (a
                    // foreign echo landed it first): nothing to write, and
                    // the legacy path must not run either.
                    None => ProfileDrop::Saved,
                }
            }
            Ok(ProfileMutation::NoOp { .. }) => ProfileDrop::Saved,
            Err(_) => ProfileDrop::Legacy,
        }
    }

    /// The context one panel of this frame is painted with: the theme and
    /// the frame's language, the same for every panel.
    fn panel_ctx<'a>(theme: &'a Theme, language: &'a str) -> PanelCtx<'a> {
        PanelCtx { theme, language }
    }

    /// The minimap layer of this frame and, in move mode, its calibration
    /// tool. The expiry render of the page runs first, on the shared store,
    /// so the frame paints what it decided.
    fn paint_minimap(
        &mut self,
        ui: &mut egui::Ui,
        now: Duration,
        language: &str,
        route: Option<&RouteView>,
        animates: bool,
        origin: Option<crate::minimap::Origin>,
    ) {
        if let Some(shared) = &self.shared {
            let mut state = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let shell = self.shell.as_deref().unwrap_or(&NoShell);
            if crate::bridge_frame::on_frame(&mut state, now, shell) {
                self.state = state.clone();
                self.copied = Some(state.revision());
            }
        }
        let view = crate::minimap::layer_view(&self.state, now, origin);
        let tool = crate::minimap::tool_view(&self.state, origin);
        let ctx = Self::panel_ctx(&self.theme, language);
        panels::minimap_layer::paint(ui, &view, &ctx);
        if !view.markers.is_empty() {
            self.painted.insert("minimap-timers");
        }
        if view
            .inhibitors
            .as_ref()
            .is_some_and(|layer| !layer.spans.is_empty())
        {
            self.painted.insert("inhibitor-timers");
        }
        if view
            .heals
            .as_ref()
            .is_some_and(|layer| !layer.spans.is_empty())
        {
            self.painted.insert("aram-heal-timers");
        }
        // The probability layer is a click-through layer of its own above the
        // observed ones and under the route's path (z-index 15, ui/jungle-tracker.css).
        if let Some(layer) = self.state.jungler().layer() {
            if self.state.window_visible() {
                let page = self.state.jungler();
                let texture =
                    self.heat_texture
                        .get(ui.ctx(), page.canvas(), page.canvas_generation());
                heatmap::paint(ui, &layer, texture, &ctx);
                self.painted.insert("jungler-heatmap");
            }
        }
        // The route's path sits over the observed layers and under the tool
        // (z-index 16, ui/jungle-route.css).
        if let Some(path) = route.and_then(RouteView::path) {
            let pose = self.route_ring.pose(now, path.ring.scale0, animates);
            route_panel::paint_path(ui, &path, pose, &self.theme);
            self.painted.insert("jungle-route-minimap");
            if animates && self.state.window_visible() {
                ui.ctx().request_repaint_after(jungle_route::RING_FRAME);
            }
        }
        let Some(tool) = tool else {
            return;
        };
        let texts = panels::minimap_tool::ToolTexts {
            fields: crate::minimap::Field::ALL
                .map(|field| self.state.minimap_tool().field_text(field).to_owned()),
            duration: self.state.minimap_tool().duration_text().to_owned(),
        };
        let dragging = self.state.minimap_tool().dragging();
        let actions = panels::minimap_tool::paint(ui, &tool, &texts, dragging, &ctx);
        if actions.is_empty() {
            return;
        }
        // The actions change the store the pipe thread writes too, in the
        // order the user made them; this frame's copy follows.
        let shell = self.shell.clone();
        let shell: &dyn Shell = shell.as_deref().unwrap_or(&NoShell);
        let apply = |state: &mut OverlayState| {
            for action in actions {
                crate::minimap::apply_tool_action(state, action, now, origin, shell);
            }
        };
        match &self.shared {
            Some(shared) => {
                let mut state = shared
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                apply(&mut state);
                self.state = state.clone();
                self.copied = Some(state.revision());
            }
            None => apply(&mut self.state),
        }
        ui.ctx().request_repaint();
    }
}

/// The panel drag as a reader of the batch: the boxes it holds are the ones
/// the gestures so far left, which is what the next press finds.
struct PanelGesture<'a> {
    app: &'a mut OverlayApp,
    ui: &'a egui::Ui,
    slots: Vec<(Panel, egui::Rect)>,
    view: (f64, f64),
}

impl PanelGesture<'_> {
    fn rect_of(&self, panel: Panel) -> Option<egui::Rect> {
        self.slots
            .iter()
            .find(|(slot, _)| *slot == panel)
            .map(|(_, rect)| *rect)
    }

    /// The panel follows the pointer: the drag clamps with the box's size and
    /// the box moves with it.
    fn follow(&mut self, panel: Panel, pointer: egui::Pos2) -> bool {
        let Some(rect) = self.rect_of(panel) else {
            return false;
        };
        let size = (f64::from(rect.width()), f64::from(rect.height()));
        let Some(pos) = self.app.drag.move_to(
            (f64::from(pointer.x), f64::from(pointer.y)),
            size,
            self.view,
        ) else {
            return false;
        };
        if let Some((_, rect)) = self.slots.iter_mut().find(|(slot, _)| *slot == panel) {
            *rect = egui::Rect::from_min_size(egui::pos2(pos.x as f32, pos.y as f32), rect.size());
        }
        true
    }
}

impl gesture::Gesture for PanelGesture<'_> {
    type Owner = Option<Panel>;

    fn begin(&mut self, held: Option<&Option<Panel>>) {
        // A drag whose press this pass did not inherit (move mode was left
        // and entered again, or another press replaced it) is over.
        if let Some(active) = self.app.drag.active() {
            if held != Some(&Some(active)) {
                self.app.end_drag();
            }
        }
    }

    fn owner_at(&self, at: egui::Pos2) -> Option<Panel> {
        // The finish button and the tool panel lie above the panels, the
        // calibration frame and its targets too.
        if !panels::minimap_tool::on_layer_of(self.ui, at)
            || panels::minimap_tool::owns_press(self.ui, at)
        {
            return None;
        }
        self.slots
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(at))
            .map(|(panel, _)| *panel)
    }

    fn step(&mut self, step: Step<Option<Panel>>) {
        match step {
            Step::Press { pos, owner } => {
                // The release of an earlier press never came.
                self.app.end_drag();
                if let Some((panel, rect)) = owner.and_then(|p| Some((p, self.rect_of(p)?))) {
                    // The slot is the scaled box; the drag carries the scale
                    // the panel stands at and its unscaled measured size, so
                    // the drop lands back in shares at the same scale.
                    let scale = self.app.panel_scale(panel);
                    self.app.drag.start_scaled(
                        panel,
                        PanelPos {
                            x: f64::from(rect.left()),
                            y: f64::from(rect.top()),
                        },
                        (f64::from(pos.x), f64::from(pos.y)),
                        scale,
                        (
                            f64::from(rect.width()) / scale,
                            f64::from(rect.height()) / scale,
                        ),
                    );
                }
            }
            Step::Move {
                pos,
                owner: Some(panel),
            } => {
                if self.app.drag.active() == Some(panel) && self.follow(panel, pos) {
                    self.ui.ctx().request_repaint();
                }
            }
            Step::Release {
                pos,
                owner: Some(panel),
                at_last_pointer,
            } => {
                // The browser moves to the release point before it fires
                // `pointerup`, and ui/storage.js saves `el.style.left/top`
                // as the last move left them.
                if self.app.drag.active() == Some(panel) {
                    if !at_last_pointer {
                        self.follow(panel, pos);
                    }
                    self.app.end_drag();
                }
            }
            // `pointercancel` ends the drag like `pointerup`.
            Step::Cancel { owner: Some(panel) } if self.app.drag.active() == Some(panel) => {
                self.app.end_drag()
            }
            _ => {}
        }
    }
}

/// The host of a shell that has none (preview): every call goes nowhere,
/// like the page's invokes before a backend exists.
struct NoShell;

impl Shell for NoShell {}

/// What `panel`'s gate reads from the store at `now`. One function for the
/// frame and for the minimap layer, which combines the gates of several
/// panels the way `renderObservedMinimapLayers` does.
pub(crate) fn gate_input_for(state: &OverlayState, panel: Panel, now: Duration) -> GateInput {
    let gate = PanelGate::new();
    let evidence = evidence_of(state, panel);
    let config = PanelGate::hold_for(&state.hold(), panel);
    let stored = match panel {
        // The jungler's switch is the config of the snapshot the card shows
        // (`snapshot.config.enabled`, ui/jungle-tracker.js:707); the backend
        // owns it and the snapshot carries it. The relic switch is a JSON
        // config of the backend's too, not the "1"/"0" spelling of the other
        // switches.
        Panel::Jungler => state
            .jungler()
            .enabled()
            .map(|on| if on { "1" } else { "0" }),
        Panel::Relics => state.relic_switch().map(|on| if on { "1" } else { "0" }),
        _ => state.prefs().get(panel.switch_key()),
    };
    GateInput {
        master_enabled: state.overlays_allowed(),
        switch_on: gate.switch_on(panel, stored),
        received_at: evidence.map(|received| received.received_at),
        observed: evidence.and_then(|received| observation_of(state, received)),
        live: state.live().map(|received| Stamp {
            received_at: received.received_at,
            observed: observation_of(state, received),
        }),
        // An event carries no transfer time; the answer of the snapshot call
        // made at the start carries the time the call took.
        deadlines: if panel == Panel::Augments {
            evidence.and_then(|received| {
                Deadlines::from_payload(&received.value.raw, state.augment_transport())
            })
        } else {
            None
        },
        now,
        // The plates have no hold row: `renderAugmentBadges` never reads
        // `overlayHold_v1`, so a missing entry must not default them to Tab.
        hold_mode: if panel == Panel::Augments {
            HoldMode::Always
        } else {
            config.mode
        },
        hold_key: config.key,
        down_keys: state.down_keys().clone(),
        moving: state.moving(),
        window_hidden: !state.window_visible(),
        // The profile mask: the visual module behind this gate panel (core's
        // `gate_panels` mapping) may only lose visibility here. Panels no
        // module maps to — the live stream itself — always permit.
        profile_permits: {
            let panel_name = format!("{panel:?}");
            let effective = state.effective_layout();
            companion_core::overlay::profiles::VISUAL_MODULES
                .iter()
                .find(|module| module.gate_panels.contains(&panel_name.as_str()))
                .is_none_or(|module| effective.permits(module.id, true))
        },
    }
}

/// What the payload says about when it was observed, against the wall
/// clock of this moment.
fn observation_of(
    state: &OverlayState,
    received: &Received<Parsed<RawPayload>>,
) -> Option<WallObservation> {
    Some(WallObservation {
        observed_ms: observed_at_unix_ms(&received.value.raw)?,
        now_ms: state.wall_now_ms(),
    })
}

/// The evidence the panel paints from. Panels without an evidence stream
/// report nothing; `Panel::freshness` decides whether and how the age of
/// what is reported counts.
fn evidence_of(state: &OverlayState, panel: Panel) -> Option<&Received<Parsed<RawPayload>>> {
    match panel {
        Panel::Relics => state.relic_timers(),
        Panel::Augments => state.augment_selection(),
        Panel::Jungler => state.jungle_tracker(),
        Panel::Skills | Panel::Wards => None,
        _ => state.live(),
    }
}

/// One event of the pipe loop, applied to the store the way the JS handlers
/// run: at its arrival, in the order of the events. The build hotkey a key
/// press triggers is judged right here, against the table, the live payload
/// and the prefs of this moment, and its target and mode are in the prefs
/// before the next event is applied. The writes go to `shell` in that same
/// order, which is the issue order of the storage write chain, so call this
/// under the lock that guards `state`: the frame's own writes (a dragged
/// position) take that lock too, and the chain sees one sequence.
pub fn apply_event(
    state: &mut OverlayState,
    event: &AppEvent,
    now: Duration,
    items: Option<&ItemDb>,
    shell: &dyn Shell,
) {
    for mutation in state.apply_with(event, now, items) {
        shell.save_pref(mutation);
    }
    // The controller asked for a route while it handled the event (a tick,
    // the opt-in or the master switch), and the call leaves at once.
    for request in state.take_route_requests() {
        shell.fetch_jungle_route(request);
    }
    drain_snapshot_requests(state, shell);
    // Every event the page answers with a render reaches the minimap view:
    // its frame, its bridge publish and its read of the calibrations.
    crate::bridge_frame::after_event(state, now, shell);
}

/// The consumers that hydrate start listening and ask the host for the
/// snapshot it holds, in the order the page connects them: the tracker
/// (jungle-tracker.js loads before overlay.js), the augment selection
/// (ui/overlay.js:901), the heal relics (ui/overlay.js:1039). Call it once
/// the event stream is taken, so every event after the call is applied first.
pub fn connect_consumers(state: &mut OverlayState, shell: &dyn Shell) {
    state.connect_jungler();
    state.connect_augments();
    state.connect_relics();
    drain_snapshot_requests(state, shell);
}

/// Sends the snapshot requests the store has queued to the host, in the
/// order the consumers connect: the tracker first, then the snapshot
/// consumers (relics, augments).
fn drain_snapshot_requests(state: &mut OverlayState, shell: &dyn Shell) {
    // The tracker asked the host for its snapshot, or for it again.
    for id in state.take_jungler_requests() {
        shell.fetch_jungler_snapshot(id);
    }
    // The relic consumer asks again when its switch changed.
    for request in state.take_snapshot_requests() {
        shell.fetch_snapshot(request);
    }
}

/// The host's answer to a snapshot call, committed to the store the way the
/// page accepts it. An accepted relic snapshot renders the minimap view as
/// the event would (`acceptRelicSnapshot` → `renderMinimapTimers`).
pub(crate) fn commit_snapshot(
    state: &mut OverlayState,
    request: Snapshot,
    answer: Result<serde_json::Value, String>,
    shell: &dyn Shell,
) {
    state.commit_snapshot(request, answer);
    if matches!(request, Snapshot::Relics(_)) {
        let now = state.evidence_now();
        crate::bridge_frame::after_event(state, now, shell);
    }
}

/// The answer to any snapshot call, committed at the place the event loop
/// met it among the events.
pub fn commit_call(
    state: &mut OverlayState,
    call: crate::hydration::Call,
    answer: Result<serde_json::Value, String>,
    shell: &dyn Shell,
) {
    match call {
        crate::hydration::Call::Jungler(id) => state.commit_jungler_snapshot(id, answer),
        crate::hydration::Call::Snapshot(request) => commit_snapshot(state, request, answer, shell),
    }
}

/// An event the pipe loop has just received: stamped with the store's own
/// clock and applied by [`apply_event`]. The frame judges the age of that
/// stamp on the same clock, and the loop and the tests share this entry, so
/// the stamp a frame later compares against is the one production writes.
pub fn receive_event(
    state: &mut OverlayState,
    event: &AppEvent,
    items: Option<&ItemDb>,
    shell: &dyn Shell,
) {
    let now = state.evidence_now();
    apply_event(state, event, now, items, shell);
}

/// `body.moving` chrome of a panel that has nothing to show
/// (ui/overlay.html:73-87): the dashed accent outline and the `⠿ <name>`
/// hint. Free function so the kittest oracle drives the exact code the shell
/// runs.
pub fn paint_move_chrome(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    panel: Panel,
    theme: &Theme,
    language: &str,
) {
    paint_move_hint(ui, rect, panel, theme, language);
    paint_move_outline(ui, rect, theme);
}

/// The dashed accent outline `body.moving` gives every movable panel, over
/// whatever the panel shows (ui/overlay.html:77, `outline: 2px dashed`).
pub(crate) fn paint_move_outline(ui: &mut egui::Ui, rect: egui::Rect, theme: &Theme) {
    // color-mix(in srgb, var(--accent) 80%, transparent) — accent at 80%
    // alpha, painted inside the border box.
    let accent = theme.accent;
    let outline = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 204);
    let stroke = egui::Stroke::new(MOVE_OUTLINE, outline);
    let inner = rect.shrink(MOVE_OUTLINE / 2.0);
    for side in [
        [inner.left_top(), inner.right_top()],
        [inner.right_top(), inner.right_bottom()],
        [inner.right_bottom(), inner.left_bottom()],
        [inner.left_bottom(), inner.left_top()],
    ] {
        ui.painter()
            .extend(egui::Shape::dashed_line(&side, stroke, 6.0, 6.0));
    }
}

/// `outline: 2px dashed`.
const MOVE_OUTLINE: f32 = 2.0;

/// The plate of a plate panel behind its placeholder: the plate colour and
/// the 1 px border of `#panel, #timers, .opanel` (ui/overlay.html:58-68). A
/// panel with content paints its own.
fn paint_placeholder_plate(ui: &mut egui::Ui, rect: egui::Rect, panel: Panel, plate: Color32) {
    if !move_mode::plated(panel) {
        return;
    }
    ui.painter().rect(
        rect,
        0.0,
        plate,
        egui::Stroke::new(1.0, css_color("#262626")),
        egui::StrokeKind::Inside,
    );
}

/// The name of a placeholder in the hint's face: `.op-move-hint` is 11px, bold
/// and spaced by 0.04em (ui/overlay.html:81-87).
fn hint_job(ctx: &egui::Context, theme: &Theme, text: &str) -> egui::text::LayoutJob {
    let family = mono_bold(ctx);
    let mut format = egui::text::TextFormat::simple(
        egui::FontId::new(move_mode::HINT_FONT, family),
        theme.accent2,
    );
    format.extra_letter_spacing = move_mode::HINT_SPACING;
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, format);
    job
}

/// How wide the name of `panel` is in the hint, `0` for a panel without one.
fn hint_width(ui: &egui::Ui, theme: &Theme, panel: Panel, language: &str) -> f64 {
    let Some(key) = name_key(panel) else {
        return 0.0;
    };
    let job = hint_job(ui.ctx(), theme, &tr(key, lang_of(language)));
    f64::from(ui.painter().layout_job(job).size().x)
}

/// The `⠿ <name>` hint of an empty panel, in the panel's box. The hint is a
/// label, not painter text, so AccessKit can find the panel name like the JS
/// `textContent` assertion can.
fn paint_move_hint(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    panel: Panel,
    theme: &Theme,
    language: &str,
) {
    let Some(key) = name_key(panel) else {
        return;
    };
    // The content box of the panel: inside the plate's border and padding.
    let (inset_x, inset_y) = move_mode::inset(panel);
    let content = rect.min + egui::vec2(inset_x as f32, inset_y as f32);
    // The drag-handle dots of the JS hint (`⠿`, overlay.js:257) are painted
    // instead of typed: the shipped JetBrains Mono has no braille glyph
    // (U+283F), and a missing glyph would render as tofu. The label carries
    // the panel name alone, which is exactly what the JS test matches
    // (`textContent` vs the title).
    let dots = content + egui::vec2(2.0, 2.0);
    for column in 0..2 {
        for row in 0..3 {
            ui.painter().circle_filled(
                dots + egui::vec2(column as f32 * 4.0, row as f32 * 4.0),
                1.0,
                theme.accent2,
            );
        }
    }
    let mut hint = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_size(
                content + egui::vec2(move_mode::HINT_PREFIX as f32, 0.0),
                rect.size(),
            ))
            .id_salt(("move_hint", panel.hold_id())),
    );
    let job = hint_job(ui.ctx(), theme, &tr(key, lang_of(language)));
    hint.add(egui::Label::new(job).extend());
}

/// The move-mode finish button: the settings card flips its own button to
/// "Save position" while the mode is on, but the overlay process needs its
/// own copy because the game covers the card. Free function so the kittest
/// oracle clicks the exact code the shell runs.
pub fn paint_finish_button(ui: &mut egui::Ui, language: &str, shell: Option<&Arc<dyn Shell>>) {
    let label = tr("settings.moveSave", lang_of(language)).to_string();
    egui::Area::new(egui::Id::unique("move_finish"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
        .show(ui.ctx(), |ui| {
            if ui.button(label).clicked() {
                if let Some(shell) = shell {
                    shell.finish_move_mode();
                }
            }
        });
}

impl eframe::App for OverlayApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // A preview round starts here, not while the window was built. This
        // call is the first read of the round's monotonic source, so both
        // clocks and the receipt begin at this frame.
        if let Some(pending) = self.pending_round.take() {
            crate::preview::begin_preview_round(self, pending).unwrap_or_else(|error| {
                eprintln!("{error}");
                std::process::exit(2);
            });
        }
        // The preview has no real game window. Pin its origin so the minimap
        // layers use the same (0, 0) the browser mock uses. The live overlay
        // and the tests keep the position they report; only the preview sets
        // the inline loadscreen.
        if self.inline_loadscreen {
            let size = ui.ctx().content_rect().size();
            ui.ctx().input_mut(|input| {
                if let Some(viewport) = input.raw.viewports.get_mut(&egui::ViewportId::ROOT) {
                    viewport.inner_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
                }
            });
        }
        self.painted.clear();
        // The window as this frame sees it, and what the jungler's timers and
        // its fade owe the moment: the page renders when its origin is read
        // again, and a due timer or display refresh runs here. The shared
        // store takes them, so the pipe thread's next event sees the result.
        let origin = crate::minimap::origin_of(ui.ctx());
        let reduced_motion = self
            .reduced_motion
            .unwrap_or_else(crate::window::reduced_motion);
        let host = self.shell.clone();
        // The page asks the catalogue for a champion's icon when it builds the
        // card, in the store the events are applied to.
        let icons = self.icon_lookup.clone();
        let frame = |state: &mut OverlayState| {
            state.set_repaint_context(ui.ctx());
            state.set_icon_lookup(icons.clone());
            state.set_system_reduced_motion(reduced_motion);
            state.set_window_origin(origin);
            let now = state.evidence_now();
            state.run_jungler(now);
            // A retry of the tracker's snapshot request goes out at its time.
            if let Some(shell) = &host {
                for id in state.take_jungler_requests() {
                    shell.fetch_jungler_snapshot(id);
                }
            }
        };
        match &self.shared {
            Some(shared) => {
                let mut state = shared
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                frame(&mut state);
                self.host_eof = state.host_eof();
                // The copy is taken while the pipe thread waits for the
                // lock, and only when the store changed since the last one:
                // most frames of an animation see the same store.
                if self.copied != Some(state.revision()) {
                    self.state = state.clone();
                    self.copied = Some(state.revision());
                }
                // The host pipe closed. The pipe thread only set the flag;
                // this frame ends the window. A thread that returns leaves it.
                if self.host_eof {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
            None => frame(&mut self.state),
        }
        // egui keeps the style of a theme until the theme switches, so it is
        // installed again only then.
        let egui_theme = ui.ctx().theme();
        if self.styled != Some(egui_theme) {
            self.theme.apply(ui.ctx());
            self.styled = Some(egui_theme);
        }
        // Not `input.time`: that counts from egui's own start, while the
        // receipts were stamped on the store's clock.
        let now = self.state.evidence_now();
        let language = self.state.language();
        // The models depend on the store and the catalogue only: a frame that
        // sees both unchanged keeps the ones it has.
        let inputs = ModelInputs {
            revision: self.state.revision(),
            item_table: self.catalog.get(),
            champions: self.catalog.champions(),
            versions: self.catalog.asset_versions(),
        };
        let panel_models = match self.panel_models.take() {
            Some(models) if models.inputs.same(&inputs) => models,
            _ => PanelModels::build(&self.state, inputs, self.state.language_lang()),
        };

        // The viewport in CSS px is the window's logical size; the host
        // mirrors the physical window rect, and egui scales it for us.
        let view = ui.max_rect();
        let view_size = (view.width() as f64, view.height() as f64);
        self.last_view = view_size;
        // A live snapshot that broke the session under a running drag
        // discards it unsaved: the frozen target no longer names this game.
        if self.consume_drag_invalidation() {
            let _ = self.drag.end_scaled();
        }
        // The session placements follow the effective profile layout
        // (never during move mode, where the freeze stands).
        self.seed_profile_placements();
        let moving = self.state.moving();
        // The window is looked at every frame, whether or not plates are due.
        self.augment_window
            .observe(&self.state, ui.ctx(), view_size);
        let timeline_key = self.timeline_key(now, view_size.1);
        let timeline = match self.timeline_memo.take() {
            Some((key, timeline)) if key == timeline_key => timeline,
            _ => self.build_timeline(timeline_key),
        };
        // The route of this frame: its list takes a slot among the panels,
        // its path goes over the minimap.
        let route = jungle_route::view(&self.state, now, origin);
        // The state already carries both inputs (`uiAnim_v1` and the system's
        // reduced-motion answer); asking `window` again here ignored the test
        // seam and turned a runner with animations switched off into a red
        // test. `animates()` is the ring's own rule with its reduced-motion
        // input already negated into it.
        let animates = self.state.animates();
        self.route_ring.observe(route.as_ref(), animates, now);

        if let (Some(model), Some(origin), Some(geometry)) = (
            panel_models.item_diff.as_ref(),
            origin,
            self.state.scoreboard_geometry(),
        ) {
            let client = self.state.scoreboard_client_rect();
            let size = client.map_or(
                (
                    geometry.game_client_rect_px.width,
                    geometry.game_client_rect_px.height,
                ),
                |client| (client.width, client.height),
            );
            let live_origin = client.map(|client| egui::pos2(client.x as f32, client.y as f32));
            let painted = item_diff_scoreboard::paint(
                ui,
                model,
                Some(geometry),
                size,
                live_origin,
                egui::pos2(origin.x as f32, origin.y as f32),
                PanelGate::new().visible(Panel::ItemDiff, &self.gate_input(Panel::ItemDiff, now)),
                &language,
                self.state
                    .prefs()
                    .get("overlayBackground_v1")
                    .unwrap_or("none"),
            );
            if painted {
                self.painted.insert("itemdiff");
            }
        }

        // Movable panels: one positioned slot each, the shared `stackY` of
        // one `applyPanelPositions` pass (overlay.js:128-152).
        let saved = self.state.panel_positions();
        let mut stack = layout::Stack::new(view_size.0);
        // The enemy jungler's card is what the page built at its last render,
        // with the animations of its elements measured from that moment.
        let animates = self.state.animates();
        let now_ms = crate::store::millis(now);
        self.jungler_pulse
            .observe(self.state.jungler().node(), animates, now_ms);
        let jungler_content = self.state.jungler().node().content.clone();
        let jungler_pulse = jungler_content
            .as_ref()
            .map_or(jungler_panel::Pulse::STILL, |content| {
                self.jungler_pulse.pulse(content, animates, now_ms)
            });
        let live_models = Models {
            next_buy: Some(&panel_models.next_buy),
            skills: Some(&panel_models.skills),
            wards: panel_models.wards.as_ref(),
            timeline: Some(&timeline),
            route: route.as_ref(),
            jungler: jungler_content.as_ref(),
            pulse: jungler_pulse,
            opacity_percent: self.opacity_percent(),
            in_move_mode: false,
        };
        // Move mode shows each panel as it stood when the mode began: the
        // page's renderers return at once while it is on (overlay.js:357,
        // 534, 636, 698, 716), so what arrives meanwhile waits for its end.
        // The plate's colour is not part of it: the slider's variable is
        // set on every storage change (overlay.js:78-87).
        if !moving {
            self.frozen = None;
        } else if self.frozen.is_none() {
            self.frozen = Some(self.freeze(ui, now, &language));
        }
        let opacity = self.opacity_percent();
        let mut frozen = self.frozen.take();
        if let Some(frozen) = &mut frozen {
            frozen.set_opacity(opacity);
            // The card's animations run on whatever the mode froze.
            frozen.pulse = jungler_pulse;
        }
        let frozen_models = frozen.as_ref().map(Frozen::models);
        let models = frozen_models.as_ref().unwrap_or(&live_models);
        let language = frozen
            .as_ref()
            .map_or(language.as_str(), |frozen| frozen.language.as_str());
        // The panels on screen in move mode and the box of each, for the drag.
        // Paint and hit-test share the effective profile order: a later
        // panel lies above an earlier one and takes a shared press.
        let mut slots = Vec::new();
        for panel in self.movable_order() {
            // Whether the panel's model has anything to draw this frame.
            let mut has_content = false;
            let (in_move_mode, size) = match &frozen {
                Some(frozen) => {
                    let (view, size) = frozen.panels[&panel];
                    // Whether the page is on screen at all is not frozen.
                    let shown = PanelGate::new().visible(panel, &self.gate_input(panel, now));
                    (Some(if shown { view } else { MoveView::Hidden }), size)
                }
                None => {
                    // The plate is measured before it is placed, so the
                    // position and the clamp use its real size (the JS reads
                    // `offsetWidth`, which is at least 340 px for `#panel`)
                    // instead of the placeholder size. A panel that is hidden
                    // now keeps the size of its last frame; one that never
                    // painted has the default.
                    let measured = models.measure(ui, panel, &self.icons, &self.theme);
                    has_content = measured.is_some();
                    if let Some(size) = measured {
                        self.sizes.insert(panel, size);
                    }
                    // The renderers run for a shown window only
                    // (overlay.js:757, 766).
                    if self.state.window_visible() {
                        self.render_node(panel, measured.is_some(), models, now);
                    }
                    let size = self
                        .sizes
                        .get(&panel)
                        .copied()
                        .unwrap_or(layout::DEFAULT_PANEL_SIZE);
                    (None, size)
                }
            };
            // The shared decision: a placement (shares + scale) or the legacy
            // saved/anchor/stack path at scale 1. `size` stays the unscaled
            // measured size; `rect` is the scaled end measure the frame, the
            // hit-test and the drag all see, `content_rect` the box the
            // panel's own drawing is laid out in before the scale transform.
            let placement = self.panel_placements.get(&panel).cloned();
            let (mut pos, scale) = layout::position_scaled_with_legacy(
                panel,
                placement,
                read_panel_pos(&saved, panel.hold_id()),
                size,
                view_size,
                &mut stack,
                self.state.effective_layout().factory,
            );
            // overlay.js:179-180 — a dragged panel follows the pointer, not
            // the layout table, until it is dropped.
            if self.drag.active() == Some(panel) {
                pos = self.drag.pos().expect("the active drag has a position");
            }
            let (scaled_w, scaled_h) = scaled_panel_size(size, scale);
            let rect = egui::Rect::from_min_size(
                egui::pos2(pos.x as f32, pos.y as f32),
                egui::vec2(scaled_w as f32, scaled_h as f32),
            );
            let content_rect = egui::Rect::from_min_size(
                egui::pos2(pos.x as f32, pos.y as f32),
                egui::vec2(size.0 as f32, size.1 as f32),
            );
            let ctx = Self::panel_ctx(&self.theme, language);
            match in_move_mode {
                Some(MoveView::Content) => {
                    // What the panel showed outside move mode, scaled about
                    // its top-left corner, then the outline over the scaled
                    // frame.
                    with_panel_scale(ui, rect.min, scale, |ui| {
                        models.paint(ui, content_rect, panel, &ctx, &self.icons);
                    });
                    paint_move_outline(ui, rect, &self.theme);
                    slots.push((panel, rect));
                    self.painted.insert(panel.hold_id());
                }
                Some(MoveView::Placeholder) => {
                    let plate = self.theme.plate(self.opacity_percent());
                    with_panel_scale(ui, rect.min, scale, |ui| {
                        paint_placeholder_plate(ui, content_rect, panel, plate);
                        paint_move_hint(ui, content_rect, panel, &self.theme, language);
                    });
                    paint_move_outline(ui, rect, &self.theme);
                    slots.push((panel, rect));
                }
                Some(MoveView::Hidden) => {}
                None if panel == Panel::Timers => {
                    // Each row group already passed its own gate in the model.
                    with_panel_scale(ui, rect.min, scale, |ui| {
                        models.paint(ui, content_rect, panel, &ctx, &self.icons);
                    });
                    if has_content {
                        self.painted.insert(panel.hold_id());
                    }
                }
                None if PanelGate::new().visible(panel, &self.gate_input(panel, now)) => {
                    with_panel_scale(ui, rect.min, scale, |ui| {
                        models.paint(ui, content_rect, panel, &ctx, &self.icons);
                    });
                    if has_content {
                        self.painted.insert(panel.hold_id());
                    }
                }
                None => {}
            }
        }
        self.frozen = frozen;
        let language = self.state.language();

        // The minimap layers (markers, inhibitors, relics) and the tool.
        self.paint_minimap(ui, now, &language, route.as_ref(), animates, origin);
        if moving {
            self.wire_drag(ui, &slots, view_size);
        } else {
            // Move mode ended with a press held: the drag ends and saves, like
            // the `pointerup` that still reaches the page.
            self.end_drag();
        }
        self.boxes = slots;

        // The live stream itself has no host of its own: what it carries is
        // drawn by the panels and layers that read it, so nothing paints for
        // `Panel::Live` here.
        let ctx = Self::panel_ctx(&self.theme, &language);
        // The augment plates sit over the game's cards, at the coordinates the
        // controller's snapshot gives them.
        if PanelGate::new().visible(Panel::Augments, &self.gate_input(Panel::Augments, now)) {
            let plates =
                augment_badges::plates(&self.state, ui.ctx(), view_size, now, &self.augment_window);
            augment_badges::paint(ui, &plates, &ctx);
            if !plates.is_empty() {
                self.painted.insert("augment-badges");
            }
        }

        if moving {
            paint_finish_button(ui, &language, self.shell.as_ref());
        }

        if self.inline_loadscreen {
            // The window is the loadscreen's: its size is the one the page
            // lays the tracks out in.
            self.state.set_loadscreen_view(view_size.0, view_size.1);
            let render = self
                .state
                .loadscreen()
                .render(&self.state.loadscreen_env(view_size.0, view_size.1));
            if !render.hidden && !render.tracks.is_empty() {
                panels::loadscreen::paint(ui, &render, &ctx);
                self.painted.insert("loadscreen");
            }
        }
        if let Some(window) = &mut self.loadscreen {
            if let Some((width, height)) =
                window.show(ui.ctx(), &mut self.state, &self.theme, &language)
            {
                self.report_loadscreen_view(width, height);
            }
        }

        // A card that pulses asks for a frame every `PULSE_FRAME` (30 Hz), and
        // only while it shows and something moves.
        let jungler_shows =
            PanelGate::new().visible(Panel::Jungler, &self.gate_input(Panel::Jungler, now));
        if jungler_shows
            && jungler_content
                .as_ref()
                .is_some_and(|content| self.jungler_pulse.moves(content, animates, now_ms))
            && self.state.window_visible()
        {
            ui.ctx().request_repaint_after(PULSE_FRAME);
        }
        let after = self.repaint_after(now);
        if after != Duration::MAX {
            ui.ctx().request_repaint_after(after);
        }
        self.panel_models = Some(panel_models);
        self.timeline_memo = Some((timeline_key, timeline));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.clear()
    }
}

/// What the movable panels paint from in one frame. The shell measures them
/// before it places a panel and paints them where the panel went, in move mode
/// as well as outside it.
struct Models<'a> {
    /// `None` while the plate has nothing to show.
    next_buy: Option<&'a NextBuyModel>,
    skills: Option<&'a SkillsModel>,
    /// `None` while the counter is hidden: outside a game or without a roster.
    wards: Option<&'a WardsModel>,
    timeline: Option<&'a Timeline>,
    /// The jungle route's list; `None` while it shows nothing, and in move
    /// mode, which clears it before the placeholder goes in
    /// (overlay.js:248-250).
    route: Option<&'a RouteView>,
    /// What the page built into the enemy jungler's card; `None` while it
    /// holds nothing.
    jungler: Option<&'a JunglerContent>,
    /// How far the card's animations are.
    pulse: jungler_panel::Pulse,
    /// The plate opacity slider, for the plate of the route.
    opacity_percent: f64,
    /// Move mode gives the item plate another `min-width`.
    in_move_mode: bool,
}

impl Models<'_> {
    /// The `min-width` of the item plate's content box.
    fn min_plate_width(&self) -> f32 {
        if self.in_move_mode {
            move_mode::MIN_CONTENT.0 as f32
        } else {
            next_buy::MIN_CONTENT_WIDTH
        }
    }

    /// The size of the panel's content in whole pixels, `None` while it has
    /// none. Rounded up: the clamp must never leave a fraction of the plate
    /// outside the screen.
    fn measure(
        &self,
        ui: &egui::Ui,
        panel: Panel,
        icons: &IconCache,
        theme: &Theme,
    ) -> Option<(f64, f64)> {
        let whole = |size: egui::Vec2| (f64::from(size.x.ceil()), f64::from(size.y.ceil()));
        match panel {
            Panel::Items => self.next_buy.and_then(|model| {
                next_buy::plate_size_with(ui, model, icons, self.min_plate_width()).map(whole)
            }),
            // The axis has a fixed width and the height of the window, which
            // is what the JS measures once the panel is shown.
            Panel::Timers => self
                .timeline
                .and_then(|timeline| timeline.axis.as_ref())
                .map(|axis| {
                    let (width, height) = axis.size();
                    (width.ceil(), height.ceil())
                }),
            Panel::Wards => self.wards.map(|model| whole(wards::plate_size(ui, model))),
            Panel::Skills => self
                .skills
                .and_then(|model| skills::plate_size(ui, model))
                .map(whole),
            Panel::JungleRoute => self
                .route
                .map(|route| whole(route_panel::plate_size(ui, route, theme))),
            Panel::Jungler => self.jungler.map(|content| {
                whole(jungler_panel::plate_size_with(
                    ui,
                    content,
                    &self.card_icon(ui, icons, content),
                    theme,
                    self.min_card_width(),
                ))
            }),
            _ => None,
        }
    }

    /// The `min-width` of the enemy jungler card's content box: move mode gives
    /// it 90 px instead of 190 (`body.moving #jungler`).
    fn min_card_width(&self) -> f32 {
        if self.in_move_mode {
            move_mode::MIN_CONTENT.0 as f32
        } else {
            jungler_panel::MIN_WIDTH
        }
    }

    /// The icon the card has at this moment. Whether it has one was decided
    /// when the page built the card (`Head::icon`); here its image is a box
    /// until it has loaded, and a card whose image failed hides it.
    fn card_icon(
        &self,
        ui: &egui::Ui,
        icons: &IconCache,
        content: &JunglerContent,
    ) -> jungler_panel::CardIcon {
        use companion_core::overlay::jungler_page::Body;
        let Body::Tracking(tracking) = &content.body else {
            return jungler_panel::CardIcon::None;
        };
        let url = tracking
            .card
            .head
            .as_ref()
            .and_then(|head| head.icon.as_deref());
        match url.map(|url| icons.icon(ui.ctx(), url)) {
            Some(Icon::Pending) => jungler_panel::CardIcon::Pending,
            Some(Icon::Ready(texture)) => jungler_panel::CardIcon::Ready(texture),
            Some(Icon::Failed) | None => jungler_panel::CardIcon::None,
        }
    }

    /// Paints the panel's content inside its slot, whatever the gate says:
    /// the caller decided that it shows.
    fn paint(
        &self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        panel: Panel,
        ctx: &PanelCtx<'_>,
        icons: &IconCache,
    ) {
        match panel {
            Panel::Items => {
                if let Some(next_buy) = self.next_buy {
                    let mut panel_ui = panel_child(ui, rect, panel);
                    next_buy::paint_with(
                        &mut panel_ui,
                        next_buy,
                        ctx,
                        icons,
                        self.min_plate_width(),
                    );
                }
            }
            Panel::Skills => {
                if let Some(skills) = self.skills {
                    let mut panel_ui = panel_child(ui, rect, panel);
                    skills::paint(&mut panel_ui, skills, ctx);
                }
            }
            // A hidden counter has no model and draws nothing.
            Panel::Wards => {
                if let Some(wards) = self.wards {
                    let mut panel_ui = panel_child(ui, rect, panel);
                    wards::paint(&mut panel_ui, wards, ctx, icons);
                }
            }
            Panel::Timers => {
                if let Some(axis) = self.timeline.and_then(|timeline| timeline.axis.as_ref()) {
                    let mut panel_ui = panel_child(ui, rect, panel);
                    timers::paint(&mut panel_ui, axis);
                }
            }
            // The route decides for itself whether it shows (its view is
            // `None` otherwise), and draws no placeholder.
            Panel::JungleRoute => {
                if let Some(route) = self.route {
                    let mut panel_ui = panel_child(ui, rect, panel);
                    route_panel::paint(&mut panel_ui, route, ctx, self.opacity_percent);
                }
            }
            // The card draws what the page built, and nothing before it did.
            Panel::Jungler => {
                if let Some(content) = self.jungler {
                    let icon = self.card_icon(ui, icons, content);
                    let mut panel_ui = panel_child(ui, rect, panel);
                    jungler_panel::paint_with(
                        &mut panel_ui,
                        content,
                        &icon,
                        ctx,
                        self.opacity_percent,
                        self.pulse,
                        self.min_card_width(),
                    );
                }
            }
            // Only the movable panels reach this match (the caller iterates
            // `Panel::MOVABLE`, exactly the panels handled above), so there
            // is no panel left for a placeholder.
            _ => {}
        }
    }
}

/// What the panel models of a frame are built from: the store at a revision
/// and the catalogue's tables, which the host replaces whole.
struct ModelInputs {
    revision: u64,
    item_table: Option<Arc<ItemDb>>,
    champions: Option<Arc<ChampionTable>>,
    versions: AssetVersions,
}

impl ModelInputs {
    fn same(&self, other: &ModelInputs) -> bool {
        fn same_table<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        }
        self.revision == other.revision
            && same_table(&self.item_table, &other.item_table)
            && same_table(&self.champions, &other.champions)
            && self.versions == other.versions
    }
}

/// The models of the movable plates, built from one [`ModelInputs`].
struct PanelModels {
    inputs: ModelInputs,
    next_buy: NextBuyModel,
    item_diff: Option<ItemDiffView>,
    skills: SkillsModel,
    /// `None` while the counter is hidden: outside a game or without a roster.
    wards: Option<WardsModel>,
}

impl PanelModels {
    fn build(state: &OverlayState, inputs: ModelInputs, lang: Lang) -> Self {
        let live = state.live().map(|live| live.value.raw.as_ref());
        // The champion table loads apart from the item table: the portraits
        // and the skill panel need it with or without items, and the patches
        // the images are named after are the catalog's own.
        let items = inputs.item_table.as_deref();
        let champions = inputs.champions.as_deref();
        Self {
            next_buy: NextBuyModel::build(live, items, state.prefs()),
            item_diff: ItemDiffView::build(live, items, champions, &inputs.versions, state.prefs()),
            skills: SkillsModel::build(live, champions, state.prefs()),
            wards: WardsModel::build(
                state.wards(),
                live,
                lang,
                items,
                champions,
                &inputs.versions,
            ),
            inputs,
        }
    }
}

/// What the timeline of a frame is built from besides the store's contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TimelineKey {
    revision: u64,
    timers_open: bool,
    inhibitors_open: bool,
    /// The window height's bits: the same height is the same axis.
    view_height: u64,
}

/// What the node of each movable panel holds, as its renderer left it
/// (`move_mode::Retained`): the state move mode freezes at its start.
#[derive(Default)]
struct RetainedNodes {
    next_buy: move_mode::Retained<NextBuyModel>,
    skills: move_mode::Retained<SkillsModel>,
    wards: move_mode::Retained<WardsModel>,
    timeline: move_mode::Retained<Timeline>,
}

/// The panels as they stood when move mode began: what each node holds, its
/// box, and the language of its texts.
struct Frozen {
    next_buy: Option<NextBuyModel>,
    skills: Option<SkillsModel>,
    wards: Option<WardsModel>,
    timeline: Option<Timeline>,
    /// The children of the enemy jungler's card, with the icon the page asked
    /// for when it built them, and how far its animations are.
    jungler: Option<JunglerContent>,
    pulse: jungler_panel::Pulse,
    language: String,
    /// The slider's current percent, carried for the cards whose own model
    /// has no opacity field (the jungler card reads it from `Models`).
    opacity_percent: f64,
    panels: HashMap<Panel, (MoveView, (f64, f64))>,
}

impl Frozen {
    fn models(&self) -> Models<'_> {
        Models {
            next_buy: self.next_buy.as_ref(),
            skills: self.skills.as_ref(),
            wards: self.wards.as_ref(),
            timeline: self.timeline.as_ref(),
            route: None,
            jungler: self.jungler.as_ref(),
            pulse: self.pulse,
            opacity_percent: self.opacity_percent,
            in_move_mode: true,
        }
    }

    /// The slider's current value: the plates are drawn with it, whatever the
    /// state they stand frozen in (`--ov-plate` is set on every storage
    /// change, ui/overlay.js:78-87).
    fn set_opacity(&mut self, percent: f64) {
        self.opacity_percent = percent;
        if let Some(model) = &mut self.next_buy {
            model.opacity_percent = percent;
        }
        if let Some(model) = &mut self.skills {
            model.opacity_percent = percent;
        }
    }
}

/// Paints a panel's content at `scale` about its top-left corner `origin`:
/// the content is laid out in its unscaled box and the finished shapes —
/// text and icons alike — are scaled as a layer transform over them, never a
/// global zoom. At scale 1 nothing is wrapped, so the unscaled path paints
/// exactly as before.
fn with_panel_scale<R>(
    ui: &mut egui::Ui,
    origin: egui::Pos2,
    scale: f64,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    if (scale - DEFAULT_PANEL_SCALE).abs() < f64::EPSILON {
        return add(ui);
    }
    let factor = scale as f32;
    // egui 0.37 does not re-export `emath::TSTransform` at its crate root, so
    // the transform type is never named: the layer's current (unset =
    // identity) transform is taken and its fields set. Scaling applies
    // first, about the origin, so the translation keeps `origin` fixed:
    // `origin + (p - origin) * factor == p * factor + origin * (1 - factor)`.
    let mut transform = ui
        .ctx()
        .layer_transform_to_global(ui.layer_id())
        .unwrap_or_default();
    transform.scaling = factor;
    transform.translation = egui::vec2(origin.x * (1.0 - factor), origin.y * (1.0 - factor));
    ui.with_visual_transform(transform, add).inner
}

/// A panel's content inside its positioned slot: the child Ui on the fixed
/// rect every panel paints into, salted by the panel's id.
fn panel_child(ui: &mut egui::Ui, rect: egui::Rect, panel: Panel) -> egui::Ui {
    ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("panel_at", panel.hold_id())),
    )
}

#[cfg(test)]
mod repaint_tests {
    use super::*;
    use companion_ipc::events::EventName;

    #[test]
    fn hidden_bridge_expiry_keeps_its_host_publish_deadline() {
        let mut state = OverlayState::new();
        state.set_window_visible(false);
        state.set_minimap_expiry(Some(Duration::from_millis(1201)));
        let mut app = OverlayApp::new(state, false);
        assert_eq!(
            app.repaint_after(Duration::from_secs(1)),
            Duration::from_millis(201)
        );
        app.state.set_minimap_expiry(None);
        assert_eq!(app.repaint_after(Duration::from_secs(1)), Duration::MAX);
    }

    #[test]
    fn hidden_visual_timers_do_not_schedule_repaints() {
        let mut state = OverlayState::new();
        state.set_window_visible(false);
        state.apply(
            &AppEvent {
                name: EventName::JungleTracker,
                payload: serde_json::value::to_raw_value(&serde_json::json!({
                    "schemaVersion": 1,
                    "revision": 1,
                    "status": "tracking",
                    "sessionKey": "hidden-game",
                    "gameTime": 600,
                    "observedAtUnixMs": 0,
                    "config": {
                        "enabled": true,
                        "heatmapEnabled": true,
                        "calloutsEnabled": false,
                        "lostAfterSeconds": 15
                    }
                }))
                .expect("tracker fixture JSON"),
            },
            Duration::ZERO,
        );
        assert!(state.jungler().snapshot().is_some());
        assert!(state.jungler_wake(Duration::ZERO).is_some());
        let app = OverlayApp::new(state, false);
        assert_eq!(app.repaint_after(Duration::ZERO), Duration::MAX);
    }

    #[test]
    fn hidden_snapshot_retry_wakes_only_at_its_deadline() {
        use crate::store::PageClock;
        use std::sync::atomic::{AtomicU64, Ordering};

        let clock = Arc::new(AtomicU64::new(0));
        let now = Arc::clone(&clock);
        let mut state = OverlayState::new().with_page_clock(PageClock::from_fn(move || {
            now.load(Ordering::Relaxed) as f64
        }));
        state.set_window_visible(false);
        let mut app = OverlayApp::new(state, false);
        assert_eq!(app.repaint_after(Duration::ZERO), Duration::MAX);
        app.state.connect_jungler();
        let requests = app.state.take_jungler_requests();
        assert_eq!(requests.len(), 1);
        app.state
            .commit_jungler_snapshot(requests[0], Err("offline".into()));
        let wake = app.repaint_after(Duration::ZERO);
        assert_eq!(wake, Duration::from_millis(5001));
        assert_eq!(
            app.repaint_after(Duration::from_secs(4)),
            Duration::from_millis(1001)
        );
        app.state.run_jungler(Duration::from_secs(4));
        assert!(app.state.take_jungler_requests().is_empty());
        app.state.run_jungler(wake);
        let retries = app.state.take_jungler_requests();
        assert_eq!(retries.len(), 1);
        assert_eq!(app.repaint_after(wake), Duration::MAX);
        clock.store(8, Ordering::Relaxed);
        app.state
            .commit_jungler_snapshot(retries[0], Err("still offline".into()));
        assert_eq!(
            app.repaint_after(Duration::from_secs(8)),
            Duration::from_millis(5001)
        );
        // A late frame consumes the retry instead of leaving a past wake armed.
        let late = Duration::from_secs(20);
        app.state.run_jungler(late);
        assert_eq!(app.state.take_jungler_requests().len(), 1);
        assert_eq!(app.repaint_after(late), Duration::MAX);
        app.state.run_jungler(late + Duration::from_secs(1));
        assert!(app.state.take_jungler_requests().is_empty());
        assert_eq!(
            app.repaint_after(late + Duration::from_secs(1)),
            Duration::MAX
        );
        app.state.set_window_visible(true);
        assert_eq!(app.repaint_after(wake), IDLE_REPAINT);
    }

    #[test]
    fn frozen_models_carry_the_slider_opacity_to_the_jungler_card() {
        let mut frozen = Frozen {
            next_buy: None,
            skills: None,
            wards: None,
            timeline: None,
            jungler: None,
            pulse: jungler_panel::Pulse::STILL,
            language: String::new(),
            opacity_percent: DEFAULT_OPACITY_PERCENT,
            panels: HashMap::new(),
        };
        frozen.set_opacity(80.0);
        assert_eq!(frozen.models().opacity_percent, 80.0);
    }

    #[test]
    fn a_poisoned_shared_store_still_adopts_frame_reports() {
        let shared = Arc::new(Mutex::new(OverlayState::new()));
        let poisoner = Arc::clone(&shared);
        let handle = std::thread::spawn(move || {
            let _guard = poisoner.lock().expect("the poisoner locks");
            panic!("poison the shared store");
        });
        assert!(handle.join().is_err(), "the poisoner panicked");
        let mut app = OverlayApp::new(OverlayState::new(), false).with_shared(Arc::clone(&shared));
        app.report_loadscreen_view(800.0, 600.0);
        let state = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert_eq!(state.loadscreen_view(), Some((800.0, 600.0)));
    }
}
