//! The static jungle route: the list `#jungle-route` beside the other panels
//! and the path `#jungle-route-minimap` over the minimap, with the ring around
//! the first target. Ported from the DOM side of `render` and `buildMarkers`
//! in `ui/jungle-route.js` and the rules of `ui/jungle-route.css`.
//!
//! What shows, in which order and where the path's points lie is
//! `companion_core::overlay::jungle_route` ([`RouteView`]), pinned to the
//! running page by its golden file; this module only turns it into shapes.
//! The route is a recommendation: nothing here marks a step as reached.

use std::sync::Arc;

use companion_core::overlay::jungle_route::{Path, RouteView, Tone, RING_BORDER_PX};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, FontId, Galley, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2, WidgetInfo,
};

use super::PanelCtx;
use crate::jungle_route::RingPose;
use crate::theme::{css_mono, css_mono_bold, Theme};

/// `#jungle-route { min-width: 190px; max-width: 320px }`, the content box.
pub const MIN_WIDTH: f32 = 190.0;
pub const MAX_WIDTH: f32 = 320.0;
/// `padding: 7px 9px` and `border: 1px solid` of the plate.
pub const PADDING: Vec2 = Vec2::new(9.0, 7.0);
const BORDER: f32 = 1.0;
/// `font-size: 12px` of the plate; the title and the numbers are bold.
const FONT: f32 = 12.0;
/// `.jungle-route__title`: `letter-spacing: 0.06em`.
const TITLE_SPACING: f32 = 0.06 * FONT;
/// `.jungle-route__static`: 11 px, `margin-top: 2px; padding-bottom: 5px`
/// above a 1 px rule.
const STATIC_FONT: f32 = 11.0;
const STATIC_MARGIN_TOP: f32 = 2.0;
const STATIC_PADDING_BOTTOM: f32 = 5.0;
/// `.jungle-route__list { margin: 6px 0 0 }`.
const LIST_MARGIN_TOP: f32 = 6.0;
/// `.jungle-route__step { gap: 8px; padding: 2px 0 }`.
const ROW_GAP: f32 = 8.0;
const ROW_PADDING: f32 = 2.0;
/// `.jungle-route__num { min-width: 1.4em }`.
const NUMBER_MIN_WIDTH: f32 = 1.4 * FONT;
/// `.jungle-route__meta`: 10 px, `margin-top: 4px`; the first one after the
/// list has `padding-top: 5px` below a 1 px rule.
const META_FONT: f32 = 10.0;
const META_MARGIN_TOP: f32 = 4.0;
const META_RULE_PADDING: f32 = 5.0;
/// `.jungle-route__note`: 11 px, `margin-top: 4px`.
const NOTE_FONT: f32 = 11.0;
const NOTE_MARGIN_TOP: f32 = 4.0;
/// How many straight pieces a half circle of a line's round cap is cut into.
const CAP_STEPS: usize = 8;
/// The outline of a digit (`paint-order: stroke`) is drawn as copies of the
/// text around it, this many.
const OUTLINE_COPIES: usize = 16;

/// One row of the list, laid out.
struct RowPlan {
    number: Arc<Galley>,
    number_width: f32,
    name: Arc<Galley>,
    time: Arc<Galley>,
    height: f32,
}

/// The list before anything is placed: every text laid out at the width the
/// plate takes, and the plate's size.
struct Plan {
    width: f32,
    title: Arc<Galley>,
    static_line: Arc<Galley>,
    rows: Vec<RowPlan>,
    source: Arc<Galley>,
    fetched: Arc<Galley>,
    note: Option<Arc<Galley>>,
    size: Vec2,
}

