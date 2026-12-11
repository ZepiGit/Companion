//! The box a panel has in move mode, in CSS px at scale 1.
//!
//! `body.moving` (ui/overlay.html:74-80, ui/jungle-tracker.css:18-24) gives
//! every grabbable panel `min-width: 90px; min-height: 22px` on its content
//! box and a dashed outline, and the move-mode listener of ui/overlay.js puts
//! the `⠿ <name>` hint into the empty ones. The plate panels carry the plate's
//! padding and border around that content box, the others (`#wards`, `#timers`) are bare. The panels are positioned and clamped with
//! this box, like the JS `offsetWidth`/`offsetHeight`.
//!
//! Pure: the shell measures the text and the content, this decides the box.
//! `tests/move_mode.rs` compares the results with the sizes the page measures.

use companion_core::overlay::next_buy::{NextBuyModel, View};

use crate::gate::Panel;

/// `min-width` and `min-height` of the content box.
pub const MIN_CONTENT: (f64, f64) = (90.0, 22.0);

/// The plate's padding (`7px 9px`) and border (`1px`), ui/overlay.html:58-68.
const PLATE_PADDING: (f64, f64) = (9.0, 7.0);
const PLATE_BORDER: f64 = 1.0;

/// `.op-move-hint { font-size: var(--fs-xs, 11px); letter-spacing: 0.04em }`.
pub const HINT_FONT: f32 = 11.0;
pub const HINT_SPACING: f32 = 0.04 * HINT_FONT;

/// The width the `⠿ ` of the hint takes before the name.
pub(crate) const HINT_PREFIX: f64 = 16.0;

/// Whether the panel is a plate (background, border and padding) around its
/// content. `#wards` draw their own surface, and the
/// timeline is a bare axis.
pub fn plated(panel: Panel) -> bool {
    matches!(
        panel,
        Panel::Items | Panel::Skills | Panel::Jungler | Panel::JungleRoute
    )
}

/// What the plate adds on each side of the content box.
pub fn inset(panel: Panel) -> (f64, f64) {
    if plated(panel) {
        (
            PLATE_PADDING.0 + PLATE_BORDER,
            PLATE_PADDING.1 + PLATE_BORDER,
        )
    } else {
        (0.0, 0.0)
    }
}

/// The smallest box a panel has in move mode.
pub fn min_size(panel: Panel) -> (f64, f64) {
    let inset = inset(panel);
    (MIN_CONTENT.0 + 2.0 * inset.0, MIN_CONTENT.1 + 2.0 * inset.1)
}

/// The box of a panel that shows its content: the measured size, grown to the
/// minimum.
pub fn content_size(panel: Panel, measured: (f64, f64)) -> (f64, f64) {
    let min = min_size(panel);
    (measured.0.max(min.0), measured.1.max(min.1))
}

/// The box of the name placeholder; `name_width` is the width of the name in
/// the hint's font. The hint is a single line, shorter than the minimum.
pub fn placeholder_size(panel: Panel, name_width: f64) -> (f64, f64) {
    let inset = inset(panel);
    (
        (HINT_PREFIX + name_width).max(MIN_CONTENT.0) + 2.0 * inset.0,
        MIN_CONTENT.1 + 2.0 * inset.1,
    )
}

/// What a panel's renderer did to the content of its DOM node when it last
/// ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Render {
    /// It built the content the model describes.
    Show,
    /// It only hid the panel (`panel.hidden = true`) and left the children
    /// where they were.
    Keep,
    /// It emptied the panel.
    Clear,
}

/// What `render` of `#panel` (ui/overlay.js:356-439) does with its node for
/// this model. Only a fully bought build empties it; the master switch, the
/// panel's switch, a missing game and a missing item table hide it and keep
/// what it showed. The order is the JS order: the two switches come before
/// the build is looked at, so a bought build behind a switch stays as it was.
pub fn next_buy_render(allowed: bool, switch_on: bool, model: &NextBuyModel) -> Render {
    if !allowed || !switch_on {
        return Render::Keep;
    }
    match (&model.view, model.emptied) {
        (View::Hidden, true) => Render::Clear,
        (View::Hidden, false) => Render::Keep,
        _ => Render::Show,
    }
}

/// What the renderer of a panel that empties its node whenever it hides it
/// (`#skills`, `#wards`, ui/overlay.js:635-726) does: it builds
/// the content when the panel is allowed at all (master and switch) and has
/// something to draw, and empties the node otherwise. The hold is not part of
/// it: a panel a hold hides has built its content.
pub fn panel_render(renders: bool, has_model: bool) -> Render {
    if renders && has_model {
        Render::Show
    } else {
        Render::Clear
    }
}

/// The content a panel's node holds: what its renderer built last and has
/// not emptied since. Move mode shows it whether the panel is hidden or not.
#[derive(Clone, Debug, PartialEq)]
pub struct Retained<T> {
    content: Option<T>,
}

impl<T> Default for Retained<T> {
    fn default() -> Self {
        Self { content: None }
    }
}

impl<T: Clone + PartialEq> Retained<T> {
    /// One run of the renderer with `model`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn apply(&mut self, render: Render, model: &T) {
        self.update(render, Some(model));
    }

    /// One run of the renderer; `model` is what it built from, `None` when it
    /// had nothing (a run that shows needs one).
    pub fn update(&mut self, render: Render, model: Option<&T>) {
        match (render, model) {
            (Render::Show, Some(model)) => {
                if self.content.as_ref() != Some(model) {
                    self.content = Some(model.clone());
                }
            }
            (Render::Show | Render::Clear, None) | (Render::Clear, Some(_)) => {
                self.content = None;
            }
            (Render::Keep, _) => {}
        }
    }

    pub fn get(&self) -> Option<&T> {
        self.content.as_ref()
    }
}
