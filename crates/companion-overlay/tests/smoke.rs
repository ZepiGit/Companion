//! Smoke test: the lib's paint code must be findable by AccessKit label,
//! so egui_kittest can query it like a screen reader would.

use companion_overlay::demo_panel;
use egui_kittest::{kittest::Queryable, Harness};

#[test]
fn demo_panel_renders_the_gold_label() {
    let mut harness = Harness::new_ui(|ui| demo_panel(ui, 415));
    harness.run();

    let node = harness.get_by_label("Gold: 415");
    assert!(
        node.rect().width() > 0.0,
        "label should have a visible rect"
    );
}
