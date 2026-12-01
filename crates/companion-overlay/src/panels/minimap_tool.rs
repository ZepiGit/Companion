//! The calibration tool of the minimap, open in move mode: the panel
//! `#minimap-tool` (title, help, status, the four frame inputs, the target
//! select, the duration and the five buttons), the frame
//! `.minimap-calibration` with its resize handle `.minimap-resize`, and the
//! target buttons `.minimap-target` on it. Measures and colours are the
//! inline styles of ui/overlay.html (colours through the theme), texts the
//! i18n keys of `createView` in ui/minimap-timers.js.
//!
//! What the tool shows comes from [`ToolView`]
//! (`companion_core::overlay::minimap_tool`); this module draws it and
//! reports what the user did as [`ToolAction`]s, which the shell applies to
//! the store. The window takes input only in move mode, the only time the
//! tool exists.

use std::sync::Arc;

use companion_core::i18n::{t, Lang};
use companion_core::overlay::minimap_tool::{Field, FrameView, TargetButton, ToolView};
use egui::{
    Color32, FontFamily, FontId, Galley, Id, Order, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, TextStyle, Vec2, WidgetInfo,
};

use crate::app::lang_of;
use crate::gesture::{self, Gesture, Step};
use crate::minimap::ToolAction;
use crate::panels::PanelCtx;
use crate::theme::{css_mono, css_mono_bold, MinimapPalette};

/// `#minimap-tool { left: 18px; top: 18px; width: 340px; padding: 14px;
/// border: 1px; font: 13px/1.45 Consolas, monospace }`, `h3 { font-size:
/// 15px; margin: 0 0 8px }`, `p { margin: 6px 0 12px }`.
pub const TOOL_LEFT: f32 = 18.0;
pub const TOOL_TOP: f32 = 18.0;
pub const TOOL_WIDTH: f32 = 340.0;
pub const TOOL_PADDING: f32 = 14.0;
pub const TOOL_BORDER: f32 = 1.0;
pub const TOOL_FONT: f32 = 13.0;
pub const HEADING_FONT: f32 = 15.0;
/// `.minimap-fields { gap: 6px }`, `.minimap-actions { gap: 6px;
/// margin-top: 12px }`, `label { margin-top: 8px }`.
pub const GAP: f32 = 6.0;
pub const ACTIONS_TOP: f32 = 12.0;
pub const LABEL_TOP: f32 = 8.0;
/// `.minimap-calibration { border: 2px dashed }`, `.minimap-resize { width:
/// 24px; height: 24px; border: 1px }`.
pub const FRAME_BORDER: f32 = 2.0;
pub const HANDLE_SIZE: f32 = 24.0;
/// `.minimap-target { font: 11px/1.3 …; padding: 2px 4px; border: 1px }`.
pub const TARGET_FONT: f32 = 11.0;
pub const TARGET_LINE: f32 = 1.3;
pub const TARGET_PAD_X: f32 = 4.0;
pub const TARGET_PAD_Y: f32 = 2.0;

/// The raw text of the inputs, which the user edits; the view carries what
/// the page reads from them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolTexts {
    pub fields: [String; 4],
    pub duration: String,
}

/// Paints the frame, its targets and the tool panel, and returns what the
/// user did this frame. `dragging` says whether the frame is held.
pub fn paint(
    ui: &mut egui::Ui,
    view: &ToolView,
    texts: &ToolTexts,
    dragging: bool,
    ctx: &PanelCtx<'_>,
) -> Vec<ToolAction> {
    let mut actions = paint_frame(ui, view, dragging, ctx);
    actions.extend(paint_panel(ui, view, texts, ctx));
    actions
}

/// The frame and its target buttons (`z-index` 20 and 21 of the page),
/// while the draft is a valid frame. `dragging` says whether the store holds
/// the frame.
pub fn paint_frame(
    ui: &mut egui::Ui,
    view: &ToolView,
    dragging: bool,
    ctx: &PanelCtx<'_>,
) -> Vec<ToolAction> {
    let lang = lang_of(ctx.language);
    let palette = &ctx.theme.minimap;
    let Some(frame) = view.frame else {
        // Gone with its targets: a press on any of them ends here.
        return dispatch(ui, None, dragging);
    };
    let targets: Vec<_> = view
        .targets
        .iter()
        .map(|target| {
            let galley = target_galley(ui, target, palette);
            (target, target_rect(target, &galley), galley)
        })
        .collect();
    let boxes: Vec<_> = targets
        .iter()
        .map(|(target, rect, _)| (target.id.as_str(), *rect))
        .collect();
    let hits = Hits {
        frame: frame_rect(frame),
        handle: handle_rect(frame),
        targets: &boxes,
    };
    publish_hits(ui, &hits);
    let mut actions = dispatch(ui, Some(&hits), dragging);
    frame_box(ui, frame, palette, lang);
    for (target, rect, galley) in targets {
        if target_button(ui, target, rect, galley, palette) {
            actions.push(ToolAction::Target(target.id.clone()));
        }
    }
    actions
}

