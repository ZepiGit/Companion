//! The probability layer `#jungler-heatmap` over the minimap: the canvas of
//! blobs, the tag that says they are an estimate and the respawn chip.
//! Ported from the DOM side of `createHeatmapView` in `ui/jungle-tracker.js`
//! and the rules of `ui/jungle-tracker.css`.
//!
//! What shows, where and when its canvas changes is
//! `companion_core::overlay::jungler_page`'s [`Layer`] and [`Canvas`], pinned
//! to the running page by its golden file. A canvas is composed from its blobs
//! like the browser composes it and shown through a texture; the layer is
//! click-through and hidden from assistive technology, so nothing here takes
//! input or has an accessible name. Only probability cells are drawn, never a
//! point.

use companion_core::overlay::jungler_page::{Canvas, Layer, LayerBody};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, ColorImage, FontId, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

use super::PanelCtx;
use crate::theme::css_mono;

/// `.ov-jungler-heatmap__canvas { opacity: 0.55 }`.
pub const CANVAS_OPACITY: f32 = 0.55;
/// `.ov-jungler-heatmap__tag`: left and bottom `2px`, padding `1px 4px`, 9 px,
/// uppercase, `0.06em`.
const TAG_OFFSET: f32 = 2.0;
const TAG_PADDING: Vec2 = Vec2::new(4.0, 1.0);
const TAG_FONT: f32 = 9.0;
const TAG_SPACING: f32 = 0.06 * TAG_FONT;
/// `.ov-jungler-heatmap__respawn-chip`: padding `5px 10px`, radius 2 px, 11 px,
/// `0.04em`.
const CHIP_PADDING: Vec2 = Vec2::new(10.0, 5.0);
const CHIP_RADIUS: f32 = 2.0;
const CHIP_FONT: f32 = 11.0;
const CHIP_SPACING: f32 = 0.04 * CHIP_FONT;

/// The canvas composed at `scale` pixels per CSS pixel: its size and every
/// pixel as premultiplied RGBA in `[0, 1]`, the blobs drawn one over the next
/// (`source-over`) like the 2D context does. A blob is a radial gradient from
/// its alpha at the centre to nothing at its radius.
pub fn compose(canvas: &Canvas, scale: f32) -> ([usize; 2], Vec<[f32; 4]>) {
    let width = ((canvas.size.0 as f32 * scale).round() as usize).max(1);
    let height = ((canvas.size.1 as f32 * scale).round() as usize).max(1);
    let mut pixels = vec![[0.0_f32; 4]; width * height];
    for blob in &canvas.blobs {
        let (x, y, radius) = (blob.x as f32, blob.y as f32, blob.radius as f32);
        if radius <= 0.0 {
            continue;
        }
        let low = |center: f32, limit: usize| {
            (((center - radius) * scale).floor().max(0.0) as usize).min(limit)
        };
        let high = |center: f32, limit: usize| {
            (((center + radius) * scale).ceil().max(0.0) as usize).min(limit)
        };
        let [red, green, blue] = blob.color.map(|channel| channel as f32 / 255.0);
        for row in low(y, height)..high(y, height) {
            let dy = (row as f32 + 0.5) / scale - y;
            for column in low(x, width)..high(x, width) {
                let dx = (column as f32 + 0.5) / scale - x;
                let t = (dx * dx + dy * dy).sqrt() / radius;
                if t >= 1.0 {
                    continue;
                }
                let alpha = blob.alpha as f32 * (1.0 - t);
                let below = &mut pixels[row * width + column];
                let keep = 1.0 - alpha;
                *below = [
                    red * alpha + below[0] * keep,
                    green * alpha + below[1] * keep,
                    blue * alpha + below[2] * keep,
                    alpha + below[3] * keep,
                ];
            }
        }
    }
    ([width, height], pixels)
}

/// The canvas as the element shows it: composed, then at the element's
/// opacity.
pub fn image(canvas: &Canvas, scale: f32) -> ColorImage {
    let (size, pixels) = compose(canvas, scale);
    let bytes = |value: f32| (value * CANVAS_OPACITY * 255.0).round().clamp(0.0, 255.0) as u8;
    ColorImage::new(
        size,
        pixels
            .into_iter()
            .map(|[r, g, b, a]| {
                Color32::from_rgba_premultiplied(bytes(r), bytes(g), bytes(b), bytes(a))
            })
            .collect(),
    )
}

/// The texture of a canvas, kept while the canvas and the scale stay.
#[derive(Default)]
pub struct HeatTexture {
    key: Option<(u64, u32)>,
    handle: Option<TextureHandle>,
}

impl HeatTexture {
    /// The texture of `canvas` (the `generation` it was drawn at), made again
    /// only when that or the scale changed; `None` while the canvas is clear.
    pub fn get(
        &mut self,
        ctx: &egui::Context,
        canvas: Option<&Canvas>,
        generation: u64,
    ) -> Option<&TextureHandle> {
        let Some(canvas) = canvas else {
            self.key = None;
            self.handle = None;
            return None;
        };
        let scale = ctx.pixels_per_point();
        let key = (generation, scale.to_bits());
        if self.key != Some(key) || self.handle.is_none() {
            self.handle = Some(ctx.load_texture(
                "jungler_heatmap",
                image(canvas, scale),
                TextureOptions::LINEAR,
            ));
            self.key = Some(key);
        }
        self.handle.as_ref()
    }
}

fn text(
    ui: &egui::Ui,
    text: &str,
    font: f32,
    color: Color32,
    spacing: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: FontId::new(font, css_mono(ui.ctx())),
            color,
            extra_letter_spacing: spacing,
            ..TextFormat::default()
        },
    );
    job.wrap.max_width = f32::INFINITY;
    ui.painter().layout_job(job)
}

/// Paints the layer in the window's coordinates: the canvas over the minimap
/// and the tag at its lower left, or the respawn chip in its middle.
pub fn paint(
    ui: &mut egui::Ui,
    layer: &Layer,
    texture: Option<&TextureHandle>,
    ctx: &PanelCtx<'_>,
) {
    let palette = &ctx.theme.jungler;
    let rect = Rect::from_min_size(
        Pos2::new(layer.rect.left as f32, layer.rect.top as f32),
        Vec2::new(layer.rect.width as f32, layer.rect.height as f32),
    );
    match &layer.body {
        LayerBody::Cells { tag } => {
            if let Some(texture) = texture {
                ui.painter().image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            let galley = text(
                ui,
                &tag.to_uppercase(),
                TAG_FONT,
                palette.heat_tag,
                TAG_SPACING,
            );
            let size = galley.size() + TAG_PADDING * 2.0;
            let min = Pos2::new(
                rect.left() + TAG_OFFSET,
                rect.bottom() - TAG_OFFSET - size.y,
            );
            ui.painter()
                .rect_filled(Rect::from_min_size(min, size), 0.0, palette.heat_tag_fill);
            ui.painter()
                .galley(min + TAG_PADDING, galley, Color32::WHITE);
        }
        LayerBody::Respawn { chip } => {
            let galley = text(ui, chip, CHIP_FONT, palette.heat_chip, CHIP_SPACING);
            let size = galley.size() + CHIP_PADDING * 2.0;
            let min = rect.center() - size / 2.0;
            ui.painter().rect_filled(
                Rect::from_min_size(min, size),
                CHIP_RADIUS,
                palette.heat_chip_fill,
            );
            ui.painter()
                .galley(min + CHIP_PADDING, galley, Color32::WHITE);
        }
    }
}
