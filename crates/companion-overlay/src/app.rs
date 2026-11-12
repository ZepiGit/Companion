//! The eframe app. Each frame reads the store, asks `PanelGate` and calls the
//! panels. The panels are empty until tickets 28-38; the shell still decides
//! which of them may paint.
//!
//! Opacity comes from `overlayOpacity_v1` (default 55, ui/overlay.js:70). The
//! plate alpha follows the slider formula in `theme::Theme::plate_alpha`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::prefs::{keys, OverlayHold};
use egui::Color32;

use crate::gate::{GateInput, Panel, PanelGate};
use crate::panels::{self, PanelCtx, PanelModel};
use crate::store::OverlayState;
use crate::theme::Theme;

/// Default of the opacity slider when the key is absent (ui/overlay.js:70).
pub const DEFAULT_OPACITY_PERCENT: f64 = 55.0;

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
}

impl OverlayApp {
    pub fn new(state: OverlayState, opaque: bool) -> Self {
        Self {
            state,
            theme: Theme::terminal(),
            opaque,
            gate: PanelGate::new(),
            shared: None,
        }
    }

    /// The pipe thread writes here; each frame copies the latest state in.
    pub fn with_shared(mut self, shared: Arc<Mutex<OverlayState>>) -> Self {
        self.shared = Some(shared);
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
        let hold = self
            .state
            .prefs()
            .get_json::<OverlayHold>(keys::OVERLAY_HOLD_V1)
            .unwrap_or_default();
        let config = PanelGate::hold_for(&hold, panel);
        let stored = match panel {
            // The jungler and relic switches are JSON configs the backend owns,
            // not the "1"/"0" spelling of the other switches.
            Panel::Jungler => self
                .state
                .prefs()
                .get_json::<serde_json::Value>(keys::JUNGLE_TRACKER_V1)
                .and_then(|value| value.get("enabled")?.as_bool())
                .map(|on| if on { "1" } else { "0" }),
            Panel::Relics => self
                .state
                .prefs()
                .get_json::<serde_json::Value>(keys::RELIC_TRACKER_V1)
                .and_then(|value| value.get("enabled")?.as_bool())
                .map(|on| if on { "1" } else { "0" }),
            _ => self.state.prefs().get(panel.switch_key()),
        };
        GateInput {
            master_enabled: self.state.overlays_allowed(),
            switch_on: self.gate.switch_on(panel, stored),
            received_at: self.evidence_at(panel),
            now,
            hold_mode: config.mode,
            hold_key: config.key,
            down_keys: self.state.down_keys().clone(),
            moving: self.state.moving(),
            window_hidden: false,
        }
    }

    /// Receipt time of the evidence the panel paints from. Panels without an
    /// evidence stream report nothing; the gate ignores it for those.
    fn evidence_at(&self, panel: Panel) -> Option<Duration> {
        match panel {
            Panel::Relics => self
                .state
                .relic_timers()
                .map(|received| received.received_at),
            Panel::Augments => self
                .state
                .augment_selection()
                .map(|received| received.received_at),
            Panel::Jungler => self
                .state
                .jungle_tracker()
                .map(|received| received.received_at),
            Panel::Skills | Panel::Wards => None,
            _ => self.state.live().map(|received| received.received_at),
        }
    }
}

impl eframe::App for OverlayApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if let Some(shared) = &self.shared {
            if let Ok(state) = shared.lock() {
                self.state = state.clone();
            }
        }
        self.theme.apply(ui.ctx());
        let now = ui.input(|input| input.time);
        let now = Duration::from_secs_f64(now);
        let language = self.state.language();
        let ctx = PanelCtx {
            theme: &self.theme,
            language: &language,
            scale: ui.ctx().pixels_per_point(),
        };
        let model = PanelModel;
        for panel in Panel::ALL {
            if self.gate.visible(panel, &self.gate_input(panel, now)) {
                panels::paint(ui, panel, &model, &ctx);
            }
        }
        // The pipe reader pushes state from another thread; a slow tick keeps
        // the window current until that push requests its own repaint.
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.clear()
    }
}

/// Plate colour at the default opacity, for the snapshot test. Kept here so
/// the test and the app cannot drift apart.
pub fn default_plate(theme: &Theme) -> Color32 {
    theme.plate(DEFAULT_OPACITY_PERCENT)
}
