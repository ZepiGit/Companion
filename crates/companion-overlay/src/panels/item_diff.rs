//! The item value panel (`#itemdiff`): the carried item value of both teams,
//! the signed difference with its arrow, the kills and five paired player rows
//! with their seven slots. Ported from the DOM side of `ui/item-diff.js` and
//! the rules of `ui/item-diff.css`.
//!
//! The texts, numbers, icon URLs and the markers for unknown or incomplete
//! inventories come from `companion_core::overlay::item_diff::view`, whose
//! golden file pins them to the JS; this module only turns the view into
//! widgets. The panel is a fixed 560 px plate; only the totals row and with it
//! the height can change, so the shell measures [`panel_size`] before it
//! places the panel.

use companion_core::overlay::item_diff::view::{
    DeltaKind, ItemDiffView, PlayerView, Side, SlotState, SlotView, TeamView,
};
use egui::text::LayoutJob;
use egui::{
    Align, Color32, FontFamily, FontId, Label, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, TextFormat, UiBuilder, Vec2,
};

use crate::icons::{Icon, IconCache};
use crate::theme::{css_color, css_mono};

/// `.item-diff { width: 560px }`, border-box.
pub const WIDTH: f32 = 560.0;
/// `border: 1px solid` of the plate and of every box inside it.
const BORDER: f32 = 1.0;
/// `padding: 12px`.
const PADDING: f32 = 12.0;
/// Inner width 534 px = 235 + 64 + 235, shared by the totals, the kills line
/// and every pair row.
const SIDE_WIDTH: f32 = 235.0;
const MIDDLE_WIDTH: f32 = 64.0;
/// `.item-diff__title`: 12 px on an 18 px line, 8 px below.
const TITLE_FONT: f32 = 12.0;
const TITLE_LINE: f32 = 18.0;
const TITLE_GAP: f32 = 8.0;
/// `.item-diff__totals { min-height: 44px }`.
const TOTALS_MIN_HEIGHT: f32 = 44.0;
/// `.item-diff__sum`: 18 px on a 22 px line.
const SUM_FONT: f32 = 18.0;
const SUM_LINE: f32 = 22.0;
/// `.item-diff__team-label` and `.item-diff__incomplete`: 11 px on 16 px.
const NOTE_FONT: f32 = 11.0;
const NOTE_LINE: f32 = 16.0;
/// `.item-diff__delta`: 16 px on a 20 px line, the arrow 16 px square.
const DELTA_FONT: f32 = 16.0;
const DELTA_LINE: f32 = 20.0;
const ARROW_SIZE: f32 = 16.0;
/// `.item-diff__kills`: 12 px on 18 px, 8 px of padding and a 1 px rule.
const KILLS_FONT: f32 = 12.0;
const KILLS_LINE: f32 = 18.0;
const KILLS_PADDING: f32 = 8.0;
/// `.item-diff__row`: at least 58 px with 4 px of padding above and below.
const ROW_MIN_HEIGHT: f32 = 58.0;
const ROW_PADDING: f32 = 4.0;
/// `.item-diff__meta`: 22 px with the portrait, the name and the value.
const META_HEIGHT: f32 = 22.0;
const PORTRAIT_SIZE: f32 = 20.0;
const PORTRAIT_GAP: f32 = 6.0;
const VALUE_GAP: f32 = 6.0;
const PLAYER_FONT: f32 = 12.0;
/// `.item-diff__inv`: 22 px high, 4 px below the meta row, 2 px between the
/// slots and 4 px more before the trinket.
const INVENTORY_GAP: f32 = 4.0;
const SLOT_SIZE: f32 = 22.0;
const SLOT_GAP: f32 = 2.0;
const TRINKET_GAP: f32 = 4.0;
/// `.item-diff__count`: 10 px on 12 px, 1 px of side padding.
const COUNT_FONT: f32 = 10.0;
const COUNT_LINE: f32 = 12.0;
const COUNT_PADDING: f32 = 1.0;
/// Dash and gap of a `border-style: dashed` 1 px border.
const DASH: f32 = 3.0;

