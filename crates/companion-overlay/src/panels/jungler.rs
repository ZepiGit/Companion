//! The enemy jungler's status card `#jungler`: the plate with its title, the
//! card in one of five levels, the sighting strip and the notes. Ported from
//! the DOM side of `buildJunglerBlock` in `ui/jungle-tracker.js` and the rules
//! of `ui/jungle-tracker.css`.
//!
//! What the card says (every text, its level, whether a strip or a note is
//! there) is `companion_core::overlay::jungler_page`'s [`Content`], pinned to
//! the running page by its golden file; this module only measures and paints
//! it. The two animations of the card (the glow of a danger card, the pulse of
//! a fresh strip) are `Pulse` values the shell takes from the core's curves.

use std::sync::Arc;

use companion_core::overlay::jungler_page::{Body, Card, Content, Detail, Level, Strip, Tracking};
use egui::epaint::Vertex;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, ColorImage, FontFamily, FontId, Galley, Mesh, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Vec2, WidgetInfo,
};

use super::PanelCtx;
use crate::theme::{has_bold, JunglerLevelPalette, Theme, BOLD_FAMILY};

/// `#jungler { min-width: 190px; max-width: 320px }`, the content box.
pub const MIN_WIDTH: f32 = 190.0;
pub const MAX_WIDTH: f32 = 320.0;
/// `padding: 7px 9px` and `border: 1px solid` of the plate.
pub const PADDING: Vec2 = Vec2::new(9.0, 7.0);
const BORDER: f32 = 1.0;
/// The title, `.op-title` of ui/overlay.html: 10 px, uppercase, spaced by
/// `0.08em`, a rule 5 px below it and 6 px of margin under that.
const TITLE_FONT: f32 = 10.0;
const TITLE_SPACING: f32 = 0.08 * TITLE_FONT;
const TITLE_PADDING_BOTTOM: f32 = 5.0;
const TITLE_MARGIN_BOTTOM: f32 = 6.0;
/// `.ov-jungler { padding: 8px 12px; border: 1px solid }`.
const CARD_PADDING: Vec2 = Vec2::new(12.0, 8.0);
/// `.ov-jungler__head { gap: 8px }`.
const HEAD_GAP: f32 = 8.0;
/// `.ov-jungler__icon { width: 28px; height: 28px; border: 1px solid }`.
const ICON_SIZE: f32 = 28.0;
/// `.ov-jungler__name`: 16 px, 800, uppercase, `0.04em`.
const NAME_FONT: f32 = 16.0;
const NAME_SPACING: f32 = 0.04 * NAME_FONT;
/// `.ov-jungler__chip`: padding `2px 8px`, a 1 px border, 12 px, 700,
/// uppercase, `0.06em`.
const CHIP_PADDING: Vec2 = Vec2::new(8.0, 2.0);
const CHIP_FONT: f32 = 12.0;
const CHIP_SPACING: f32 = 0.06 * CHIP_FONT;
/// `.ov-jungler__detail`, `__none`: 12 px, `margin-top: 6px`.
const DETAIL_FONT: f32 = 12.0;
const DETAIL_MARGIN_TOP: f32 = 6.0;
/// `.gank-sighting`: 11 px, `margin-top: 6px; padding-top: 5px` below a 1 px
/// rule.
const STRIP_FONT: f32 = 11.0;
const STRIP_MARGIN_TOP: f32 = 6.0;
const STRIP_PADDING_TOP: f32 = 5.0;
/// `.ov-jungler__note`: 11 px, `margin-top: 6px`.
const NOTE_FONT: f32 = 11.0;
const NOTE_MARGIN_TOP: f32 = 6.0;
/// `box-shadow: 0 0 14px`: a Gaussian with half the blur as its deviation.
const GLOW_SIGMA: f32 = 7.0;

/// The icon at the head of the card.
#[derive(Clone)]
pub enum CardIcon {
    /// The catalogue does not know the champion (or the image failed): the
    /// page builds no `img`, or hides it.
    None,
    /// The image is on its way: the box is there, empty.
    Pending,
    Ready(TextureHandle),
}

impl CardIcon {
    fn shows(&self) -> bool {
        !matches!(self, Self::None)
    }
}

/// How far the card's two animations are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulse {
    /// The opacity of a danger card's glow.
    pub glow: f32,
    /// How much of its colour a fresh strip's background shows.
    pub strip: f32,
}

