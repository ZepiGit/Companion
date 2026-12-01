//! Oracle for the hardened ex-style: the transition non-interactive →
//! interactive must clear BOTH hand-set bits, exactly like the tauri flow
//! (`set_focusable(true)` removes `WS_EX_NOACTIVATE`,
//! `set_ignore_cursor_events(false)` removes `WS_EX_TRANSPARENT`,
//! src-tauri/src/overlay_window.rs:143-152).
//!
//! The computation is pure, so the transition runs natively; the selftest
//! pins the same transition on real Win32.

use companion_overlay::window::hardened_ex_style;

/// The raw Win32 ex-style bits (winuser.h). `src/window.rs` pins these
/// against the windows-crate flags at compile time.
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;

/// What winit gives the overlay at creation: click-through plus layered, and
/// the hand-set TOOLWINDOW|NOACTIVATE from the first non-interactive mirror.
fn hardened_non_interactive() -> u32 {
    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
}

#[test]
fn the_interactive_transition_clears_transparent_and_noactivate() {
    // Move mode: clicks reach the panels and the window may take focus.
    // A stale NOACTIVATE would swallow the activation exactly when the user
    // starts a drag — the transition must clear both bits.
    let interactive = hardened_ex_style(hardened_non_interactive(), true);
    assert!(
        interactive & WS_EX_TRANSPARENT == 0,
        "interactive must clear WS_EX_TRANSPARENT"
    );
    assert!(
        interactive & WS_EX_NOACTIVATE == 0,
        "interactive must clear WS_EX_NOACTIVATE"
    );
    assert!(
        interactive & WS_EX_TOOLWINDOW != 0,
        "interactive keeps the window out of Alt-Tab"
    );
    // Bits the applier does not own pass through untouched.
    assert!(
        interactive & WS_EX_LAYERED != 0,
        "interactive must not rewrite foreign bits"
    );
}

#[test]
fn a_stale_noactivate_from_before_the_first_mirror_is_cleared_too() {
    // Regression: the first interactive mirror often arrives on a window
    // whose NOACTIVATE was set by an earlier non-interactive mirror. Only
    // clearing on the else-path would leave it set forever.
    let stale = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let interactive = hardened_ex_style(stale, true);
    assert!(
        interactive & WS_EX_NOACTIVATE == 0,
        "interactive clears a stale NOACTIVATE"
    );
}

#[test]
fn back_to_non_interactive_re_sets_both_bits() {
    let interactive = hardened_ex_style(hardened_non_interactive(), true);
    let hardened_again = hardened_ex_style(interactive, false);
    assert!(
        hardened_again & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE)
            == WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
        "leaving move mode re-hardens both bits"
    );
}

#[test]
fn an_untouched_window_hardens_in_one_step() {
    // The very first mirror on a bare window: both bits arrive in one write.
    let hardened = hardened_ex_style(0, false);
    assert_eq!(
        hardened,
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        "the non-interactive hardening sets exactly the owned bits"
    );
}
