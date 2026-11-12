//! Overlay panels for `companion-overlay.exe`.
//!
//! The lib keeps every paint function platform-neutral so it can be tested
//! natively on Linux with `egui_kittest` (see `tests/smoke.rs`). Window
//! mechanics (transparency, click-through, topmost) live in the bin.

pub mod app;
pub mod backend_pipe;
pub mod drag;
pub mod gate;
pub mod layout;
pub mod panels;
pub mod preview;
pub mod store;
pub mod theme;
/// Window mechanics are Windows-only; the lib keeps them out of the neutral
/// build, exactly like the bin keeps its pipe plumbing behind `cfg(windows)`.
#[cfg(windows)]
pub mod window;

/// Draws the demo panel: a gold readout plus a filled swatch.
///
/// Spike placeholder for the real in-game overlay panels (tickets 28-38):
/// proves that a lib function renders text that `egui_kittest` can find by
/// label through the AccessKit tree.
pub fn demo_panel(ui: &mut egui::Ui, gold: u32) {
    ui.label(format!("Gold: {gold}"));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 24.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 3.0, egui::Color32::from_rgb(0xC8, 0x96, 0x3C));
}
