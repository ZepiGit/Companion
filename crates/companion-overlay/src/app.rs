//! The eframe app. Each frame reads the store, asks `PanelGate` and calls the
//! panels. The panels are empty until tickets 28-38; the shell still decides
//! which of them may paint.
//!
//! Panels sit absolutely positioned like the JS ones: the start position per
//! panel comes from `layout` (anchors, saved `overlayPanelPos_v1`, stack).
//! In move mode every movable panel shows its move chrome (dashed frame plus
//! name, ui/overlay.html:73-87), drags through `drag`, and a "Fertig" button
//! ends the mode. Hold panels stay hidden until their key is down: the gate
//! resolves each panel's `overlayHold_v1` entry through
//! `PanelGate::hold_for` and only opens while the `global-key` set has it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::i18n::{t as tr, Lang};
use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::ItemDiffView;
use companion_core::overlay::jungle_route::{RouteRequest, RouteView};
use companion_core::overlay::next_buy::NextBuyModel;
use companion_core::overlay::panels::{read_panel_pos, PanelPos};
use companion_core::overlay::skills::SkillsModel;
use companion_core::overlay::timeline::{self, Timeline, TimelineInput};
use companion_core::overlay::wards::WardsModel;
use companion_core::prefs::{keys, HoldMode, Mutation, OverlayHold};
use companion_ipc::events::AppEvent;
use egui::Color32;

use crate::catalog::ItemCatalog;
use crate::drag::PanelDrag;
use crate::gate::{Deadlines, GateInput, Panel, PanelGate, Stamp, WallObservation};
use crate::icons::IconCache;
use crate::jungle_route::{self, RingClock};
use crate::layout;
use crate::panels::augment_badges;
use crate::panels::item_diff;
use crate::panels::jungle_route as route_panel;
use crate::panels::next_buy;
use crate::panels::skills;
use crate::panels::timers;
use crate::panels::wards;
use crate::panels::{self, PanelCtx, PanelModel};
use crate::store::{OverlayState, Parsed, RawPayload, Received};
use crate::theme::Theme;

/// Default of the opacity slider when the key is absent (ui/overlay.js:70).
pub const DEFAULT_OPACITY_PERCENT: f64 = companion_core::overlay::next_buy::DEFAULT_OPACITY_PERCENT;

/// The frame interval while nothing is due earlier.
const IDLE_REPAINT: Duration = Duration::from_millis(250);

/// Added to the whole milliseconds left of the evidence: the boundary itself
/// is still fresh, so the frame has to land after it (`+ 1` of
/// ui/overlay.js:976).
const EXPIRY_MARGIN: Duration = Duration::from_millis(1);

/// `duration` rounded down to whole milliseconds, the `Math.floor` of
/// ui/overlay.js:976. Down plus the margin still lands after the boundary
/// (199.5 ms left asks for 200 ms); rounding up first would ask for 201 ms.
fn whole_ms(duration: Duration) -> Duration {
    Duration::from_millis(duration.as_millis() as u64)
}

/// What the shell needs from its host process: the two things
/// `ui/overlay.js` invokes that the overlay process must send itself. The
/// pipe side implements it over the session; preview and the test harness
/// pass `None`, exactly like the pages before a backend exists.
pub trait Shell: Send + Sync {
    /// `AppStorage.setItem(POS_KEY, …)` (overlay.js:185-189): the queue's
    /// write goes out as `storage_set`, and the pref-store ticket is
    /// confirmed or rolled back once the host answered.
    fn save_panel_pos(&self, mutation: Mutation);
    /// Any other `AppStorage.setItem` the shell makes (the build target a
    /// hotkey sets, see [`apply_event`]). It leaves through the same FIFO write
    /// chain as the position, so hosts only know the one chain and the default
    /// forwards.
    fn save_pref(&self, mutation: Mutation) {
        self.save_panel_pos(mutation);
    }
    /// The "Fertig" button of move mode (ui/overlay.js:1127).
    fn finish_move_mode(&self);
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
}