impl Pulse {
    /// Nothing moves: no glow, no pulse (`animation: none`).
    pub const STILL: Self = Self {
        glow: 0.0,
        strip: 0.0,
    };
}

/// One text, laid out.
struct Text {
    galley: Arc<Galley>,
    /// The words the page's `textContent` has.
    label: String,
}

struct HeadPlan {
    icon: bool,
    name: Text,
    chip: Option<(Text, Vec2)>,
    height: f32,
}

struct CardPlan {
    level: Level,
    head: Option<HeadPlan>,
    detail: Text,
    size: Vec2,
}

struct StripPlan {
    galley: Arc<Galley>,
    label: String,
    height: f32,
}

enum BodyPlan {
    State {
        note: Text,
        detail: Text,
    },
    Tracking {
        card: CardPlan,
        strip: Option<StripPlan>,
        estimate: Option<Text>,
        speech: Option<Text>,
    },
}

struct Plan {
    width: f32,
    title: Text,
    body: BodyPlan,
    size: Vec2,
}

fn regular() -> FontFamily {
    FontFamily::Monospace
}

fn bold(ctx: &egui::Context) -> FontFamily {
    if has_bold(ctx) {
        FontFamily::Name(BOLD_FAMILY.into())
    } else {
        FontFamily::Monospace
    }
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

fn level_palette(level: Level, theme: &Theme) -> Option<JunglerLevelPalette> {
    let palette = &theme.jungler;
    match level {
        Level::Muted => None,
        Level::Safe => Some(palette.safe),
        Level::Info => Some(palette.info),
        Level::Warning => Some(palette.warning),
        Level::Danger => Some(palette.danger),
    }
}

/// Everything at one content width; `width` infinite gives the widths the
/// elements want.
struct Layout<'a> {
    ui: &'a egui::Ui,
    theme: &'a Theme,
    icon: bool,
}