/// What a press of the primary button went down on: the topmost element
/// under it, hit-tested at the press against the exact boxes like the page's
/// `pointerdown`. egui's own hit test cannot stand in: it runs once a frame,
/// where the pointer is at the end of the batch (somewhere else when the
/// pointer went on from the press in the same batch), and it reaches past a
/// widget's edge by its interaction radius.
#[derive(Clone, Debug, PartialEq)]
enum PressOwner {
    /// The frame or its resize handle.
    Frame,
    /// The topmost target button under the press, by id.
    Target(String),
    /// A layer above the tool's (the tool panel, the finish button), or
    /// nothing of the tool.
    Elsewhere,
}

/// Where the frame, its handle and its targets are this frame.
struct Hits<'a> {
    frame: Rect,
    handle: Rect,
    targets: &'a [(&'a str, Rect)],
}

impl Hits<'_> {
    fn owner_at(&self, ui: &egui::Ui, at: Pos2) -> PressOwner {
        if !on_layer_of(ui, at) {
            return PressOwner::Elsewhere;
        }
        // A later button lies above an earlier one, as in the DOM.
        if let Some((id, _)) = self
            .targets
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(at))
        {
            return PressOwner::Target((*id).to_owned());
        }
        if self.frame.contains(at) {
            PressOwner::Frame
        } else {
            PressOwner::Elsewhere
        }
    }
}

fn held_press_id() -> Id {
    Id::unique("minimap-held-press")
}

fn at(pos: Pos2) -> (f64, f64) {
    (f64::from(pos.x), f64::from(pos.y))
}

/// The boxes of the frame, its handle and its targets as this pass painted
/// them, for whoever else takes presses in move mode (the panels below).
#[derive(Clone)]
struct PublishedHits {
    pass: u64,
    frame: Rect,
    handle: Rect,
    targets: Vec<(String, Rect)>,
}

fn published_hits_id() -> Id {
    Id::unique("minimap-published-hits")
}

fn publish_hits(ui: &egui::Ui, hits: &Hits<'_>) {
    let published = PublishedHits {
        pass: ui.ctx().cumulative_pass_nr(),
        frame: hits.frame,
        handle: hits.handle,
        targets: hits
            .targets
            .iter()
            .map(|(id, rect)| ((*id).to_owned(), *rect))
            .collect(),
    };
    ui.ctx()
        .data_mut(|data| data.insert_temp(published_hits_id(), published));
}

/// Whether a press at `at` belongs to the tool's frame or one of its target
/// buttons, the way [`dispatch`] decides it for this pass: the whole box of
/// every target counts, also the part that reaches out of the frame. The
/// page's targets and frame lie above the panels (`z-index` 20 and 21,
/// ui/overlay.html:315-317), so a press on them is never a panel's. `false`
/// while the tool shows no frame, or before it painted this pass.
pub(crate) fn owns_press(ui: &egui::Ui, at: Pos2) -> bool {
    let pass = ui.ctx().cumulative_pass_nr();
    let Some(published) = ui
        .ctx()
        .data(|data| data.get_temp::<PublishedHits>(published_hits_id()))
        .filter(|published| published.pass == pass)
    else {
        return false;
    };
    let boxes: Vec<(&str, Rect)> = published
        .targets
        .iter()
        .map(|(id, rect)| (id.as_str(), *rect))
        .collect();
    let hits = Hits {
        frame: published.frame,
        handle: published.handle,
        targets: &boxes,
    };
    hits.owner_at(ui, at) != PressOwner::Elsewhere
}

