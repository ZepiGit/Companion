//! The loadscreen window's tracks, painted like `ui/loadscreen.html`: one
//! 52 px data track per client card, on the left artwork edge, with role, rank,
//! champion win rate, form, KDA and the form glyphs.
//!
//! The geometry, the field text and the visibility come from
//! `companion_core::overlay::loadscreen`; this module only draws. Sizes are CSS
//! px at `--s` (window height / 1440), which the render result carries as
//! `scale`. The style scope of the page does not use the app tokens, so the
//! colours are its own `:root` variables; `tests/panel_loadscreen.rs` pins
//! them against the computed inks of the golden loadscreen document and
//! fails when one of them drifts.

use std::sync::{Arc, Mutex, PoisonError};

use companion_core::i18n::t as tr;
use companion_core::overlay::loadscreen::{
    run_label, Env, Field, FieldKind, FlyIn, Render, Track, ENTRY_SECS,
};
use egui::epaint::{Mesh, TextShape};
use egui::{
    Align, Color32, FontFamily, FontId, Layout, Pos2, Rect, RichText, Sense, Shape, UiBuilder,
    Vec2, WidgetInfo,
};

use super::PanelCtx;
use crate::app::lang_of;
use crate::store::OverlayState;
use crate::theme::{has_bold, Theme, BOLD_FAMILY};
use crate::window::{LOADSCREEN_INITIAL_SIZE, LOADSCREEN_TITLE};

/// `--ink`: values.
pub const INK: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
/// `--ink2`.
pub const INK2: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
/// `--ink3`.
pub const INK3: Color32 = Color32::from_rgb(0xb4, 0xb4, 0xb4);
/// `--run`: the form glyphs.
pub const RUN: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xa8);
/// `--dim`: labels.
pub const DIM: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);
/// `--rule`: divider between fields.
pub const RULE: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);
/// `--edge`: the track edge.
pub const EDGE: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);
/// `--hot`: the lane opponent marker only.
pub const HOT: Color32 = Color32::from_rgb(0xff, 0x44, 0x44);
/// The dark bar behind a track, `rgba(2, 5, 5, a)`.
const BAR_RGB: [u8; 3] = [2, 5, 5];

/// `.trk` width in px at `--s` 1.
const TRACK_W: f32 = 52.0;
/// `.trk` padding top and bottom.
const PAD_TOP: f32 = 18.0;
const PAD_BOTTOM: f32 = 20.0;
/// `.rule`: width and the margin above and below.
const RULE_W: f32 = 16.0;
const RULE_MARGIN: f32 = 13.0;
/// `trk-in`: the start offset of the fly-in; its duration is
/// [`ENTRY_SECS`].
const ENTRY_SHIFT: f32 = 10.0;

/// How far one track is into its fly-in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    /// 0 to 1.
    pub alpha: f32,
    /// Horizontal offset in px at `--s` 1; negative while flying in.
    pub shift: f32,
}

impl Entry {
    /// A track at rest.
    pub const SETTLED: Entry = Entry {
        alpha: 1.0,
        shift: 0.0,
    };
}

/// `cubic-bezier(0.2, 0.7, 0.2, 1)`, the easing of `trk-in`.
fn ease(progress: f64) -> f64 {
    let (x1, y1, x2, y2) = (0.2, 0.7, 0.2, 1.0);
    let bezier = |a: f64, b: f64, u: f64| {
        let v = 1.0 - u;
        3.0 * v * v * u * a + 3.0 * v * u * u * b + u * u * u
    };
    // Solve x(u) = progress by bisection; x is monotonic for these controls.
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if bezier(x1, x2, mid) < progress {
            low = mid;
        } else {
            high = mid;
        }
    }
    bezier(y1, y2, (low + high) / 2.0)
}

