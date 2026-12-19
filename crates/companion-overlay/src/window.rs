//! Win32 application of the host's `Window` messages.
//!
//! The hardened ex-style computation is pure and runs on every target so the
//! non-interactive → interactive transition is pinned natively; the Win32
//! calls are `#[cfg(windows)]` and only the Windows CI can run them —
//! `--selftest` proves them on real Win32.
//
//! The loadscreen viewport goes through the same applier with
//! [`loadscreen_message`]: it is always click-through.
//
//! One call of [`native::apply`] applies one mirrored `Window` message:
//! `SetWindowPos` onto the mirrored rect, show without activation or hide,
//! click-through per `interactive`, and afterwards the hand-set hardening
//! `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` plus the topmost re-assert. While
//! move mode makes the window interactive, BOTH hand-set bits come off —
//! `set_focusable(true)` clears `WS_EX_NOACTIVATE` and
//! `set_ignore_cursor_events(false)` clears `WS_EX_TRANSPARENT` — so clicks
//! reach the panels and the window can take focus.
//!
//! The applier owns the window's native state. It never sends egui viewport
//! commands for these changes: winit rewrites the whole `GWL_EXSTYLE` from
//! its own flags on every window change (winit 0.30 `window_state.rs`,
//! `apply_diff`), which would drop the hand-set bits, so the hardening runs
//! again right after every change.

use companion_ipc::protocol::session::WindowMessage;

/// Window title of the loadscreen viewport; the applier finds its HWND by it.
pub const LOADSCREEN_TITLE: &str = "LoL Companion Loadscreen";

/// Inner size of the loadscreen viewport when it is created, in points. It is
/// also the size the page model assumes until a frame has reported the real one.
pub(crate) const LOADSCREEN_INITIAL_SIZE: (f32, f32) = (1280.0, 720.0);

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
pub(crate) fn reduced_motion() -> bool {
    native::client_area_animation_off()
}

#[cfg(not(windows))]
pub(crate) fn reduced_motion() -> bool {
    false
}

/// The raw Win32 ex-style bits this applier owns (`winuser.h`). The windows
/// crate is a target-only dependency, and the hardened ex-style must be pure
/// so the transition is testable natively; the compile-time pins at the
/// bottom of this file keep the raw values from drifting off the real flags.
pub(crate) const WS_EX_TRANSPARENT_BIT: u32 = 0x0000_0020;
pub(crate) const WS_EX_TOOLWINDOW_BIT: u32 = 0x0000_0080;
pub(crate) const WS_EX_NOACTIVATE_BIT: u32 = 0x0800_0000;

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

#[cfg(any(windows, test))]
const WS_EX_LAYERED_BIT: u32 = 0x0008_0000;

#[cfg(any(windows, test))]
#[derive(Clone, Copy)]
struct Applied {
    command: WindowMessage,
    ex_style: u32,
}

#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
struct ApplyPlan {
    geometry_and_visibility: bool,
    style_and_layered: bool,
    ex_style: u32,
    topmost: bool,
}

#[cfg(any(windows, test))]
fn apply_plan(
    last: Option<&Applied>,
    command: &WindowMessage,
    current_exstyle: u32,
    actual: Option<(companion_ipc::protocol::message::WindowRect, bool)>,
    layered_ok: bool,
) -> ApplyPlan {
    let changed = last.is_none_or(|last| {
        last.command.rect != command.rect
            || last.command.visible != command.visible
            || last.command.interactive != command.interactive
    });
    // Preserve layering if an external style rewrite dropped it. Its applied
    // attributes are always COLORREF(0), alpha 255 and LWA_ALPHA.
    let layered = last.map_or(0, |last| last.ex_style & WS_EX_LAYERED_BIT);
    let ex_style = hardened_ex_style(current_exstyle, command.interactive) | layered;
    ApplyPlan {
        geometry_and_visibility: changed
            || actual
                .is_none_or(|(rect, visible)| rect != command.rect || visible != command.visible),
        style_and_layered: changed
            || !layered_ok
            || ex_style != current_exstyle
            || last.is_some_and(|last| {
                last.ex_style & WS_EX_LAYERED_BIT != current_exstyle & WS_EX_LAYERED_BIT
            }),
        ex_style,
        topmost: command.visible,
    }
}

