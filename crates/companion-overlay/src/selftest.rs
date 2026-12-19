//! Windows selftest for the overlay window mechanics (`--selftest`).
//!
//! Proves on real Win32: the ex-style flags
//! (LAYERED, TRANSPARENT, TOPMOST plus the hand-set TOOLWINDOW|NOACTIVATE
//! hardening), click-through toggling via `ViewportCommand::MousePassthrough`,
//! desktop transparency through a `BitBlt` capture, and a second viewport
//! with its own HWND. The `Window`-message phases follow: simulated
//! mirrors drive `window::apply` and the check then pins rect, visibility and
//! ex-styles on real Win32, with and without interactivity. The loadscreen
//! phases follow: the real `LoadscreenWindow` viewport is opened late, the
//! host's message waits for it through the pending-apply retry, and the
//! checks pin the hidden start, the rect,
//! show and hide without activation, and click-through that survives
//! `interactive: true`. Prints a JSON
//! report and exits 0 on success, 1 on failure. The Linux build machine only
//! cross-compiles this (elsewhere `--selftest` prints that it requires
//! Windows); the Windows CI runs `lol-companion.exe overlay --selftest` with
//! both renderers.
//!
//! The report names the renderer that actually ran and whether it can deliver
//! per-pixel alpha. Only `glow` can; `wgpu`'s HWND surface is a DXGI flip swap
//! chain that advertises `CompositeAlphaMode::Opaque` only, so the
//! `edge_magenta` probe is printed as `"supported": false` there and not
//! required, while every other check holds for both. Exit 0 therefore means
//! "everything this renderer promises holds" — the same run is green on the
//! GPU-less CI with `--renderer wgpu`.

/// The selftest window's title in the string form `window::hwnd_by_title`
/// takes: one literal feeds every viewport builder and probe below, so the
/// two cannot drift apart.
#[cfg(windows)]
const OVERLAY_TITLE_NAME: &str = "Companion Selftest Overlay";

pub fn run(renderer: crate::cli::RendererChoice) -> i32 {
    imp::run(renderer)
}

/// Non-Windows: the checks are Win32 checks, so there is nothing to probe.
#[cfg(not(windows))]
mod imp {
    pub fn run(_renderer: crate::cli::RendererChoice) -> i32 {
        println!("selftest requires Windows");
        0
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use eframe::egui;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
        DeleteObject, GetDC, GetDIBits, GetPixel, ReleaseDC, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow,
        GetLayeredWindowAttributes, GetWindowLongPtrW, RegisterClassW, SetForegroundWindow,
        SetWindowLongPtrW, ShowWindow, GWLP_HINSTANCE, GWL_EXSTYLE, HCURSOR, HICON,
        LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE, WNDCLASSW,
        WNDCLASS_STYLES, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };

    use crate::panels::loadscreen::LoadscreenWindow;
    use crate::store::OverlayState;
    use crate::theme::Theme;
    use crate::window::{self, ex_style, LOADSCREEN_TITLE};
    use companion_ipc::protocol::session::WindowMessage;
    use companion_ipc::protocol::{WindowRect, WindowTarget};

    use super::OVERLAY_TITLE_NAME;
    use crate::cli::RendererChoice;
    /// The deferred placeholder's title in the string form
    /// `window::hwnd_by_title` takes: one literal feeds both the viewport
    /// builder and the probe, so the two cannot drift apart.
    const SECOND_TITLE: &str = "Companion Selftest Loadscreen";

    /// Frames the loadscreen phase waits for the viewport's HWND; the 60th
    /// frame without one ends the run with the checks still false.
    const LOADSCREEN_OPEN_FRAMES: u32 = 60;

    /// How much larger than the overlay the magenta helper is, on every side.
    /// The probe reads one pixel of it outside the overlay's rect, where only
    /// the helper can be: that pixel proves the helper is painted and placed as
    /// expected, so a non-magenta pixel at the overlay's edge means the overlay
    /// composited opaquely, not that the helper is missing.
    const HELPER_MARGIN: i32 = 24;

    /// Rects of the loadscreen phases (physical pixels, 100% display scale
    /// like the overlay phases).
    const LOADSCREEN_SHOWN: WindowRect = WindowRect {
        x: 160,
        y: 160,
        width: 640,
        height: 360,
    };
    const LOADSCREEN_HIDDEN: WindowRect = WindowRect {
        x: 200,
        y: 180,
        width: 480,
        height: 270,
    };
    /// The rect both window phases show the overlay at.
    const SHOW_RECT: WindowRect = WindowRect {
        x: 120,
        y: 120,
        width: 280,
        height: 180,
    };

    /// All checks of the style, passthrough and window-apply phases.
    /// Every field must hold for the selftest to exit 0; `edge_magenta`
    /// is the one exception, required only where the renderer can deliver
    /// alpha (see `all_ok`).
    #[derive(Clone, Copy, Default)]
    struct Checks {
        layered: bool,
        transparent: bool,
        topmost: bool,
        toolwindow: bool,
        noactivate: bool,
        passthrough_off_clears: bool,
        passthrough_on_sets: bool,
        center_green: bool,
        edge_magenta: bool,
        focus_attempted: bool,
        focus_kept_on_show: Option<bool>,
        focus_skip_reason: Option<&'static str>,
        second_viewport: bool,
        // One simulated `Window` message per phase, checked on real Win32
        // (rect, visibility and ex-styles).
        window_rect_while_hidden: bool,
        window_hidden: bool,
        window_rect: bool,
        window_shown: bool,
        window_hardened: bool,
        // A layered window without attributes shows only stale frames.
        window_layered_alpha: bool,
        window_interactive: bool,
        // The live root starts hidden and an external show (eframe's
        // first-paint show) is reconciled back to the wanted state.
        window_hidden_start: bool,
        window_reassert: bool,
        // The loadscreen viewport, one check per property.
        loadscreen_deferred: bool,
        loadscreen_hidden_start: bool,
        loadscreen_applied: bool,
        loadscreen_rect: bool,
        loadscreen_shown: bool,
        loadscreen_click_through: bool,
        loadscreen_inactive: bool,
        loadscreen_hidden: bool,
        loadscreen_rect_while_hidden: bool,
        loadscreen_click_through_hidden: bool,
        loadscreen_reshown: bool,
        loadscreen_click_through_reshown: bool,
    }

