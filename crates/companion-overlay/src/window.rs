//! Win32 application of the host's `Window` messages (ticket 27, step 1).
//!
//! The hardened ex-style computation is pure and runs on every target so the
//! non-interactive → interactive transition is pinned natively; the Win32
//! calls are `#[cfg(windows)]` and only the Windows CI can run them —
//! `--selftest` proves them on real Win32 ("Offen bis Push").
//!
//! The loadscreen viewport goes through the same applier with
//! [`loadscreen_message`]: it is always click-through.
//!
//! One call of [`native::apply`] is the minimal rebuild of what `src-tauri`
//! does to its overlay windows today (`win_overlay.rs:300-340`,
//! `overlay_window.rs`): `SetWindowPos` onto the mirrored rect, show without
//! activation or hide, click-through per `interactive`, and afterwards the
//! hand-set hardening `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` plus the topmost
//! re-assert. While move mode makes the window interactive, BOTH hand-set
//! bits come off — `set_focusable(true)` clears `WS_EX_NOACTIVATE` and
//! `set_ignore_cursor_events(false)` clears `WS_EX_TRANSPARENT`
//! (src-tauri/src/overlay_window.rs:143-152) — so clicks reach the panels and
//! the window can take focus.
//!
//! The applier owns the window's native state. It never sends egui viewport
//! commands for these changes: winit rewrites the whole `GWL_EXSTYLE` from
//! its own flags on every window change (winit 0.30 `window_state.rs`,
//! `apply_diff`), which would drop the hand-set bits, so the hardening runs
//! again right after every change — the same reason `reassert_hardening`
//! exists in `src-tauri`.

use companion_ipc::protocol::session::WindowMessage;

/// Window title of the loadscreen viewport; the applier finds its HWND by it.
pub const LOADSCREEN_TITLE: &str = "LoL Companion Loadscreen";

/// Inner size of the loadscreen viewport when it is created, in points. It is
/// also the size the page model assumes until a frame has reported the real one.
pub const LOADSCREEN_INITIAL_SIZE: (f32, f32) = (1280.0, 720.0);

/// The `Window` message the loadscreen window applies. The loadscreen never
/// takes input, so whatever interactivity the host mirrored (it follows the
/// overlay's move mode) is dropped: the window stays click-through and never
/// takes focus away from the game.
pub fn loadscreen_message(message: &WindowMessage) -> WindowMessage {
    WindowMessage {
        interactive: false,
        ..*message
    }
}

/// Whether the system asks for reduced motion: the "show animations in
/// Windows" switch (`SPI_GETCLIENTAREAANIMATION`) is off. The page maps the
/// same preference through `prefers-reduced-motion: reduce`. Other targets have
/// no such switch; there motion stays on.
#[cfg(windows)]
pub fn reduced_motion() -> bool {
    native::client_area_animation_off()
}

#[cfg(not(windows))]
pub fn reduced_motion() -> bool {
    false
}

/// The raw Win32 ex-style bits this applier owns (`winuser.h`). The windows
/// crate is a target-only dependency, and the hardened ex-style must be pure
/// so the transition is testable natively; the compile-time pins at the
/// bottom of this file keep the raw values from drifting off the real flags.
pub const WS_EX_TRANSPARENT_BIT: u32 = 0x0000_0020;
pub const WS_EX_TOOLWINDOW_BIT: u32 = 0x0000_0080;
pub const WS_EX_NOACTIVATE_BIT: u32 = 0x0800_0000;

/// The hardened `GWL_EXSTYLE` for one mirrored `Window` message, computed
/// from the current style. Pure: same inputs, same bits.
///
/// - Non-interactive (the default overlay): `WS_EX_TRANSPARENT` and
///   `WS_EX_NOACTIVATE` are always re-set — even if a previous interactive
///   window left them cleared.
/// - Interactive (move mode): both bits are always CLEARED, whatever they
///   were — a stale `WS_EX_NOACTIVATE` from an earlier non-interactive
///   mirror would otherwise swallow the activation exactly when the user
///   starts a drag.
/// - `WS_EX_TOOLWINDOW` is hand-set in both modes (out of Alt-Tab), and
///   every bit the applier does not own passes through untouched.
pub fn hardened_ex_style(current: u32, interactive: bool) -> u32 {
    let owned = WS_EX_TRANSPARENT_BIT | WS_EX_NOACTIVATE_BIT;
    let focus_bits = if interactive {
        current & !owned
    } else {
        current | owned
    };
    focus_bits | WS_EX_TOOLWINDOW_BIT
}