impl Layout<'_> {
    fn text(&self, text: &str, font: FontId, color: Color32, width: f32, spacing: f32) -> Text {
        Text {
            galley: lay_out(self.ui, text, font, color, width, false, spacing),
            label: text.to_owned(),
        }
    }

    fn head(&self, card: &Card, width: f32) -> Option<HeadPlan> {
        let head = card.head.as_ref()?;
        let palette = &self.theme.jungler;
        let ctx = self.ui.ctx();
        let chip = head.chip.as_ref().map(|chip| {
            let color =
                level_palette(card.level, self.theme).map_or(palette.detail, |level| level.chip);
            let text = lay_out(
                self.ui,
                &chip.to_uppercase(),
                FontId::new(CHIP_FONT, bold(ctx)),
                color,
                f32::INFINITY,
                false,
                CHIP_SPACING,
            );
            let size = text.size() + CHIP_PADDING * 2.0 + Vec2::splat(BORDER * 2.0);
            (
                Text {
                    galley: text,
                    label: chip.clone(),
                },
                size,
            )
        });
        let icon = self.icon && head.icon.is_some();
        let icon_width = if icon {
            ICON_SIZE + 2.0 * BORDER + HEAD_GAP
        } else {
            0.0
        };
        let chip_width = chip.as_ref().map_or(0.0, |(_, size)| size.x + HEAD_GAP);
        // The name takes what the icon and the chip leave and breaks anywhere
        // when that is not enough.
        let name_width = (width - icon_width - chip_width).max(1.0);
        let name = Text {
            galley: lay_out(
                self.ui,
                &head.name.to_uppercase(),
                FontId::new(NAME_FONT, bold(ctx)),
                palette.name,
                name_width,
                true,
                NAME_SPACING,
            ),
            label: head.name.clone(),
        };
        let height = [
            name.galley.size().y,
            if icon { ICON_SIZE + 2.0 * BORDER } else { 0.0 },
            chip.as_ref().map_or(0.0, |(_, size)| size.y),
        ]
        .into_iter()
        .fold(0.0, f32::max);
        Some(HeadPlan {
            icon,
            name,
            chip,
            height,
        })
    }

    /// The card at an inner width (inside its border and padding).
    fn card(&self, card: &Card, inner: f32) -> CardPlan {
        let palette = &self.theme.jungler;
        let head = self.head(card, inner);
        let (text, color) = match &card.detail {
            Detail::Line(text) => (text, palette.detail),
            Detail::None(text) => (text, palette.none),
        };
        let detail = Text {
            galley: lay_out(
                self.ui,
                text,
                FontId::new(DETAIL_FONT, regular()),
                color,
                inner,
                false,
                0.0,
            ),
            label: text.clone(),
        };
        let detail_height = detail.galley.size().y
            + if head.is_some() {
                DETAIL_MARGIN_TOP
            } else {
                0.0
            };
        let head_height = head.as_ref().map_or(0.0, |head| head.height);
        let wanted = [
            head.as_ref().map_or(0.0, |head| {
                let icon = if head.icon {
                    ICON_SIZE + 2.0 * BORDER + HEAD_GAP
                } else {
                    0.0
                };
                let chip = head
                    .chip
                    .as_ref()
                    .map_or(0.0, |(_, size)| HEAD_GAP + size.x);
                icon + head.name.galley.size().x + chip
            }),
            detail.galley.size().x,
        ]
        .into_iter()
        .fold(0.0, f32::max);
        let inner_width = if inner.is_finite() { inner } else { wanted };
        CardPlan {
            level: card.level,
            head,
            detail,
            size: Vec2::new(
                inner_width + 2.0 * (CARD_PADDING.x + BORDER),
                head_height + detail_height + 2.0 * (CARD_PADDING.y + BORDER),
            ),
        }
    }

    fn strip(&self, strip: &Strip, width: f32) -> StripPlan {
        let palette = &self.theme.jungler;
        let font = FontId::new(STRIP_FONT, regular());
        let mut job = LayoutJob::default();
        job.append(
            &format!("{} ", strip.seen),
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: palette.strip,
                ..TextFormat::default()
            },
        );
        job.append(
            &strip.ago,
            0.0,
            TextFormat {
                font_id: font,
                color: palette.strip_ago,
                ..TextFormat::default()
            },
        );
        job.wrap.max_width = width;
        let galley = self.ui.painter().layout_job(job);
        StripPlan {
            height: galley.size().y + STRIP_PADDING_TOP + BORDER,
            galley,
            label: format!("{} {}", strip.seen, strip.ago),
        }
    }

    fn note(&self, text: &str, color: Color32, width: f32) -> Text {
        self.text(text, FontId::new(NOTE_FONT, regular()), color, width, 0.0)
    }

    fn tracking(&self, tracking: &Tracking, width: f32) -> BodyPlan {
        let palette = &self.theme.jungler;
        let inner = if width.is_finite() {
            width - 2.0 * (CARD_PADDING.x + BORDER)
        } else {
            f32::INFINITY
        };
        BodyPlan::Tracking {
            card: self.card(&tracking.card, inner),
            strip: tracking
                .strip
                .as_ref()
                .map(|strip| self.strip(strip, width)),
            estimate: tracking
                .estimate
                .as_ref()
                .map(|text| self.note(text, palette.note, width)),
            speech: tracking
                .speech
                .as_ref()
                .map(|text| self.note(text, palette.note_error, width)),
        }
    }

    fn body(&self, body: &Body, width: f32) -> BodyPlan {
        let palette = &self.theme.jungler;
        match body {
            Body::State { note, detail } => BodyPlan::State {
                note: self.note(note, palette.note, width),
                detail: self.text(
                    detail,
                    FontId::new(DETAIL_FONT, regular()),
                    palette.detail,
                    width,
                    0.0,
                ),
            },
            Body::Tracking(tracking) => self.tracking(tracking, width),
        }
    }
}

impl BodyPlan {
    /// The width the elements want, and the height they take at their width.
    fn wanted(&self) -> f32 {
        match self {
            Self::State { note, detail } => note.galley.size().x.max(detail.galley.size().x),
            Self::Tracking {
                card,
                strip,
                estimate,
                speech,
            } => [
                Some(card.size.x),
                strip.as_ref().map(|strip| strip.galley.size().x),
                estimate.as_ref().map(|note| note.galley.size().x),
                speech.as_ref().map(|note| note.galley.size().x),
            ]
            .into_iter()
            .flatten()
            .fold(0.0, f32::max),
        }
    }