/// A text laid out in `width`; wrapping at word breaks, or anywhere for
/// `overflow-wrap: anywhere`.
fn lay_out(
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

fn plan(ui: &egui::Ui, view: &RouteView, theme: &Theme) -> Plan {
    let palette = &theme.jungle_route;
    let regular = |size: f32| FontId::new(size, css_mono(ui.ctx()));
    let bold = |size: f32| FontId::new(size, css_mono_bold(ui.ctx()));
    let texts = &view.texts;
    // `text-transform: uppercase`; the accessible name keeps the text the JS
    // puts in the DOM.
    let title_text = texts.title.to_uppercase();
    let at = |width: f32| {
        let title = lay_out(
            ui,
            &title_text,
            bold(FONT),
            palette.title,
            width,
            false,
            TITLE_SPACING,
        );
        let static_line = lay_out(
            ui,
            &texts.static_line,
            regular(STATIC_FONT),
            palette.static_line,
            width,
            false,
            0.0,
        );
        let source = lay_out(
            ui,
            &texts.source,
            regular(META_FONT),
            palette.meta,
            width,
            true,
            0.0,
        );
        let fetched = lay_out(
            ui,
            &texts.fetched,
            regular(META_FONT),
            palette.meta,
            width,
            true,
            0.0,
        );
        let note = texts
            .note
            .as_ref()
            .map(|note| lay_out(ui, note, regular(NOTE_FONT), theme.warn, width, false, 0.0));
        let rows: Vec<RowPlan> = texts
            .rows
            .iter()
            .map(|row| {
                let number = lay_out(
                    ui,
                    &row.number.to_string(),
                    bold(FONT),
                    palette.number,
                    f32::INFINITY,
                    false,
                    0.0,
                );
                let time = lay_out(
                    ui,
                    &row.time,
                    regular(FONT),
                    palette.time,
                    f32::INFINITY,
                    false,
                    0.0,
                );
                let number_width = number.size().x.max(NUMBER_MIN_WIDTH);
                // The name takes what the number and the time leave, and
                // wraps anywhere when that is not enough.
                let name_width = (width - number_width - time.size().x - 2.0 * ROW_GAP).max(1.0);
                let name = lay_out(
                    ui,
                    &row.name,
                    regular(FONT),
                    theme.plate_text,
                    name_width,
                    true,
                    0.0,
                );
                let height = number.size().y.max(name.size().y).max(time.size().y);
                RowPlan {
                    number,
                    number_width,
                    name,
                    time,
                    height,
                }
            })
            .collect();
        (title, static_line, source, fetched, note, rows)
    };

    // `display: inline-block` takes the width its widest line wants, held
    // between the min and max of the content box.
    let (title, static_line, source, fetched, note, rows) = at(f32::INFINITY);
    let wanted =
        [
            title.size().x,
            static_line.size().x,
            source.size().x,
            fetched.size().x,
        ]
        .into_iter()
        .chain(note.iter().map(|note| note.size().x))
        .chain(rows.iter().map(|row| {
            row.number_width + ROW_GAP + row.name.size().x + ROW_GAP + row.time.size().x
        }))
        .fold(0.0, f32::max);
    let width = wanted.clamp(MIN_WIDTH, MAX_WIDTH);
    let (title, static_line, source, fetched, note, rows) = at(width);

    let list_height: f32 = rows.iter().map(|row| row.height + 2.0 * ROW_PADDING).sum();
    let mut height = title.size().y
        + STATIC_MARGIN_TOP
        + static_line.size().y
        + STATIC_PADDING_BOTTOM
        + BORDER
        + LIST_MARGIN_TOP
        + list_height
        + META_MARGIN_TOP
        + META_RULE_PADDING
        + BORDER
        + source.size().y
        + META_MARGIN_TOP
        + fetched.size().y;
    if let Some(note) = &note {
        height += NOTE_MARGIN_TOP + note.size().y;
    }
    Plan {
        width,
        title,
        static_line,
        rows,
        source,
        fetched,
        note,
        size: Vec2::new(width, height) + PADDING * 2.0 + Vec2::splat(BORDER * 2.0),
    }
}

/// The size of the plate `paint` draws. The shell asks before it places the
/// panel, so the position and the clamp use the real size, the
/// `offsetWidth`/`offsetHeight` the JS positions with.
pub fn plate_size(ui: &egui::Ui, view: &RouteView, theme: &Theme) -> Vec2 {
    plan(ui, view, theme).size
}

/// Paints the list at the top left of `ui`'s cursor: the plate at the slider
/// opacity, the title, the static notice, one line per camp, the source, the
/// source time and, when the minimap path is missing, why.
pub fn paint(ui: &mut egui::Ui, view: &RouteView, ctx: &PanelCtx<'_>, opacity_percent: f64) {
    let theme = ctx.theme;
    let Plan {
        width,
        title,
        static_line,
        rows,
        source,
        fetched,
        note,
        size,
    } = plan(ui, view, theme);
    let (plate, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        plate,
        0.0,
        theme.plate(opacity_percent),
        Stroke::new(BORDER, theme.line),
        StrokeKind::Inside,
    );
    let left = plate.left() + BORDER + PADDING.x;
    let mut top = plate.top() + BORDER + PADDING.y;
    let rule = |ui: &egui::Ui, y: f32| {
        ui.painter().rect_filled(
            Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, BORDER)),
            0.0,
            theme.line,
        );
    };

    let title_height = title.size().y;
    text_at(ui, Pos2::new(left, top), title, "title", &view.texts.title);
    top += title_height + STATIC_MARGIN_TOP;
    let static_height = static_line.size().y;
    text_at(
        ui,
        Pos2::new(left, top),
        static_line,
        "static",
        &view.texts.static_line,
    );
    top += static_height + STATIC_PADDING_BOTTOM;
    rule(ui, top);
    top += BORDER + LIST_MARGIN_TOP;

    for (index, (row, text)) in rows.into_iter().zip(&view.texts.rows).enumerate() {
        let y = top + ROW_PADDING;
        let name_left = left + row.number_width + ROW_GAP;
        let time_left = left + width - row.time.size().x;
        let height = row.height;
        text_at(ui, Pos2::new(left, y), row.number, ("number", index), "");
        text_at(ui, Pos2::new(name_left, y), row.name, ("name", index), "");
        text_at(ui, Pos2::new(time_left, y), row.time, ("time", index), "");
        // One accessible node per camp, like the `li` it stands for.
        let line = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, height));
        let response = ui.interact(
            line,
            ui.scope_id().with(("jungle_route_row", index)),
            Sense::hover(),
        );
        let label = format!("{} {} {}", text.number, text.name, text.time);
        response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::ListItem, true, &label));
        top += height + 2.0 * ROW_PADDING;
    }

    top += META_MARGIN_TOP;
    rule(ui, top);
    top += BORDER + META_RULE_PADDING;
    let source_height = source.size().y;
    text_at(
        ui,
        Pos2::new(left, top),
        source,
        "source",
        &view.texts.source,
    );
    top += source_height + META_MARGIN_TOP;
    let fetched_height = fetched.size().y;
    text_at(
        ui,
        Pos2::new(left, top),
        fetched,
        "fetched",
        &view.texts.fetched,
    );
    top += fetched_height;
    if let (Some(galley), Some(text)) = (note, &view.texts.note) {
        top += NOTE_MARGIN_TOP;
        text_at(ui, Pos2::new(left, top), galley, "note", text);
    }
}

