//! The skill order panel (`#skills`): the four skill keys with the next one
//! lit and a line that names it. Ported from the DOM side of `renderSkills` in
//! `ui/overlay.js` (:635-690) and the `.op-title`, `.sk-*` and `.opanel` rules
//! in `ui/overlay.html` (:61-72, :91-101, :161-182).
//!
//! The keys and texts come from `companion_core::overlay::skills`, whose
//! golden file pins them to the JS; this module only turns the model into
//! widgets.

use std::sync::{Arc, LazyLock};

use companion_core::overlay::skills::{Line, SkillKey, Skills, SkillsModel, View};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, FontFamily, FontId, Galley, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, WidgetInfo,
};

use super::PanelCtx;
use crate::theme::{
    css_color, mono_bold, CSS_BRIGHT_TEXT, CSS_ICON_BORDER, CSS_MUTED_TEXT, CSS_PLATE_BORDER,
};

/// `padding: 7px 9px` of the plate (ui/overlay.html:64), as x/y: the shared
/// plate padding of [`super::PLATE_PADDING`].
pub use super::PLATE_PADDING;
/// `border: 1px solid` of the plate, the keys and the title rule.
const BORDER: f32 = 1.0;
/// `.sk-key` is 22 x 20 content-box, so the 1 px border adds to both sides.
const KEY_SIZE: Vec2 = Vec2::new(22.0 + BORDER * 2.0, 20.0 + BORDER * 2.0);
/// `.sk-keys { gap: 5px }`.
const KEY_GAP: f32 = 5.0;
/// `.op-title`: `padding-bottom: 5px` above the rule and `margin: 0 0 6px`
/// below it.
const TITLE_PADDING_BOTTOM: f32 = 5.0;
const TITLE_MARGIN_BOTTOM: f32 = 6.0;
/// `.sk-next { margin-top: 5px }`.
const LINE_MARGIN_TOP: f32 = 5.0;
/// Font sizes: `.op-title` 10, `.sk-key` 11, `.sk-next` 10.
const TITLE_FONT: f32 = 10.0;
const KEY_FONT: f32 = 11.0;
const LINE_FONT: f32 = 10.0;
/// `letter-spacing: 0.08em` of the title.
const TITLE_LETTER_SPACING: f32 = 0.08;
/// `.sk-key.max { opacity: 0.4 }`.
const MAX_OPACITY: f32 = 0.4;

/// The colours of the `.sk-*` and `.op-title` rules. They are plain hex values
/// in `ui/overlay.html`, not theme tokens; `tests/panel_skills.rs` reads the
/// CSS and compares each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub border: Color32,
    pub title: Color32,
    pub title_rule: Color32,
    pub key_border: Color32,
    pub key: Color32,
    pub next_border: Color32,
    pub next: Color32,
    pub line: Color32,
    pub line_key: Color32,
}

impl Colors {
    pub fn css() -> Self {
        Self {
            border: css_color(CSS_PLATE_BORDER),
            title: css_color(CSS_MUTED_TEXT),
            title_rule: css_color("#1c1c1c"),
            key_border: css_color("#181818"),
            key: css_color(CSS_MUTED_TEXT),
            next_border: css_color(CSS_ICON_BORDER),
            next: css_color(CSS_BRIGHT_TEXT),
            line: css_color(CSS_MUTED_TEXT),
            line_key: css_color(CSS_BRIGHT_TEXT),
        }
    }
}

/// The CSS colours, parsed once: the hex strings never change, so a frame
/// must not pay for re-reading them.
fn css_colors() -> Colors {
    static COLORS: LazyLock<Colors> = LazyLock::new(Colors::css);
    *COLORS
}

/// What the plate needs before anything is placed: the text of every part laid
/// out, and the size of the plate, which takes the width of its widest part
/// (`display: inline-block`).
struct Plan {
    title: Arc<Galley>,
    keys: Vec<Arc<Galley>>,
    line: Arc<Galley>,
    content_width: f32,
    plate_size: Vec2,
}

fn format(size: f32, color: Color32, bold: bool, bold_family: &FontFamily) -> TextFormat {
    let family = if bold {
        bold_family.clone()
    } else {
        FontFamily::Monospace
    };
    TextFormat::simple(FontId::new(size, family), color)
}

fn layout(ui: &egui::Ui, job: LayoutJob) -> Arc<Galley> {
    ui.painter().layout_job(job)
}