    fn height(&self) -> f32 {
        match self {
            Self::State { note, detail } => {
                // The title's bottom margin and the note's top margin are
                // one margin (they collapse).
                note.galley.size().y + NOTE_MARGIN_TOP + detail.galley.size().y
            }
            Self::Tracking {
                card,
                strip,
                estimate,
                speech,
            } => {
                let mut height = card.size.y;
                if let Some(strip) = strip {
                    height += STRIP_MARGIN_TOP + strip.height;
                }
                for note in [estimate, speech].into_iter().flatten() {
                    height += NOTE_MARGIN_TOP + note.galley.size().y;
                }
                height
            }
        }
    }
}

fn plan(ui: &egui::Ui, content: &Content, icon: &CardIcon, theme: &Theme, min_width: f32) -> Plan {
    let layout = Layout {
        ui,
        theme,
        icon: icon.shows(),
    };
    let title_text = content.title.to_uppercase();
    let title_at = |width: f32| Text {
        galley: lay_out(
            ui,
            &title_text,
            FontId::new(TITLE_FONT, regular()),
            theme.jungler.title,
            width,
            false,
            TITLE_SPACING,
        ),
        label: content.title.clone(),
    };
    // `display: inline-block` takes the width its widest element wants, held
    // between the min and max of the content box.
    let wanted = title_at(f32::INFINITY)
        .galley
        .size()
        .x
        .max(layout.body(&content.body, f32::INFINITY).wanted());
    let width = wanted.clamp(min_width, MAX_WIDTH);
    let title = title_at(width);
    let body = layout.body(&content.body, width);
    let height =
        title.galley.size().y + TITLE_PADDING_BOTTOM + BORDER + TITLE_MARGIN_BOTTOM + body.height();
    Plan {
        width,
        title,
        body,
        size: Vec2::new(width, height) + PADDING * 2.0 + Vec2::splat(BORDER * 2.0),
    }
}

/// The size of the plate `paint` draws. The shell asks before it places the
/// panel, so the position and the clamp use the real size, the
/// `offsetWidth`/`offsetHeight` the JS positions with.
pub fn plate_size(ui: &egui::Ui, content: &Content, icon: &CardIcon, theme: &Theme) -> Vec2 {
    plate_size_with(ui, content, icon, theme, MIN_WIDTH)
}

/// [`plate_size`] with another `min-width` of the content box: move mode gives
/// the plate 90 px instead of 190 (`body.moving #jungler`,
/// ui/jungle-tracker.css:18-23).
pub fn plate_size_with(
    ui: &egui::Ui,
    content: &Content,
    icon: &CardIcon,
    theme: &Theme,
    min_width: f32,
) -> Vec2 {
    plan(ui, content, icon, theme, min_width).size
}

/// The size of a text with its accessible name.
fn text_at(ui: &mut egui::Ui, at: Pos2, text: Text, id: impl std::hash::Hash + std::fmt::Debug) {
    let rect = Rect::from_min_size(at, text.galley.size());
    ui.painter().galley(at, text.galley, Color32::WHITE);
    let response = ui.interact(rect, ui.scope_id().with(("jungler", id)), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Label, true, &text.label));
}

/// The vertical gradient of a tinted card: `linear-gradient(top, bottom)`,
/// interpolated like CSS does, in premultiplied colour.
fn gradient(rect: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut mesh = Mesh::default();
    let vertex = |pos: Pos2, color: Color32| Vertex {
        pos,
        uv: egui::epaint::WHITE_UV,
        color,
    };
    mesh.vertices.extend([
        vertex(rect.left_top(), top),
        vertex(rect.right_top(), top),
        vertex(rect.right_bottom(), bottom),
        vertex(rect.left_bottom(), bottom),
    ]);
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    Shape::mesh(mesh)
}

/// The error function, Abramowitz and Stegun 7.1.26 (error below 1.5e-7).
fn erf(x: f32) -> f32 {
    let sign = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let poly = ((((1.061_405_4 * t - 1.453_152_1) * t + 1.421_413_7) * t - 0.284_496_74) * t
        + 0.254_829_6)
        * t;
    sign * (1.0 - poly * (-x * x).exp())
}

/// The cumulative distribution of a standard normal.
fn phi(x: f32) -> f32 {
    0.5 * (1.0 + erf(x / std::f32::consts::SQRT_2))
}

/// How far the glow reaches past the box before it is as good as gone.
const GLOW_REACH: f32 = 3.0 * GLOW_SIGMA;

