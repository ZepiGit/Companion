//! The minimap layer of the overlay window: the legacy marker badges
//! (`#minimap-timers`, `.minimap-timer` in ui/overlay.html) and the two
//! observed layers, the inhibitor labels (`#inhibitor-timers`, styled by
//! ui/inhibitor-timers.js) and the heal relic countdowns
//! (`#aram-heal-timers`, styled by ui/aram-heal-timers.js).
//!
//! What shows, where and how big is `companion_core::overlay::minimap_layer`
//! ([`LayerView`]), pinned to the running page; this module only draws it.
//! CSS pixels of the page are egui points of the window, both measured from
//! its client origin. Every label is centred with its measured size, the way
//! the `translate(-50%, …)` transforms centre them. The layer takes no
//! input: the window is click-through outside move mode, and the page's
//! layers have `pointer-events: none`.

use std::sync::Arc;

use companion_core::overlay::inhibitors::InhibitorSpan;
use companion_core::overlay::minimap_layer::{LayerHost, LayerView, MarkerBadge};
use companion_core::overlay::relics::HealSpan;
use egui::{Color32, FontId, Galley, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, WidgetInfo};

use crate::panels::PanelCtx;
use crate::theme::{css_color, css_mono, css_mono_bold, css_sans_bold, Theme};

/// `.minimap-timer { font: 600 12px/1.4 Consolas, monospace }`.
pub const MARKER_FONT: f32 = 12.0;
const MARKER_LINE: f32 = 1.4;
/// `padding: 1px 4px; border: 1px solid`.
const MARKER_PAD_X: f32 = 4.0;
const MARKER_PAD_Y: f32 = 1.0;
pub const MARKER_BORDER: f32 = 1.0;

/// Paints the three layers in the page's stacking order: markers, then
/// inhibitors, then relics.
pub fn paint(ui: &mut egui::Ui, view: &LayerView, ctx: &PanelCtx<'_>) {
    for badge in &view.markers {
        paint_marker(ui, badge, ctx.theme);
    }
    for badge in &view.respawns {
        use companion_core::overlay::timeline::Tone;
        let color = match badge.tone {
            Tone::Ally => ctx.theme.ok,
            Tone::Enemy => ctx.theme.accent,
            _ => ctx.theme.plate_text,
        };
        let text = text_galley(
            ui,
            &badge.text,
            FontId::new(MARKER_FONT, css_mono_bold(ui.ctx())),
            color,
        );
        let at = egui::pos2(badge.left as f32 + 3.0, badge.top as f32 + 1.0);
        let rect = Rect::from_min_size(at, text.size()).expand2(egui::vec2(3.0, 1.0));
        ui.painter()
            .rect_filled(rect, 0.0, ctx.theme.minimap.marker_fill);
        ui.painter().galley(at, text, color);
        label(ui, ("respawn", badge.id.as_str()), rect, &badge.text);
    }
    if let Some(layer) = &view.inhibitors {
        for span in &layer.spans {
            paint_inhibitor(ui, &layer.host, span, ctx.theme);
        }
    }
    if let Some(layer) = &view.heals {
        for span in &layer.spans {
            paint_heal(ui, &layer.host, span, ctx.theme);
        }
    }
}

/// The box of a centred label: its text width and line height plus padding
/// and border on each side, centred on `center`.
pub(crate) fn centered_box(
    center: Pos2,
    text_width: f32,
    line_height: f32,
    pad_x: f32,
    pad_y: f32,
    border: f32,
) -> Rect {
    Rect::from_center_size(
        center,
        Vec2::new(
            text_width + 2.0 * (pad_x + border),
            line_height + 2.0 * (pad_y + border),
        ),
    )
}

fn text_galley(ui: &egui::Ui, text: &str, font: FontId, color: Color32) -> Arc<Galley> {
    ui.painter().layout_no_wrap(text.to_owned(), font, color)
}

fn marker_galley(ui: &egui::Ui, badge: &MarkerBadge, color: Color32) -> Arc<Galley> {
    // `600 … Consolas, monospace`: the bold Consolas face where Windows has
    // it, not the JetBrains Mono of the plate panels.
    let family = css_mono_bold(ui.ctx());
    text_galley(ui, &badge.text, FontId::new(MARKER_FONT, family), color)
}

/// The badge box of a marker whose text is `galley`: its text plus padding
/// and border, centred on the marker's point.
fn marker_rect(badge: &MarkerBadge, galley: &Galley) -> Rect {
    centered_box(
        Pos2::new(badge.left as f32, badge.top as f32),
        galley.size().x,
        MARKER_FONT * MARKER_LINE,
        MARKER_PAD_X,
        MARKER_PAD_Y,
        MARKER_BORDER,
    )
}

