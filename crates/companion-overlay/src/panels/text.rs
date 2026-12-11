//! Text layout shared by the jungle panels.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Galley};

/// A text laid out in `width`; wrapping at word breaks, or anywhere for
/// `overflow-wrap: anywhere`.
pub(crate) fn lay_out(
    ui: &egui::Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
    anywhere: bool,
    spacing: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: spacing,
            ..TextFormat::default()
        },
    );
    job.wrap.max_width = width;
    job.wrap.break_anywhere = anywhere;
    ui.painter().layout_job(job)
}