/// The shadow `box-shadow: 0 0 14px <colour>` casts around a box of `size`:
/// the box blurred by a Gaussian, painted outside the box only (an outer
/// shadow is clipped where the box is). The image covers the box plus
/// [`GLOW_REACH`] on each side, at `ppp` pixels per point, premultiplied.
pub fn glow_image(size: Vec2, ppp: f32, color: Color32) -> ColorImage {
    let width = ((size.x + 2.0 * GLOW_REACH) * ppp).ceil() as usize;
    let height = ((size.y + 2.0 * GLOW_REACH) * ppp).ceil() as usize;
    let strength = f32::from(color.a()) / 255.0;
    let mut pixels = Vec::with_capacity(width * height);
    for row in 0..height {
        let v = (row as f32 + 0.5) / ppp - GLOW_REACH;
        for column in 0..width {
            let u = (column as f32 + 0.5) / ppp - GLOW_REACH;
            let inside = (0.0..=size.x).contains(&u) && (0.0..=size.y).contains(&v);
            let alpha = if inside {
                0.0
            } else {
                let gx = phi(u / GLOW_SIGMA) - phi((u - size.x) / GLOW_SIGMA);
                let gy = phi(v / GLOW_SIGMA) - phi((v - size.y) / GLOW_SIGMA);
                strength * gx * gy
            };
            pixels.push(Color32::from_rgba_premultiplied(
                (f32::from(color.r()) / 255.0 * alpha * 255.0).round() as u8,
                (f32::from(color.g()) / 255.0 * alpha * 255.0).round() as u8,
                (f32::from(color.b()) / 255.0 * alpha * 255.0).round() as u8,
                (alpha * 255.0).round() as u8,
            ));
        }
    }
    ColorImage::new([width, height], pixels)
}

/// The glow's texture for a box, kept while the box and the scale stay.
fn glow_texture(ui: &egui::Ui, size: Vec2, color: Color32) -> TextureHandle {
    let ppp = ui.ctx().pixels_per_point();
    let key = (size.x.to_bits(), size.y.to_bits(), ppp.to_bits(), color);
    let id = egui::Id::unique("jungler_glow");
    if let Some((known, texture)) = ui
        .ctx()
        .data(|data| data.get_temp::<((u32, u32, u32, Color32), TextureHandle)>(id))
    {
        if known == key {
            return texture;
        }
    }
    let texture = ui.ctx().load_texture(
        "jungler_glow",
        glow_image(size, ppp, color),
        TextureOptions::LINEAR,
    );
    ui.ctx()
        .data_mut(|data| data.insert_temp(id, (key, texture.clone())));
    texture
}

/// Where everything of the card sits, in points from the plate's top left
/// corner: the boxes the page's elements have. A text's rectangle is the text
/// itself; the others are the element's border box.
#[derive(Clone, Debug, PartialEq)]
pub struct Boxes {
    /// `#jungler`.
    pub plate: Rect,
    /// `.op-title` with its padding and rule.
    pub title: Rect,
    /// `.ov-jungler`.
    pub card: Option<Rect>,
    /// `.ov-jungler__head`.
    pub head: Option<Rect>,
    /// `.ov-jungler__icon`, when the card has one.
    pub icon: Option<Rect>,
    /// The champion's name.
    pub name: Option<Rect>,
    /// `.ov-jungler__chip`.
    pub chip: Option<Rect>,
    /// The text under the head, or of a card without a jungler.
    pub detail: Option<Rect>,
    /// `.gank-sighting` with its padding and rule.
    pub strip: Option<Rect>,
    /// The notes under the card, in order: the estimate, the voice callouts.
    pub notes: Vec<Rect>,
    /// The note and the detail of a state that is not tracking.
    pub state_note: Option<Rect>,
    pub state_detail: Option<Rect>,
}

fn rect(left: f32, top: f32, size: Vec2) -> Rect {
    Rect::from_min_size(Pos2::new(left, top), size)
}