fn paint_marker(ui: &mut egui::Ui, badge: &MarkerBadge, theme: &Theme) {
    let palette = &theme.minimap;
    // One layout serves the box and the painting; the colour does not
    // change the measured size.
    let text = marker_galley(ui, badge, palette.marker_text);
    let rect = marker_rect(badge, &text);
    // `[data-source="manual"]` borders in `--state-warning`.
    let border = if badge.source == "manual" {
        theme.warn
    } else {
        palette.marker_border
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, palette.marker_fill);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(MARKER_BORDER, border),
        StrokeKind::Inside,
    );
    let at = rect.center() - text.size() / 2.0;
    ui.painter().galley(at, text, palette.marker_text);
    label(ui, ("marker", badge.id.as_str()), rect, &badge.text);
}

/// The box of an inhibitor label: `translateX(-50%)` hangs the 280-unit text
/// box from its top edge, `translate(-50%, -50%)` centres it on a point.
// Test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn inhibitor_rect(ui: &egui::Ui, host: &LayerHost, span: &InhibitorSpan) -> Rect {
    let galley = inhibitor_galley(ui, span, Color32::WHITE);
    inhibitor_box(host, span, &galley)
}

fn inhibitor_box(host: &LayerHost, span: &InhibitorSpan, galley: &Galley) -> Rect {
    let width = span.width as f32;
    let height = galley.size().y;
    let left = (host.left + span.left) as f32 - width / 2.0;
    let top = (host.top + span.top) as f32;
    let top = if span.transform == "translateX(-50%)" {
        top
    } else {
        top - height / 2.0
    };
    Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, height))
}

fn inhibitor_galley(ui: &egui::Ui, span: &InhibitorSpan, color: Color32) -> Arc<Galley> {
    // `font-weight: bold; font-family: Roboto, sans-serif`: what the webview
    // draws that with on this machine.
    let family = css_sans_bold(ui.ctx());
    text_galley(
        ui,
        &span.label,
        FontId::new(span.font_px as f32, family),
        color,
    )
}

/// The zero-blur shadow copies of a text at `at`, in the model's order.
fn shadow_text(
    ui: &egui::Ui,
    at: Pos2,
    galley: &Arc<Galley>,
    offsets: &[[f64; 2]],
    color: Color32,
) {
    for [dx, dy] in offsets {
        ui.painter().galley_with_override_text_color(
            at + Vec2::new(*dx as f32, *dy as f32),
            galley.clone(),
            color,
        );
    }
}

fn paint_inhibitor(ui: &mut egui::Ui, host: &LayerHost, span: &InhibitorSpan, theme: &Theme) {
    let palette = &theme.minimap;
    // One layout serves the box and the painting.
    let galley = inhibitor_galley(ui, span, palette.inhibitor_text);
    let rect = inhibitor_box(host, span, &galley);
    // `text-align: center` inside the box.
    let at = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.top());
    // Eight zero-blur shadows in the OP.GG order, then the text.
    shadow_text(ui, at, &galley, &span.shadow, palette.inhibitor_shadow);
    ui.painter().galley(at, galley, palette.inhibitor_text);
    label(ui, ("inhibitor", span.key.as_str()), rect, &span.label);
}

/// The box of a heal countdown: `line-height: 1`, centred on its point.
// Test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn heal_rect(ui: &egui::Ui, host: &LayerHost, span: &HealSpan) -> Rect {
    let galley = heal_galley(ui, span, Color32::WHITE);
    heal_box(host, span, &galley)
}

fn heal_box(host: &LayerHost, span: &HealSpan, galley: &Galley) -> Rect {
    centered_box(
        Pos2::new((host.left + span.left) as f32, (host.top + span.top) as f32),
        galley.size().x,
        span.font_px as f32,
        0.0,
        0.0,
        0.0,
    )
}

fn heal_galley(ui: &egui::Ui, span: &HealSpan, color: Color32) -> Arc<Galley> {
    // `font: 400 …px Consolas, monospace`.
    let family = css_mono(ui.ctx());
    text_galley(
        ui,
        &span.label,
        FontId::new(span.font_px as f32, family),
        color,
    )
}

fn paint_heal(ui: &mut egui::Ui, host: &LayerHost, span: &HealSpan, theme: &Theme) {
    // The number's colour is part of the model row (normal, gold below 30 s).
    let color = css_color(&span.color);
    // One layout serves the box and the painting.
    let galley = heal_galley(ui, span, color);
    let rect = heal_box(host, span, &galley);
    let at = rect.center() - galley.size() / 2.0;
    shadow_text(ui, at, &galley, &span.shadow, theme.minimap.heal_outline);
    ui.painter().galley(at, galley, color);
    label(ui, ("heal", span.id.as_str()), rect, &span.label);
}

/// The text of a painted label in the accessibility tree, so the tests read
/// what the layer shows. It takes no space in the parent's layout and senses
/// nothing.
fn label(ui: &mut egui::Ui, salt: (&str, &str), rect: Rect, text: &str) {
    let response = ui.interact(
        rect,
        ui.scope_id().with(("minimap_layer", salt)),
        Sense::hover(),
    );
    response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Label, true, text));
}
