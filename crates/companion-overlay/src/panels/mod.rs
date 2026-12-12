//! Overlay panels: each module paints one panel. The shell decides whether
//! a panel may paint and then calls it directly. An empty panel still has an
//! accessible name, so the snapshot test can find it.

pub mod augment_badges;
pub mod heatmap;
pub mod item_diff_scoreboard;
pub mod jungle_route;
pub mod jungler;
pub mod loadscreen;
pub mod minimap_layer;
pub mod minimap_tool;

use crate::gate::Panel;
use crate::theme::Theme;

pub mod next_buy;
pub mod skills;
pub mod text;
pub mod timers;
pub mod wards;

/// The plate geometry the movable panels share: `padding: 7px 9px` of the
/// plate (ui/overlay.html:64), as x/y.
pub const PLATE_PADDING: egui::Vec2 = egui::Vec2::new(9.0, 7.0);
/// The shared content-box width limits of the route and jungler plates.
pub(crate) const PLATE_MIN_WIDTH: f32 = 190.0;
pub(crate) const PLATE_MAX_WIDTH: f32 = 320.0;

/// The empty model of the render smoke below. The shipped panels paint from
/// their own models in `companion_core::overlay`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PanelModel;

/// Theme and language for one frame. The shell fills it; a panel only
/// reads it.
#[derive(Clone, Copy, Debug)]
pub struct PanelCtx<'a> {
    pub theme: &'a Theme,
    pub language: &'a str,
}

/// A child Ui on the fixed rect `rect`, laid out with `layout`: the box a
/// panel draws one of its parts into.
pub(crate) fn child_at(ui: &mut egui::Ui, rect: egui::Rect, layout: egui::Layout) -> egui::Ui {
    ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout))
}

/// Keep the slider's full range, including a clear background at the minimum.
pub(crate) fn paint_hud_backdrop(ui: &egui::Ui, rect: egui::Rect, theme: &Theme, percent: f64) {
    let [r, g, b] = theme.plate_rgb;
    let alpha = ((percent.clamp(10.0, 100.0) - 10.0) * 2.25).round() as u8;
    ui.painter().rect_filled(
        rect,
        2.0,
        egui::Color32::from_rgba_unmultiplied(r, g, b, alpha),
    );
}

/// Paints a laid-out text at `at` and, when `label` is `Some`, gives it the
/// accessible name `label` under `id`. An empty name stays the caller's
/// `None`, so a line carried by a parent node gets no node of its own.
pub(crate) fn paint_labelled_text(
    ui: &mut egui::Ui,
    at: egui::Pos2,
    galley: std::sync::Arc<egui::Galley>,
    id: egui::Id,
    label: Option<&str>,
) {
    let rect = egui::Rect::from_min_size(at, galley.size());
    ui.painter().galley_with_override_text_color(
        at + egui::vec2(0.0, 1.0),
        galley.clone(),
        egui::Color32::from_black_alpha(210),
    );
    ui.painter().galley(at, galley, egui::Color32::WHITE);
    if let Some(label) = label {
        let response = ui.interact(rect, id, egui::Sense::hover());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, label));
    }
}

/// A labelled region and nothing else: the render smoke of
/// `tests/snapshot.rs`, which proves the panel context paints on the test
/// renderer. No shipped panel goes through it.
pub fn paint(ui: &mut egui::Ui, panel: Panel, _model: &PanelModel, ctx: &PanelCtx<'_>) {
    let label = format!("panel:{}", panel.hold_id());
    ui.label(
        egui::RichText::new(label)
            .color(ctx.theme.plate_text)
            .size(ctx.theme.plate_font_px),
    );
}
