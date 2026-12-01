//! The next-buy panel (`#panel`): the next whole item of the build, its open
//! components with their remaining gold, and a bar per row. Ported from the
//! DOM side of `render`/`row` in `ui/overlay.js` (:280-439) and the `.orow`
//! rules in `ui/overlay.html` (:103-159).
//!
//! The rows and texts come from `companion_core::overlay::next_buy`, whose
//! golden file pins them to the JS; this module only turns the model into
//! widgets. The build hotkeys are not handled here: the store runs them when
//! the key event arrives (`OverlayState::apply_with`), so a frame only draws.

use companion_core::overlay::next_buy::{NextBuyModel, Row, View};
use egui::{Align, Color32, Layout, Rect, RichText, Sense, StrokeKind, UiBuilder, Vec2};

use super::PanelCtx;
use crate::icons::{Icon, IconCache};
use crate::theme::css_color;

/// `padding: 7px 9px` of the panel plate (ui/overlay.html:64), as x/y.
pub const PLATE_PADDING: Vec2 = Vec2::new(9.0, 7.0);
/// `min-width: calc(var(--s-6) * 10)` (ui/overlay.html:47), `--s-6` = 32px.
pub const MIN_CONTENT_WIDTH: f32 = 320.0;

/// `border: 1px solid` of the plate and of the icons.
const BORDER: f32 = 1.0;
/// `gap: 8px` between the cells of a row (ui/overlay.html:107).
const CELL_GAP: f32 = 8.0;
/// `padding: 2px 0` of a row.
const ROW_PADDING: f32 = 2.0;
/// `.orow .gold { flex: 0 0 64px }`.
const GOLD_WIDTH: f32 = 64.0;
/// `.orow .bar { height: 4px }`.
const BAR_HEIGHT: f32 = 4.0;
/// `.orow.icon-mode .bar { flex-basis: 70px }`.
const ICON_MODE_BAR_BASIS: f32 = 70.0;
/// `.orow.comp .name { padding-left: 12px }` and `.orow.comp .icon
/// { margin-left: 12px }`.
const COMPONENT_INDENT: f32 = 12.0;
/// `.orow .icon` is 22 px and `.orow.comp .icon` 18 px, content-box, so the
/// 1 px border adds to both sides.
const ICON_SIZE: f32 = 22.0;
const COMPONENT_ICON_SIZE: f32 = 18.0;
/// Font sizes: `.orow` 12, `.orow.comp` 11, `.orow.ready .gold` 10.
const ROW_FONT: f32 = 12.0;
const COMPONENT_FONT: f32 = 11.0;
const READY_GOLD_FONT: f32 = 10.0;
/// Box of the painted tick, about the size of a `✓` at the ready-gold size.
const TICK_SIZE: Vec2 = Vec2::new(9.0, 8.0);

/// The colours of the `.orow` rules. They are plain hex values in
/// `ui/overlay.html`, not theme tokens; `tests/panel_next_buy.rs` reads the
/// CSS and compares each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub border: Color32,
    pub name: Color32,
    pub component_name: Color32,
    pub icon_border: Color32,
    pub ready_icon_border: Color32,
    pub bar_background: Color32,
    pub bar_fill: Color32,
    pub gold: Color32,
    pub ready_gold: Color32,
}

impl Colors {
    pub fn css() -> Self {
        Self {
            border: css_color("#262626"),
            name: css_color("#ffffff"),
            component_name: css_color("#8c8c8c"),
            icon_border: css_color("#2A2A2A"),
            ready_icon_border: css_color("#ffffff"),
            bar_background: css_color("#1a1a1a"),
            bar_fill: css_color("#e6e6e6"),
            gold: css_color("#ffffff"),
            ready_gold: css_color("#e6e6e6"),
        }
    }
}

/// What the plate needs before anything is placed: the size of each row and
/// the plate, which takes the width of its widest row (`display:
/// inline-block`).
struct Plan {
    measured: Vec<Measured>,
    content_width: f32,
    plate_size: Vec2,
}

