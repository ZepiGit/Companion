//! The timeline panel (`#timers`): a 1 px line with markers, "now" at the
//! bottom and the future upwards. A marker opens into a row only for an
//! event (an objective at 30 s and below, a death or an inhibitor about to
//! return). Ported from the DOM side of `renderTimers` in `ui/overlay.js` and
//! the `.tmx*` rules in `ui/overlay.html`.
//!
//! The rows, texts and positions come from `companion_core::overlay::timeline`,
//! whose golden file pins them to the JS; this module only draws them.

use std::sync::{Arc, LazyLock};

use companion_core::overlay::timeline::{Axis, EventRow, Quiet, Tone};
use egui::text::LayoutJob;
use egui::{Color32, FontFamily, FontId, Galley, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::theme::{
    css_color, mono_bold, CSS_BRIGHT_TEXT, CSS_ICON_BORDER, CSS_MUTED_TEXT, CSS_SOFT_TEXT,
};

/// `.tmx-line { width: 1px }`.
const LINE_WIDTH: f32 = 1.0;
/// `.tmx-grid { width: 7px; height: 1px }`.
const GRID_WIDTH: f32 = 7.0;
/// `.tmx-now { left: -6px; width: 14px; height: 1px }`.
const NOW_LEFT: f32 = -6.0;
const NOW_WIDTH: f32 = 14.0;
/// `.tmx-mark { width: 11px }`, 12 px for `soon` and `enemy`.
const MARK_WIDTH: f32 = 11.0;
const URGENT_MARK_WIDTH: f32 = 12.0;
/// `.tmx-nowlbl { bottom: -19px; font-size: 10px; letter-spacing: 0.12em }`.
const NOW_LABEL_BOTTOM: f32 = 19.0;
const NOW_LABEL_FONT: f32 = 10.0;
const NOW_LABEL_SPACING: f32 = 0.12;
/// `.tmx-quiet { left: 18px; font-size: 10px; letter-spacing: 0.04em }`.
const QUIET_LEFT: f32 = 18.0;
const QUIET_FONT: f32 = 10.0;
const QUIET_SPACING: f32 = 0.04;
/// `.tmx-row { left: 12px; padding: 3px 9px; gap: 9px; border: 1px }`, the
/// texts 12 px.
const ROW_LEFT: f32 = 12.0;
const ROW_PADDING_X: f32 = 9.0;
const ROW_GAP: f32 = 9.0;
const ROW_BORDER: f32 = 1.0;
const ROW_FONT: f32 = 12.0;

/// The colours of the `.tmx*` rules. They are plain hex values in
/// `ui/overlay.html`, not theme tokens; `tests/panel_timers.rs` reads the CSS
/// and compares each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub line: Color32,
    pub grid: Color32,
    pub now: Color32,
    pub now_label: Color32,
    pub mark: Color32,
    pub mark_ally: Color32,
    pub urgent: Color32,
    pub quiet: Color32,
    pub row_fill: Color32,
    pub row_border: Color32,
    pub label: Color32,
    pub value: Color32,
}

impl Colors {
    pub fn css() -> Self {
        Self {
            line: css_color("#4a4a4a"),
            grid: css_color("#5a5a5a"),
            now: css_color(CSS_MUTED_TEXT),
            now_label: css_color(CSS_MUTED_TEXT),
            mark: css_color("#6a6a6a"),
            mark_ally: css_color("#b4b4b4"),
            urgent: css_color("#FF4444"),
            quiet: css_color(CSS_MUTED_TEXT),
            // rgba(2, 3, 5, 0.88)
            row_fill: Color32::from_rgba_unmultiplied(2, 3, 5, 224),
            row_border: css_color(CSS_ICON_BORDER),
            label: css_color(CSS_SOFT_TEXT),
            value: css_color(CSS_BRIGHT_TEXT),
        }
    }

    /// `.tmx-mark`, `.tmx-mark.ally`, `.tmx-mark.soon|enemy`.
    pub fn mark_of(&self, tone: Tone) -> Color32 {
        if is_urgent(tone) {
            return self.urgent;
        }
        match tone {
            Tone::Plain => self.mark,
            Tone::Ally => self.mark_ally,
            Tone::Soon | Tone::Enemy => self.urgent,
        }
    }

    /// `.tmx-row .tmx-val` and its `soon|enemy` rule.
    pub fn value_of(&self, tone: Tone) -> Color32 {
        if is_urgent(tone) {
            self.urgent
        } else {
            self.value
        }
    }
}

/// The `soon|enemy` tones, which the CSS paints with the urgent colour and
/// the wider mark.
fn is_urgent(tone: Tone) -> bool {
    matches!(tone, Tone::Soon | Tone::Enemy)
}

/// The CSS colours, parsed once: the hex strings never change, so a frame
/// must not pay for re-reading them.
fn css_colors() -> Colors {
    static COLORS: LazyLock<Colors> = LazyLock::new(Colors::css);
    *COLORS
}