/// The pointer's part of the tool this frame: its input events, in their
/// order, turned into the actions the page's listeners would take, in that
/// order (a batch can hold whole gestures, several clicks among them).
/// `hits` is `None` while there is no frame. The press model (owner at the
/// press, focus loss, pointer capture, the pass chain) is
/// [`gesture::replay`]; what is left here is what the tool does with it.
/// - A press belongs to the [`PressOwner`] under it; the frame's starts its
///   drag (`PointerDown`), and moves while it is held follow it.
/// - A release ends the frame's drag at the release point (`PointerUp`), or
///   clicks a target when the press went down on that target and the
///   release is on it too, the topmost element there: the `click` the
///   browser fires for press and release on one button, however far apart
///   in distance and time.
/// - A cancelled press ends the frame's drag like `pointerup`.
/// - A drag the store runs without a held press of the frame (let go, or
///   replaced by a press whose release never came) ends first.
fn dispatch(ui: &egui::Ui, hits: Option<&Hits<'_>>, dragging: bool) -> Vec<ToolAction> {
    let mut reader = ToolGesture {
        ui,
        hits,
        dragging,
        actions: Vec::new(),
    };
    gesture::replay(ui, held_press_id(), hits.is_some(), &mut reader);
    reader.actions
}

struct ToolGesture<'a> {
    ui: &'a egui::Ui,
    hits: Option<&'a Hits<'a>>,
    dragging: bool,
    actions: Vec<ToolAction>,
}

impl Gesture for ToolGesture<'_> {
    type Owner = PressOwner;

    fn begin(&mut self, held: Option<&PressOwner>) {
        if self.dragging && held != Some(&PressOwner::Frame) {
            self.actions.push(ToolAction::PointerUp);
        }
    }

    fn owner_at(&self, pos: Pos2) -> PressOwner {
        self.hits
            .map_or(PressOwner::Elsewhere, |hits| hits.owner_at(self.ui, pos))
    }

    fn step(&mut self, step: Step<PressOwner>) {
        match step {
            Step::Press {
                pos,
                owner: PressOwner::Frame,
            } => {
                let (x, y) = at(pos);
                let resize = self.hits.is_some_and(|hits| hits.handle.contains(pos));
                self.actions.push(ToolAction::PointerDown { x, y, resize });
            }
            Step::Move {
                pos,
                owner: PressOwner::Frame,
            } => {
                let (x, y) = at(pos);
                self.actions.push(ToolAction::PointerMove { x, y });
            }
            Step::Release {
                pos,
                owner: PressOwner::Frame,
                at_last_pointer,
            } => {
                // The browser moves to the release point first.
                if !at_last_pointer {
                    let (x, y) = at(pos);
                    self.actions.push(ToolAction::PointerMove { x, y });
                }
                self.actions.push(ToolAction::PointerUp);
            }
            Step::Release {
                pos,
                owner: PressOwner::Target(target),
                ..
            } => {
                if self.owner_at(pos) == PressOwner::Target(target.clone()) {
                    self.actions.push(ToolAction::Target(target));
                }
            }
            Step::Cancel {
                owner: PressOwner::Frame,
            } => self.actions.push(ToolAction::PointerUp),
            _ => {}
        }
    }
}

/// The tool panel at its fixed place above everything (`z-index: 30`).
pub fn paint_panel(
    ui: &mut egui::Ui,
    view: &ToolView,
    texts: &ToolTexts,
    ctx: &PanelCtx<'_>,
) -> Vec<ToolAction> {
    let lang = lang_of(ctx.language);
    let palette = &ctx.theme.minimap;
    let mut actions = Vec::new();
    egui::Area::new(Id::unique("minimap-tool"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(TOOL_LEFT, TOOL_TOP))
        .show(ui.ctx(), |ui| {
            panel(ui, view, texts, palette, lang, &mut actions);
        });
    actions
}

/// The frame rect of the view in window points.
pub fn frame_rect(frame: FrameView) -> Rect {
    Rect::from_min_size(
        Pos2::new(frame.left as f32, frame.top as f32),
        Vec2::new(frame.width as f32, frame.height as f32),
    )
}

/// The resize handle in the frame's bottom-right corner, inside its border.
pub fn handle_rect(frame: FrameView) -> Rect {
    let rect = frame_rect(frame).shrink(FRAME_BORDER);
    Rect::from_min_max(rect.max - Vec2::splat(HANDLE_SIZE), rect.max)
}

/// Paints the frame and its resize handle. Both sense presses, so none falls
/// through to the panels' move chrome underneath; what a press does is
/// [`dispatch`]'s call.
fn frame_box(ui: &mut egui::Ui, frame: FrameView, palette: &MinimapPalette, lang: Lang) {
    let rect = frame_rect(frame);
    let handle = handle_rect(frame);
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, palette.frame_fill);
    // `border: 2px dashed`, drawn inside the box like `box-sizing: border-box`.
    let inner = rect.shrink(FRAME_BORDER / 2.0);
    let stroke = Stroke::new(FRAME_BORDER, palette.frame_border);
    for side in [
        [inner.left_top(), inner.right_top()],
        [inner.right_top(), inner.right_bottom()],
        [inner.right_bottom(), inner.left_bottom()],
        [inner.left_bottom(), inner.left_top()],
    ] {
        painter.extend(Shape::dashed_line(&side, stroke, 6.0, 6.0));
    }
    painter.rect_filled(handle, 0.0, palette.handle_fill);
    painter.rect_stroke(
        handle,
        0.0,
        Stroke::new(1.0, palette.handle_border),
        StrokeKind::Inside,
    );
    let body = ui.interact(
        rect,
        Id::unique("minimap-calibration"),
        Sense::click_and_drag(),
    );
    body.widget_info(|| {
        WidgetInfo::labeled(egui::accesskit::Role::Group, true, t("minimap.frame", lang))
    });
    let grip = ui.interact(
        handle,
        Id::unique("minimap-resize"),
        Sense::click_and_drag(),
    );
    grip.widget_info(|| {
        WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            t("minimap.resize", lang),
        )
    });
}

