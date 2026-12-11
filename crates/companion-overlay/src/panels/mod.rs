//! Overlay panels. Tickets 28-38 fill these; the shell only asks whether a
//! panel may paint and then calls it. An empty panel still has an accessible
//! name, so the snapshot test can find it.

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

/// The empty model of the render smoke below. The shipped panels paint from
/// their own models in `companion_core::overlay`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PanelModel;

/// Theme, language and scale for one frame. The shell fills it; a panel only
/// reads it.
#[derive(Clone, Copy, Debug)]
pub struct PanelCtx<'a> {
    pub theme: &'a Theme,
    pub language: &'a str,
    pub scale: f32,
}

/// A child Ui on the fixed rect `rect`, laid out with `layout`: the box a
/// panel draws one of its parts into.
pub(crate) fn child_at(ui: &mut egui::Ui, rect: egui::Rect, layout: egui::Layout) -> egui::Ui {
    ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout))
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