/// The Win32 half. On other targets there is no named pipe and no window to
/// apply to; the pure computation above still compiles for its oracle.
#[cfg(windows)]
mod native {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};

    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetLayeredWindowAttributes, GetWindowLongPtrW, GetWindowRect, IsWindow,
        IsWindowVisible, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        SystemParametersInfoW, GWL_EXSTYLE, HWND_TOPMOST, LAYERED_WINDOW_ATTRIBUTES_FLAGS,
        LWA_ALPHA, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    use super::{WS_EX_NOACTIVATE_BIT, WS_EX_TOOLWINDOW_BIT, WS_EX_TRANSPARENT_BIT};
    use companion_ipc::protocol::session::WindowMessage;

    // The raw values are pinned against the windows-crate flags, so a typo
    // in the constants above fails the Windows build instead of hardening
    // the wrong bits at runtime.
    const _: () = assert!(WS_EX_TRANSPARENT.0 == WS_EX_TRANSPARENT_BIT);
    const _: () = assert!(WS_EX_TOOLWINDOW.0 == WS_EX_TOOLWINDOW_BIT);
    const _: () = assert!(WS_EX_NOACTIVATE.0 == WS_EX_NOACTIVATE_BIT);
    const _: () = assert!(WS_EX_LAYERED.0 == super::WS_EX_LAYERED_BIT);

    /// Applies one mirrored `Window` message to the window. Messages are full
    /// snapshots (rect, visibility, interactivity), so applying them in order
    /// is idempotent per field, and a dropped message between two mirrors
    /// costs nothing.
    ///
    /// The rect is physical pixels, the same space the host reads its anchor
    /// windows in; multi-monitor setups may carry negative coordinates.
    pub fn apply(hwnd: HWND, command: &WindowMessage) {
        static APPLIED: LazyLock<Mutex<HashMap<usize, super::Applied>>> =
            LazyLock::new(|| Mutex::new(HashMap::new()));
        let mut applied = APPLIED.lock().unwrap_or_else(|error| error.into_inner());
        let key = hwnd.0 as usize;
        // A recreated viewport must get its first full apply, not its old HWND's state.
        // SAFETY: a state query on a handle value by value; a handle that no
        // longer names a window only yields FALSE.
        applied.retain(|handle, _| unsafe {
            IsWindow(Some(HWND(*handle as *mut std::ffi::c_void))).as_bool()
        });
        // SAFETY: as above, a by-value state query.
        if !(unsafe { IsWindow(Some(hwnd)).as_bool() }) {
            return;
        }
        let current = ex_style(hwnd);
        let actual =
            // SAFETY: a by-value state query on the window handle.
            window_rect(hwnd).map(|rect| (rect, unsafe { IsWindowVisible(hwnd).as_bool() }));
        // The cache cannot vouch for the layered attributes: a recreated viewport
        // may reuse the old HWND value, and other code can reset the attributes.
        // A layered window without them shows only stale frames, so read the
        // real state on every apply (one cheap call, no allocation).
        let layered_ok = current & WS_EX_LAYERED.0 == 0 || {
            let mut alpha = 0u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            // SAFETY: `alpha` and `flags` are live locals the call writes once;
            // the colour key is not requested.
            unsafe { GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)) }
                .is_ok()
                && flags.contains(LWA_ALPHA)
                && alpha == 255
        };
        let plan = super::apply_plan(applied.get(&key), command, current, actual, layered_ok);
        let rect = &command.rect;
        let mut succeeded = true;
        // SAFETY: every call takes `hwnd` and plain values by value (style
        // bits, flags, the HWND_TOPMOST sentinel); none takes a pointer. A
        // window destroyed meanwhile only makes the calls fail, which the
        // `succeeded` flag records for a retry.
        unsafe {
            if plan.geometry_and_visibility {
                succeeded &= SetWindowPos(
                    hwnd,
                    None,
                    rect.x,
                    rect.y,
                    rect.width as i32,
                    rect.height as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
                .is_ok();
                // Never activate the overlay while mirroring visibility.
                let _ = ShowWindow(
                    hwnd,
                    if command.visible {
                        SW_SHOWNOACTIVATE
                    } else {
                        SW_HIDE
                    },
                );
            }
            if plan.style_and_layered {
                if plan.ex_style != current {
                    let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, plan.ex_style as isize);
                }
                // Alpha 255 keeps DWM composing new OpenGL frames, retaining per-pixel alpha.
                if plan.ex_style & WS_EX_LAYERED.0 != 0 {
                    succeeded &=
                        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA).is_ok();
                }
                succeeded &= GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 == plan.ex_style;
            }
            // League can reassert its own topmost window even when nothing else changed.
            if plan.topmost {
                succeeded &= SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
                .is_ok();
            }
        }
        if succeeded {
            applied.insert(
                key,
                super::Applied {
                    command: *command,
                    ex_style: plan.ex_style,
                },
            );
        } else {
            // A failed native mutation must be retried on the next snapshot.
            applied.remove(&key);
        }
    }

    /// The window's current extended style bits.
    pub fn ex_style(hwnd: HWND) -> u32 {
        // SAFETY: a by-value query; a stale handle reads as 0.
        unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
    }

    /// The window's rect in physical pixels, as [`apply`] reads it.
    pub fn window_rect(hwnd: HWND) -> Option<companion_ipc::protocol::message::WindowRect> {
        let mut rect = RECT::default();
        // SAFETY: `rect` is a live RECT local the call writes once.
        unsafe { GetWindowRect(hwnd, &mut rect) }.ok().map(|()| {
            companion_ipc::protocol::message::WindowRect {
                x: rect.left,
                y: rect.top,
                width: (rect.right - rect.left) as u32,
                height: (rect.bottom - rect.top) as u32,
            }
        })
    }

    /// `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)`: `true` when the
    /// user switched animations off. A failed query reads as "animations on".
    pub fn client_area_animation_off() -> bool {
        let mut enabled: i32 = 1;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL (an i32) through
        // `pvParam`, which points at `enabled`, a live i32 local.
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
        // SAFETY: a by-value state query; a stale handle yields FALSE.
        unsafe { IsWindowVisible(hwnd).as_bool() }
    }

    /// Finds a top-level window by its title. winit owns the HWND and egui
    /// does not expose it, and the selftest already pins `FindWindowW` as the
    /// way to anchor an eframe window. `None` while the window does not exist
    /// yet.
    pub fn hwnd_by_title(title: &str) -> Option<HWND> {
        let wide = HSTRING::from(title);
        // SAFETY: `wide` is a NUL-terminated HSTRING that outlives the call;
        // the null class name matches any class.
        unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) }
            .ok()
            .filter(|hwnd| !hwnd.0.is_null())
    }
}