/// `OVERLAY_PANELS`' nameKey per panel (ui/shared.js:900-911), for the
/// move-mode hint. Only the movable panels carry a name; the layer panels
/// render inside others and have none.
fn name_key(panel: Panel) -> Option<&'static str> {
    match panel {
        Panel::Items => Some("overlay.panel.items"),
        Panel::Skills => Some("overlay.panel.skills"),
        Panel::ItemDiff => Some("overlay.panel.itemdiff"),
        Panel::Wards => Some("overlay.panel.wards"),
        Panel::Timers => Some("overlay.panel.timers"),
        Panel::Jungler => Some("jungle.panel.title"),
        Panel::JungleRoute => Some("jungleRoute.title"),
        _ => None,
    }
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
    gate: PanelGate,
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
    /// The window as the frames saw it, for the draws it causes.
    augment_window: augment_badges::WindowWatch,
    /// When the jungle route's ring began its animation.
    route_ring: RingClock,
}

impl OverlayApp {
    pub fn new(state: OverlayState, opaque: bool) -> Self {
        Self {
            state,
            theme: Theme::overlay(),
            opaque,
            gate: PanelGate::new(),
            shared: None,
            shell: None,
            drag: PanelDrag::new(),
            loadscreen: None,
            catalog: ItemCatalog::new(),
            icons: IconCache::detached(),
            sizes: HashMap::new(),
            augment_window: augment_badges::WindowWatch::default(),
            route_ring: RingClock::default(),
        }
    }

    /// The item table the host loads after the shell is up.
    pub fn with_catalog(mut self, catalog: ItemCatalog) -> Self {
        self.catalog = catalog;
        self
    }