/// The state of one track of the fly-in (`trk-in`, staggered by card) at
/// `now`, on the clock `fly_in` started on. In the page the animation belongs
/// to the nodes of the generation's first render and runs from their insertion
/// (`Controller::render_event`), so a track is measured from that render: a
/// window that paints for the first time later joins the animation where it
/// is, and finds it over once the delay and the duration have passed. Without
/// a fly-in, and for a track that was not among those nodes, the track sits
/// at rest.
pub fn entry_of(fly_in: Option<&FlyIn>, track: &Track, now: f64) -> Entry {
    let Some(fly_in) = fly_in else {
        return Entry::SETTLED;
    };
    let Some(delay) = fly_in.delay_ms(track.team, track.slot) else {
        return Entry::SETTLED;
    };
    let elapsed = now - fly_in.started() - f64::from(delay) / 1000.0;
    if elapsed <= 0.0 {
        // Before its delay the track keeps the base style, `opacity: 0`.
        return Entry {
            alpha: 0.0,
            shift: -ENTRY_SHIFT,
        };
    }
    let eased = ease((elapsed / ENTRY_SECS).min(1.0));
    Entry {
        alpha: eased as f32,
        shift: -ENTRY_SHIFT * (1.0 - eased as f32),
    }
}

/// The `Env` the page reads at render time, from the pref store and the master
/// switch: the `lsField_*` switches, `loadingCalibration_v1` and
/// `overlayControl.isEnabled()`. `width`/`height` are the viewport in CSS px.
pub fn env(state: &OverlayState, width: f64, height: f64) -> Env {
    state.loadscreen_env(width, height)
}

/// The second viewport of the overlay process: a transparent, topmost window
/// over League's loading screen. The host's `Window` message with target
/// `loadscreen` places and shows it (`window::apply`); this side only draws
/// into it, and the window is always click-through.
///
/// The window decides nothing about the page: which render is the first one of
/// a generation, and when the fly-in began, is settled by the events in
/// [`OverlayState`]. A frame reports its size, which is the one page event it
/// sees first, and paints what the state says.
///
/// With reduced motion (`prefers-reduced-motion: reduce` in the page, the
/// system's "show animations" switch here) there is no fly-in at all: every
/// track is at rest on its first frame.
///
/// The host hides the window for the whole game. A hidden window gets no egui
/// pass, no clear and no buffer swap: it stays registered as a viewport that
/// paints only when its own window asks (created, resized, shown), so the
/// native window lives on for the host's next `Window` message.
#[derive(Debug)]
pub struct LoadscreenWindow {
    /// Polled each frame: the user can flip the system's animation switch
    /// while the process runs. `None` reads the answer the frame already
    /// stored (`OverlayState::system_reduced_motion`).
    reduced_motion: Option<fn() -> bool>,
    /// The size the hidden window measured when it last painted; the next
    /// frame hands it to the store like a frame of the shown window does.
    hidden_size: Arc<Mutex<Option<(f64, f64)>>>,
}

impl Default for LoadscreenWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl LoadscreenWindow {
    /// A window that follows the system's motion preference.
    pub fn new() -> Self {
        Self {
            reduced_motion: None,
            hidden_size: Arc::default(),
        }
    }

    /// Replaces the motion preference source, for tests and hosts that know
    /// better than the system query.
    pub fn with_motion_source(mut self, source: fn() -> bool) -> Self {
        self.reduced_motion = Some(source);
        self
    }

    fn viewport_id() -> egui::ViewportId {
        egui::ViewportId::from_hash_of("loadscreen")
    }

    /// The viewport's native window: borderless, transparent, topmost, out of
    /// the taskbar and Alt-Tab, never active, never hit. It starts hidden
    /// because the host's first `Window` message decides when it shows.
    pub fn viewport_builder() -> egui::ViewportBuilder {
        egui::ViewportBuilder::default()
            .with_title(LOADSCREEN_TITLE)
            .with_inner_size(Vec2::new(
                LOADSCREEN_INITIAL_SIZE.0,
                LOADSCREEN_INITIAL_SIZE.1,
            ))
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_visible(false)
            .with_mouse_passthrough(true)
    }

