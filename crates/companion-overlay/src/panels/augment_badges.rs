//! The augment tier plates over the three selection cards (`#augment-badges`).
//! Ported from the DOM side of `renderBadge` in `ui/augment-selection.js` and
//! the `.aug-badge` rules of `ui/overlay.html` (:247-289).
//!
//! Which plates exist, where they sit and every number and text on them come
//! from `companion_core::overlay::augments::badges`, whose golden files pin them
//! to the running JS; this module only turns the plates into widgets. A plate
//! is a tier letter, and unless it is compact two lines: the scope of the
//! rating and, below it, the provider or the champion's Arena pick rate.

use std::time::Duration;

use companion_core::overlay::augments::{badges, Badge, Env, Origin, PickRateColor, Source, TIERS};
use companion_core::overlay::minimap_layer::LayerHost;
use companion_core::prefs::keys;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, Direction, FontFamily, FontId, Label, Layout, Rect, RichText, TextWrapMode,
    Vec2,
};

use super::{child_at, PanelCtx};
use crate::store::{millis, OverlayState, RedrawStamp};
use crate::theme::{css_mono, has_bold, Theme, BOLD_FAMILY};

/// `border: 1px solid` on three sides of a plate.
const BORDER: f32 = 1.0;
/// `border-left: 2px solid var(--aug-tone)`.
const TONE_EDGE: f32 = 2.0;
/// Small text has to remain readable over bright card art.
const BACKGROUND_ALPHA: u8 = 165;

/// The colours of the `.aug-badge` rules: the terminal tokens the CSS names
/// (`--card`, `--line-strong`, `--text`, `--muted`, `--tier-*`), taken from the
/// shell's [`Theme`] like every other panel's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub background: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
}

impl Colors {
    pub fn from_theme(theme: &Theme) -> Self {
        let [r, g, b, _] = theme.card.to_array();
        Self {
            background: Color32::from_rgba_unmultiplied(r, g, b, BACKGROUND_ALPHA),
            border: theme.line_strong,
            text: theme.text,
            muted: theme.muted,
        }
    }
}

/// The accent edge of a plate: `--aug-tone`, by tier, and Mayhem's own scale
/// when the offer is a Mayhem one (`.aug-badge[data-mode="mayhem"]`).
pub fn tone(theme: &Theme, badge: &Badge) -> Color32 {
    let index = TIERS
        .iter()
        .position(|tier| *tier == badge.tier)
        .unwrap_or(TIERS.len() - 1);
    if badge.mode == "mayhem" {
        theme.tier_mayhem[index]
    } else {
        theme.tier[index]
    }
}

/// The mono family of the plate (`font-family: var(--font-mono)`) and, for the
/// bold lines (`font-weight: 600` and `800`), the bold face when it is installed.
struct Faces {
    regular: FontFamily,
    bold: FontFamily,
}

impl Faces {
    fn of(ctx: &egui::Context) -> Self {
        let regular = css_mono(ctx);
        let bold = if has_bold(ctx) {
            FontFamily::Name(BOLD_FAMILY.into())
        } else {
            regular.clone()
        };
        Self { regular, bold }
    }
}

fn color_of(color: PickRateColor, neutral: Color32) -> Color32 {
    match color {
        PickRateColor::Neutral => neutral,
        PickRateColor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

/// A single line of fixed height, as one section per piece of text.
fn line(pieces: &[(&str, Color32)], family: &FontFamily, size: f32, height: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (text, color) in pieces {
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: FontId::new(size, family.clone()),
                color: *color,
                line_height: Some(height),
                ..TextFormat::default()
            },
        );
    }
    job
}

/// The two text lines of a plate.
struct Lines {
    context: LayoutJob,
    source: LayoutJob,
}

fn lines_of(badge: &Badge, colors: &Colors, faces: &Faces) -> Lines {
    let m = &badge.metrics;
    let context = line(
        &[(badge.context.as_str(), colors.text)],
        &faces.bold,
        m.context_font as f32,
        m.context_line as f32,
    );
    let source = match &badge.source {
        Source::Blitz => line(
            &[("Blitz", colors.muted)],
            &faces.regular,
            m.source_font as f32,
            m.source_line as f32,
        ),
        // The row is neutral, only the value carries a colour.
        Source::PickRate {
            label,
            value,
            color,
        } => line(
            &[
                (label.as_str(), colors.text),
                (value.as_str(), color_of(*color, colors.text)),
            ],
            &faces.regular,
            m.source_font as f32,
            m.source_line as f32,
        ),
    };
    Lines { context, source }
}

fn natural_width(ui: &egui::Ui, job: &LayoutJob) -> f32 {
    ui.painter().layout_job(job.clone()).size().x
}

