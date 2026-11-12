//! Win32 application of the host's `Window` messages (ticket 27, step 1).
//!
//! One call of [`apply`] is the minimal rebuild of what `src-tauri` does to
//! its overlay windows today (`win_overlay.rs:300-340`, `overlay_window.rs`):
//! `SetWindowPos` onto the mirrored rect, show without activation or hide,
//! click-through per `interactive`, and afterwards the hand-set hardening
//! `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` plus the topmost re-assert. While
//! move mode makes the window interactive, `WS_EX_NOACTIVATE` stays off —
//! `set_focusable(true)` clears it there too — and `WS_EX_TRANSPARENT` comes
//! off so clicks reach the panels.
//!
//! The applier owns the window's native state. It never sends egui viewport
//! commands for these changes: winit rewrites the whole `GWL_EXSTYLE` from
//! its own flags on every window change (winit 0.30 `window_state.rs`,
//! `apply_diff`), which would drop the hand-set bits, so the hardening runs
//! again right after every change — the same reason `reassert_hardening`
//! exists in `src-tauri`.
//!
//! Everything here is `#[cfg(windows)]` and only the Windows CI can run it;
//! `--selftest` proves it on real Win32 ("Offen bis Push").

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowLongPtrW, IsWindowVisible, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

use companion_ipc::protocol::session::WindowMessage;

/// Applies one mirrored `Window` message to the window. Messages are full
/// snapshots (rect, visibility, interactivity), so applying them in order is
/// idempotent per field, and a dropped message between two mirrors costs
/// nothing.
///
/// The rect is physical pixels, the same space the host reads its anchor
/// windows in; multi-monitor setups may carry negative coordinates.
pub fn apply(hwnd: HWND, command: &WindowMessage) {
    let rect = &command.rect;
    // Geometry first (win_overlay.rs mirrors position and size in one step).
    // NOZORDER keeps the stacking alone — the topmost re-assert below owns
    // it — and NOACTIVATE keeps the game's focus untouched.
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
    // Show without stealing focus, or hide. Never SW_SHOW: the overlay must
    // not take focus from the game (win_overlay.rs uses SW_SHOWNOACTIVATE
    // for the same reason).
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
    // Click-through follows `interactive`, then the hand-set hardening bits.
    // This is the `WS_EX_TOOLWINDOW` rebuild of `harden_overlay_window`
    // (win_overlay.rs:315-339), with NOACTIVATE per `set_focusable`.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let mut wanted = current;
        if command.interactive {
            wanted &= !WS_EX_TRANSPARENT.0;
        } else {
            wanted |= WS_EX_TRANSPARENT.0;
        }
        wanted |= WS_EX_TOOLWINDOW.0;
        if !command.interactive {
            wanted |= WS_EX_NOACTIVATE.0;
        }
        if wanted != current {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as isize);
        }
        // Topmost re-assert: the game render window makes itself topmost and
        // would otherwise cover the overlay (overlay_window.rs:
        // assert_overlay_on_top). SWP_NOACTIVATE always, like the original.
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

/// Whether the window is currently visible, the check the selftest pins.
pub fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() }
}

/// Finds a top-level window by its title. winit owns the HWND and egui does
/// not expose it, and the selftest already pins `FindWindowW` as the way to
/// anchor an eframe window. `None` while the window does not exist yet.
pub fn hwnd_by_title(title: &str) -> Option<HWND> {
    let wide = HSTRING::from(title);
    unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) }
        .ok()
        .filter(|hwnd| !hwnd.0.is_null())
}