    /// Runs one frame of the viewport from `state` and returns the window's
    /// size in CSS px, or `None` when this frame did not learn it. The size is
    /// reported into `state` first, because a new size is a page event that
    /// renders before this frame paints; the caller forwards the returned size
    /// to the store the pipe thread writes to.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        state: &mut OverlayState,
        theme: &Theme,
        language: &str,
    ) -> Option<(f64, f64)> {
        // A size the hidden window measured is current only while it stays
        // hidden; a shown window measures itself below.
        let hidden_size = self
            .hidden_size
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if !state.loadscreen_shown() {
            return self.keep_hidden(ctx, state, hidden_size);
        }
        let reduced_motion = match self.reduced_motion {
            Some(source) => source(),
            None => state.system_reduced_motion(),
        };
        let mut size = (0.0, 0.0);
        ctx.show_viewport_immediate(
            Self::viewport_id(),
            Self::viewport_builder(),
            |ui, _class| {
                let view = ui.ctx().content_rect();
                size = (f64::from(view.width()), f64::from(view.height()));
                state.set_loadscreen_view(size.0, size.1);
                let controller = state.loadscreen();
                let render = controller.render(&state.loadscreen_env(size.0, size.1));
                let now = state.page_now();
                let fly_in = controller.fly_in().filter(|_| !reduced_motion);
                let panel_ctx = PanelCtx {
                    theme,
                    language,
                    scale: ui.ctx().pixels_per_point(),
                };
                paint_with(ui, &render, &panel_ctx, |track| {
                    entry_of(fly_in, track, now)
                });
                if fly_in.is_some_and(|fly_in| fly_in.running(now)) {
                    ui.ctx().request_repaint();
                }
            },
        );
        Some(size)
    }

    /// The frame of a hidden window. An immediate viewport is painted with
    /// every frame of its parent, shown or not, so the hidden window becomes
    /// a deferred one, whose callback runs only when the window itself asks
    /// for a frame. The callback measures the window for the store and wakes
    /// the shell, which paints it again once the host shows it. A backend
    /// without native viewports (the test harness) has no window to keep.
    fn keep_hidden(
        &self,
        ctx: &egui::Context,
        state: &mut OverlayState,
        measured: Option<(f64, f64)>,
    ) -> Option<(f64, f64)> {
        if ctx.embed_viewports() {
            return None;
        }
        let hidden_size = Arc::clone(&self.hidden_size);
        ctx.show_viewport_deferred(
            Self::viewport_id(),
            Self::viewport_builder(),
            move |ui, _class| {
                let view = ui.ctx().content_rect();
                *hidden_size.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((f64::from(view.width()), f64::from(view.height())));
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            },
        );
        let (width, height) = measured?;
        state.set_loadscreen_view(width, height);
        Some((width, height))
    }
}

/// Paints every track of `render` at rest. Nothing is painted while the stage
/// is hidden.
pub fn paint(ui: &mut egui::Ui, render: &Render, ctx: &PanelCtx<'_>) {
    paint_with(ui, render, ctx, |_| Entry::SETTLED);
}

/// Paints every track of `render`, each at the state `entry_of` reports.
fn paint_with(
    ui: &mut egui::Ui,
    render: &Render,
    ctx: &PanelCtx<'_>,
    entry_of: impl Fn(&Track) -> Entry,
) {
    let Some(scale) = render.scale.filter(|_| !render.hidden) else {
        return;
    };
    let origin = ui.ctx().content_rect().min;
    // One scan per frame, not per track: the answer cannot change in a frame.
    let bold_family = has_bold(ui.ctx());
    for track in &render.tracks {
        paint_track(
            ui,
            origin,
            track,
            scale as f32,
            ctx,
            entry_of(track),
            bold_family,
        );
    }
}

/// The vertical alpha stops of the bar's mask: opaque down to 95 %, then out.
const BAR_MASK: [(f32, f32); 3] = [(0.0, 1.0), (0.95, 1.0), (1.0, 0.0)];