    /// Opens the loadscreen viewport next to the overlay window.
    pub fn with_loadscreen_window(mut self) -> Self {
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

    pub fn replace_state(&mut self, state: OverlayState) {
        self.state = state;
    }

    /// Opacity percent from `overlayOpacity_v1`, falling back to 55.
    pub fn opacity_percent(&self) -> f64 {
        self.state
            .prefs()
            .get_number(keys::OVERLAY_OPACITY_V1)
            .unwrap_or(DEFAULT_OPACITY_PERCENT)
    }

    /// Clear colour for this frame: the plate at the slider opacity when the
    /// window is opaque (preview), fully transparent otherwise.
    pub fn clear(&self) -> [f32; 4] {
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
    pub fn timeline(&self, now: Duration, view_height: f64) -> Timeline {
        let open = |panel: Panel| {
            let mut input = self.gate_input(panel, now);
            input.moving = false;
            self.gate.visible(panel, &input)
        };
        let language = self.state.language();
        timeline::build(&TimelineInput {
            live: self.state.live().map(|live| &live.value.raw),
            timers_open: open(Panel::Timers),
            inhibitors_open: open(Panel::Inhibitors),
            clock_backwards: self.state.live_clock_backwards(),
            lang: lang_of(&language),
            view_height,
        })
    }

    /// When the next frame is due although no event arrives. The pipe reader
    /// pushes state from another thread and requests its own repaint for it;
    /// the idle tick only keeps the window current until then. A panel whose
    /// evidence runs out earlier brings the frame forward to a millisecond
    /// after that moment, so its rows are gone in the frame that follows. The
    /// gate owns the freshness rule; this only asks it for every panel.
    pub fn repaint_after(&self, now: Duration) -> Duration {
        let due = Panel::ALL
            .into_iter()
            .filter_map(|panel| self.gate.next_expiry(panel, &self.gate_input(panel, now)))
            .map(|left| whole_ms(left) + EXPIRY_MARGIN)
            .fold(IDLE_REPAINT, Duration::min);
        // The minimap view renders when its evidence runs out, whether a
        // layer shows or not (its frame goes to the bridge as well).
        match self.state.minimap_expiry() {
            Some(at) => due.min(at.saturating_sub(now)),
            None => due,
        }
    }

    /// The loadscreen window has this size. The frame already told its local
    /// copy of the state; the shared store, which the next frame copies back
    /// and the pipe thread renders events on, has to learn it too. A size it
    /// already knows changes nothing there.
    pub fn report_loadscreen_view(&mut self, width: f64, height: f64) {
        if let Some(shared) = &self.shared {
            if let Ok(mut state) = shared.lock() {
                state.set_loadscreen_view(width, height);
            }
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
        let Ok(mut state) = shared.lock() else {
            return;
        };
        let mut saved: serde_json::Map<String, serde_json::Value> = state
            .prefs()
            .get_json(keys::OVERLAY_PANEL_POS_V1)
            .unwrap_or_default();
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
    /// the pointer clamped to the viewport, save on release. `move_to`
    /// returns `false`-shaped `None` while nothing is dragged, and the
    /// repaint keeps the dragged panel under the pointer between frames.
    /// Public so the oracle drives the exact pointer → shell wiring. The
    /// clamp uses the size of `rect`, the box the panel occupies, like the
    /// JS `el.offsetWidth`/`offsetHeight` (overlay.js:174-175).
    pub fn wire_drag(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        panel: Panel,
        view: (f64, f64),
    ) {
        let size = (rect.width() as f64, rect.height() as f64);
        let response = ui.interact(
            rect,
            egui::Id::unique(("panel_drag", panel.hold_id())),
            egui::Sense::drag(),
        );
        if response.drag_started() {
            if let Some(pointer) = response.interact_pointer_pos() {
                self.drag.start(
                    panel,
                    PanelPos {
                        x: rect.left() as f64,
                        y: rect.top() as f64,
                    },
                    (pointer.x as f64, pointer.y as f64),
                );
            }
        }
        if response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                if self
                    .drag
                    .move_to((pointer.x as f64, pointer.y as f64), size, view)
                    .is_some()
                {
                    ui.ctx().request_repaint();
                }
            }
        }
        if response.drag_stopped() {
            // The release frame clears DRAGGED, so a release at a position no
            // move frame has seen would save the previous frame's position —
            // or the drag start, when the move landed in the release frame.
            // The final pointer position is still on the response; take it
            // before ending (ui/storage.js saves `el.style.left/top`, which
            // the browser updated on every move).
            if let Some(pointer) = response.interact_pointer_pos() {
                self.drag
                    .move_to((pointer.x as f64, pointer.y as f64), size, view);
            }
            if let Some((panel, pos)) = self.drag.end() {
                self.save_panel_pos(panel, pos);
            }
        }
    }

    /// `body.moving` chrome (ui/overlay.html:73-87): a dashed accent outline
    /// and, on the empty placeholder panels, the `⠿ <name>` hint. The
    /// placeholder panels of this shell are always empty until the panel
    /// tickets land, so every movable panel shows the hint.
    fn paint_move_chrome(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        panel: Panel,
        language: &str,
    ) {
        paint_move_chrome(ui, rect, panel, &self.theme, language);
    }

    /// The move-mode finish button. The settings card of the main window
    /// flips its own button text to "Save position" while the mode is on
    /// (overlay-cards.js:779); the overlay process needs its own copy,
    /// because the game covers the card.
    fn paint_finish_button(&self, ui: &mut egui::Ui, language: &str) {
        paint_finish_button(ui, language, self.shell.as_ref());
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
    ) {
        let origin = crate::minimap::origin_of(ui.ctx());
        if let Some(shared) = &self.shared {
            if let Ok(mut state) = shared.lock() {
                let shell = self.shell.as_deref().unwrap_or(&NoShell);
                if crate::bridge_frame::on_frame(&mut state, now, shell) {
                    self.state = state.clone();
                }
            }
        }
        let view = crate::minimap::layer_view(&self.state, now, origin);
        let tool = crate::minimap::tool_view(&self.state, origin);
        let texts = panels::minimap_tool::ToolTexts {
            fields: crate::minimap::Field::ALL
                .map(|field| self.state.minimap_tool().field_text(field).to_owned()),
            duration: self.state.minimap_tool().duration_text().to_owned(),
        };
        let dragging = self.state.minimap_tool().dragging();
        let ctx = PanelCtx {
            theme: &self.theme,
            language,
            scale: ui.ctx().pixels_per_point(),
        };
        panels::minimap_layer::paint(ui, &view, &ctx);
        // The route's path sits over the observed layers and under the tool
        // (z-index 16, ui/jungle-route.css).
        if let Some(path) = route.and_then(RouteView::path) {
            let pose = self.route_ring.pose(now, path.ring.scale0, animates);
            route_panel::paint_path(ui, &path, pose, &self.theme);
            if animates {
                ui.ctx().request_repaint_after(jungle_route::RING_FRAME);
            }
        }
        let Some(tool) = tool else {
            return;
        };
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
                if let Ok(mut state) = shared.lock() {
                    apply(&mut state);
                    self.state = state.clone();
                }
            }
            None => apply(&mut self.state),
        }
        ui.ctx().request_repaint();
    }
}