fn rows_of(model: &NextBuyModel) -> Vec<RowKind<'_>> {
    match &model.view {
        View::Hidden => Vec::new(),
        View::Note(text) => vec![RowKind::Note(text)],
        View::Rows { target, components } => std::iter::once(RowKind::Item {
            row: target,
            component: false,
        })
        .chain(components.iter().map(|row| RowKind::Item {
            row,
            component: true,
        }))
        .collect(),
    }
}

fn plan(
    ui: &egui::Ui,
    rows: &[RowKind<'_>],
    icon_mode: bool,
    icons: &IconCache,
    min_content_width: f32,
) -> Plan {
    let measured: Vec<Measured> = rows
        .iter()
        .map(|kind| measure(ui, kind, icon_mode, icons))
        .collect();
    let content_width = measured
        .iter()
        .map(|row| row.min_width)
        .fold(min_content_width, f32::max);
    let content_height: f32 = measured.iter().map(|row| row.height).sum();
    let plate_size =
        Vec2::new(content_width, content_height) + PLATE_PADDING * 2.0 + Vec2::splat(BORDER * 2.0);
    Plan {
        measured,
        content_width,
        plate_size,
    }
}

/// The size of the plate `paint` draws, `None` while the panel is hidden. The
/// shell asks before it places the panel, so the position and the clamp use
/// the real size, the `offsetWidth`/`offsetHeight` the JS positions with.
pub fn plate_size(ui: &egui::Ui, model: &NextBuyModel, icons: &IconCache) -> Option<Vec2> {
    plate_size_with(ui, model, icons, MIN_CONTENT_WIDTH)
}

/// [`plate_size`] under another `min-width` of the content box: move mode
/// replaces the plate's 320 px by 90 (`body.moving #panel`,
/// ui/overlay.html:74-80), so a filled plate is as wide as its rows.
pub fn plate_size_with(
    ui: &egui::Ui,
    model: &NextBuyModel,
    icons: &IconCache,
    min_content_width: f32,
) -> Option<Vec2> {
    let rows = rows_of(model);
    if rows.is_empty() {
        return None;
    }
    Some(plan(ui, &rows, model.icon_mode, icons, min_content_width).plate_size)
}

/// Paints the plate and its rows at the top left of `ui`'s cursor.
pub fn paint(ui: &mut egui::Ui, model: &NextBuyModel, ctx: &PanelCtx<'_>, icons: &IconCache) {
    paint_with(ui, model, ctx, icons, MIN_CONTENT_WIDTH);
}

/// [`paint`] under the `min-width` of [`plate_size_with`].
pub fn paint_with(
    ui: &mut egui::Ui,
    model: &NextBuyModel,
    ctx: &PanelCtx<'_>,
    icons: &IconCache,
    min_content_width: f32,
) {
    let colors = Colors::css();
    let rows = rows_of(model);
    if rows.is_empty() {
        return;
    }
    let Plan {
        measured,
        content_width,
        plate_size,
    } = plan(ui, &rows, model.icon_mode, icons, min_content_width);
    let (plate, _) = ui.allocate_exact_size(plate_size, Sense::hover());

    ui.painter().rect(
        plate,
        0.0,
        ctx.theme.plate(model.opacity_percent),
        egui::Stroke::new(BORDER, colors.border),
        StrokeKind::Inside,
    );
    let mut top = plate.top() + BORDER + PLATE_PADDING.y;
    let left = plate.left() + BORDER + PLATE_PADDING.x;
    for (index, (kind, row)) in rows.iter().zip(&measured).enumerate() {
        let rect = Rect::from_min_size(egui::pos2(left, top), Vec2::new(content_width, row.height));
        paint_row(ui, rect, index, kind, row, ctx, &colors);
        top += row.height;
    }
}

enum RowKind<'a> {
    Note(&'a str),
    Item { row: &'a Row, component: bool },
}

/// How one row's first cell shows the item.
enum Cell {
    /// The note text, or an item name.
    Name {
        width: f32,
    },
    Icon {
        state: Icon,
        outer: f32,
    },
}

struct Measured {
    cell: Cell,
    /// Flex basis of the bar (0, or 70 in icon mode).
    bar_basis: f32,
    /// Width at which nothing is squeezed: the sum of the flex bases.
    min_width: f32,
    height: f32,
}

fn font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Monospace)
}