/// Paints the axis at the top left of `ui`'s cursor. The axis box is
/// [`Axis::size`]; the rows and the "now" label hang outside it, as they do in
/// the page. The colours are fixed in the CSS and the texts are already in
/// the UI language, so there is no theme or language to pass.
pub fn paint(ui: &mut egui::Ui, axis: &Axis) {
    let colors = css_colors();
    let bold_family = mono_bold(ui.ctx());
    let (width, height) = axis.size();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width as f32, height as f32), Sense::hover());
    let at = |x: f32, y: f32| Pos2::new(rect.left() + x, rect.top() + y);
    let painter = ui.painter();

    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(LINE_WIDTH, rect.height())),
        0.0,
        colors.line,
    );
    for tick in axis.grid {
        painter.rect_filled(
            Rect::from_min_size(at(0.0, tick as f32), Vec2::new(GRID_WIDTH, 1.0)),
            0.0,
            colors.grid,
        );
    }
    painter.rect_filled(
        Rect::from_min_size(at(NOW_LEFT, rect.height() - 1.0), Vec2::new(NOW_WIDTH, 1.0)),
        0.0,
        colors.now,
    );
    let now = text(
        ui,
        &axis.now_label,
        NOW_LABEL_FONT,
        colors.now_label,
        NOW_LABEL_SPACING,
        FontFamily::Monospace,
    );
    // `bottom: -19px`: the label's lower edge hangs 19 px below the axis.
    let now_top = rect.height() + NOW_LABEL_BOTTOM - now.size().y;
    place(ui, "now", 0, at(0.0, now_top), now, &axis.now_label);

    for (index, quiet) in axis.quiets.iter().enumerate() {
        paint_quiet(ui, &at, index, quiet, &colors);
    }
    for (index, row) in axis.events.iter().enumerate() {
        paint_event(ui, &at, index, row, &colors, &bold_family);
    }
}

/// A marker with its short text beside it, centred on the marker
/// (`transform: translateY(-50%)`).
fn paint_quiet(
    ui: &mut egui::Ui,
    at: &impl Fn(f32, f32) -> Pos2,
    index: usize,
    quiet: &Quiet,
    colors: &Colors,
) {
    let y = quiet.y as f32;
    ui.painter().rect_filled(
        Rect::from_min_size(at(0.0, y), Vec2::new(MARK_WIDTH, 1.0)),
        0.0,
        colors.mark_of(Tone::Plain),
    );
    let galley = text(
        ui,
        &quiet.text,
        QUIET_FONT,
        colors.quiet,
        QUIET_SPACING,
        FontFamily::Monospace,
    );
    let top = y - galley.size().y / 2.0;
    place(ui, "quiet", index, at(QUIET_LEFT, top), galley, &quiet.text);
}

/// An opened row: the marker at its middle, then a plate with the label and
/// the time (the time in the bold face, red for `soon` and `enemy`).
fn paint_event(
    ui: &mut egui::Ui,
    at: &impl Fn(f32, f32) -> Pos2,
    index: usize,
    row: &EventRow,
    colors: &Colors,
    bold_family: &FontFamily,
) {
    let mark_width = if is_urgent(row.tone) {
        URGENT_MARK_WIDTH
    } else {
        MARK_WIDTH
    };
    ui.painter().rect_filled(
        Rect::from_min_size(at(0.0, row.mark_y as f32), Vec2::new(mark_width, 1.0)),
        0.0,
        colors.mark_of(row.tone),
    );

    let label = text(
        ui,
        &row.label,
        ROW_FONT,
        colors.label,
        0.0,
        FontFamily::Monospace,
    );
    let value = text(
        ui,
        &row.value,
        ROW_FONT,
        colors.value_of(row.tone),
        0.0,
        bold_family.clone(),
    );
    let inner = ROW_BORDER + ROW_PADDING_X;
    let width = inner * 2.0 + label.size().x + ROW_GAP + value.size().x;
    let plate = Rect::from_min_size(
        at(ROW_LEFT, row.y as f32),
        Vec2::new(width, row.height as f32),
    );
    ui.painter().rect(
        plate,
        0.0,
        colors.row_fill,
        Stroke::new(ROW_BORDER, colors.row_border),
        StrokeKind::Inside,
    );
    // `align-items: center`: both texts sit on the plate's middle line.
    let middle = plate.center().y;
    let label_x = plate.left() + inner;
    let value_x = label_x + label.size().x + ROW_GAP;
    let label_top = middle - label.size().y / 2.0;
    let value_top = middle - value.size().y / 2.0;
    place(
        ui,
        "label",
        index,
        Pos2::new(label_x, label_top),
        label,
        &row.label,
    );
    place(
        ui,
        "value",
        index,
        Pos2::new(value_x, value_top),
        value,
        &row.value,
    );
}

/// One line of text, with the letter spacing of the CSS in em. The caller
/// resolves the family once per frame: without the bundled bold face (a
/// context that never installed the fonts) the regular one stands in.
fn text(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    color: Color32,
    spacing_em: f32,
    family: FontFamily,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), FontId::new(size, family), color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = spacing_em * size;
    }
    ui.painter().layout_job(job)
}

/// Paints a laid-out text and gives it an accessible label, so a screen
/// reader (and the tests) read what the page's `textContent` holds.
fn place(ui: &mut egui::Ui, kind: &str, index: usize, pos: Pos2, galley: Arc<Galley>, label: &str) {
    let rect = Rect::from_min_size(pos, galley.size());
    ui.painter().galley(pos, galley, Color32::PLACEHOLDER);
    let response = ui.interact(
        rect,
        ui.scope_id().with(("timers_text", kind, index)),
        Sense::hover(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, label.to_owned())
    });
}