/// The colours of `ui/item-diff.css`, resolved for the overlay window. The CSS
/// names theme tokens; the overlay page resolves them to the base tokens of
/// `ui/tokens.css` with its own `:root` overrides (it has no `data-theme`).
/// `tests/panel_item_diff.rs` compares each one with the computed styles
/// recorded in `tests/golden/overlay_theme.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    /// `--bg2`, the plate.
    pub plate: Color32,
    /// `--line`, the plate border, the rule under the kills and the slots.
    pub line: Color32,
    /// `--line-soft`, between two pair rows.
    pub line_soft: Color32,
    /// `--line-strong`, the left border of the trinket slot.
    pub line_strong: Color32,
    /// `--text`.
    pub text: Color32,
    /// `--muted`, the kills label.
    pub muted: Color32,
    /// `--gold`, sums and values.
    pub gold: Color32,
    /// `--accent`, the enemy side.
    pub accent: Color32,
    /// `--bg`, behind a slot, a portrait that has no image and a count badge.
    pub background: Color32,
    /// `--state-warning`, the incomplete notes.
    pub warning: Color32,
    /// `--state-success`, the leading difference.
    pub success: Color32,
    /// `--state-danger`, the difference we trail by.
    pub danger: Color32,
    /// `--state-disabled`, an unknown value and its slots.
    pub disabled: Color32,
}

impl Colors {
    pub fn css() -> Self {
        Self {
            plate: css_color("#0f0f16"),
            line: css_color("#25252f"),
            line_soft: css_color("#1b1b23"),
            line_strong: css_color("#34343f"),
            text: css_color("#ededf2"),
            muted: css_color("#a0a0b0"),
            gold: css_color("#c8aa6e"),
            accent: css_color("#6e7bff"),
            background: css_color("#08080c"),
            warning: css_color("#f5c451"),
            success: css_color("#52e39c"),
            danger: css_color("#ffb3b3"),
            disabled: css_color("#868695"),
        }
    }

    fn of_delta(&self, kind: DeltaKind) -> Color32 {
        match kind {
            DeltaKind::Incomplete => self.warning,
            DeltaKind::Lead => self.success,
            DeltaKind::Behind => self.danger,
            DeltaKind::Equal => self.text,
        }
    }
}

/// `font-family: var(--font-mono)` of `.item-diff`: the one face every text of
/// the panel is set in.
fn font(family: &FontFamily, size: f32) -> FontId {
    FontId::new(size, family.clone())
}

/// A text in one fixed line box, the way the CSS gives each text its
/// `font-size` and `line-height`.
fn rich(family: &FontFamily, text: &str, size: f32, line: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(font(family, size))
        .color(color)
        .line_height(Some(line))
}

/// The delta text wraps inside its 64 px cell and may break inside a word
/// (`overflow-wrap: anywhere`).
fn delta_job(family: &FontFamily, text: &str, size: f32, line: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font(family, size),
            color,
            line_height: Some(line),
            ..TextFormat::default()
        },
    );
    job.wrap.max_width = MIDDLE_WIDTH;
    job.wrap.break_anywhere = true;
    job
}

/// What the middle cell of the totals row holds, measured.
struct DeltaCell {
    arrow: bool,
    text_height: f32,
    size: f32,
    line: f32,
}

impl DeltaCell {
    fn of(ui: &egui::Ui, view: &ItemDiffView, family: &FontFamily) -> Self {
        let incomplete = view.delta.kind == DeltaKind::Incomplete;
        let (size, line) = if incomplete {
            (NOTE_FONT, NOTE_LINE)
        } else {
            (DELTA_FONT, DELTA_LINE)
        };
        let galley = ui.painter().layout_job(delta_job(
            family,
            &view.delta.text,
            size,
            line,
            Color32::WHITE,
        ));
        Self {
            arrow: view.delta.arrow.is_some(),
            text_height: galley.size().y,
            size,
            line,
        }
    }

    fn height(&self) -> f32 {
        self.text_height + if self.arrow { ARROW_SIZE } else { 0.0 }
    }
}