fn row_font(component: bool) -> f32 {
    if component {
        COMPONENT_FONT
    } else {
        ROW_FONT
    }
}

fn text_width(ui: &egui::Ui, text: &str, size: f32) -> (f32, f32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font(size), Color32::WHITE);
    (galley.size().x, galley.size().y)
}

fn measure(ui: &egui::Ui, kind: &RowKind<'_>, icon_mode: bool, icons: &IconCache) -> Measured {
    match kind {
        RowKind::Note(text) => {
            let (width, height) = text_width(ui, text, ROW_FONT);
            Measured {
                cell: Cell::Name { width },
                bar_basis: 0.0,
                min_width: width,
                height: ROW_PADDING * 2.0 + height,
            }
        }
        RowKind::Item { row, component } => {
            let size = row_font(*component);
            let indent = if *component { COMPONENT_INDENT } else { 0.0 };
            // The line height of the gold cell, measured on a digit: the tick
            // of an owned row is painted, not typed, and has no glyph to measure.
            let (_, gold_height) = text_width(ui, "0", size);
            let bar_basis = if icon_mode { ICON_MODE_BAR_BASIS } else { 0.0 };
            let icon = row
                .icon_url
                .as_deref()
                .map(|url| icons.icon(ui.ctx(), url))
                .filter(|icon| !matches!(icon, Icon::Failed));
            let (cell, first_basis, first_height) = match icon {
                Some(state) => {
                    let outer = if *component {
                        COMPONENT_ICON_SIZE
                    } else {
                        ICON_SIZE
                    } + BORDER * 2.0;
                    (Cell::Icon { state, outer }, indent + outer, outer)
                }
                None => {
                    let (width, height) = text_width(ui, &row.name, size);
                    (Cell::Name { width }, indent + width, height)
                }
            };
            Measured {
                cell,
                bar_basis,
                min_width: first_basis + CELL_GAP + bar_basis + CELL_GAP + GOLD_WIDTH,
                height: ROW_PADDING * 2.0 + first_height.max(gold_height),
            }
        }
    }
}