#[cfg(windows)]
pub use native::{apply, ex_style, hwnd_by_title, is_visible, window_rect};

#[cfg(test)]
mod tests {
    use super::*;
    use companion_ipc::protocol::message::{WindowRect, WindowTarget};

    fn command(visible: bool) -> WindowMessage {
        WindowMessage {
            target: WindowTarget::Overlay,
            visible,
            rect: WindowRect {
                x: -100,
                y: 20,
                width: 800,
                height: 600,
            },
            interactive: false,
        }
    }

    fn applied(command: WindowMessage) -> Applied {
        Applied {
            command,
            ex_style: hardened_ex_style(WS_EX_LAYERED_BIT, command.interactive),
        }
    }

    #[test]
    fn first_apply_is_full() {
        let plan = apply_plan(
            None,
            &command(true),
            WS_EX_LAYERED_BIT,
            Some((command(true).rect, true)),
            true,
        );
        assert!(plan.geometry_and_visibility);
        assert!(plan.style_and_layered);
        assert!(plan.topmost);
    }

    #[test]
    fn identical_visible_apply_only_reasserts_topmost() {
        let last = applied(command(true));
        assert_eq!(
            apply_plan(
                Some(&last),
                &last.command,
                last.ex_style,
                Some((last.command.rect, last.command.visible)),
                true
            ),
            ApplyPlan {
                geometry_and_visibility: false,
                style_and_layered: false,
                ex_style: last.ex_style,
                topmost: true,
            }
        );
    }

