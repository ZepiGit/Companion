//! Overlay panels for `companion-overlay.exe`.
//!
//! The lib keeps every paint function platform-neutral so it can be tested
//! natively on Linux with `egui_kittest` (see `tests/smoke.rs`). Window
//! mechanics (transparency, click-through, topmost) live in the bin.

pub mod app;
pub mod backend_pipe;
/// The minimap frame the native renderer receives, and when it goes out.
pub mod bridge_frame;
pub mod catalog;
/// The command-line surface of the overlay process: argument parsing, the
/// eframe runners, the pipe shell and the selftest dispatch. The shipped
/// Windows app exe serves the same surface as its `overlay` subcommand, so
/// the CLI has to live in the library, not in a bin.
pub mod cli;
pub mod drag;
pub mod gate;
/// How the primary button's presses are read from a frame's input events.
pub mod gesture;
/// The tracker's snapshot answer, applied after the events queued before it.
pub mod hydration;
pub mod icons;
/// The shell side of the static jungle route: its gates and the ring's clock.
pub mod jungle_route;
/// The shell side of the enemy jungler: the clock of the card's animations.
pub mod jungler;
pub mod layout;
/// The shell side of the minimap layer and its calibration tool.
pub mod minimap;
/// The box a panel has in move mode.
pub mod move_mode;
pub mod panels;
pub mod preview;
pub mod renderer;
/// The Win32 selftests behind `--selftest`; driven by the CLI, reports JSON.
mod selftest;
/// The engine that speaks the jungle tracker's callouts.
pub mod speech;
pub mod store;
pub mod system_fonts;
pub mod theme;
/// Window mechanics are Windows-only behind `native`, but the hardened
/// ex-style computation is pure and stays out of the gate so the
/// non-interactive → interactive transition runs its oracle natively.
pub mod window;
/// The shell's storage write chain (ui/storage.js:133-160), pure async so
/// the FIFO order runs its oracle natively.
pub mod writes;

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