/// The host of a shell that has none (preview): every call goes nowhere,
/// like the page's invokes before a backend exists.
struct NoShell;

impl Shell for NoShell {
    fn save_panel_pos(&self, _mutation: Mutation) {}

    fn finish_move_mode(&self) {}
}

/// What `panel`'s gate reads from the store at `now`. One function for the
/// frame and for the minimap layer, which combines the gates of several
/// panels the way `renderObservedMinimapLayers` does.
pub(crate) fn gate_input_for(state: &OverlayState, panel: Panel, now: Duration) -> GateInput {
    let gate = PanelGate::new();
    let evidence = evidence_of(state, panel);
    let hold = state
        .prefs()
        .get_json::<OverlayHold>(keys::OVERLAY_HOLD_V1)
        .unwrap_or_default();
    let config = PanelGate::hold_for(&hold, panel);
    let stored = match panel {
        // The jungler and relic switches are JSON configs the backend owns,
        // not the "1"/"0" spelling of the other switches.
        Panel::Jungler => state
            .prefs()
            .get_json::<serde_json::Value>(keys::JUNGLE_TRACKER_V1)
            .and_then(|value| value.get("enabled")?.as_bool())
            .map(|on| if on { "1" } else { "0" }),
        Panel::Relics => state
            .prefs()
            .get_json::<serde_json::Value>(keys::RELIC_TRACKER_V1)
            .and_then(|value| value.get("enabled")?.as_bool())
            .map(|on| if on { "1" } else { "0" }),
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
        // An event carries no transfer time: the JS counts one only for
        // the reply of a snapshot request, which this process never makes.
        deadlines: if panel == Panel::Augments {
            evidence
                .and_then(|received| Deadlines::from_payload(&received.value.raw, Duration::ZERO))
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
    // Every event the page answers with a render reaches the minimap view:
    // its frame, its bridge publish and its read of the calibrations.
    crate::bridge_frame::after_event(state, now, shell);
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

/// `body.moving` chrome (ui/overlay.html:73-87). Free function so the kittest
/// oracle drives the exact code the shell runs. The hint is a label, not
/// painter text, so AccessKit can find the panel name like the JS
/// `textContent` assertion can.
pub fn paint_move_chrome(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    panel: Panel,
    theme: &Theme,
    language: &str,
) {
    // color-mix(in srgb, var(--accent) 80%, transparent) — accent at 80%
    // alpha, painted inside the border like the CSS outline.
    let accent = theme.accent;
    let outline = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 204);
    ui.painter().rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(2.0, outline),
        egui::StrokeKind::Inside,
    );
    if let Some(key) = name_key(panel) {
        // The drag-handle dots of the JS hint (`⠿`, overlay.js:257) are
        // painted instead of typed: the shipped JetBrains Mono has no
        // braille glyph (U+283F), and a missing glyph would render as tofu.
        // The label carries the panel name alone, which is exactly what the
        // JS test matches (`textContent` vs the title).
        let dots = rect.left_top() + egui::vec2(6.0, 6.0);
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
                .max_rect(rect.translate(egui::vec2(16.0, 3.0)))
                .id_salt(("move_hint", panel.hold_id())),
        );
        hint.label(
            egui::RichText::new(tr(key, lang_of(language)))
                .color(theme.accent2)
                .size(theme.font_size_sm),
        );
    }
}

