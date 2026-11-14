//! The control ward panel (`#wards`): a title, a hint, and a portrait beside a
//! square field per ally. Ported from the DOM side of `render` in
//! `ui/ward-counter.js` and the `.ward-counter` rules in `ui/overlay.html`
//! (:181-198).
//!
//! The texts, the field of each player and the image addresses come from
//! `companion_core::overlay::wards`, whose golden file pins them to the JS;
//! this module only turns the model into widgets. What the panel counts is
//! inventory decreases, not proven placements, and the hint says so.

use std::sync::Arc;

use companion_core::overlay::wards::{Cell, PlayerRow, WardsModel};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, Direction, FontFamily, FontId, Galley, Label, Layout, Rect, RichText, Sense,
    StrokeKind, UiBuilder, Vec2,
};

use super::PanelCtx;
use crate::icons::{Icon, IconCache};
use crate::theme::{has_bold, Theme, BOLD_FAMILY};

/// `.ward-counter { width: 140px; box-sizing: border-box }`.
pub const WIDTH: f32 = 140.0;
/// `padding: 8px`.
pub const PADDING: f32 = 8.0;
/// `border: 1px solid`.
const BORDER: f32 = 1.0;
/// `.ward-counter__title`: 14 px on an 18 px line, bold.
pub const TITLE_FONT: f32 = 14.0;
pub const TITLE_LINE: f32 = 18.0;
/// `.ward-counter__hint`: a 4 px margin above, 10 px on a 14 px line.
pub const HINT_GAP: f32 = 4.0;
pub const HINT_FONT: f32 = 10.0;
pub const HINT_LINE: f32 = 14.0;
/// `.ward-counter__list { padding: 12px 0 4px }`.
pub const LIST_TOP: f32 = 12.0;
pub const LIST_BOTTOM: f32 = 4.0;
/// `.ward-counter__row { margin-bottom: 12px }`.
pub const ROW_GAP: f32 = 12.0;
/// The portrait and the field are 32 px squares.
pub const SQUARE: f32 = 32.0;
/// `.ward-counter__portrait { margin-right: 8px }`.
pub const PORTRAIT_GAP: f32 = 8.0;
/// `.ward-counter__count`: `padding: 0 4px`, 11 px on a 14 px line.
pub const BADGE_PADDING: f32 = 4.0;
pub const BADGE_FONT: f32 = 11.0;
pub const BADGE_LINE: f32 = 14.0;
/// The dash of an excluded or unknown field inherits the 12 px of `.opanel`.
const DASH_FONT: f32 = 12.0;

/// The width the text lines wrap in: the plate without border and padding.
const CONTENT_WIDTH: f32 = WIDTH - 2.0 * (BORDER + PADDING);
/// What a row takes in the list: the field and the margin below it.
const ROW_PITCH: f32 = SQUARE + ROW_GAP;
/// The portrait, its gap and the field, centered in a row of `.row`.
const ROW_WIDTH: f32 = 2.0 * SQUARE + PORTRAIT_GAP;

/// The colours of the `.ward-counter` rules. They are the tokens the CSS names
/// (`--line`, `--bg2`, `--text`, `--muted`, `--card`, `--bg`), taken from the
/// shell's [`Theme`] like every other panel's, but on an opaque plate instead
/// of the translucent one; `tests/panel_wards.rs` compares each one with the
/// computed styles in `tests/golden/overlay_theme.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub border: Color32,
    pub background: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub field: Color32,
    pub badge: Color32,
}

impl Colors {
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            border: theme.line,
            background: theme.bg2,
            text: theme.text,
            muted: theme.muted,
            field: theme.card,
            badge: theme.bg,
        }
    }
}

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// The title is `font-weight: 700`; a context without the bold face (a test
/// that skipped the fonts) falls back to the regular one.
fn title_font(ctx: &egui::Context) -> FontId {
    if has_bold(ctx) {
        FontId::new(TITLE_FONT, FontFamily::Name(BOLD_FAMILY.into()))
    } else {
        mono(TITLE_FONT)
    }
}

/// A text that wraps in the plate's content width on lines of a fixed height.
fn text_job(text: &str, font: FontId, color: Color32, line: f32) -> LayoutJob {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font,
            color,
            line_height: Some(line),
            ..TextFormat::default()
        },
    );
    job.wrap.max_width = CONTENT_WIDTH;
    job
}

/// What the plate needs before anything is placed: the height of the wrapped
/// texts, and the height they and the rows add up to. The wrapping does not
/// depend on a colour, so the size is known without a theme.
struct Plan {
    title_height: f32,
    hint_height: f32,
    size: Vec2,
}

fn lines(galley: &Arc<Galley>, line: f32) -> f32 {
    galley.rows.len() as f32 * line
}

fn plan(ui: &egui::Ui, model: &WardsModel) -> Plan {
    let measured = |text: &str, font: FontId, line: f32| {
        let job = text_job(text, font, Color32::PLACEHOLDER, line);
        lines(&ui.painter().layout_job(job), line)
    };
    let title_height = measured(&model.title, title_font(ui.ctx()), TITLE_LINE);
    let hint_height = measured(&model.hint, mono(HINT_FONT), HINT_LINE);
    let height = 2.0 * (BORDER + PADDING)
        + title_height
        + HINT_GAP
        + hint_height
        + LIST_TOP
        + model.rows.len() as f32 * ROW_PITCH
        + LIST_BOTTOM;
    Plan {
        title_height,
        hint_height,
        size: Vec2::new(WIDTH, height),
    }
}