/// Whether `at` lies on the frame's layer, under no layer above it (the
/// tool panel, the finish button).
pub(crate) fn on_layer_of(ui: &egui::Ui, at: Pos2) -> bool {
    ui.ctx()
        .layer_id_at(at)
        .is_none_or(|layer| layer == ui.layer_id())
}

fn target_galley(ui: &egui::Ui, target: &TargetButton, palette: &MinimapPalette) -> Arc<Galley> {
    let font = FontId::new(TARGET_FONT, css_mono(ui.ctx()));
    ui.painter()
        .layout_no_wrap(target.label.clone(), font, palette.target_text)
}

/// The box of a target button: its label plus padding and border, centred
/// on the target's point.
fn target_rect(target: &TargetButton, galley: &Galley) -> Rect {
    let size = Vec2::new(
        galley.size().x + 2.0 * (TARGET_PAD_X + 1.0),
        TARGET_FONT * TARGET_LINE + 2.0 * (TARGET_PAD_Y + 1.0),
    );
    Rect::from_center_size(Pos2::new(target.left as f32, target.top as f32), size)
}

/// Paints a target button. Returns whether it was clicked without the
/// pointer; the pointer's clicks are [`dispatch`]'s.
fn target_button(
    ui: &mut egui::Ui,
    target: &TargetButton,
    rect: Rect,
    galley: Arc<Galley>,
    palette: &MinimapPalette,
) -> bool {
    // A target owns every press on it, a drag as much as a click: the page
    // keeps its targets in a layer above the frame whose events never bubble
    // into it. egui hands such a press to nothing below, and `dispatch`
    // gives it to the target, never to the frame.
    let response = ui.interact(
        rect,
        Id::unique(("minimap-target", &target.id)),
        Sense::click_and_drag(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, palette.target_fill);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, palette.target_border),
        StrokeKind::Inside,
    );
    painter.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        palette.target_text,
    );
    response.widget_info(|| {
        WidgetInfo::labeled(egui::accesskit::Role::Button, true, target.label.as_str())
    });
    // egui's click stands only for the keyboard and the accessibility tree,
    // which press no pointer.
    response.clicked() && !response.clicked_by(egui::PointerButton::Primary)
}