/// The move-mode finish button. Free function so the kittest oracle clicks
/// the exact code the shell runs.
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
        if let Some(shared) = &self.shared {
            if let Ok(state) = shared.lock() {
                self.state = state.clone();
            }
        }
        self.theme.apply(ui.ctx());
        // Not `input.time`: that counts from egui's own start, while the
        // receipts were stamped on the store's clock.
        let now = self.state.evidence_now();
        let language = self.state.language();
        let model = PanelModel;
        let next_buy_model = NextBuyModel::build(
            self.state.live().map(|live| &live.value.raw),
            self.catalog.get().as_deref(),
            self.state.prefs(),
        );
        // The champion table loads apart from the item table: the portraits and
        // the skill panel need it with or without items, and the patches the
        // images are named after are the catalog's own.
        let champions = self.catalog.champions();
        let item_table = self.catalog.get();
        let versions = self.catalog.asset_versions();
        let item_diff_view = ItemDiffView::build(
            self.state.live().map(|live| &live.value.raw),
            item_table.as_deref(),
            champions.as_deref(),
            &versions,
            self.state.prefs(),
        );
        let skills_model = SkillsModel::build(
            self.state.live().map(|live| &live.value.raw),
            champions.as_deref(),
            self.state.prefs(),
        );
        // `None` while the counter is hidden: outside a game or without a roster.
        let wards_model = WardsModel::build(
            self.state.wards(),
            self.state.live().map(|live| &live.value.raw),
            lang_of(&language),
            item_table.as_deref(),
            champions.as_deref(),
            &versions,
        );

        // The viewport in CSS px is the window's logical size; the host
        // mirrors the physical window rect, and egui scales it for us.
        let view = ui.max_rect();
        let view_size = (view.width() as f64, view.height() as f64);
        let moving = self.state.moving();
        // The window is looked at every frame, whether or not plates are due.
        self.augment_window
            .observe(&self.state, ui.ctx(), view_size);
        let timeline = self.timeline(now, view_size.1);
        // The route of this frame: its list takes a slot among the panels,
        // its path goes over the minimap.
        let route = jungle_route::view(&self.state, now, crate::minimap::origin_of(ui.ctx()));
        let animates = jungle_route::ring_animates(&self.state, crate::window::reduced_motion());
        self.route_ring.observe(route.as_ref(), animates, now);

        // Movable panels: one positioned slot each, the shared `stackY` of
        // one `applyPanelPositions` pass (overlay.js:128-152).
        let saved: serde_json::Map<String, serde_json::Value> = self
            .state
            .prefs()
            .get_json(keys::OVERLAY_PANEL_POS_V1)
            .unwrap_or_default();
        let mut stack = layout::Stack::new(view_size.0);
        for panel in Panel::MOVABLE {
            // The plate is measured before it is placed, so the position and
            // the clamp use its real size (the JS reads `offsetWidth`, which
            // is at least 340 px for `#panel`) instead of the placeholder
            // size. A panel that is hidden now keeps the size of its last
            // frame; one that never painted has the default.
            if panel == Panel::Items {
                if let Some(size) = next_buy::plate_size(ui, &next_buy_model, &self.icons) {
                    // Rounded up to whole pixels: the clamp must never leave
                    // a fraction of the plate outside the screen.
                    self.sizes
                        .insert(panel, (f64::from(size.x.ceil()), f64::from(size.y.ceil())));
                }
            }
            // The axis has a fixed width and the height of the window, which
            // is what the JS measures once the panel is shown.
            if panel == Panel::Timers {
                if let Some(axis) = &timeline.axis {
                    let (width, height) = axis.size();
                    self.sizes.insert(panel, (width.ceil(), height.ceil()));
                }
            }
            if let (Panel::Wards, Some(model)) = (panel, &wards_model) {
                let size = wards::plate_size(ui, model);
                self.sizes
                    .insert(panel, (f64::from(size.x.ceil()), f64::from(size.y.ceil())));
            }
            if let (Panel::JungleRoute, Some(route)) = (panel, &route) {
                let size = route_panel::plate_size(ui, route, &self.theme);
                self.sizes
                    .insert(panel, (f64::from(size.x.ceil()), f64::from(size.y.ceil())));
            }
            if panel == Panel::ItemDiff {
                if let Some(view) = &item_diff_view {
                    let size = item_diff::panel_size(ui, view);
                    self.sizes
                        .insert(panel, (f64::from(size.x.ceil()), f64::from(size.y.ceil())));
                }
            }
            if panel == Panel::Skills {
                if let Some(size) = skills::plate_size(ui, &skills_model) {
                    self.sizes
                        .insert(panel, (f64::from(size.x.ceil()), f64::from(size.y.ceil())));
                }
            }
            let size = self
                .sizes
                .get(&panel)
                .copied()
                .unwrap_or(layout::DEFAULT_PANEL_SIZE);
            let mut pos = layout::position(
                panel,
                read_panel_pos(&saved, panel.hold_id()),
                size,
                view_size,
                &mut stack,
            );
            // overlay.js:179-180 — a dragged panel follows the pointer, not
            // the layout table, until it is dropped.
            if self.drag.active() == Some(panel) {
                pos = self.drag.pos().expect("the active drag has a position");
            }
            let rect = egui::Rect::from_min_size(
                egui::pos2(pos.x as f32, pos.y as f32),
                egui::vec2(size.0 as f32, size.1 as f32),
            );
            if moving {
                self.paint_move_chrome(ui, rect, panel, &language);
                self.wire_drag(ui, rect, panel, view_size);
            } else if panel == Panel::Timers {
                // Each row group already passed its own gate in the model.
                if let Some(axis) = &timeline.axis {
                    paint_timers_at(ui, rect, axis);
                }
            } else if self.gate.visible(panel, &self.gate_input(panel, now)) {
                // The PanelCtx borrows the theme, so it lives exactly for
                // this call: the drag wiring above borrows the shell itself.
                let ctx = PanelCtx {
                    theme: &self.theme,
                    language: &language,
                    scale: ui.ctx().pixels_per_point(),
                };
                if panel == Panel::Items {
                    paint_next_buy_at(ui, rect, &next_buy_model, &ctx, &self.icons);
                } else if panel == Panel::ItemDiff {
                    if let Some(view) = &item_diff_view {
                        paint_item_diff_at(ui, rect, view, &self.icons);
                    }
                } else if panel == Panel::Skills {
                    paint_skills_at(ui, rect, &skills_model, &ctx);
                } else if panel == Panel::Wards {
                    // A hidden counter has no model and draws nothing, not
                    // even the placeholder label of the other panels.
                    if let Some(model) = &wards_model {
                        paint_wards_at(ui, rect, model, &ctx, &self.icons);
                    }
                } else if panel == Panel::JungleRoute {
                    // The route decides for itself whether it shows (its
                    // view is `None` otherwise), and draws no placeholder.
                    if let Some(route) = &route {
                        paint_jungle_route_at(ui, rect, route, &ctx, self.opacity_percent());
                    }
                } else {
                    paint_panel_at(ui, rect, panel, &model, &ctx);
                }
            }
        }

        // The minimap layers (markers, inhibitors, relics) and the tool.
        self.paint_minimap(ui, now, &language, route.as_ref(), animates);

        // The other layer panels (live evidence, augment cards) render inside
        // other panels or layers; until those tickets land the shell paints
        // the placeholders in flow.
        let ctx = PanelCtx {
            theme: &self.theme,
            language: &language,
            scale: ui.ctx().pixels_per_point(),
        };
        for panel in Panel::ALL {
            let minimap = matches!(panel, Panel::Inhibitors | Panel::Minimap | Panel::Relics);
            if !Panel::MOVABLE.contains(&panel)
                && !minimap
                && panel != Panel::Augments
                && self.gate.visible(panel, &self.gate_input(panel, now))
            {
                panels::paint(ui, panel, &model, &ctx);
            }
        }
        // The augment plates sit over the game's cards, at the coordinates the
        // controller's snapshot gives them.
        if self
            .gate
            .visible(Panel::Augments, &self.gate_input(Panel::Augments, now))
        {
            let plates =
                augment_badges::plates(&self.state, ui.ctx(), view_size, now, &self.augment_window);
            augment_badges::paint(ui, &plates, &ctx);
        }

        if moving {
            self.paint_finish_button(ui, &language);
        }

        if let Some(window) = &mut self.loadscreen {
            let (width, height) = window.show(ui.ctx(), &mut self.state, &self.theme, &language);
            self.report_loadscreen_view(width, height);
        }

        ui.ctx().request_repaint_after(self.repaint_after(now));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.clear()
    }
}