/// Places the elements of a plan.
fn place(plan: &Plan) -> Boxes {
    let left = BORDER + PADDING.x;
    let mut top = BORDER + PADDING.y;
    let width = plan.width;
    let title_height = plan.title.galley.size().y + TITLE_PADDING_BOTTOM + BORDER;
    let mut boxes = Boxes {
        plate: Rect::from_min_size(Pos2::ZERO, plan.size),
        title: rect(left, top, Vec2::new(width, title_height)),
        card: None,
        head: None,
        icon: None,
        name: None,
        chip: None,
        detail: None,
        strip: None,
        notes: Vec::new(),
        state_note: None,
        state_detail: None,
    };
    top += title_height + TITLE_MARGIN_BOTTOM;
    match &plan.body {
        BodyPlan::State { note, detail } => {
            boxes.state_note = Some(rect(left, top, note.galley.size()));
            top += note.galley.size().y + NOTE_MARGIN_TOP;
            boxes.state_detail = Some(rect(left, top, detail.galley.size()));
        }
        BodyPlan::Tracking {
            card,
            strip,
            estimate,
            speech,
        } => {
            let card_box = rect(left, top, card.size);
            boxes.card = Some(card_box);
            let inner_left = card_box.left() + BORDER + CARD_PADDING.x;
            let mut inner_top = card_box.top() + BORDER + CARD_PADDING.y;
            if let Some(head) = &card.head {
                let inner = card_box.width() - 2.0 * (BORDER + CARD_PADDING.x);
                boxes.head = Some(rect(inner_left, inner_top, Vec2::new(inner, head.height)));
                let mut x = inner_left;
                if head.icon {
                    let size = Vec2::splat(ICON_SIZE + 2.0 * BORDER);
                    boxes.icon = Some(rect(x, inner_top + (head.height - size.y) / 2.0, size));
                    x += size.x + HEAD_GAP;
                }
                let name = head.name.galley.size();
                boxes.name = Some(rect(x, inner_top + (head.height - name.y) / 2.0, name));
                if let Some((_, size)) = &head.chip {
                    boxes.chip = Some(rect(
                        inner_left + inner - size.x,
                        inner_top + (head.height - size.y) / 2.0,
                        *size,
                    ));
                }
                inner_top += head.height + DETAIL_MARGIN_TOP;
            }
            boxes.detail = Some(rect(inner_left, inner_top, card.detail.galley.size()));
            top += card.size.y;
            if let Some(strip) = strip {
                top += STRIP_MARGIN_TOP;
                boxes.strip = Some(rect(left, top, Vec2::new(width, strip.height)));
                top += strip.height;
            }
            for note in [estimate, speech].into_iter().flatten() {
                top += NOTE_MARGIN_TOP;
                boxes.notes.push(rect(left, top, note.galley.size()));
                top += note.galley.size().y;
            }
        }
    }
    boxes
}

/// Where the elements of the card sit when it shows `content`.
pub fn boxes(ui: &egui::Ui, content: &Content, icon: &CardIcon, theme: &Theme) -> Boxes {
    place(&plan(ui, content, icon, theme, MIN_WIDTH))
}

/// Paints the card at the top left of `ui`'s cursor: the plate at the slider
/// opacity, the title, then the card with its strip and notes, or the note of
/// a state that is not tracking. `pulse` is how far the two animations are.
pub fn paint(
    ui: &mut egui::Ui,
    content: &Content,
    icon: &CardIcon,
    ctx: &PanelCtx<'_>,
    opacity_percent: f64,
    pulse: Pulse,
) {
    paint_with(ui, content, icon, ctx, opacity_percent, pulse, MIN_WIDTH);
}