    impl Checks {
        /// Every check this run has to hold. `edge_magenta` proves per-pixel
        /// alpha, which only glow gets from Windows: wgpu's HWND surface
        /// advertises `CompositeAlphaMode::Opaque` only, so the probe is
        /// reported as unsupported there instead of failing the run.
        fn all_ok(self, alpha_supported: bool) -> bool {
            self.layered
                && self.transparent
                && self.topmost
                && self.toolwindow
                && self.noactivate
                && self.passthrough_off_clears
                && self.passthrough_on_sets
                && self.center_green
                && (!alpha_supported || self.edge_magenta)
                && self.focus_attempted
                && self.focus_kept_on_show.unwrap_or(true)
                && self.second_viewport
                && self.window_rect_while_hidden
                && self.window_hidden
                && self.window_rect
                && self.window_shown
                && self.window_hardened
                && self.window_layered_alpha
                && self.window_interactive
                && self.window_hidden_start
                && self.window_reassert
                && self.loadscreen_deferred
                && self.loadscreen_hidden_start
                && self.loadscreen_applied
                && self.loadscreen_rect
                && self.loadscreen_shown
                && self.loadscreen_click_through
                && self.loadscreen_inactive
                && self.loadscreen_hidden
                && self.loadscreen_rect_while_hidden
                && self.loadscreen_click_through_hidden
                && self.loadscreen_reshown
                && self.loadscreen_click_through_reshown
        }
    }

    /// Frame-driven state machine: viewport commands are applied by eframe
    /// after the current frame returns, so every step waits a few rendered
    /// frames (`settle`) before reading the resulting window state.
    #[derive(Clone, Copy, PartialEq)]
    enum Phase {
        /// 3a/3c: locate the overlay, create the helper, check and harden
        /// styles, then send MousePassthrough(false).
        Init,
        /// 3d: TRANSPARENT must be gone, then send MousePassthrough(true).
        PassthroughOff,
        /// 3d: TRANSPARENT must be back.
        PassthroughOn,
        /// 3e: let three fully rendered frames pass before the capture.
        Settle(u32),
        /// 3e/3f: BitBlt the desktop, then ask for the second viewport (which
        /// `ui` then requests in every pass until the check below ran).
        Capture,
        /// 3f: verify the second viewport has its own HWND, finish.
        SecondViewport,
        /// 27: a simulated `Window` message with visible=false must hide the
        /// window and still set its rect.
        WindowHide,
        /// 27: visible=false → true shows the window without activation and
        /// the non-interactive ex-styles must all be set.
        WindowShow,
        /// 27: interactive=true clears TRANSPARENT and NOACTIVATE, keeps
        /// TOOLWINDOW and TOPMOST.
        WindowInteractive,
        /// Evaluates the interactive-phase check.
        WindowFinalCheck,
        /// The production reconciliation: an external show over a hidden
        /// window (what eframe's first-paint show does) must end hidden.
        WindowReassert,
        /// The host's `Window` message for the loadscreen arrives before its
        /// viewport exists and must stay pending.
        LoadscreenPending,
        /// The viewport is shown every frame; the first frame that finds its
        /// HWND checks the hidden start and applies the pending message.
        LoadscreenOpen,
        /// Rect, visibility, click-through and focus after the message; then a
        /// hide message.
        LoadscreenShown,
        /// Hidden but moved, still click-through; then a show message.
        LoadscreenHidden,
        /// Shown again without activation, still click-through, finish.
        LoadscreenReshown,
        Done,
    }

    /// One deferred ex-style/rect check, run two frames after the `Window`
    /// message it probes landed.
    type WindowCheck = Box<dyn FnOnce(&mut Checks, HWND)>;

    /// Non-check evidence for a failed transparency probe: the raw colours the
    /// probe read and the rects of the overlay and the helper. A black
    /// `edge_rgb` next to a magenta `beside_rgb` means the renderer composited
    /// the overlay opaquely; a non-magenta `beside_rgb` means the helper itself
    /// is not painted where the probe expects it.
    #[derive(Clone, Copy, Default)]
    struct Evidence {
        edge_rgb: [u8; 3],
        beside_rgb: [u8; 3],
        overlay_rect: Option<(i32, i32, u32, u32)>,
        helper_rect: Option<(i32, i32, u32, u32)>,
    }

    struct SelftestApp {
        checks: Arc<Mutex<Checks>>,
        phase: Phase,
        settle: u32,
        retries: u32,
        overlay_hwnd: Option<HWND>,
        helper_hwnd: Option<HWND>,
        previous_foreground: Option<HWND>,
        pending_check: Option<WindowCheck>,
        loadscreen: Option<LoadscreenWindow>,
        loadscreen_state: OverlayState,
        theme: Theme,
        loadscreen_pending: Option<WindowMessage>,
        loadscreen_hwnd: Option<HWND>,
        /// Set when the deferred placeholder must exist: it is requested in
        /// every pass from the capture until the check has read its HWND.
        second_viewport: bool,
        /// What the capture read and where the two probe windows were; printed
        /// but not checked.
        evidence: Arc<Mutex<Evidence>>,
    }

