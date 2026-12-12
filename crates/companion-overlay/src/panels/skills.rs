//! One compact key row. The group label remains available to screen readers.

use std::sync::Arc;

use companion_core::overlay::skills::{Line, SkillKey, Skills, SkillsModel, View};
use egui::{Color32, FontId, Galley, Pos2, Rect, Sense, Vec2, WidgetInfo};

use super::{paint_hud_backdrop, PanelCtx};
use crate::theme::mono_bold;

pub use super::PLATE_PADDING;
const KEY_SIZE: Vec2 = Vec2::new(24.0, 22.0);
const KEY_GAP: f32 = 5.0;
const INSET: Vec2 = Vec2::new(PLATE_PADDING.x + 1.0, PLATE_PADDING.y + 1.0);

struct Plan {
    line: Arc<Galley>,
    size: Vec2,
}

fn plan(ui: &egui::Ui, skills: &Skills) -> Plan {
    let label = match &skills.line {
        Line::Maxed(text) => text.clone(),
        Line::Next { label, key } => format!("{label}{key}"),
    };
    let line = ui.painter().layout_no_wrap(
        label,
        FontId::new(12.0, mono_bold(ui.ctx())),
        Color32::PLACEHOLDER,
    );
    let width = KEY_SIZE.x * 4.0 + KEY_GAP * 3.0;
    let size = Vec2::new(
        width.max(line.size().x),
        KEY_SIZE.y + KEY_GAP + line.size().y,
    ) + INSET * 2.0;
    Plan { line, size }
}

pub fn plate_size(ui: &egui::Ui, model: &SkillsModel) -> Option<Vec2> {
    match &model.view {
        View::Hidden => None,
        View::Shown(skills) => Some(plan(ui, skills).size),
    }
}

pub fn paint(ui: &mut egui::Ui, model: &SkillsModel, ctx: &PanelCtx<'_>) {
    let View::Shown(skills) = &model.view else {
        return;
    };
    let Plan { line, size } = plan(ui, skills);
    let (plate, response) = ui.allocate_exact_size(size, Sense::hover());
    paint_hud_backdrop(ui, plate, ctx.theme, model.opacity_percent);
    let origin = plate.min + INSET;
    response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Group, true, &skills.title));
    let font = FontId::new(14.0, mono_bold(ui.ctx()));
    for (index, key) in skills.keys.iter().enumerate() {
        let at = Pos2::new(origin.x + index as f32 * (KEY_SIZE.x + KEY_GAP), origin.y);
        paint_key(
            ui,
            Rect::from_min_size(at, KEY_SIZE),
            index,
            key,
            font.clone(),
            ctx,
        );
    }
    let at = Pos2::new(origin.x, origin.y + KEY_SIZE.y + KEY_GAP);
    let bounds = Rect::from_min_size(at, line.size());
    let label = ui.interact(bounds, ui.scope_id().with("skills_line"), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Label, true, line.text()));
    ui.painter().galley(at, line, ctx.theme.plate_text);
}

fn paint_key(
    ui: &mut egui::Ui,
    rect: Rect,
    index: usize,
    key: &SkillKey,
    font: FontId,
    ctx: &PanelCtx<'_>,
) {
    let theme = ctx.theme;
    let color = if key.next {
        ui.painter().rect_filled(rect, 1.0, theme.warn);
        theme.bg
    } else if key.max {
        theme.muted
    } else {
        ui.painter()
            .rect_filled(rect, 1.0, Color32::from_black_alpha(95));
        theme.text
    };
    let letter = key.key.to_string();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &letter,
        font,
        color,
    );
    let response = ui.interact(
        rect,
        ui.scope_id().with(("skills_key", index)),
        Sense::hover(),
    );
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(egui::accesskit::Role::Label, !key.max, &letter);
        info.selected = Some(key.next);
        info
    });
}