fn paint_row(
    ui: &mut egui::Ui,
    rect: Rect,
    index: usize,
    kind: &RowKind<'_>,
    row: &Measured,
    ctx: &PanelCtx<'_>,
    colors: &Colors,
) {
    let (item, component) = match kind {
        RowKind::Note(text) => {
            let mut text_ui = row_ui(ui, rect, Layout::left_to_right(Align::Center));
            text_ui.add(
                egui::Label::new(
                    RichText::new(*text)
                        .size(ROW_FONT)
                        .color(ctx.theme.plate_text),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
            return;
        }
        RowKind::Item { row, component } => (*row, *component),
    };
    let size = row_font(component);
    let indent = if component { COMPONENT_INDENT } else { 0.0 };
    let center_y = rect.center().y;

    // The flex line: first cell, bar, gold. `flex: 1 1 auto` cells share the
    // free space equally; the icon cell is fixed.
    let first_basis = indent
        + match &row.cell {
            Cell::Name { width } => *width,
            Cell::Icon { outer, .. } => *outer,
        };
    let free = (rect.width() - row.min_width).max(0.0);
    let (first_width, bar_width) = match &row.cell {
        Cell::Name { .. } => (first_basis + free / 2.0, row.bar_basis + free / 2.0),
        Cell::Icon { .. } => (first_basis, row.bar_basis + free),
    };
    let first = Rect::from_min_size(rect.min, Vec2::new(first_width, rect.height()));
    let bar = Rect::from_min_size(
        egui::pos2(first.right() + CELL_GAP, center_y - BAR_HEIGHT / 2.0),
        Vec2::new(bar_width, BAR_HEIGHT),
    );
    let gold = Rect::from_min_max(
        egui::pos2(rect.right() - GOLD_WIDTH, rect.top()),
        rect.right_bottom(),
    );

    match &row.cell {
        Cell::Name { .. } => {
            let name = Rect::from_min_max(
                egui::pos2(first.left() + indent, first.top()),
                first.right_bottom(),
            );
            let color = if component {
                colors.component_name
            } else {
                colors.name
            };
            let mut name_ui = row_ui(ui, name, Layout::left_to_right(Align::Center));
            name_ui.add(
                egui::Label::new(RichText::new(&item.name).size(size).color(color)).truncate(),
            );
        }
        Cell::Icon { state, outer } => {
            let box_rect = Rect::from_min_size(
                egui::pos2(first.left() + indent, center_y - outer / 2.0),
                Vec2::splat(*outer),
            );
            paint_icon(ui, index, box_rect, item, component, state, colors);
        }
    }

    // Bar: the track, then the share of the gold (`.fill` width in percent).
    ui.painter().rect_filled(bar, 0.0, colors.bar_background);
    let filled = Rect::from_min_size(
        bar.min,
        Vec2::new(bar.width() * f32::from(item.percent) / 100.0, bar.height()),
    );
    ui.painter().rect_filled(filled, 0.0, colors.bar_fill);
    let bar_response = ui.interact(
        bar,
        ui.scope_id().with(("next_buy_bar", index)),
        Sense::hover(),
    );
    bar_response.widget_info(|| {
        let mut info = egui::WidgetInfo::new(egui::accesskit::Role::ProgressIndicator);
        info.value = Some(f64::from(item.percent));
        info
    });

    // Gold: right-aligned in its 64 px cell; a ready row writes it smaller.
    let (gold_size, gold_color) = if item.ready {
        (READY_GOLD_FONT, colors.ready_gold)
    } else {
        (size, colors.gold)
    };
    if item.done {
        paint_tick(ui, index, gold, item, gold_color);
        return;
    }
    let mut gold_ui = row_ui(ui, gold, Layout::right_to_left(Align::Center));
    gold_ui.add(
        egui::Label::new(
            RichText::new(&item.gold_text)
                .size(gold_size)
                .color(gold_color),
        )
        .wrap_mode(egui::TextWrapMode::Extend),
    );
}

/// The `✓` of an owned component. The shipped font has no U+2713 and a
/// missing glyph would paint as tofu, so the tick is drawn as a path (the
/// move-mode grip does the same for its braille dots) while the accessible
/// label stays the character the JS puts in the cell.
fn paint_tick(ui: &mut egui::Ui, index: usize, cell: Rect, item: &Row, color: Color32) {
    let (width, height) = (TICK_SIZE.x, TICK_SIZE.y);
    let right = cell.right();
    let top = cell.center().y - height / 2.0;
    let points = vec![
        egui::pos2(right - width, top + height * 0.55),
        egui::pos2(right - width * 0.62, top + height),
        egui::pos2(right, top),
    ];
    ui.painter()
        .add(egui::Shape::line(points, egui::Stroke::new(1.5, color)));
    let response = ui.interact(
        Rect::from_min_size(egui::pos2(right - width, top), TICK_SIZE),
        ui.scope_id().with(("next_buy_tick", index)),
        Sense::hover(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, item.gold_text.as_str())
    });
}

fn row_ui(ui: &mut egui::Ui, rect: Rect, layout: Layout) -> egui::Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(layout))
}

/// The icon cell: a 1 px border around the image, and the same box while the
/// image is still on its way. `.orow.comp.ready .icon` whitens the border.
fn paint_icon(
    ui: &mut egui::Ui,
    index: usize,
    outer: Rect,
    item: &Row,
    component: bool,
    state: &Icon,
    colors: &Colors,
) {
    let border = if component && item.ready {
        colors.ready_icon_border
    } else {
        colors.icon_border
    };
    ui.painter().rect_stroke(
        outer,
        0.0,
        egui::Stroke::new(BORDER, border),
        StrokeKind::Inside,
    );
    if let Icon::Ready(texture) = state {
        ui.painter().image(
            texture.id(),
            outer.shrink(BORDER),
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    // `alt` and `title` of the JS `img`.
    let response = ui.interact(
        outer,
        ui.scope_id().with(("next_buy_icon", index)),
        Sense::hover(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, item.name.as_str())
    });
}