    impl SelftestApp {
        fn new(checks: Arc<Mutex<Checks>>, evidence: Arc<Mutex<Evidence>>) -> Self {
            Self {
                checks,
                phase: Phase::Init,
                settle: 0,
                retries: 0,
                overlay_hwnd: None,
                helper_hwnd: None,
                previous_foreground: {
                    // SAFETY: a parameterless query of the foreground window.
                    let hwnd = unsafe { GetForegroundWindow() };
                    (!hwnd.0.is_null()).then_some(hwnd)
                },
                pending_check: None,
                loadscreen: None,
                loadscreen_state: OverlayState::new(),
                theme: Theme::overlay(),
                loadscreen_pending: None,
                loadscreen_hwnd: None,
                second_viewport: false,
                evidence,
            }
        }

        fn lock_checks(&self) -> std::sync::MutexGuard<'_, Checks> {
            self.checks.lock().expect("checks mutex poisoned")
        }

        fn lock_evidence(&self) -> std::sync::MutexGuard<'_, Evidence> {
            self.evidence.lock().expect("evidence mutex poisoned")
        }

        /// 3b: the selftest scene — one opaque green rectangle in the middle,
        /// everything else fully transparent. Painted directly into the root
        /// Ui (eframe 0.37 gives it no margin or background).
        fn draw_scene(&self, ui: &mut egui::Ui) {
            let area = ui.available_rect_before_wrap();
            let rect = egui::Rect::from_center_size(area.center(), area.size() * 0.34);
            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_rgb(0x00, 0xFF, 0x00));
        }

        fn set_phase(&mut self, phase: Phase, settle: u32) {
            self.phase = phase;
            self.settle = settle;
        }

        fn step_init(&mut self, ctx: &egui::Context) {
            // Retry a few frames in case the native window is not registered
            // yet; give up and report failure after roughly a second.
            let Some(hwnd) = window::hwnd_by_title(OVERLAY_TITLE_NAME) else {
                self.retries += 1;
                if self.retries > 20 {
                    self.set_phase(Phase::Done, 0);
                }
                return;
            };
            self.overlay_hwnd = Some(hwnd);

            // The guard borrows only the field: the helper window is assigned
            // while it is held.
            let mut checks = self.checks.lock().expect("checks mutex poisoned");
            // 3c, first half: builder set transparent + passthrough +
            // always-on-top, so the window must carry all three bits.
            let style = ex_style(hwnd);
            checks.layered = style & WS_EX_LAYERED.0 != 0;
            checks.transparent = style & WS_EX_TRANSPARENT.0 != 0;
            checks.topmost = style & WS_EX_TOPMOST.0 != 0;
            // 3c, second half: hand-set the bits the real app reasserts after
            // every window change (minimal rebuild of the win_overlay.rs
            // hardening). winit owns the ex-style and rewrites it on window
            // changes, so the checked window state — not who wrote it last —
            // is what the check pins down.
            let manual = (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize;
            // SAFETY: the handle and the style bits are passed by value; no
            // pointer is involved, and a stale handle only makes the call fail.
            unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style as isize | manual) };
            let style = ex_style(hwnd);
            checks.toolwindow = style & WS_EX_TOOLWINDOW.0 != 0;
            checks.noactivate = style & WS_EX_NOACTIVATE.0 != 0;

            // 3a: opaque magenta helper under the overlay. Created after the
            // overlay so its HINSTANCE can be borrowed from the overlay HWND
            // (saves the LibraryLoader feature); without always-on-top it
            // stays under the overlay, so transparent pixels show it. The
            // helper takes the overlay's OWN rect: `capture_pixel_checks`
            // samples the rect `GetWindowRect` reports for the overlay, and
            // winit applies the requested position itself
            // (winit-0.30.13 window.rs:1283, `on_create` →
            // `set_outer_position`), so a cover built from that rect is
            // guaranteed to sit under the sampled pixel.
            let overlay_rect = window::window_rect(hwnd);
            if let (Some(rect), Ok(hinstance)) = (overlay_rect, helper_hinstance(hwnd)) {
                self.helper_hwnd = create_helper_window(
                    hinstance,
                    rect.x - HELPER_MARGIN,
                    rect.y - HELPER_MARGIN,
                    rect.width + 2 * HELPER_MARGIN as u32,
                    rect.height + 2 * HELPER_MARGIN as u32,
                )
                .ok();
            }
            drop(checks);

            // The live window starts hidden (the startup fix under test); the
            // style, transparency and capture phases need it painted, so ask
            // for the show explicitly — applied after this frame, exactly when
            // eframe's own first-paint show would fire anyway.
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));

            // 3d, first half: click-through off. The builder starts the window
            // with passthrough on, so this is the only thing that can clear
            // WS_EX_TRANSPARENT before the next phase reads it. The command is
            // applied after this frame returns (egui-winit turns it into
            // `Window::set_cursor_hittest(true)` and winit clears
            // `IGNORE_CURSOR_EVENT`, which drops WS_EX_TRANSPARENT|WS_EX_LAYERED
            // in `window_state.rs:301`).
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(false));
            self.set_phase(Phase::PassthroughOff, 2);
        }

        fn step_passthrough_off(&mut self, ctx: &egui::Context) {
            if let Some(hwnd) = self.overlay_hwnd {
                let style = ex_style(hwnd);
                let cleared = style & WS_EX_TRANSPARENT.0 == 0;
                self.lock_checks().passthrough_off_clears = cleared;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(true));
            self.set_phase(Phase::PassthroughOn, 2);
        }

        fn step_passthrough_on(&mut self) {
            if let Some(hwnd) = self.overlay_hwnd {
                let style = ex_style(hwnd);
                let set = style & WS_EX_TRANSPARENT.0 != 0;
                self.lock_checks().passthrough_on_sets = set;
            }
            self.set_phase(Phase::Settle(3), 3);
        }

        fn step_capture(&mut self) {
            if let Some(hwnd) = self.overlay_hwnd {
                // 3e: read the composed desktop; layered windows are part of
                // the image because of CAPTUREBLT.
                let captured = capture_pixel_checks(hwnd);
                {
                    let mut checks = self.lock_checks();
                    checks.center_green = captured.center_green;
                    checks.edge_magenta = captured.edge_magenta;
                }
                // Evidence for a failed transparency probe: the raw colours say
                // whether the overlay composited opaquely (black edge next to a
                // magenta helper) or the helper is not where the probe expects
                // it (no magenta beside the overlay either).
                *self.lock_evidence() = Evidence {
                    edge_rgb: captured.edge_rgb,
                    beside_rgb: captured.beside_rgb,
                    overlay_rect: window::window_rect(hwnd)
                        .map(|rect| (rect.x, rect.y, rect.width, rect.height)),
                    helper_rect: self
                        .helper_hwnd
                        .and_then(window::window_rect)
                        .map(|rect| (rect.x, rect.y, rect.width, rect.height)),
                };

                // 3f: second viewport (loadscreen placeholder). It is not
                // opened here but requested in every pass from now on (`ui`),
                // because a deferred viewport only lives while it is requested.
                self.second_viewport = true;
            }
            self.set_phase(Phase::SecondViewport, 3);
        }

        /// 3f: requests the placeholder viewport for one pass. egui drops a
        /// deferred child that was "never used this pass" when the pass ends
        /// (egui-0.37.0 context.rs:3264) and eframe then closes the window it
        /// had created, so a single request would leave the check below looking
        /// for a window that lived for one frame.
        fn show_second_viewport(&self, ctx: &egui::Context) {
            ctx.show_viewport_deferred(
                egui::ViewportId(egui::Id::unique("selftest_loadscreen")),
                egui::ViewportBuilder::default()
                    .with_title(SECOND_TITLE)
                    .with_inner_size(egui::vec2(200.0, 100.0)),
                |ui, _class| {
                    ui.label("Loadscreen placeholder");
                },
            );
        }

        fn step_second_viewport(&mut self) {
            // The production lookup the loadscreen phase uses too, so the title
            // probed is exactly the one the builder was given.
            let found = window::hwnd_by_title(SECOND_TITLE);
            self.lock_checks().second_viewport = match (found, self.overlay_hwnd) {
                (Some(second), Some(overlay)) => second != overlay,
                _ => false,
            };
            self.second_viewport = false;
            self.check_focus_on_show();
            // Restore before destroying the helper, while this process may
            // still own the foreground and can hand it back, including on skips.
            if let Some(previous) = self.previous_foreground.take() {
                // SAFETY: the handle is passed by value; a window that has gone
                // meanwhile only makes the call fail.
                unsafe {
                    let _ = SetForegroundWindow(previous);
                }
            }
            if let Some(helper) = self.helper_hwnd {
                // SAFETY: `helper` is the window this thread created in
                // `create_helper_window` (DestroyWindow must run on the creating
                // thread, which this UI thread is); it is forgotten right after.
                unsafe {
                    let _ = DestroyWindow(helper);
                }
            }
            self.helper_hwnd = None;
            self.set_phase(Phase::WindowHide, 0);
        }

        fn check_focus_on_show(&self) {
            let mut checks = self.lock_checks();
            checks.focus_attempted = true;
            let (Some(helper), Some(overlay)) = (self.helper_hwnd, self.overlay_hwnd) else {
                checks.focus_skip_reason = Some("no_window");
                return;
            };
            let Some(rect) = window::window_rect(overlay) else {
                checks.focus_kept_on_show = Some(false);
                return;
            };
            self.apply_window_message(false, rect, false);
            // SAFETY: the handle is passed by value; no pointers.
            unsafe {
                let _ = SetForegroundWindow(helper);
            }
            // Windows can refuse foreground activation for a background process.
            // That invalidates the probe rather than proving focus was stolen.
            // SAFETY: a parameterless query of the foreground window.
            if unsafe { GetForegroundWindow() } != helper {
                checks.focus_skip_reason = Some("helper_not_foreground");
                return;
            }
            self.apply_window_message(true, rect, false);
            // SAFETY: a parameterless query of the foreground window.
            checks.focus_kept_on_show = Some(unsafe { GetForegroundWindow() } == helper);
        }

        /// 27: drives one simulated `Window` message through the same
        /// `window::apply` the pipe reader calls, then the next phase checks
        /// the result the way the mirror consumer would see it.
        fn apply_window_message(&self, visible: bool, rect: WindowRect, interactive: bool) {
            if let Some(hwnd) = self.overlay_hwnd {
                window::apply(
                    hwnd,
                    &WindowMessage {
                        target: WindowTarget::Overlay,
                        visible,
                        rect,
                        interactive,
                    },
                );
            }
        }

        fn step_window_hide(&mut self) {
            // Hide while parked elsewhere: the rect must still move, so a
            // hidden overlay comes back at the mirrored position. Like the
            // helper window below, the comparison assumes 100% display scale
            // (the Windows CI): the mirror carries physical pixels and
            // GetWindowRect answers in the same space.
            let hide_rect = WindowRect {
                x: 140,
                y: 140,
                width: 320,
                height: 200,
            };
            self.apply_window_message(false, hide_rect, false);
            self.pending_check = Some(Box::new(move |checks: &mut Checks, hwnd: HWND| {
                checks.window_rect_while_hidden = window::window_rect(hwnd) == Some(hide_rect);
                checks.window_hidden = !window::is_visible(hwnd);
            }));
            self.set_phase(Phase::WindowShow, 2);
        }

        fn step_window_show(&mut self) {
            self.apply_window_message(true, SHOW_RECT, false);
            self.pending_check = Some(Box::new(move |checks: &mut Checks, hwnd: HWND| {
                let style = ex_style(hwnd);
                checks.window_rect = window::window_rect(hwnd) == Some(SHOW_RECT);
                checks.window_shown = window::is_visible(hwnd);
                checks.window_hardened = Self::hardened_click_through(hwnd);
                let (mut alpha, mut flags) = (0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
                // SAFETY: `alpha` and `flags` are live locals the call writes
                // once; the colour key is not requested.
                let read = unsafe {
                    GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags))
                };
                checks.window_layered_alpha = style & WS_EX_LAYERED.0 == 0
                    || (read.is_ok() && flags.contains(LWA_ALPHA) && alpha == 255);
            }));
            self.set_phase(Phase::WindowInteractive, 2);
        }

        fn step_window_interactive(&mut self) {
            self.apply_window_message(true, SHOW_RECT, true);
            self.pending_check = Some(Box::new(move |checks: &mut Checks, hwnd: HWND| {
                let style = ex_style(hwnd);
                // Move mode clears both bits by hand (the NOACTIVATE clears
                // with focusable(true) in the tauri flow); TOOLWINDOW and
                // TOPMOST must survive.
                checks.window_interactive = style & WS_EX_TRANSPARENT.0 == 0
                    && style & WS_EX_NOACTIVATE.0 == 0
                    && style & WS_EX_TOOLWINDOW.0 != 0
                    && style & WS_EX_TOPMOST.0 != 0
                    && window::is_visible(hwnd);
            }));
            self.set_phase(Phase::WindowFinalCheck, 2);
        }

        /// Replays eframe's first-paint show over a hidden window and runs the
        /// production reconciliation the pipe loop's retry tick uses: the
        /// window must end hidden again, without a second `ShowWindow` when a
        /// later tick finds it already hidden (the query gates the call).
        fn step_window_reassert(&mut self) {
            let Some(hwnd) = self.overlay_hwnd else {
                self.set_phase(Phase::LoadscreenPending, 0);
                return;
            };
            // The hidden state the host's last message left, then the rogue
            // show: exactly the race the reconciliation exists for.
            // SAFETY: the handle and show commands are passed by value.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let after = crate::cli::reassert_root_visibility(OVERLAY_TITLE_NAME, false);
            let mut checks = self.lock_checks();
            checks.window_reassert = after == Some(false);
            // A second tick must find nothing to do: idempotent, no re-show.
            checks.window_reassert &=
                crate::cli::reassert_root_visibility(OVERLAY_TITLE_NAME, false) == Some(false);
            drop(checks);
            self.set_phase(Phase::LoadscreenPending, 0);
        }

        /// The loadscreen message the host would mirror: always visible-state
        /// and rect as given, and `interactive: true` on purpose — the
        /// production path (`loadscreen_message`) must drop it.
        fn host_loadscreen_message(visible: bool, rect: WindowRect) -> WindowMessage {
            window::loadscreen_message(&WindowMessage {
                target: WindowTarget::Loadscreen,
                visible,
                rect,
                interactive: true,
            })
        }

        /// Click-through, out of Alt-Tab, topmost and never activating: the
        /// four bits a hardened window must keep whatever the host mirrors.
        fn hardened_click_through(hwnd: HWND) -> bool {
            let style = ex_style(hwnd);
            style & WS_EX_TRANSPARENT.0 != 0
                && style & WS_EX_NOACTIVATE.0 != 0
                && style & WS_EX_TOOLWINDOW.0 != 0
                && style & WS_EX_TOPMOST.0 != 0
        }

        fn loadscreen_at(hwnd: HWND, rect: WindowRect) -> bool {
            window::window_rect(hwnd) == Some(rect)
        }

        /// Applies the deferred loadscreen message once its viewport
        /// exists; until then the message stays pending for the retry.
        fn apply_pending_loadscreen(&mut self) {
            let Some(command) = self.loadscreen_pending else {
                return;
            };
            let Some(hwnd) = window::hwnd_by_title(LOADSCREEN_TITLE) else {
                return;
            };
            window::apply(hwnd, &command);
            self.loadscreen_pending = None;
        }

        fn step_loadscreen_pending(&mut self) {
            // The viewport does not exist yet: the production retry must keep
            // the message instead of dropping it.
            self.loadscreen_pending = Some(Self::host_loadscreen_message(true, LOADSCREEN_SHOWN));
            self.apply_pending_loadscreen();
            self.lock_checks().loadscreen_deferred = self.loadscreen_pending.is_some()
                && window::hwnd_by_title(LOADSCREEN_TITLE).is_none();
            self.loadscreen = Some(LoadscreenWindow::new());
            self.retries = 0;
            self.set_phase(Phase::LoadscreenOpen, 0);
        }

        fn step_loadscreen_open(&mut self) {
            let Some(hwnd) = window::hwnd_by_title(LOADSCREEN_TITLE) else {
                // Not created yet: the retry tick of the pipe reader.
                self.apply_pending_loadscreen();
                self.retries += 1;
                if self.retries >= LOADSCREEN_OPEN_FRAMES {
                    self.set_phase(Phase::Done, 0);
                }
                return;
            };
            self.loadscreen_hwnd = Some(hwnd);
            // Seen before the host's message touched it: the viewport starts
            // hidden.
            let hidden_start = !window::is_visible(hwnd);
            self.apply_pending_loadscreen();
            let mut checks = self.lock_checks();
            checks.loadscreen_hidden_start = hidden_start;
            checks.loadscreen_applied = self.loadscreen_pending.is_none();
            drop(checks);
            self.set_phase(Phase::LoadscreenShown, 2);
        }

        fn step_loadscreen_shown(&mut self) {
            let Some(hwnd) = self.loadscreen_hwnd else {
                self.set_phase(Phase::Done, 0);
                return;
            };
            {
                let mut checks = self.lock_checks();
                checks.loadscreen_rect = Self::loadscreen_at(hwnd, LOADSCREEN_SHOWN);
                checks.loadscreen_shown = window::is_visible(hwnd);
                checks.loadscreen_click_through = Self::hardened_click_through(hwnd);
                // SW_SHOWNOACTIVATE: showing the window must not make it the
                // foreground window.
                // SAFETY: a parameterless query of the foreground window.
                checks.loadscreen_inactive = unsafe { GetForegroundWindow() } != hwnd;
            }
            window::apply(
                hwnd,
                &Self::host_loadscreen_message(false, LOADSCREEN_HIDDEN),
            );
            self.set_phase(Phase::LoadscreenHidden, 2);
        }

        fn step_loadscreen_hidden(&mut self) {
            let Some(hwnd) = self.loadscreen_hwnd else {
                self.set_phase(Phase::Done, 0);
                return;
            };
            {
                let mut checks = self.lock_checks();
                checks.loadscreen_hidden = !window::is_visible(hwnd);
                checks.loadscreen_rect_while_hidden = Self::loadscreen_at(hwnd, LOADSCREEN_HIDDEN);
                checks.loadscreen_click_through_hidden = Self::hardened_click_through(hwnd);
            }
            window::apply(hwnd, &Self::host_loadscreen_message(true, LOADSCREEN_SHOWN));
            self.set_phase(Phase::LoadscreenReshown, 2);
        }

        fn step_loadscreen_reshown(&mut self) {
            if let Some(hwnd) = self.loadscreen_hwnd {
                let mut checks = self.lock_checks();
                checks.loadscreen_reshown = window::is_visible(hwnd)
                    && Self::loadscreen_at(hwnd, LOADSCREEN_SHOWN)
                    // SAFETY: a parameterless query of the foreground window.
                    && unsafe { GetForegroundWindow() } != hwnd;
                checks.loadscreen_click_through_reshown = Self::hardened_click_through(hwnd);
            }
            // Always report and close, like the overlay phases.
            self.set_phase(Phase::Done, 0);
        }

        fn run_pending_check(&mut self) {
            if let Some(check) = self.pending_check.take() {
                if let Some(hwnd) = self.overlay_hwnd {
                    let mut checks = self.lock_checks();
                    check(&mut checks, hwnd);
                }
            }
        }
    }

    impl eframe::App for SelftestApp {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            self.draw_scene(ui);
            // The real loadscreen viewport, exactly as the overlay shell shows
            // it every frame once it exists (no snapshot: nothing to paint).
            if let Some(window) = &mut self.loadscreen {
                let _ = window.show(&ctx, &mut self.loadscreen_state, &self.theme, "en");
            }
            if self.settle > 0 {
                self.settle -= 1;
            } else {
                match self.phase {
                    Phase::Init => self.step_init(&ctx),
                    Phase::PassthroughOff => self.step_passthrough_off(&ctx),
                    Phase::PassthroughOn => self.step_passthrough_on(),
                    Phase::Settle(remaining) => {
                        self.set_phase(
                            if remaining <= 1 {
                                Phase::Capture
                            } else {
                                Phase::Settle(remaining - 1)
                            },
                            0,
                        );
                    }
                    Phase::Capture => self.step_capture(),
                    Phase::SecondViewport => self.step_second_viewport(),
                    // The window phases check the previous message first: two
                    // frames have passed since it was applied, so winit and
                    // DWM have settled.
                    Phase::WindowHide => self.step_window_hide(),
                    Phase::WindowShow => {
                        self.run_pending_check();
                        self.step_window_show();
                    }
                    Phase::WindowInteractive => {
                        self.run_pending_check();
                        self.step_window_interactive();
                    }
                    Phase::WindowFinalCheck => {
                        self.run_pending_check();
                        // Every phase ends in `Done`, so a failed check still
                        // prints JSON and exits 1 instead of hanging the CI
                        // step.
                        self.set_phase(Phase::WindowReassert, 0);
                    }
                    Phase::WindowReassert => self.step_window_reassert(),
                    Phase::LoadscreenPending => self.step_loadscreen_pending(),
                    Phase::LoadscreenOpen => self.step_loadscreen_open(),
                    Phase::LoadscreenShown => self.step_loadscreen_shown(),
                    Phase::LoadscreenHidden => self.step_loadscreen_hidden(),
                    Phase::LoadscreenReshown => self.step_loadscreen_reshown(),
                    Phase::Done => {}
                }
            }
            // 3f: the placeholder is a deferred viewport, so it must be
            // requested in every pass while its window should exist; see
            // `show_second_viewport`.
            if self.second_viewport {
                self.show_second_viewport(&ctx);
            }
            ctx.request_repaint_after(Duration::from_millis(50));
            if self.phase == Phase::Done {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
            // The transparency check (3e) depends on the clear color being
            // fully transparent; see OverlayApp::clear_color.
            [0.0; 4]
        }
    }

    pub fn run(renderer: RendererChoice) -> i32 {
        let checks = Arc::new(Mutex::new(Checks::default()));
        let app_checks = checks.clone();
        let start_checks = checks.clone();
        let evidence = Arc::new(Mutex::new(Evidence::default()));
        let app_evidence = evidence.clone();

        let options = eframe::NativeOptions {
            viewport: crate::cli::overlay_builder(OVERLAY_TITLE_NAME)
                .with_position(egui::pos2(100.0, 100.0))
                .with_inner_size(egui::vec2(400.0, 300.0)),
            ..Default::default()
        };
        let (run_result, used) = crate::cli::run_native_with_fallback(
            "companion-overlay-selftest",
            options,
            renderer,
            SelftestApp::new(app_checks, app_evidence),
            &move |_: &egui::Context| {
                // The creator runs after the window exists and before any
                // frame painted: the exact moment between winit's hidden
                // creation and eframe's first-paint show. The builder starts
                // the window hidden, so it must still be hidden here.
                if let Some(hwnd) = window::hwnd_by_title(OVERLAY_TITLE_NAME) {
                    start_checks
                        .lock()
                        .expect("checks mutex poisoned")
                        .window_hidden_start = !window::is_visible(hwnd);
                }
            },
            None,
        );
        // What the run promises is decided by the renderer that actually ran,
        // which is wgpu after a glow fallback. Only glow gets per-pixel alpha.
        let alpha_supported = used == RendererChoice::Glow;

        let checks = Arc::into_inner(checks)
            .expect("checks Arc has leaked clones")
            .into_inner()
            .expect("checks mutex poisoned");
        let evidence = Arc::into_inner(evidence)
            .expect("evidence Arc has leaked clones")
            .into_inner()
            .expect("evidence mutex poisoned");
        let report = serde_json::json!({
            "renderer": used.name(),
            // Differs from `renderer` when glow could not initialise and the
            // run fell back to wgpu; the log line above names the reason.
            "renderer_requested": renderer.name(),
            "alpha_supported": alpha_supported,
            "styles": {
                "layered": checks.layered,
                "transparent": checks.transparent,
                "topmost": checks.topmost,
                "toolwindow": checks.toolwindow,
                "noactivate": checks.noactivate,
            },
            "passthrough": {
                "off_clears_transparent": checks.passthrough_off_clears,
                "on_sets_transparent": checks.passthrough_on_sets,
            },
            "transparency": {
                // Whether the renderer that ran can deliver the alpha this
                // check proves. `false` on wgpu: the check is not applicable
                // there, and the probes below are printed as measured.
                "supported": alpha_supported,
                "center_green": checks.center_green,
                "edge_magenta": checks.edge_magenta,
                // Informational, not a check: what the probe read and where the
                // two probe windows were. A magenta `beside_rgb` (outside the
                // overlay, inside the helper) with a black `edge_rgb` means the
                // renderer composited the overlay opaquely; no magenta beside
                // means the helper is not painted where the probe looks.
                "edge_rgb": evidence.edge_rgb,
                "beside_rgb": evidence.beside_rgb,
                "overlay_rect": evidence.overlay_rect,
                "helper_rect": evidence.helper_rect,
            },
            "focus": {
                "kept_on_show": checks.focus_kept_on_show,
                "supported": checks.focus_kept_on_show.is_some(),
                "reason": checks.focus_skip_reason,
            },
            "second_viewport": { "own_hwnd": checks.second_viewport },
            "window_apply": {
                "rect_while_hidden": checks.window_rect_while_hidden,
                "hidden": checks.window_hidden,
                "rect": checks.window_rect,
                "shown": checks.window_shown,
                "hardened": checks.window_hardened,
                "layered_alpha": checks.window_layered_alpha,
                "interactive": checks.window_interactive,
            },
            "startup_visibility": {
                "hidden_start": checks.window_hidden_start,
                "reassert_after_external_show": checks.window_reassert,
            },
            "loadscreen_window": {
                "deferred_creation_keeps_message": checks.loadscreen_deferred,
                "hidden_start": checks.loadscreen_hidden_start,
                "applied_after_retry": checks.loadscreen_applied,
                "rect": checks.loadscreen_rect,
                "shown": checks.loadscreen_shown,
                "click_through_with_interactive": checks.loadscreen_click_through,
                "not_foreground_after_show": checks.loadscreen_inactive,
                "hidden": checks.loadscreen_hidden,
                "rect_while_hidden": checks.loadscreen_rect_while_hidden,
                "click_through_while_hidden": checks.loadscreen_click_through_hidden,
                "reshown": checks.loadscreen_reshown,
                "click_through_reshown": checks.loadscreen_click_through_reshown,
                // Informational, not a check: what the system says.
                "system_reduced_motion": window::reduced_motion(),
            },
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("json report shape is static")
        );
        if run_result.is_ok() && checks.all_ok(alpha_supported) {
            0
        } else {
            1
        }
    }

    /// The overlay's own module handle, read from its HWND. Saves the
    /// LibraryLoader feature that `GetModuleHandleW` would need.
    fn helper_hinstance(overlay: HWND) -> windows::core::Result<HINSTANCE> {
        // SAFETY: a by-value query on the handle; a stale handle reads as 0,
        // which is turned into an error below.
        let handle = unsafe { GetWindowLongPtrW(overlay, GWLP_HINSTANCE) };
        if handle == 0 {
            return Err(windows::core::Error::from_win32());
        }
        Ok(HINSTANCE(handle as *mut c_void))
    }

    /// WNDPROC shim for the helper window: `DefWindowProcW` in windows 0.61 is
    /// a Rust wrapper (`unsafe fn`), not an `extern "system"` fn, so it cannot
    /// be passed to `WNDCLASSW` directly.
    ///
    /// # Safety
    ///
    /// Only USER32 calls this, as the window procedure of the helper class,
    /// with the arguments of one message for one of its windows.
    unsafe extern "system" fn helper_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: the message is passed on unchanged as USER32 delivered it,
        // so its parameters are whatever `DefWindowProcW` expects for `msg`.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// 3a: opaque magenta window around the overlay's rect (`HELPER_MARGIN`
    /// larger on every side), so transparent pixels of the overlay show it and
    /// one probe can still read it outside the overlay. Assumes 100% display
    /// scale like the Windows CI: egui sizes are logical points, Win32 sizes
    /// physical pixels.
    fn create_helper_window(
        hinstance: HINSTANCE,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> windows::core::Result<HWND> {
        let class = w!("companion_selftest_helper");
        // SAFETY: takes a colour value only. The brush is owned by the class
        // for the rest of the process (the selftest exits after its run).
        let brush = unsafe { CreateSolidBrush(COLORREF(0x00FF_00FF)) }; // magenta, 0x00BBGGRR
        let wndclass = WNDCLASSW {
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(helper_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: HICON(std::ptr::null_mut()),
            hCursor: HCURSOR(std::ptr::null_mut()),
            hbrBackground: brush,
            lpszMenuName: PCWSTR::null(),
            lpszClassName: class,
        };
        // SAFETY: `wndclass` is fully initialised; its class name is a static
        // `w!` literal and its window procedure a valid `extern "system"` fn,
        // both of which live for the whole process as a registered class needs.
        if unsafe { RegisterClassW(&wndclass) } == 0 {
            return Err(windows::core::Error::from_win32());
        }
        // SAFETY: the class and title are static `w!` literals; there is no
        // parent, menu or creation parameter, so no pointer outlives the call.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Companion Selftest Helper"),
                WS_POPUP,
                x,
                y,
                width as i32,
                height as i32,
                None,
                None,
                Some(hinstance),
                None,
            )
        }?;
        // No UpdateWindow: windows 0.61 does not export it as a free
        // user32 function, and the frame-driven check phases below wait
        // many rendered frames anyway, so queued WM_PAINT is fine.
        // SAFETY: shows the window just created on this thread, by value.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
        Ok(hwnd)
    }

    /// The two probe pixels of one capture plus the raw colours around them.
    /// The booleans are the checks; the colours are printed, not judged. They
    /// separate the two ways the edge probe can fail: `beside_rgb` is read
    /// outside the overlay, where only the inflated helper can be, so a magenta
    /// `beside_rgb` with a non-magenta `edge_rgb` means the overlay composited
    /// opaquely, while a non-magenta `beside_rgb` means the helper itself is
    /// not painted where the probe looks.
    ///
    /// The wgpu path cannot composite per-pixel alpha on Windows: the surface
    /// of an HWND window is a DXGI flip swap chain, which ignores the alpha
    /// channel — `wgpu-hal` advertises only `CompositeAlphaMode::Opaque` for
    /// `SurfaceTarget::WndHandle` (dx12/adapter.rs:1364) and `egui-wgpu` then
    /// falls back to `Auto` (winit.rs:286).
    struct Capture {
        center_green: bool,
        edge_magenta: bool,
        edge_rgb: [u8; 3],
        /// The desktop colour just outside the overlay's left edge, inside the
        /// inflated helper: magenta when the helper is painted where the probe
        /// expects it.
        beside_rgb: [u8; 3],
    }

    impl Capture {
        const FAILED: Self = Self {
            center_green: false,
            edge_magenta: false,
            edge_rgb: [0; 3],
            beside_rgb: [0; 3],
        };
    }

    /// 3e: capture the composed desktop region under the overlay window and
    /// probe two pixels: the center must be the green rectangle, a pixel near
    /// the top edge must be the magenta helper (nothing painted there, so the
    /// overlay is transparent at that spot).
    fn capture_pixel_checks(hwnd: HWND) -> Capture {
        let Some(rect) = window::window_rect(hwnd) else {
            return Capture::FAILED;
        };
        let (width, height) = (rect.width as i32, rect.height as i32);
        if width <= 0 || height <= 0 {
            return Capture::FAILED;
        }

        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height; // top-down rows
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        // A 32 bpp row is `width * 4` bytes and already DWORD-aligned, so the
        // DIB has no row padding: `height` rows fill exactly this buffer.
        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        // SAFETY: the screen DC, the memory DC and the bitmap are created,
        // used and released in this block on this thread, and the previous
        // bitmap is selected back before the DC is deleted. GetDIBits writes
        // `height` scanlines of the 32 bpp, BI_RGB, `width`-wide DIB that `info`
        // describes into `pixels`, which holds exactly `width * height * 4`
        // bytes (see above). With BI_RGB at 32 bpp it writes no colour table or
        // masks into `info.bmiColors`, so the one-entry BITMAPINFO suffices.
        let (blit, copied) = unsafe {
            let hdc_screen = GetDC(None);
            let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
            let bitmap = CreateCompatibleBitmap(hdc_screen, width, height);
            let previous = SelectObject(hdc_mem, bitmap.into());
            let blit = BitBlt(
                hdc_mem,
                0,
                0,
                width,
                height,
                Some(hdc_screen),
                rect.x,
                rect.y,
                SRCCOPY | CAPTUREBLT,
            );
            let copied = GetDIBits(
                hdc_mem,
                bitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            SelectObject(hdc_mem, previous);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            (blit, copied)
        };

        // 32bpp DIB rows are BGRX bytes.
        let pixel = |x: i32, y: i32| {
            let i = ((y as usize) * (width as usize) + x as usize) * 4;
            (pixels[i + 2], pixels[i + 1], pixels[i]) // (r, g, b)
        };
        let (r, g, b) = pixel(width / 2, height / 2);
        let center_green = r < 64 && g > 192 && b < 64;
        let (r, g, b) = pixel(width / 2, 2);
        let edge_magenta = r > 192 && g < 64 && b > 192;

        // Half the margin left of the overlay, vertically centred: only the
        // helper can be there, so this pixel works whether or not the overlay
        // is transparent. Magenta here and not at the edge means the overlay
        // composited opaquely.
        let beside_rgb = desktop_pixel(rect.x - HELPER_MARGIN / 2, rect.y + height / 2);

        let captured = blit.is_ok() && copied != 0;
        Capture {
            center_green: captured && center_green,
            edge_magenta: captured && edge_magenta,
            edge_rgb: [r, g, b],
            beside_rgb,
        }
    }

    /// One pixel of the composed desktop, `(r, g, b)`. `GetPixel` answers
    /// `CLR_INVALID` on failure, which reads as black.
    fn desktop_pixel(x: i32, y: i32) -> [u8; 3] {
        // SAFETY: the screen DC is obtained, read and released in this block
        // on this thread; the calls take plain values only.
        let value = unsafe {
            let hdc = GetDC(None);
            let value = GetPixel(hdc, x, y).0;
            ReleaseDC(None, hdc);
            value
        };
        [
            (value & 0xFF) as u8,
            ((value >> 8) & 0xFF) as u8,
            ((value >> 16) & 0xFF) as u8,
        ]
    }
}