/// Paints one panel inside its positioned slot. A child Ui on the fixed rect
/// is the `el.style.left/top` of the JS panel.
fn paint_panel_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    panel: Panel,
    model: &PanelModel,
    ctx: &PanelCtx<'_>,
) {
    let mut panel_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("panel_at", panel.hold_id())),
    );
    panels::paint(&mut panel_ui, panel, model, ctx);
}

/// Paints the next-buy plate inside its positioned slot, the same child Ui on
/// the fixed rect as every other panel.
fn paint_next_buy_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    model: &NextBuyModel,
    ctx: &PanelCtx<'_>,
    icons: &IconCache,
) {
    let mut panel_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("panel_at", Panel::Items.hold_id())),
    );
    next_buy::paint(&mut panel_ui, model, ctx, icons);
}

/// Paints the item value plate inside its positioned slot.
fn paint_item_diff_at(ui: &mut egui::Ui, rect: egui::Rect, view: &ItemDiffView, icons: &IconCache) {
    let mut panel_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("panel_at", Panel::ItemDiff.hold_id())),
    );
    item_diff::paint(&mut panel_ui, view, icons);
}

/// Paints the skill order plate inside its positioned slot.
fn paint_skills_at(ui: &mut egui::Ui, rect: egui::Rect, model: &SkillsModel, ctx: &PanelCtx<'_>) {
    let mut panel_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("panel_at", Panel::Skills.hold_id())),
    );
    skills::paint(&mut panel_ui, model, ctx);
}