fn plan(ui: &egui::Ui, skills: &Skills, colors: &Colors) -> Plan {
    let bold_family = mono_bold(ui.ctx());
    // `text-transform: uppercase` and the letter spacing are part of the look;
    // the accessible name keeps the text the JS puts in the DOM.
    let mut title_format = format(TITLE_FONT, colors.title, false, &bold_family);
    title_format.extra_letter_spacing = TITLE_LETTER_SPACING * TITLE_FONT;
    let title = layout(
        ui,
        LayoutJob::single_section(skills.title.to_uppercase(), title_format),
    );
    let keys: Vec<Arc<Galley>> = skills
        .keys
        .iter()
        .map(|key| {
            let (_, color) = key_colors(key, colors);
            layout(
                ui,
                LayoutJob::single_section(
                    key.key.to_string(),
                    format(KEY_FONT, color, true, &bold_family),
                ),
            )
        })
        .collect();
    let mut job = LayoutJob::default();
    match &skills.line {
        Line::Maxed(text) => job.append(
            text,
            0.0,
            format(LINE_FONT, colors.line, false, &bold_family),
        ),
        Line::Next { label, key } => {
            job.append(
                label,
                0.0,
                format(LINE_FONT, colors.line, false, &bold_family),
            );
            job.append(
                &key.to_string(),
                0.0,
                format(LINE_FONT, colors.line_key, true, &bold_family),
            );
        }
    }
    let line = layout(ui, job);

    let keys_width = KEY_SIZE.x * 4.0 + KEY_GAP * 3.0;
    let content_width = title.size().x.max(keys_width).max(line.size().x);
    let content_height = title.size().y
        + TITLE_PADDING_BOTTOM
        + BORDER
        + TITLE_MARGIN_BOTTOM
        + KEY_SIZE.y
        + LINE_MARGIN_TOP
        + line.size().y;
    let plate_size =
        Vec2::new(content_width, content_height) + PLATE_PADDING * 2.0 + Vec2::splat(BORDER * 2.0);
    Plan {
        title,
        keys,
        line,
        content_width,
        plate_size,
    }
}

/// The border and the text colour of a key: `.sk-key`, lit by `.next`, and
/// dimmed as a whole by `.max`.
fn key_colors(key: &SkillKey, colors: &Colors) -> (Color32, Color32) {
    let (border, text) = if key.next {
        (colors.next_border, colors.next)
    } else {
        (colors.key_border, colors.key)
    };
    if key.max {
        (
            border.gamma_multiply(MAX_OPACITY),
            text.gamma_multiply(MAX_OPACITY),
        )
    } else {
        (border, text)
    }
}

/// The size of the plate `paint` draws, `None` while the panel is hidden. The
/// shell asks before it places the panel, so the position and the clamp use
/// the real size, the `offsetWidth`/`offsetHeight` the JS positions with.
pub fn plate_size(ui: &egui::Ui, model: &SkillsModel) -> Option<Vec2> {
    match &model.view {
        View::Hidden => None,
        View::Shown(skills) => Some(plan(ui, skills, &css_colors()).plate_size),
    }
}

/// Paints the plate at the top left of `ui`'s cursor.
pub fn paint(ui: &mut egui::Ui, model: &SkillsModel, ctx: &PanelCtx<'_>) {
    let View::Shown(skills) = &model.view else {
        return;
    };
    let colors = css_colors();
    let Plan {
        title,
        keys,
        line,
        content_width,
        plate_size,
    } = plan(ui, skills, &colors);
    let (plate, _) = ui.allocate_exact_size(plate_size, Sense::hover());
    ui.painter().rect(
        plate,
        0.0,
        ctx.theme.plate(model.opacity_percent),
        Stroke::new(BORDER, colors.border),
        StrokeKind::Inside,
    );

    let origin = plate.min + Vec2::new(BORDER, BORDER) + PLATE_PADDING;
    let title_rect = Rect::from_min_size(origin, title.size());
    let rule_top = title_rect.bottom() + TITLE_PADDING_BOTTOM;
    paint_text(ui, title_rect, title, "skills_title", &skills.title);

    ui.painter().rect_filled(
        Rect::from_min_size(
            Pos2::new(origin.x, rule_top),
            Vec2::new(content_width, BORDER),
        ),
        0.0,
        colors.title_rule,
    );

    let keys_top = rule_top + BORDER + TITLE_MARGIN_BOTTOM;
    for (index, (key, galley)) in skills.keys.iter().zip(keys).enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(origin.x + index as f32 * (KEY_SIZE.x + KEY_GAP), keys_top),
            KEY_SIZE,
        );
        paint_key(ui, rect, index, key, galley, &colors);
    }

    let line_top = keys_top + KEY_SIZE.y + LINE_MARGIN_TOP;
    let line_rect = Rect::from_min_size(Pos2::new(origin.x, line_top), line.size());
    match &skills.line {
        Line::Maxed(text) => paint_text(ui, line_rect, line, "skills_line", text),
        Line::Next { label, key } => {
            let line_text = format!("{label}{key}");
            paint_text(ui, line_rect, line, "skills_line", &line_text);
        }
    }
}

/// A laid-out text at `rect` with its accessible name.
fn paint_text(ui: &mut egui::Ui, rect: Rect, galley: Arc<Galley>, id: &str, name: &str) {
    ui.painter().galley(rect.min, galley, Color32::WHITE);
    let response = ui.interact(rect, ui.scope_id().with(id), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Label, true, name));
}

/// One key: its border, its letter centred, and the state the colours carry
/// (`.next`, `.max`) as the node's toggled and disabled state.
fn paint_key(
    ui: &mut egui::Ui,
    rect: Rect,
    index: usize,
    key: &SkillKey,
    galley: Arc<Galley>,
    colors: &Colors,
) {
    let (border, _) = key_colors(key, colors);
    ui.painter()
        .rect_stroke(rect, 0.0, Stroke::new(BORDER, border), StrokeKind::Inside);
    let letter = Rect::from_center_size(rect.center(), galley.size());
    ui.painter().galley(letter.min, galley, Color32::WHITE);
    let response = ui.interact(
        rect,
        ui.scope_id().with(("skills_key", index)),
        Sense::hover(),
    );
    response.widget_info(|| {
        let mut info =
            WidgetInfo::labeled(egui::accesskit::Role::Label, !key.max, key.key.to_string());
        info.selected = Some(key.next);
        info
    });
}
