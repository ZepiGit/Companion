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
use egui::{
    Color32, FontFamily, FontId, Galley, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, WidgetInfo,
};

use crate::panels::PanelCtx;
use crate::theme::{css_color, css_mono, has_bold, Theme, BOLD_FAMILY};

/// `.minimap-timer { font: 600 12px/1.4 Consolas, monospace }`.
pub const MARKER_FONT: f32 = 12.0;
pub const MARKER_LINE: f32 = 1.4;
/// `padding: 1px 4px; border: 1px solid`.
pub const MARKER_PAD_X: f32 = 4.0;
pub const MARKER_PAD_Y: f32 = 1.0;
pub const MARKER_BORDER: f32 = 1.0;

/// Paints the three layers in the page's stacking order: markers, then
/// inhibitors, then relics.
pub fn paint(ui: &mut egui::Ui, view: &LayerView, ctx: &PanelCtx<'_>) {
    for badge in &view.markers {
        paint_marker(ui, badge, ctx.theme);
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

/// The badge box of a marker: its text plus padding and border, centred on
/// the marker's point.
pub fn marker_rect(ui: &egui::Ui, badge: &MarkerBadge) -> Rect {
    let galley = marker_galley(ui, badge, Color32::WHITE);
    let size = Vec2::new(
        galley.size().x + 2.0 * (MARKER_PAD_X + MARKER_BORDER),
        MARKER_FONT * MARKER_LINE + 2.0 * (MARKER_PAD_Y + MARKER_BORDER),
    );
    Rect::from_center_size(Pos2::new(badge.left as f32, badge.top as f32), size)
}

fn marker_galley(ui: &egui::Ui, badge: &MarkerBadge, color: Color32) -> Arc<Galley> {
    let family = if has_bold(ui.ctx()) {
        FontFamily::Name(BOLD_FAMILY.into())
    } else {
        css_mono(ui.ctx())
    };
    ui.painter()
        .layout_no_wrap(badge.text.clone(), FontId::new(MARKER_FONT, family), color)
}

fn paint_marker(ui: &mut egui::Ui, badge: &MarkerBadge, theme: &Theme) {
    let palette = &theme.minimap;
    let rect = marker_rect(ui, badge);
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
    let galley = marker_galley(ui, badge, palette.marker_text);
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, palette.marker_text);
    label(ui, ("marker", badge.id.as_str()), rect, &badge.text);
}

/// The box of an inhibitor label: `translateX(-50%)` hangs the 280-unit text
/// box from its top edge, `translate(-50%, -50%)` centres it on a point.
pub fn inhibitor_rect(ui: &egui::Ui, host: &LayerHost, span: &InhibitorSpan) -> Rect {
    let galley = inhibitor_galley(ui, span, Color32::WHITE);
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
    // `font-weight: bold`; the page names Roboto and falls back to sans-serif.
    let family = if has_bold(ui.ctx()) {
        FontFamily::Name(BOLD_FAMILY.into())
    } else {
        FontFamily::Proportional
    };
    ui.painter().layout_no_wrap(
        span.label.clone(),
        FontId::new(span.font_px as f32, family),
        color,
    )
}

fn paint_inhibitor(ui: &mut egui::Ui, host: &LayerHost, span: &InhibitorSpan, theme: &Theme) {
    let palette = &theme.minimap;
    let rect = inhibitor_rect(ui, host, span);
    let galley = inhibitor_galley(ui, span, palette.inhibitor_text);
    // `text-align: center` inside the box.
    let at = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.top());
    // Eight zero-blur shadows in the OP.GG order, then the text.
    for [dx, dy] in span.shadow {
        ui.painter().galley_with_override_text_color(
            at + Vec2::new(dx as f32, dy as f32),
            galley.clone(),
            palette.inhibitor_shadow,
        );
    }
    ui.painter().galley(at, galley, palette.inhibitor_text);
    label(ui, ("inhibitor", span.key.as_str()), rect, &span.label);
}

/// The box of a heal countdown: `line-height: 1`, centred on its point.
pub fn heal_rect(ui: &egui::Ui, host: &LayerHost, span: &HealSpan) -> Rect {
    let galley = heal_galley(ui, span, Color32::WHITE);
    let size = Vec2::new(galley.size().x, span.font_px as f32);
    let center = Pos2::new((host.left + span.left) as f32, (host.top + span.top) as f32);
    Rect::from_center_size(center, size)
}

fn heal_galley(ui: &egui::Ui, span: &HealSpan, color: Color32) -> Arc<Galley> {
    // `font: 400 …px Consolas, monospace`.
    let family = css_mono(ui.ctx());
    ui.painter().layout_no_wrap(
        span.label.clone(),
        FontId::new(span.font_px as f32, family),
        color,
    )
}

fn paint_heal(ui: &mut egui::Ui, host: &LayerHost, span: &HealSpan, theme: &Theme) {
    // The number's colour is part of the model row (normal, gold below 30 s).
    let color = css_color(&span.color);
    let rect = heal_rect(ui, host, span);
    let galley = heal_galley(ui, span, color);
    let at = rect.center() - galley.size() / 2.0;
    for [dx, dy] in span.shadow {
        ui.painter().galley_with_override_text_color(
            at + Vec2::new(dx as f32, dy as f32),
            galley.clone(),
            theme.minimap.heal_outline,
        );
    }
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