/// A laid-out text at `at` with its accessible name; an empty name leaves the
/// text to the node that carries its whole line.
fn text_at(
    ui: &mut egui::Ui,
    at: Pos2,
    galley: Arc<Galley>,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
) {
    let rect = Rect::from_min_size(at, galley.size());
    ui.painter().galley(at, galley, Color32::WHITE);
    if name.is_empty() {
        return;
    }
    let response = ui.interact(
        rect,
        ui.scope_id().with(("jungle_route", id)),
        Sense::hover(),
    );
    response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Label, true, name));
}

fn tone_color(tone: Tone, theme: &Theme) -> Color32 {
    match tone {
        Tone::First => theme.jungle_route.first,
        Tone::Other => theme.jungle_route.other,
    }
}

/// Paints the minimap path in the window's coordinates: the lines first, then
/// the dots, then the numbers, and the ring around the first dot. The layer
/// takes no input (`pointer-events: none`) and is hidden from assistive
/// technology (`aria-hidden`).
pub fn paint_path(ui: &mut egui::Ui, path: &Path, pose: RingPose, theme: &Theme) {
    let to_pos =
        |at: companion_core::overlay::jungle_route::At| Pos2::new(at.x as f32, at.y as f32);
    for link in &path.links {
        let shape = capsule(
            to_pos(link.from),
            to_pos(link.to),
            link.width as f32 / 2.0,
            tone_color(link.tone, theme),
        );
        ui.painter().add(shape);
    }
    for dot in &path.dots {
        ui.painter().circle_filled(
            to_pos(dot.at),
            dot.radius as f32,
            tone_color(dot.tone, theme),
        );
    }
    let family = css_mono_bold(ui.ctx());
    for digit in &path.digits {
        let font = FontId::new(digit.font as f32, family.clone());
        let galley =
            ui.painter()
                .layout_no_wrap(digit.text.clone(), font, theme.jungle_route.digit);
        // `text-anchor: middle; dominant-baseline: central`.
        let at = to_pos(digit.at) - galley.size() / 2.0;
        // `paint-order: stroke`: the black outline sits behind the fill.
        let reach = digit.outline as f32 / 2.0;
        for copy in 0..OUTLINE_COPIES {
            let angle = copy as f32 / OUTLINE_COPIES as f32 * std::f32::consts::TAU;
            ui.painter().galley_with_override_text_color(
                at + Vec2::angled(angle) * reach,
                galley.clone(),
                theme.jungle_route.digit_outline,
            );
        }
        ui.painter().galley(at, galley, theme.jungle_route.digit);
    }
    // The ring is a box of `ring.size` with a 2 px border inside it, scaled
    // about its centre and faded by the animation; the border scales with it.
    let ring = &path.ring;
    let scale = pose.scale as f32;
    let outer = ring.size as f32 / 2.0 * scale;
    let width = RING_BORDER_PX as f32 * scale;
    let centre = Pos2::new(
        (ring.left + ring.size / 2.0) as f32,
        (ring.top + ring.size / 2.0) as f32,
    );
    let color = theme.jungle_route.first.gamma_multiply(pose.opacity as f32);
    ui.painter()
        .circle_stroke(centre, outer - width / 2.0, Stroke::new(width, color));
}

/// A line of `radius * 2` width with round caps, as one filled shape so its
/// translucent colour is not doubled where the caps overlap the line.
fn capsule(from: Pos2, to: Pos2, radius: f32, color: Color32) -> Shape {
    let delta = to - from;
    // A zero-length line has no direction; its caps then make a circle.
    let direction = if delta.length() > 0.0 {
        delta / delta.length()
    } else {
        Vec2::X
    };
    let side = direction.rot90();
    let mut points = Vec::with_capacity(2 * (CAP_STEPS + 1));
    // Half a turn around each end, the one at `to` bulging forward and the
    // one at `from` backward, so the outline closes along the line's sides.
    for step in 0..=CAP_STEPS {
        let angle = std::f32::consts::PI * step as f32 / CAP_STEPS as f32;
        points.push(to + (side * angle.cos() + direction * angle.sin()) * radius);
    }
    for step in 0..=CAP_STEPS {
        let angle = std::f32::consts::PI * step as f32 / CAP_STEPS as f32;
        points.push(from - (side * angle.cos() + direction * angle.sin()) * radius);
    }
    Shape::convex_polygon(points, color, Stroke::NONE)
}