fn panel(
    ui: &mut egui::Ui,
    view: &ToolView,
    texts: &ToolTexts,
    palette: &MinimapPalette,
    lang: Lang,
    actions: &mut Vec<ToolAction>,
) {
    let family = css_mono(ui.ctx());
    style(ui, palette, &family);
    egui::Frame::new()
        .fill(palette.tool_fill)
        .stroke(Stroke::new(TOOL_BORDER, palette.tool_border))
        .inner_margin(TOOL_PADDING)
        .show(ui, |ui| {
            ui.set_width(TOOL_WIDTH);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            // An `h3`: the tool's Consolas in the bold weight of a heading.
            ui.label(
                RichText::new(t("minimap.title", lang))
                    .font(FontId::new(HEADING_FONT, css_mono_bold(ui.ctx())))
                    .color(palette.tool_text),
            );
            ui.add_space(8.0 + 6.0);
            ui.add(egui::Label::new(t("minimap.help", lang)).wrap());
            ui.add_space(12.0 + 6.0);
            // The status line (`role="status"`); empty before a layout key.
            let status = view.status.map(|key| t(key, lang).into_owned());
            ui.add(egui::Label::new(status.unwrap_or_default()).wrap());
            ui.add_space(12.0);
            fields(ui, view, texts, lang, actions);
            target_select(ui, view, lang, actions);
            if view.manual {
                ui.add_space(LABEL_TOP);
                let caption = ui.label(t("minimap.duration", lang));
                let mut text = texts.duration.clone();
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .id(Id::unique("minimap-duration"))
                        .desired_width(f32::INFINITY),
                );
                let edit = edit.labelled_by(caption.id);
                if edit.changed() {
                    actions.push(ToolAction::Duration(text));
                }
            }
            ui.add_space(ACTIONS_TOP);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(GAP);
                let button = |ui: &mut egui::Ui, enabled: bool, key: &str| {
                    ui.add_enabled(enabled, egui::Button::new(t(key, lang)))
                        .clicked()
                };
                if button(ui, view.inputs_enabled, "minimap.save") {
                    actions.push(ToolAction::Save);
                }
                if button(ui, view.inputs_enabled, "minimap.anchor") {
                    actions.push(ToolAction::Anchor);
                }
                // Start exists only for a target that starts by hand.
                if view.manual && button(ui, true, "minimap.start") {
                    actions.push(ToolAction::Start);
                }
                if button(ui, true, "minimap.clear") {
                    actions.push(ToolAction::Clear);
                }
                if button(ui, true, "minimap.finish") {
                    actions.push(ToolAction::Finish);
                }
            });
        });
}

/// The tool's own look: its font and the colours of its controls.
fn style(ui: &mut egui::Ui, palette: &MinimapPalette, family: &FontFamily) {
    let style = ui.style_mut();
    for text_style in [TextStyle::Body, TextStyle::Button, TextStyle::Monospace] {
        style
            .text_styles
            .insert(text_style, FontId::new(TOOL_FONT, family.clone()));
    }
    let visuals = &mut style.visuals;
    visuals.override_text_color = Some(palette.tool_text);
    visuals.extreme_bg_color = palette.control_fill;
    visuals.selection.stroke = Stroke::new(2.0, palette.tool_text);
    let widgets = &mut visuals.widgets;
    for visual in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        visual.bg_fill = palette.control_fill;
        visual.weak_bg_fill = palette.control_fill;
        visual.bg_stroke = Stroke::new(1.0, palette.control_border);
        visual.fg_stroke = Stroke::new(1.0, palette.tool_text);
        visual.corner_radius = egui::CornerRadius::ZERO;
    }
    // `:focus-visible { outline: 2px solid #fff }`.
    widgets.active.bg_stroke = Stroke::new(2.0, palette.tool_text);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.tool_text);
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::TRANSPARENT);
}

fn fields(
    ui: &mut egui::Ui,
    view: &ToolView,
    texts: &ToolTexts,
    lang: Lang,
    actions: &mut Vec<ToolAction>,
) {
    ui.columns(4, |columns| {
        for (column, field) in columns.iter_mut().zip(Field::ALL) {
            column.spacing_mut().item_spacing = Vec2::ZERO;
            let caption = column.label(t(field.label_key(), lang));
            let mut text = texts.fields[field as usize].clone();
            let edit = column.add_enabled(
                view.inputs_enabled,
                egui::TextEdit::singleline(&mut text)
                    .id(Id::unique(("minimap-field", field as usize)))
                    .desired_width(f32::INFINITY),
            );
            let edit = edit.labelled_by(caption.id);
            if edit.changed() {
                actions.push(ToolAction::Field(field, text));
            }
        }
    });
}

fn target_select(ui: &mut egui::Ui, view: &ToolView, lang: Lang, actions: &mut Vec<ToolAction>) {
    ui.add_space(LABEL_TOP);
    let caption = ui.label(t("minimap.target", lang));
    let selected_label = view
        .selected
        .as_ref()
        .and_then(|id| view.options.iter().find(|option| &option.value == id))
        .map(|option| option.label.clone())
        .unwrap_or_default();
    let mut chosen = None;
    let response = egui::ComboBox::from_id_salt("minimap-target")
        .selected_text(selected_label)
        .width(TOOL_WIDTH)
        .show_ui(ui, |ui| {
            for option in &view.options {
                let selected = view.selected.as_deref() == Some(option.value.as_str());
                if ui.selectable_label(selected, &option.label).clicked() {
                    chosen = Some(option.value.clone());
                }
            }
        });
    response.response.labelled_by(caption.id);
    if let Some(value) = chosen {
        actions.push(ToolAction::Select(value));
    }
}