fn team_height(team: &TeamView) -> f32 {
    SUM_LINE
        + NOTE_LINE
        + if team.incomplete.is_some() {
            NOTE_LINE
        } else {
            0.0
        }
}

/// Everything the vertical layout depends on.
struct Metrics {
    family: FontFamily,
    delta: DeltaCell,
    totals_height: f32,
    size: Vec2,
}

impl Metrics {
    fn of(ui: &egui::Ui, view: &ItemDiffView) -> Self {
        let family = css_mono(ui.ctx());
        let delta = DeltaCell::of(ui, view, &family);
        let totals_height = TOTALS_MIN_HEIGHT
            .max(team_height(&view.left))
            .max(team_height(&view.right))
            .max(delta.height());
        let kills_height = KILLS_LINE + KILLS_PADDING + BORDER;
        let height = (BORDER + PADDING) * 2.0
            + TITLE_LINE
            + TITLE_GAP
            + totals_height
            + kills_height
            + ROW_MIN_HEIGHT * view.rows.len() as f32;
        Self {
            family,
            delta,
            totals_height,
            size: Vec2::new(WIDTH, height),
        }
    }
}

/// The size of the plate `paint` draws. The shell asks before it places the
/// panel, so the position and the clamp use the real size, the
/// `offsetWidth`/`offsetHeight` the JS positions with.
pub fn panel_size(ui: &egui::Ui, view: &ItemDiffView) -> Vec2 {
    Metrics::of(ui, view).size
}

/// Paints the plate at the top left of `ui`'s cursor.
pub fn paint(ui: &mut egui::Ui, view: &ItemDiffView, icons: &IconCache) {
    let colors = Colors::css();
    let metrics = Metrics::of(ui, view);
    let (plate, _) = ui.allocate_exact_size(metrics.size, Sense::hover());
    ui.painter().rect(
        plate,
        0.0,
        colors.plate,
        Stroke::new(BORDER, colors.line),
        StrokeKind::Inside,
    );
    let title = rich(
        &metrics.family,
        &view.title,
        TITLE_FONT,
        TITLE_LINE,
        colors.text,
    );
    let mut canvas = Canvas {
        ui,
        colors,
        family: metrics.family.clone(),
        icons,
        next: 0,
    };
    let left = plate.left() + BORDER + PADDING;
    let mut top = plate.top() + BORDER + PADDING;

    canvas.text(
        Rect::from_min_size(Pos2::new(left, top), Vec2::new(inner_width(), TITLE_LINE)),
        Align::Min,
        title,
    );
    top += TITLE_LINE + TITLE_GAP;

    canvas.totals(view, &metrics, left, top);
    top += metrics.totals_height;

    canvas.kills(view, left, top);
    top += KILLS_LINE + KILLS_PADDING + BORDER;

    let last = view.rows.len().saturating_sub(1);
    for (index, row) in view.rows.iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(left, top),
            Vec2::new(inner_width(), ROW_MIN_HEIGHT),
        );
        if let Some(player) = &row.left {
            canvas.player(player, column(rect, 0), Side::Left);
        }
        if let Some(player) = &row.right {
            canvas.player(player, column(rect, 2), Side::Right);
        }
        // The last row has no rule (`:last-child { border-bottom: 0 }`); the
        // others keep theirs inside the 58 px.
        if index != last {
            canvas.ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(left, rect.bottom() - BORDER),
                    Vec2::new(inner_width(), BORDER),
                ),
                0.0,
                colors.line_soft,
            );
        }
        top += ROW_MIN_HEIGHT;
    }
}

fn inner_width() -> f32 {
    SIDE_WIDTH * 2.0 + MIDDLE_WIDTH
}

/// One of the three grid columns of a row, left (0), middle (1) or right (2).
fn column(row: Rect, index: usize) -> Rect {
    let x = row.left()
        + match index {
            0 => 0.0,
            1 => SIDE_WIDTH,
            _ => SIDE_WIDTH + MIDDLE_WIDTH,
        };
    let width = if index == 1 { MIDDLE_WIDTH } else { SIDE_WIDTH };
    Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(width, row.height()))
}