/// The Win32 half. On other targets there is no named pipe and no window to
/// apply to; the pure computation above still compiles for its oracle.
#[cfg(windows)]
mod native {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HWND};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongPtrW, IsWindowVisible, SetLayeredWindowAttributes,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, GWL_EXSTYLE,
        HWND_TOPMOST, LWA_ALPHA, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    use super::{
        hardened_ex_style, WS_EX_NOACTIVATE_BIT, WS_EX_TOOLWINDOW_BIT, WS_EX_TRANSPARENT_BIT,
    };
    use companion_ipc::protocol::session::WindowMessage;

    // The raw values are pinned against the windows-crate flags, so a typo
    // in the constants above fails the Windows build instead of hardening
    // the wrong bits at runtime.
    const _: () = assert!(WS_EX_TRANSPARENT.0 == WS_EX_TRANSPARENT_BIT);
    const _: () = assert!(WS_EX_TOOLWINDOW.0 == WS_EX_TOOLWINDOW_BIT);
    const _: () = assert!(WS_EX_NOACTIVATE.0 == WS_EX_NOACTIVATE_BIT);

    /// Applies one mirrored `Window` message to the window. Messages are full
    /// snapshots (rect, visibility, interactivity), so applying them in order
    /// is idempotent per field, and a dropped message between two mirrors
    /// costs nothing.
    ///
    /// The rect is physical pixels, the same space the host reads its anchor
    /// windows in; multi-monitor setups may carry negative coordinates.
    pub fn apply(hwnd: HWND, command: &WindowMessage) {
        let rect = &command.rect;
        // Geometry first (win_overlay.rs mirrors position and size in one
        // step). NOZORDER keeps the stacking alone — the topmost re-assert
        // below owns it — and NOACTIVATE keeps the game's focus untouched.
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                rect.x,
                rect.y,
                rect.width as i32,
                rect.height as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        // Show without stealing focus, or hide. Never SW_SHOW: the overlay
        // must not take focus from the game (win_overlay.rs uses
        // SW_SHOWNOACTIVATE for the same reason).
        unsafe {
            let _ = ShowWindow(
                hwnd,
                if command.visible {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_HIDE
                },
            );
        }
        // Click-through and focus follow `interactive` — the pure computation
        // owns the two bits exactly like `set_focusable` +
        // `set_ignore_cursor_events` do in the tauri flow — then the
        // `WS_EX_TOOLWINDOW` rebuild of `harden_overlay_window`
        // (win_overlay.rs:315-339).
        unsafe {
            let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let wanted = hardened_ex_style(current, command.interactive);
            if wanted != current {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as isize);
            }
            // winit's click-through makes the window layered (WS_EX_LAYERED with
            // WS_EX_TRANSPARENT). A layered window without attributes is composed
            // only from the frame it holds when it is shown or moved; every later
            // OpenGL frame stays off screen (measured in game: the screen kept an
            // old move-mode frame while the window held the current one).
            // Alpha 255 makes DWM compose each frame; per-pixel alpha is kept.
            if wanted & WS_EX_LAYERED.0 != 0 {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
            // Topmost re-assert: the game render window makes itself topmost
            // and would otherwise cover the overlay (overlay_window.rs:
            // assert_overlay_on_top). SWP_NOACTIVATE always, like the
            // original.
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    /// `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)`: `true` when the
    /// user switched animations off. A failed query reads as "animations on".
    pub fn client_area_animation_off() -> bool {
        let mut enabled: i32 = 1;
        let queried = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut enabled as *mut i32).cast::<std::ffi::c_void>()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        queried.is_ok() && enabled == 0
    }

    /// Whether the window is currently visible, the check the selftest pins.
    pub fn is_visible(hwnd: HWND) -> bool {
        unsafe { IsWindowVisible(hwnd).as_bool() }
    }

    /// Finds a top-level window by its title. winit owns the HWND and egui
    /// does not expose it, and the selftest already pins `FindWindowW` as the
    /// way to anchor an eframe window. `None` while the window does not exist
    /// yet.
    pub fn hwnd_by_title(title: &str) -> Option<HWND> {
        let wide = HSTRING::from(title);
        unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) }
            .ok()
            .filter(|hwnd| !hwnd.0.is_null())
    }
}

#[cfg(windows)]
pub use native::{apply, hwnd_by_title, is_visible};