/// Paints the timeline axis inside its positioned slot, the same child Ui on
/// the fixed rect as every other panel.
fn paint_timers_at(ui: &mut egui::Ui, rect: egui::Rect, axis: &timeline::Axis) {
    let mut panel_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("panel_at", Panel::Timers.hold_id())),
    );
    timers::paint(&mut panel_ui, axis);
}

/// Paints the jungle route's list inside its positioned slot, the same child
/// Ui on the fixed rect as every other panel.
fn paint_jungle_route_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    view: &RouteView,
    ctx: &PanelCtx<'_>,
    opacity_percent: f64,
) {
    let mut panel_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("panel_at", Panel::JungleRoute.hold_id())),
    );
    route_panel::paint(&mut panel_ui, view, ctx, opacity_percent);
}

/// Paints the control ward counter inside its positioned slot, the same child
/// Ui on the fixed rect as every other panel.
fn paint_wards_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    model: &WardsModel,
    ctx: &PanelCtx<'_>,
    icons: &IconCache,
) {
    let mut panel_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("panel_at", Panel::Wards.hold_id())),
    );
    wards::paint(&mut panel_ui, model, ctx, icons);
}

/// Plate colour at the default opacity, for the snapshot test. Kept here so
/// the test and the app cannot drift apart.
pub fn default_plate(theme: &Theme) -> Color32 {
    theme.plate(DEFAULT_OPACITY_PERCENT)
}