    #[test]
    fn identical_hidden_apply_does_nothing() {
        let last = applied(command(false));
        assert_eq!(
            apply_plan(
                Some(&last),
                &last.command,
                last.ex_style,
                Some((last.command.rect, last.command.visible)),
                true
            ),
            ApplyPlan {
                geometry_and_visibility: false,
                style_and_layered: false,
                ex_style: last.ex_style,
                topmost: false,
            }
        );
    }

    #[test]
    fn changed_rect_visibility_or_interactivity_requires_full_apply() {
        let last = applied(command(true));
        let mut moved = last.command;
        moved.rect.x += 1;
        let mut resized = last.command;
        resized.rect.width += 1;
        let hidden = WindowMessage {
            visible: false,
            ..last.command
        };
        let interactive = WindowMessage {
            interactive: true,
            ..last.command
        };
        for next in [moved, resized, hidden, interactive] {
            let plan = apply_plan(
                Some(&last),
                &next,
                last.ex_style,
                Some((last.command.rect, last.command.visible)),
                true,
            );
            assert!(plan.geometry_and_visibility);
            assert!(plan.style_and_layered);
            assert_eq!(plan.topmost, next.visible);
        }
    }

    #[test]
    fn external_resize_or_show_is_healed_without_reapplying_styles() {
        let last = applied(command(false));
        let mut moved = last.command.rect;
        moved.x -= 100;
        for actual in [Some((moved, false)), Some((last.command.rect, true)), None] {
            let plan = apply_plan(Some(&last), &last.command, last.ex_style, actual, true);
            assert!(plan.geometry_and_visibility);
            assert!(!plan.style_and_layered);
            assert!(!plan.topmost);
        }
    }

    #[test]
    fn lost_hardening_or_layering_repairs_style_without_moving() {
        let last = applied(command(true));
        for bit in [
            WS_EX_TOOLWINDOW_BIT,
            WS_EX_NOACTIVATE_BIT,
            WS_EX_TRANSPARENT_BIT,
            WS_EX_LAYERED_BIT,
        ] {
            let plan = apply_plan(
                Some(&last),
                &last.command,
                last.ex_style & !bit,
                Some((last.command.rect, last.command.visible)),
                true,
            );
            assert!(!plan.geometry_and_visibility);
            assert!(plan.style_and_layered);
            assert!(plan.topmost);
            assert_eq!(plan.ex_style, last.ex_style);
        }
    }

    #[test]
    fn unverified_layered_attributes_force_reapply_despite_cached_state() {
        let last = applied(command(true));
        let plan = apply_plan(
            Some(&last),
            &last.command,
            last.ex_style,
            Some((last.command.rect, last.command.visible)),
            false,
        );
        assert!(!plan.geometry_and_visibility);
        assert!(plan.style_and_layered);
        assert_eq!(plan.ex_style, last.ex_style);
    }

    #[test]
    fn unexpected_focus_bits_are_cleared_in_move_mode() {
        let last = applied(WindowMessage {
            interactive: true,
            ..command(true)
        });
        let current = last.ex_style | WS_EX_NOACTIVATE_BIT | WS_EX_TRANSPARENT_BIT;
        let plan = apply_plan(
            Some(&last),
            &last.command,
            current,
            Some((last.command.rect, last.command.visible)),
            true,
        );
        assert!(!plan.geometry_and_visibility);
        assert!(plan.style_and_layered);
        assert_eq!(plan.ex_style, last.ex_style);
    }

    #[test]
    fn unrelated_style_bits_are_preserved_without_reapplying() {
        let last = applied(command(true));
        let current = last.ex_style | 0x0000_0008;
        let plan = apply_plan(
            Some(&last),
            &last.command,
            current,
            Some((last.command.rect, last.command.visible)),
            true,
        );
        assert!(!plan.geometry_and_visibility);
        assert!(!plan.style_and_layered);
        assert_eq!(plan.ex_style, current);
        assert!(plan.topmost);
    }
}