/// The width a plate takes for its already-built `lines`: `width:
/// max-content` under `max-width`. The two borders, the padding and the tier
/// cell are always there; a compact plate has nothing else, the others the
/// gap and the wider of their two lines.
fn width_of(ui: &egui::Ui, badge: &Badge, lines: &Lines) -> f32 {
    let m = &badge.metrics;
    let icon = m.icon as f32;
    let content = if badge.compact {
        icon
    } else {
        icon + m.gap as f32
            + natural_width(ui, &lines.context).max(natural_width(ui, &lines.source))
    };
    (TONE_EDGE + BORDER + 2.0 * m.padding as f32 + content).min(badge.max_width as f32)
}

/// Where the overlay window's client area sits on the desktop
/// (`refreshOverlayOrigin`, ui/overlay.js:811): the position the window
/// reports, in physical pixels, and the scale that makes a CSS pixel. The
/// window reports its inner rect in points, so the points are scaled back by
/// the same ratio the plates are divided by. `None` until the window has
/// reported a position.
fn origin_of(ctx: &egui::Context) -> Option<Origin> {
    let scale = f64::from(ctx.pixels_per_point());
    let inner = ctx.input(|input| input.viewport().inner_rect)?;
    Origin::new(
        f64::from(inner.min.x) * scale,
        f64::from(inner.min.y) * scale,
        scale,
    )
}

/// The window as the frames have seen it, and the draw a change of it caused.
///
/// The page draws the plates when the window changes (a resize, a move, a
/// scale change) as well as on events, and rates the cards as of that moment;
/// between two draws the plates stay as they are, and only the evidence
/// running out takes them away. The store notes the draws events cause, this
/// the window's; [`last_redraw`](Self::last_redraw) is the later of the two on
/// the monotonic clock, with the wall time read at that draw.
#[derive(Clone, Debug, Default)]
pub struct WindowWatch {
    seen: Option<(Option<Origin>, (f64, f64))>,
    redraw: Option<RedrawStamp>,
}

impl WindowWatch {
    /// Looks at the window, every frame whether or not plates are due. What
    /// the very first frame sees is the window as it already was, whether or
    /// not it knows its position yet: not a change. Every later difference of
    /// origin (including an unknown origin that resolves, or a known one that
    /// is lost) or of size is a draw, as `refreshOverlayOrigin` draws
    /// (ui/overlay.js:817-826).
    pub fn observe(&mut self, state: &OverlayState, ctx: &egui::Context, view: (f64, f64)) {
        let now = (origin_of(ctx), view);
        match self.seen {
            None => self.seen = Some(now),
            Some(before) if before == now => {}
            Some(_) => {
                self.redraw = Some(RedrawStamp {
                    at: state.evidence_now(),
                    wall_ms: state.wall_now_ms(),
                });
                self.seen = Some(now);
            }
        }
    }

    /// The latest draw of the plates. At the same moment of the monotonic
    /// clock the window's wins: a frame looks at the window after the events
    /// it was handed.
    pub fn last_redraw(&self, state: &OverlayState) -> Option<RedrawStamp> {
        match (state.augment_redraw(), self.redraw) {
            (Some(event), Some(window)) if event.at > window.at => Some(event),
            (event, window) => window.or(event),
        }
    }
}

/// The plates this frame draws: what `renderAugmentBadges` would put on
/// screen for the store as it is now, at `now` on the store's clock, with the
/// cards rated as of the last draw (see [`WindowWatch`]). `view` is the
/// window's size in points.
pub fn plates(
    state: &OverlayState,
    ctx: &egui::Context,
    view: (f64, f64),
    now: Duration,
    watch: &WindowWatch,
) -> Vec<Badge> {
    badges(state.augments(), &plate_env(state, ctx, view, now, watch))
}

fn plate_env(
    state: &OverlayState,
    ctx: &egui::Context,
    view: (f64, f64),
    now: Duration,
    watch: &WindowWatch,
) -> Env {
    let origin = origin_of(ctx);
    Env {
        overlays_allowed: state.overlays_allowed(),
        window_hidden: !state.window_visible(),
        moving: state.moving(),
        origin,
        mayhem_enabled: state.prefs().get(keys::MAYHEM_TIER_V1) == Some("1"),
        viewport: view,
        now_ms: millis(now),
        wall_now_s: watch
            .last_redraw(state)
            .map_or_else(|| state.wall_now_ms(), |draw| draw.wall_ms)
            / 1000.0,
        lang: state.language_lang(),
    }
}