struct Canvas<'a> {
    ui: &'a mut egui::Ui,
    colors: Colors,
    family: FontFamily,
    icons: &'a IconCache,
    /// Counts the accessible nodes, so every one has its own id.
    next: usize,
}

impl Canvas<'_> {
    fn node_id(&mut self, name: &str) -> egui::Id {
        self.next += 1;
        self.ui.scope_id().with(("item_diff", name, self.next))
    }

    /// A label named `label` over `rect`, for the things that are painted.
    fn named(&mut self, rect: Rect, role: egui::accesskit::Role, label: &str) {
        let id = self.node_id("named");
        let response = self.ui.interact(rect, id, Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(role, true, label));
    }

    /// `text` in `area`, centred vertically, placed by `align` horizontally and
    /// cut with an ellipsis when it does not fit one line.
    fn text(&mut self, area: Rect, align: Align, text: RichText) {
        let layout = match align {
            Align::Min => Layout::left_to_right(Align::Center),
            Align::Center => Layout::top_down(Align::Center).with_main_align(Align::Center),
            Align::Max => Layout::right_to_left(Align::Center),
        };
        let mut child = self
            .ui
            .new_child(UiBuilder::new().max_rect(area).layout(layout));
        child.add(Label::new(text).halign(align).selectable(false).truncate());
    }

    fn totals(&mut self, view: &ItemDiffView, metrics: &Metrics, left: f32, top: f32) {
        let row = Rect::from_min_size(
            Pos2::new(left, top),
            Vec2::new(inner_width(), metrics.totals_height),
        );
        self.team(&view.left, column(row, 0), Align::Min, self.colors.text);
        self.team(&view.right, column(row, 2), Align::Max, self.colors.accent);
        self.delta(view, &metrics.delta, column(row, 1));
    }

    /// The sum, the team label and, for a team that is not complete, the note.
    fn team(&mut self, team: &TeamView, area: Rect, align: Align, label_color: Color32) {
        let mut top = area.top();
        let mut line = |canvas: &mut Self, height: f32, text: RichText| {
            let rect =
                Rect::from_min_size(Pos2::new(area.left(), top), Vec2::new(area.width(), height));
            canvas.text(rect, align, text);
            top += height;
        };
        let colors = self.colors;
        let family = self.family.clone();
        line(
            self,
            SUM_LINE,
            rich(&family, &team.sum, SUM_FONT, SUM_LINE, colors.gold),
        );
        line(
            self,
            NOTE_LINE,
            rich(&family, &team.label, NOTE_FONT, NOTE_LINE, label_color),
        );
        if let Some(note) = &team.incomplete {
            line(
                self,
                NOTE_LINE,
                rich(&family, note, NOTE_FONT, NOTE_LINE, colors.warning),
            );
        }
    }

    /// The middle cell: the arrow above the signed number, or the message
    /// alone, centred as a block in the row.
    fn delta(&mut self, view: &ItemDiffView, cell: &DeltaCell, area: Rect) {
        let color = self.colors.of_delta(view.delta.kind);
        self.named(area, egui::accesskit::Role::Group, &view.delta.label);
        let mut top = area.center().y - cell.height() / 2.0;
        if let Some(side) = view.delta.arrow {
            let origin = Pos2::new(area.center().x - ARROW_SIZE / 2.0, top);
            self.arrow(origin, side, color);
            top += ARROW_SIZE;
        }
        let text = Rect::from_min_size(
            Pos2::new(area.left(), top),
            Vec2::new(area.width(), cell.text_height),
        );
        let mut child = self.ui.new_child(
            UiBuilder::new()
                .max_rect(text)
                .layout(Layout::top_down(Align::Center)),
        );
        child.add(
            Label::new(delta_job(
                &self.family,
                &view.delta.text,
                cell.size,
                cell.line,
                color,
            ))
            .halign(Align::Center)
            .selectable(false),
        );
    }

    /// `M6 12L11 8L6 4L6 12Z` in a 16 px box. The left arrow is the same path
    /// turned half a circle around (8, 8).
    fn arrow(&mut self, origin: Pos2, side: Side, color: Color32) {
        let points = [(6.0, 12.0), (11.0, 8.0), (6.0, 4.0)].map(|(x, y)| {
            let (x, y) = match side {
                Side::Right => (x, y),
                Side::Left => (16.0 - x, 16.0 - y),
            };
            origin + Vec2::new(x, y)
        });
        self.ui
            .painter()
            .add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
    }

    fn kills(&mut self, view: &ItemDiffView, left: f32, top: f32) {
        let row = Rect::from_min_size(Pos2::new(left, top), Vec2::new(inner_width(), KILLS_LINE));
        let colors = self.colors;
        let family = self.family.clone();
        let kills = &view.kills;
        self.text(
            column(row, 0),
            Align::Min,
            rich(&family, &kills.left, KILLS_FONT, KILLS_LINE, colors.text),
        );
        self.text(
            column(row, 1),
            Align::Center,
            rich(&family, &kills.label, KILLS_FONT, KILLS_LINE, colors.muted),
        );
        self.text(
            column(row, 2),
            Align::Max,
            rich(&family, &kills.right, KILLS_FONT, KILLS_LINE, colors.text),
        );
        let rule = Rect::from_min_size(
            Pos2::new(left, top + KILLS_LINE + KILLS_PADDING),
            Vec2::new(inner_width(), BORDER),
        );
        self.ui.painter().rect_filled(rule, 0.0, colors.line);
    }

    /// One player cell: the meta line, then the seven slots.
    fn player(&mut self, player: &PlayerView, cell: Rect, side: Side) {
        let meta = Rect::from_min_size(
            Pos2::new(cell.left(), cell.top() + ROW_PADDING),
            Vec2::new(cell.width(), META_HEIGHT),
        );
        self.meta(player, meta, side);
        let inventory_top = meta.bottom() + INVENTORY_GAP;
        let mut x = cell.left();
        for slot in &player.slots {
            if slot.trinket {
                x += TRINKET_GAP;
            }
            let rect = Rect::from_min_size(Pos2::new(x, inventory_top), Vec2::splat(SLOT_SIZE));
            self.slot(slot, rect);
            x += SLOT_SIZE + SLOT_GAP;
        }
    }

    /// Portrait, name and value. The name takes what the portrait and the value
    /// leave and is cut with an ellipsis.
    fn meta(&mut self, player: &PlayerView, meta: Rect, side: Side) {
        let colors = self.colors;
        let value_color = if player.value.unknown {
            colors.disabled
        } else {
            colors.gold
        };
        let family = self.family.clone();
        let value_width = self
            .ui
            .painter()
            .layout_no_wrap(
                player.value.text.clone(),
                font(&family, PLAYER_FONT),
                value_color,
            )
            .size()
            .x;
        let value = Rect::from_min_max(
            Pos2::new(meta.right() - value_width, meta.top()),
            meta.right_bottom(),
        );
        let mut name_left = meta.left();
        if let Some(border) = self.portrait(player, meta, side) {
            name_left += border + PORTRAIT_GAP;
        }
        let name = Rect::from_min_max(
            Pos2::new(name_left, meta.top()),
            Pos2::new((value.left() - VALUE_GAP).max(name_left), meta.bottom()),
        );
        self.text(
            name,
            Align::Min,
            rich(&family, &player.name, PLAYER_FONT, META_HEIGHT, colors.text),
        );
        if player.value.unknown {
            // An unknown value is a dash with a name for the screen reader
            // (`aria-label`); a known one is the number itself.
            self.ui.painter().text(
                value.left_center(),
                egui::Align2::LEFT_CENTER,
                &player.value.text,
                font(&family, PLAYER_FONT),
                value_color,
            );
            self.named(value, egui::accesskit::Role::Label, &player.value.title);
        } else {
            self.text(
                value,
                Align::Max,
                rich(
                    &family,
                    &player.value.text,
                    PLAYER_FONT,
                    META_HEIGHT,
                    value_color,
                ),
            );
        }
    }

    /// The portrait box. Returns its width, `None` when the image failed and
    /// the JS hid it (`image.hidden = true`).
    fn portrait(&mut self, player: &PlayerView, meta: Rect, side: Side) -> Option<f32> {
        let state = player
            .portrait_url
            .as_deref()
            .map(|url| self.icons.icon(self.ui.ctx(), url));
        if matches!(state, Some(Icon::Failed)) {
            return None;
        }
        let rect = Rect::from_min_size(
            Pos2::new(meta.left(), meta.center().y - PORTRAIT_SIZE / 2.0),
            Vec2::splat(PORTRAIT_SIZE),
        );
        let border = match side {
            Side::Left => self.colors.text,
            Side::Right => self.colors.accent,
        };
        let painter = self.ui.painter();
        if state.is_none() {
            painter.rect_filled(rect, 0.0, self.colors.background);
        }
        if let Some(Icon::Ready(texture)) = &state {
            painter.image(
                texture.id(),
                rect.shrink(BORDER),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(BORDER, border), StrokeKind::Inside);
        Some(PORTRAIT_SIZE)
    }

    fn slot(&mut self, slot: &SlotView, rect: Rect) {
        let colors = self.colors;
        self.ui.painter().rect_filled(rect, 0.0, colors.background);
        match &slot.state {
            SlotState::Unknown => self.dashed_border(rect),
            SlotState::Empty | SlotState::Filled { .. } => {
                self.ui.painter().rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(BORDER, colors.line),
                    StrokeKind::Inside,
                );
                if slot.trinket {
                    let x = rect.left() + BORDER / 2.0;
                    self.ui.painter().line_segment(
                        [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                        Stroke::new(BORDER, colors.line_strong),
                    );
                }
            }
        }
        match &slot.state {
            SlotState::Filled { icon_url, count } => {
                self.filled(rect, slot, icon_url.as_deref(), count.as_deref());
            }
            SlotState::Empty | SlotState::Unknown => {
                self.named(rect, egui::accesskit::Role::Label, &slot.title);
            }
        }
    }

    /// `border-style: dashed` in the colour of an unknown value.
    fn dashed_border(&mut self, rect: Rect) {
        let inset = rect.shrink(BORDER / 2.0);
        let path = [
            inset.left_top(),
            inset.right_top(),
            inset.right_bottom(),
            inset.left_bottom(),
            inset.left_top(),
        ];
        let stroke = Stroke::new(BORDER, self.colors.disabled);
        self.ui
            .painter()
            .extend(Shape::dashed_line(&path, stroke, DASH, DASH));
    }

    /// The icon in the 22 px frame, the stack badge from two, and the item name
    /// as the accessible name (`alt` and `title` of the JS `img`).
    fn filled(&mut self, rect: Rect, slot: &SlotView, icon_url: Option<&str>, count: Option<&str>) {
        if let Some(url) = icon_url {
            if let Icon::Ready(texture) = self.icons.icon(self.ui.ctx(), url) {
                self.ui.painter().image(
                    texture.id(),
                    rect.shrink(BORDER),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
        self.named(rect, egui::accesskit::Role::Image, &slot.title);
        if let Some(count) = count {
            let family = self.family.clone();
            let width = self
                .ui
                .painter()
                .layout_no_wrap(
                    count.to_owned(),
                    font(&family, COUNT_FONT),
                    self.colors.text,
                )
                .size()
                .x
                + COUNT_PADDING * 2.0;
            let inner = rect.shrink(BORDER);
            let badge = Rect::from_min_max(
                Pos2::new(inner.right() - width, inner.bottom() - COUNT_LINE),
                inner.right_bottom(),
            );
            self.ui
                .painter()
                .rect_filled(badge, 0.0, self.colors.background);
            self.text(
                badge,
                Align::Center,
                rich(&family, count, COUNT_FONT, COUNT_LINE, self.colors.text),
            );
        }
    }
}
