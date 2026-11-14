//! The box a panel has in move mode, in CSS px at scale 1.
//!
//! `body.moving` (ui/overlay.html:74-80, ui/jungle-tracker.css:18-24) gives
//! every grabbable panel `min-width: 90px; min-height: 22px` on its content
//! box and a dashed outline, and the move-mode listener of ui/overlay.js puts
//! the `⠿ <name>` hint into the empty ones. The plate panels carry the plate's
//! padding and border around that content box, the others (`#itemdiff`,
//! `#wards`, `#timers`) are bare. The panels are positioned and clamped with
//! this box, like the JS `offsetWidth`/`offsetHeight`.
//!
//! Pure: the shell measures the text and the content, this decides the box.
//! `tests/move_mode.rs` compares the results with the sizes the page measures.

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
pub const HINT_PREFIX: f64 = 16.0;

/// Whether the panel is a plate (background, border and padding) around its
/// content. `#itemdiff` and `#wards` draw their own surface, and the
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