/// [`paint`] with another `min-width` of the content box (see
/// [`plate_size_with`]).
pub fn paint_with(
    ui: &mut egui::Ui,
    content: &Content,
    icon: &CardIcon,
    ctx: &PanelCtx<'_>,
    opacity_percent: f64,
    pulse: Pulse,
    min_width: f32,
) {
    let theme = ctx.theme;
    let palette = theme.jungler;
    let plan = plan(ui, content, icon, theme, min_width);
    let boxes = place(&plan);
    let (plate, _) = ui.allocate_exact_size(plan.size, Sense::hover());
    let at = |rect: Rect| rect.translate(plate.min.to_vec2());
    ui.painter().rect(
        plate,
        0.0,
        theme.plate(opacity_percent),
        Stroke::new(BORDER, palette.plate_border),
        StrokeKind::Inside,
    );
    let title = at(boxes.title);
    text_at(ui, title.min, plan.title, "title");
    ui.painter().rect_filled(
        Rect::from_min_size(
            Pos2::new(title.left(), title.bottom() - BORDER),
            Vec2::new(plan.width, BORDER),
        ),
        0.0,
        palette.title_rule,
    );
    match plan.body {
        BodyPlan::State { note, detail } => {
            if let (Some(note_box), Some(detail_box)) = (boxes.state_note, boxes.state_detail) {
                text_at(ui, at(note_box).min, note, "note");
                text_at(ui, at(detail_box).min, detail, "detail");
            }
        }
        BodyPlan::Tracking {
            card,
            strip,
            estimate,
            speech,
        } => {
            paint_card(ui, &boxes, plate.min, card, icon, theme, pulse);
            if let (Some(strip), Some(strip_box)) = (strip, boxes.strip) {
                let block = at(strip_box);
                if pulse.strip > 0.0 {
                    ui.painter().rect_filled(
                        block,
                        0.0,
                        palette.strip_pulse.gamma_multiply(pulse.strip),
                    );
                }
                ui.painter().rect_filled(
                    Rect::from_min_size(block.min, Vec2::new(plan.width, BORDER)),
                    0.0,
                    palette.strip_rule,
                );
                let origin = Pos2::new(block.left(), block.top() + BORDER + STRIP_PADDING_TOP);
                let galley = strip.galley.clone();
                ui.painter().galley(origin, galley.clone(), Color32::WHITE);
                let response = ui.interact(
                    Rect::from_min_size(origin, galley.size()),
                    ui.scope_id().with(("jungler", "strip")),
                    Sense::hover(),
                );
                let label = strip.label;
                response.widget_info(|| {
                    WidgetInfo::labeled(egui::accesskit::Role::Label, true, &label)
                });
            }
            for (id, (note, note_box)) in ["estimate", "speech"].into_iter().zip(
                [estimate, speech]
                    .into_iter()
                    .flatten()
                    .zip(boxes.notes.iter()),
            ) {
                text_at(ui, at(*note_box).min, note, id);
            }
        }
    }
}

/// `.ov-jungler` and what is in it.
fn paint_card(
    ui: &mut egui::Ui,
    boxes: &Boxes,
    origin: Pos2,
    card: CardPlan,
    icon: &CardIcon,
    theme: &Theme,
    pulse: Pulse,
) {
    let palette = &theme.jungler;
    let at = |rect: Rect| rect.translate(origin.to_vec2());
    let Some(card_box) = boxes.card else {
        return;
    };
    let rect = at(card_box);
    let tint = level_palette(card.level, theme);
    // The glow of a danger card sits outside the card's border box, under
    // the card.
    if card.level == Level::Danger && pulse.glow > 0.0 {
        let texture = glow_texture(ui, rect.size(), palette.glow);
        let reach = Vec2::splat(GLOW_REACH);
        ui.painter().image(
            texture.id(),
            Rect::from_min_max(rect.min - reach, rect.max + reach),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE.gamma_multiply(pulse.glow),
        );
    }
    match tint {
        Some(level) => {
            ui.painter().add(gradient(rect, level.top, level.bottom));
        }
        None => {
            ui.painter()
                .rect_filled(rect, 0.0, palette.muted_background);
        }
    }
    let border = tint.map_or(palette.muted_border, |level| level.border);
    ui.painter()
        .rect_stroke(rect, 0.0, Stroke::new(BORDER, border), StrokeKind::Inside);
    if let Some(head) = card.head {
        if let Some(icon_box) = boxes.icon {
            let icon_rect = at(icon_box);
            if let CardIcon::Ready(texture) = icon {
                ui.painter().image(
                    texture.id(),
                    icon_rect.shrink(BORDER),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            ui.painter().rect_stroke(
                icon_rect,
                2.0,
                Stroke::new(BORDER, palette.icon_border),
                StrokeKind::Inside,
            );
        }
        if let Some(name_box) = boxes.name {
            text_at(ui, at(name_box).min, head.name, "name");
        }
        if let (Some((chip, _)), Some(chip_box)) = (head.chip, boxes.chip) {
            let chip_rect = at(chip_box);
            let chip_border = tint.map_or(palette.icon_border, |level| level.chip_border);
            ui.painter().rect_stroke(
                chip_rect,
                0.0,
                Stroke::new(BORDER, chip_border),
                StrokeKind::Inside,
            );
            text_at(
                ui,
                chip_rect.min + CHIP_PADDING + Vec2::splat(BORDER),
                chip,
                "chip",
            );
        }
    }
    if let Some(detail_box) = boxes.detail {
        text_at(ui, at(detail_box).min, card.detail, "detail");
    }
}
