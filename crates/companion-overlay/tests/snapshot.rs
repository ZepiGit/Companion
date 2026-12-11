//! Snapshot of one empty panel: the labelled region `panels::paint` draws
//! for `Panel::Items`, with its AccessKit name present, on the test
//! renderer.

use companion_overlay::gate::Panel;
use companion_overlay::panels::{self, PanelCtx, PanelModel};
use companion_overlay::theme::Theme;
use egui_kittest::{kittest::Queryable, Harness};

#[test]
fn an_empty_panel_renders_on_lavapipe() {
    let theme = Theme::overlay();
    let mut harness = Harness::new_ui(|ui| {
        theme.apply(ui.ctx());
        let ctx = PanelCtx {
            theme: &theme,
            language: "de",
            scale: 1.0,
        };
        panels::paint(ui, Panel::Items, &PanelModel, &ctx);
    });
    harness.run();

    // The accessible name is there whether or not the GPU render works.
    harness.get_by_label("panel:panel");

    harness.snapshot("empty_panel");
}
