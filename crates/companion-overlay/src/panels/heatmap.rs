//! The click-through minimap shows only the estimated probability cells.
//! Death status and the estimate explanation belong to the separate card.

use companion_core::overlay::jungler_page::{Canvas, Layer};
use egui::{Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

pub const CANVAS_OPACITY: f32 = 0.55;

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
fn image(canvas: &Canvas, scale: f32) -> ColorImage {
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

pub fn paint(ui: &mut egui::Ui, layer: &Layer, texture: Option<&TextureHandle>) {
    let Some(texture) = texture else {
        return;
    };
    let rect = Rect::from_min_size(
        Pos2::new(layer.rect.left as f32, layer.rect.top as f32),
        Vec2::new(layer.rect.width as f32, layer.rect.height as f32),
    );
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}