/// The Mayhem offer belongs to the minimap surface, not the captured card
/// geometry. The host is the resolved minimap bounds; compact plates are kept
/// inside its top edge so observed countdown labels remain unobscured.
pub fn minimap_plates(
    state: &OverlayState,
    ctx: &egui::Context,
    view: (f64, f64),
    now: Duration,
    watch: &WindowWatch,
    host: LayerHost,
) -> Vec<Badge> {
    companion_core::overlay::augments::minimap_badges(
        state.augments(),
        &plate_env(state, ctx, view, now, watch),
        host,
    )
}

pub fn paint(ui: &mut egui::Ui, badges: &[Badge], ctx: &PanelCtx<'_>) {
    // One font lookup for the whole frame, not one per plate.
    let colors = Colors::from_theme(ctx.theme);
    let faces = Faces::of(ui.ctx());
    for badge in badges {
        paint_plate(ui, badge, &colors, &faces, ctx);
    }
}

fn paint_plate(
    ui: &mut egui::Ui,
    badge: &Badge,
    colors: &Colors,
    faces: &Faces,
    ctx: &PanelCtx<'_>,
) {
    let m = &badge.metrics;
    let (icon, gap, pad) = (m.icon as f32, m.gap as f32, m.padding as f32);
    // The lines are built once: their width sizes the plate, and the labels
    // below paint them.
    let lines = lines_of(badge, colors, faces);
    let width = width_of(ui, badge, &lines);
    let rect = Rect::from_min_size(
        egui::pos2(badge.left as f32 - width / 2.0, badge.top as f32),
        Vec2::new(width, badge.height as f32),
    );
    let painter = ui.painter().clone();

    let tier_color = tone(ctx.theme, badge);
    painter.rect_filled(rect, 1.0, colors.background);
    // Three 1 px borders and the 2 px accent edge, which wins the corners.
    let width = rect.width();
    for edge in [
        Rect::from_min_size(rect.min, Vec2::new(width, BORDER)),
        Rect::from_min_size(
            egui::pos2(rect.left(), rect.bottom() - BORDER),
            Vec2::new(width, BORDER),
        ),
        Rect::from_min_size(
            egui::pos2(rect.right() - BORDER, rect.top()),
            Vec2::new(BORDER, rect.height()),
        ),
    ] {
        painter.rect_filled(edge, 0.0, colors.border);
    }
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(TONE_EDGE, rect.height())),
        0.0,
        tier_color,
    );

    // The content box inside the borders and the padding.
    let inner = Rect::from_min_max(
        egui::pos2(rect.left() + TONE_EDGE + pad, rect.top() + BORDER + pad),
        egui::pos2(rect.right() - BORDER - pad, rect.bottom() - BORDER - pad),
    );
    // `align-items: center`; a compact plate also centres its one item.
    let tier_left = if badge.compact {
        inner.center().x - icon / 2.0
    } else {
        inner.left()
    };
    let tier = Rect::from_min_size(
        egui::pos2(tier_left, inner.center().y - icon / 2.0),
        Vec2::splat(icon),
    );
    child_at(ui, tier, Layout::centered_and_justified(Direction::TopDown)).add(
        Label::new(
            RichText::new(badge.tier)
                .family(faces.bold.clone())
                .size(m.tier_font as f32)
                .color(tier_color.lerp_to_gamma(colors.text, 0.38)),
        )
        .wrap_mode(TextWrapMode::Extend)
        .selectable(false),
    );
    if badge.compact {
        return;
    }

    // The copy block (`.aug-badge-copy`: a column, centred vertically, no row
    // gap): both lines start at the block's left edge and the second sits
    // directly under the first, on the CSS line heights. The glyphs of a 10 px
    // line on a 10.91 px line box reach past the box above and below, so the
    // clip only cuts the text at the right edge and at the plate's borders.
    let (context_line, source_line) = (m.context_line as f32, m.source_line as f32);
    let left = tier.right() + gap;
    let top = inner.center().y - (context_line + source_line) / 2.0;
    let available = (inner.right() - left).max(0.0);
    let clip = Rect::from_min_max(
        egui::pos2(left, rect.top() + BORDER),
        egui::pos2(inner.right(), rect.bottom() - BORDER),
    )
    .intersect(ui.clip_rect());
    let mut line_at = |y: f32, height: f32, label: Label| {
        let row = Rect::from_min_size(egui::pos2(left, y), Vec2::new(available, height));
        let mut row_ui = child_at(ui, row, Layout::left_to_right(Align::Min));
        row_ui.spacing_mut().item_spacing = Vec2::ZERO;
        row_ui.set_clip_rect(clip);
        row_ui.add(label.selectable(false));
    };
    // The context line ends in an ellipsis; the source line is cut off.
    line_at(
        top,
        context_line,
        Label::new(lines.context).wrap_mode(TextWrapMode::Truncate),
    );
    line_at(
        top + context_line,
        source_line,
        Label::new(lines.source).wrap_mode(TextWrapMode::Extend),
    );
}