/// One mesh of a linear gradient on a grid: `columns` and `rows` are
/// `(fraction, alpha)` stops, the vertex alpha is their product times
/// `opacity`. Straight alpha colours; egui premultiplies.
fn gradient(
    rect: Rect,
    rgb: [u8; 3],
    columns: &[(f32, f32)],
    rows: &[(f32, f32)],
    opacity: f32,
) -> Shape {
    let mut mesh = Mesh::default();
    for (fy, ay) in rows {
        for (fx, ax) in columns {
            let alpha = (ax * ay * opacity * 255.0).round().clamp(0.0, 255.0) as u8;
            mesh.colored_vertex(
                Pos2::new(
                    rect.left() + rect.width() * fx,
                    rect.top() + rect.height() * fy,
                ),
                Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], alpha),
            );
        }
    }
    let width = columns.len() as u32;
    for row in 0..rows.len() as u32 - 1 {
        for column in 0..width - 1 {
            let a = row * width + column;
            mesh.add_triangle(a, a + 1, a + width);
            mesh.add_triangle(a + 1, a + width + 1, a + width);
        }
    }
    Shape::mesh(mesh)
}

/// The `.f-*` rule of one field: (size px, colour, weight 600, letter-spacing em).
fn field_style(kind: FieldKind, scale: f32) -> (f32, Color32, bool, f32) {
    match kind {
        FieldKind::Role => (15.0 * scale, DIM, true, 0.06),
        FieldKind::Rank => (16.0 * scale, INK, true, 0.0),
        FieldKind::ChampWinRate | FieldKind::Form => (15.0 * scale, INK2, false, 0.0),
        FieldKind::Kda => (14.0 * scale, INK3, false, 0.0),
    }
}

fn field_label(
    field: &Field,
    lane: bool,
    scale: f32,
    bold_family: bool,
    alpha: f32,
) -> egui::Label {
    let (size, color, weight_600, spacing) = field_style(field.kind, scale);
    let color = if lane && field.kind == FieldKind::Role {
        HOT
    } else {
        color
    };
    let mut text = RichText::new(&field.text)
        .size(size)
        .color(color.gamma_multiply(alpha))
        .extra_letter_spacing(spacing * size);
    if weight_600 && bold_family {
        text = text.family(FontFamily::Name(BOLD_FAMILY.into()));
    }
    egui::Label::new(text).extend().selectable(false)
}