/// The size of the plate `paint` draws. The shell asks before it places the
/// panel, so the position and the clamp use the real size, the
/// `offsetWidth`/`offsetHeight` the JS positions with.
pub fn plate_size(ui: &egui::Ui, model: &WardsModel) -> Vec2 {
    plan(ui, model).size
}

/// Paints the plate and its rows at the top left of `ui`'s cursor and returns
/// the plate. The colours are the tokens of `ctx.theme`; only the
/// plate is opaque where the other panels are translucent.
pub fn paint(ui: &mut egui::Ui, model: &WardsModel, ctx: &PanelCtx<'_>, icons: &IconCache) -> Rect {
    let colors = Colors::from_theme(ctx.theme);
    let Plan {
        title_height,
        hint_height,
        size,
    } = plan(ui, model);
    let title = text_job(&model.title, title_font(ui.ctx()), colors.text, TITLE_LINE);
    let hint = text_job(&model.hint, mono(HINT_FONT), colors.muted, HINT_LINE);
    let (plate, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        plate,
        0.0,
        colors.background,
        egui::Stroke::new(BORDER, colors.border),
        StrokeKind::Inside,
    );
    let left = plate.left() + BORDER + PADDING;
    let mut top = plate.top() + BORDER + PADDING;

    let title_rect = Rect::from_min_size(
        egui::pos2(left, top),
        Vec2::new(CONTENT_WIDTH, title_height),
    );
    child_ui(ui, title_rect, Layout::top_down(Align::Min)).add(Label::new(title));
    top += title_height + HINT_GAP;

    let hint_rect =
        Rect::from_min_size(egui::pos2(left, top), Vec2::new(CONTENT_WIDTH, hint_height));
    // The limitations are the `title` of the hint and, through it, its
    // accessible description.
    child_ui(ui, hint_rect, Layout::top_down(Align::Min))
        .add(Label::new(hint))
        .on_hover_text(&model.limitations);
    top += hint_height + LIST_TOP;

    let row_left = left + (CONTENT_WIDTH - ROW_WIDTH) / 2.0;
    for (index, row) in model.rows.iter().enumerate() {
        let row_top = top + index as f32 * ROW_PITCH;
        let portrait = Rect::from_min_size(egui::pos2(row_left, row_top), Vec2::splat(SQUARE));
        let field = Rect::from_min_size(
            egui::pos2(row_left + SQUARE + PORTRAIT_GAP, row_top),
            Vec2::splat(SQUARE),
        );
        paint_portrait(ui, portrait, row, icons);
        paint_field(ui, field, index, row, icons, &colors);
    }
    plate
}

fn child_ui(ui: &mut egui::Ui, rect: Rect, layout: Layout) -> egui::Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(layout))
}

fn paint_image(ui: &egui::Ui, rect: Rect, icons: &IconCache, url: &str) {
    // A pending or failed image leaves its box as it is: the portrait is an
    // empty box without an address, and the field keeps its colour.
    if let Icon::Ready(texture) = icons.icon(ui.ctx(), url) {
        ui.painter().image(
            texture.id(),
            rect,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

/// The portrait is decorative (`aria-hidden`), so it has no accessible node.
fn paint_portrait(ui: &egui::Ui, rect: Rect, row: &PlayerRow, icons: &IconCache) {
    if let Some(url) = &row.portrait_url {
        paint_image(ui, rect, icons, url);
    }
}

/// The field carries the whole meaning (`role="img"`, `aria-label`, `title`);
/// what is drawn inside it is decorative.
fn paint_field(
    ui: &mut egui::Ui,
    rect: Rect,
    index: usize,
    row: &PlayerRow,
    icons: &IconCache,
    colors: &Colors,
) {
    ui.painter().rect_filled(rect, 0.0, colors.field);
    match &row.cell {
        Cell::Untrackable | Cell::Unknown => {
            let mut dash = child_ui(ui, rect, Layout::centered_and_justified(Direction::TopDown));
            dash.add(
                Label::new(
                    RichText::new("\u{2014}")
                        .font(mono(DASH_FONT))
                        .color(colors.muted),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
        }
        Cell::Empty => {}
        Cell::Used { count, icon_url } => {
            if let Some(url) = icon_url {
                paint_image(ui, rect, icons, url);
            }
            paint_badge(ui, rect, &count.to_string(), colors);
        }
    }
    let response = ui.interact(
        rect,
        ui.scope_id().with(("wards_field", index)),
        Sense::hover(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, row.label.as_str())
    });
    response.on_hover_text(&row.label);
}

/// `.ward-counter__count`: bottom right of the field, on its own background.
fn paint_badge(ui: &mut egui::Ui, field: Rect, text: &str, colors: &Colors) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), mono(BADGE_FONT), colors.text);
    let width = galley.size().x + 2.0 * BADGE_PADDING;
    let badge = Rect::from_min_max(
        egui::pos2(field.right() - width, field.bottom() - BADGE_LINE),
        field.right_bottom(),
    );
    ui.painter().rect_filled(badge, 0.0, colors.badge);
    let mut label = child_ui(
        ui,
        badge.shrink2(Vec2::new(BADGE_PADDING, 0.0)),
        Layout::left_to_right(Align::Center),
    );
    label.add(
        Label::new(
            RichText::new(text)
                .font(mono(BADGE_FONT))
                .color(colors.text),
        )
        .wrap_mode(egui::TextWrapMode::Extend),
    );
}