fn paint_track(
    ui: &mut egui::Ui,
    origin: Pos2,
    track: &Track,
    scale: f32,
    ctx: &PanelCtx<'_>,
    entry: Entry,
    bold_family: bool,
) {
    if entry.alpha <= 0.0 {
        return;
    }
    let alpha = entry.alpha;
    let rect = Rect::from_min_size(
        origin + Vec2::new(track.left as f32 + entry.shift * scale, track.top as f32),
        Vec2::new(TRACK_W * scale, track.height as f32),
    );

    // The dark bar fades out to the right and over the last 5 % at the bottom.
    ui.painter().add(gradient(
        rect,
        BAR_RGB,
        &[(0.0, 0.94), (0.62, 0.84), (1.0, 0.0)],
        &BAR_MASK,
        alpha,
    ));
    // The 1 px edge on the right fades out from 58 %. The lane opponent's edge
    // is red.
    let edge = if track.lane { HOT } else { EDGE };
    let edge_rect = Rect::from_min_max(
        Pos2::new(rect.right() - 1.0, rect.top()),
        rect.right_bottom(),
    );
    ui.painter().add(gradient(
        edge_rect,
        [edge.r(), edge.g(), edge.b()],
        &[(0.0, 1.0), (1.0, 1.0)],
        &[(0.0, 1.0), (0.58, 1.0), (1.0, 0.0)],
        alpha,
    ));
    // The corner tick of the lane opponent: the top and left line only.
    if track.lane {
        let tick = 12.0 * scale;
        let color = HOT.gamma_multiply(alpha);
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(tick, 1.0)),
            0.0,
            color,
        );
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(1.0, tick)),
            0.0,
            color,
        );
    }

    // The accessible handle of the track, like the `panel:<id>` regions of the
    // other panels; the egui tree has no data attributes to carry team and slot.
    let handle = ui.interact(
        rect,
        egui::Id::unique(("loadscreen_track", track.team, track.slot)),
        Sense::hover(),
    );
    handle.widget_info(|| {
        WidgetInfo::labeled(
            egui::Role::Label,
            true,
            format!("loadscreen:{}-{}", track.team, track.slot),
        )
    });

    // The fields stack from the top padding, centred, with the rule between.
    let content = Rect::from_min_max(
        rect.min + Vec2::new(0.0, PAD_TOP * scale),
        rect.max - Vec2::new(0.0, PAD_BOTTOM * scale),
    );
    let mut column = ui.new_child(
        UiBuilder::new()
            .max_rect(content)
            .layout(Layout::top_down(Align::Center))
            .id_salt(("loadscreen_fields", track.team, track.slot)),
    );
    column.set_clip_rect(rect.expand2(Vec2::new(0.0, 1.0)));
    column.spacing_mut().item_spacing = Vec2::ZERO;
    // The theme forces one text colour; the page picks its own per field.
    column.visuals_mut().override_text_color = None;
    for (index, field) in track.fields.iter().enumerate() {
        if index > 0 {
            column.add_space(RULE_MARGIN * scale);
            let (rule, _) =
                column.allocate_exact_size(Vec2::new(RULE_W * scale, 1.0), Sense::hover());
            column
                .painter()
                .rect_filled(rule, 0.0, RULE.gamma_multiply(alpha));
            column.add_space(RULE_MARGIN * scale);
        }
        column.add(field_label(field, track.lane, scale, bold_family, alpha));
    }

    if let Some(run) = &track.run {
        paint_run(ui, track, rect, run, scale, ctx, alpha);
    }
}

/// The form glyphs: `+` for a win and `.` for a loss, newest first, written
/// top to bottom (`writing-mode: vertical-rl`) at the bottom of the track.
fn paint_run(
    ui: &mut egui::Ui,
    track: &Track,
    rect: Rect,
    run: &[bool],
    scale: f32,
    ctx: &PanelCtx<'_>,
    alpha: f32,
) {
    let size = 14.0 * scale;
    let spacing = 2.5 * scale;
    let font = FontId::new(size, FontFamily::Monospace);
    let color = RUN.gamma_multiply(alpha);
    // Only two glyphs exist; lay each out once and clone the galley.
    let plus = ui
        .painter()
        .layout_no_wrap("+".to_owned(), font.clone(), color);
    let dot = ui.painter().layout_no_wrap(".".to_owned(), font, color);
    let glyphs: Vec<_> = run
        .iter()
        .map(|won| if *won { plus.clone() } else { dot.clone() })
        .collect();
    let advance = glyphs.first().map_or(0.0, |glyph| glyph.size().x);
    let pitch = advance + spacing;
    let top = rect.bottom() - PAD_BOTTOM * scale - pitch * run.len() as f32;
    let centre = rect.center().x;
    for (index, glyph) in glyphs.into_iter().enumerate() {
        // Rotated 90 degrees clockwise around its top left corner, a glyph's
        // height extends to the left of the pivot and its width downwards.
        let pivot = Pos2::new(centre + glyph.size().y / 2.0, top + pitch * index as f32);
        ui.painter().add(Shape::Text(
            TextShape::new(pivot, glyph, color).with_angle(std::f32::consts::FRAC_PI_2),
        ));
    }
    let language = lang_of(ctx.language);
    let label = run_label(run, |key| tr(key, language).to_string());
    let area = Rect::from_min_size(
        Pos2::new(rect.left(), top),
        Vec2::new(rect.width(), pitch * run.len() as f32),
    );
    let response = ui.interact(
        area,
        egui::Id::unique(("loadscreen_run", track.team, track.slot)),
        Sense::hover(),
    );
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, label.clone()));
}
