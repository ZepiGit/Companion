//! Windows selftest for the overlay window mechanics (`--selftest`).
//!
//! Proves on real Win32 (ticket 08, steps 3a-3g): the ex-style flags
//! (LAYERED, TRANSPARENT, TOPMOST plus the hand-set TOOLWINDOW|NOACTIVATE
//! hardening), click-through toggling via `ViewportCommand::MousePassthrough`,
//! desktop transparency through a `BitBlt` capture, and a second viewport
//! with its own HWND. Prints a JSON report and exits 0 on success, 1 on
//! failure. The Linux build machine only cross-compiles this; the Windows CI
//! runs `companion-overlay.exe --selftest` with both renderers.

#[cfg(not(windows))]
pub fn run(_renderer: super::RendererChoice) -> i32 {
    println!("selftest requires Windows");
    0
}

#[cfg(windows)]
pub fn run(renderer: super::RendererChoice) -> i32 {
    imp::run(renderer)
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use eframe::egui;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
        DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, GetWindowLongPtrW,
        GetWindowRect, RegisterClassW, SetWindowLongPtrW, ShowWindow, GWLP_HINSTANCE, GWL_EXSTYLE,
        HCURSOR, HICON, SW_SHOW, WINDOW_EX_STYLE, WNDCLASSW, WNDCLASS_STYLES, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    use super::super::RendererChoice;

    /// Distinct titles so `FindWindowW` can anchor each window unambiguously.
    const OVERLAY_TITLE: PCWSTR = w!("Companion Selftest Overlay");
    const SECOND_TITLE: PCWSTR = w!("Companion Selftest Loadscreen");

    /// All checks of ticket 08 steps 3c-3f; every field must be true for the
    /// selftest to exit 0.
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
        second_viewport: bool,
    }

    impl Checks {
        fn all_ok(self) -> bool {
            self.layered
                && self.transparent
                && self.topmost
                && self.toolwindow
                && self.noactivate
                && self.passthrough_off_clears
                && self.passthrough_on_sets
                && self.center_green
                && self.edge_magenta
                && self.second_viewport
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
        /// 3e/3f: BitBlt the desktop, then open the second viewport.
        Capture,
        /// 3f: verify the second viewport has its own HWND, finish.
        SecondViewport,
        Done,
    }

    struct SelftestApp {
        checks: Arc<Mutex<Checks>>,
        phase: Phase,
        settle: u32,
        retries: u32,
        overlay_hwnd: Option<HWND>,
        helper_hwnd: Option<HWND>,
    }

    impl SelftestApp {
        fn new(checks: Arc<Mutex<Checks>>) -> Self {
            Self {
                checks,
                phase: Phase::Init,
                settle: 0,
                retries: 0,
                overlay_hwnd: None,
                helper_hwnd: None,
            }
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

        fn step_init(&mut self) {
            // Retry a few frames in case the native window is not registered
            // yet; give up and report failure after roughly a second.
            let Some(hwnd) = find_by_title(OVERLAY_TITLE).ok() else {
                self.retries += 1;
                if self.retries > 20 {
                    self.set_phase(Phase::Done, 0);
                }
                return;
            };
            self.overlay_hwnd = Some(hwnd);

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
            unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style as isize | manual) };
            let style = ex_style(hwnd);
            checks.toolwindow = style & WS_EX_TOOLWINDOW.0 != 0;
            checks.noactivate = style & WS_EX_NOACTIVATE.0 != 0;

            // 3a: opaque magenta helper below the overlay. Created after the
            // overlay so its HINSTANCE can be borrowed from the overlay HWND
            // (saves the LibraryLoader feature); without always-on-top it
            // stays under the overlay, so transparent pixels show it.
            self.helper_hwnd = unsafe { helper_hinstance(hwnd) }
                .and_then(|hinstance| unsafe { create_helper_window(hinstance) })
                .ok();
            drop(checks);

            // 3d, first half: the command lands after this frame returns.
            self.set_phase(Phase::PassthroughOff, 2);
        }

        fn step_passthrough_off(&mut self, ctx: &egui::Context) {
            if let Some(hwnd) = self.overlay_hwnd {
                let style = ex_style(hwnd);
                let cleared = style & WS_EX_TRANSPARENT.0 == 0;
                self.checks
                    .lock()
                    .expect("checks mutex poisoned")
                    .passthrough_off_clears = cleared;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(true));
            self.set_phase(Phase::PassthroughOn, 2);
        }

        fn step_passthrough_on(&mut self) {
            if let Some(hwnd) = self.overlay_hwnd {
                let style = ex_style(hwnd);
                let set = style & WS_EX_TRANSPARENT.0 != 0;
                self.checks
                    .lock()
                    .expect("checks mutex poisoned")
                    .passthrough_on_sets = set;
            }
            self.set_phase(Phase::Settle(3), 3);
        }

        fn step_capture(&mut self, ctx: &egui::Context) {
            if let Some(hwnd) = self.overlay_hwnd {
                // 3e: read the composed desktop; layered windows are part of
                // the image because of CAPTUREBLT.
                let (center_green, edge_magenta) = unsafe { capture_pixel_checks(hwnd) };
                {
                    let mut checks = self.checks.lock().expect("checks mutex poisoned");
                    checks.center_green = center_green;
                    checks.edge_magenta = edge_magenta;
                }

                // 3f: second viewport (loadscreen placeholder).
                ctx.show_viewport_deferred(
                    egui::ViewportId(egui::Id::unique("selftest_loadscreen")),
                    egui::ViewportBuilder::default()
                        .with_title("Companion Selftest Loadscreen")
                        .with_inner_size(egui::vec2(200.0, 100.0)),
                    |ui, _class| {
                        ui.label("Loadscreen placeholder");
                    },
                );
            }
            self.set_phase(Phase::SecondViewport, 3);
        }

        fn step_second_viewport(&mut self) {
            let found = find_by_title(SECOND_TITLE);
            self.checks
                .lock()
                .expect("checks mutex poisoned")
                .second_viewport = match (found, self.overlay_hwnd) {
                (Ok(second), Some(overlay)) => second != overlay && !second.0.is_null(),
                _ => false,
            };
            if let Some(helper) = self.helper_hwnd {
                unsafe {
                    let _ = DestroyWindow(helper);
                }
            }
            self.helper_hwnd = None;
            self.set_phase(Phase::Done, 0);
        }
    }

    impl eframe::App for SelftestApp {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            self.draw_scene(ui);
            if self.settle > 0 {
                self.settle -= 1;
            } else {
                match self.phase {
                    Phase::Init => self.step_init(),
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
                    Phase::Capture => self.step_capture(&ctx),
                    Phase::SecondViewport => self.step_second_viewport(),
                    Phase::Done => {}
                }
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

        let options = eframe::NativeOptions {
            viewport: super::super::overlay_builder("Companion Selftest Overlay")
                .with_position(egui::pos2(100.0, 100.0))
                .with_inner_size(egui::vec2(400.0, 300.0)),
            renderer: renderer.into_eframe(),
            ..Default::default()
        };
        let run_result = eframe::run_native(
            "companion-overlay-selftest",
            options,
            Box::new(move |_cc| Ok(Box::new(SelftestApp::new(app_checks)))),
        );

        let checks = Arc::into_inner(checks)
            .expect("checks Arc has leaked clones")
            .into_inner()
            .expect("checks mutex poisoned");
        let report = serde_json::json!({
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
                "center_green": checks.center_green,
                "edge_magenta": checks.edge_magenta,
            },
            "second_viewport": { "own_hwnd": checks.second_viewport },
            "renderer": match renderer {
                RendererChoice::Wgpu => "wgpu",
                RendererChoice::Glow => "glow",
            },
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("json report shape is static")
        );
        if run_result.is_ok() && checks.all_ok() {
            0
        } else {
            1
        }
    }

    fn ex_style(hwnd: HWND) -> u32 {
        unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
    }

    fn find_by_title(title: PCWSTR) -> windows::core::Result<HWND> {
        unsafe { FindWindowW(PCWSTR::null(), title) }
    }

    /// The overlay's own module handle, read from its HWND. Saves the
    /// LibraryLoader feature that `GetModuleHandleW` would need.
    unsafe fn helper_hinstance(overlay: HWND) -> windows::core::Result<HINSTANCE> {
        let handle = GetWindowLongPtrW(overlay, GWLP_HINSTANCE);
        if handle == 0 {
            return Err(windows::core::Error::from_win32());
        }
        Ok(HINSTANCE(handle as *mut c_void))
    }

    /// WNDPROC shim for the helper window: `DefWindowProcW` in windows 0.61 is
    /// a Rust wrapper (`unsafe fn`), not an `extern "system"` fn, so it cannot
    /// be passed to `WNDCLASSW` directly.
    unsafe extern "system" fn helper_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// 3a: opaque magenta window, 400x300 at (100, 100). Assumes 100% display
    /// scale like the Windows CI: egui sizes are logical points, Win32 sizes
    /// physical pixels.
    unsafe fn create_helper_window(hinstance: HINSTANCE) -> windows::core::Result<HWND> {
        let class = w!("companion_selftest_helper");
        let brush = CreateSolidBrush(COLORREF(0x00FF_00FF)); // magenta, 0x00BBGGRR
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
        if RegisterClassW(&wndclass) == 0 {
            return Err(windows::core::Error::from_win32());
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Companion Selftest Helper"),
            WS_POPUP,
            100,
            100,
            400,
            300,
            None,
            None,
            Some(hinstance),
            None,
        )?;
        // No UpdateWindow: windows 0.61 does not export it as a free
        // user32 function, and the frame-driven check phases below wait
        // many rendered frames anyway, so queued WM_PAINT is fine.
        let _ = ShowWindow(hwnd, SW_SHOW);
        Ok(hwnd)
    }

    /// 3e: capture the composed desktop region under the overlay window and
    /// probe two pixels: the center must be the green rectangle, a pixel near
    /// the top edge must be the magenta helper (nothing painted there, so the
    /// overlay is transparent at that spot).
    unsafe fn capture_pixel_checks(hwnd: HWND) -> (bool, bool) {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return (false, false);
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return (false, false);
        }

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
            rect.left,
            rect.top,
            SRCCOPY | CAPTUREBLT,
        );

        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height; // top-down rows
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        let copied = GetDIBits(
            hdc_mem,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );

        // 32bpp DIB rows are BGRX bytes.
        let pixel = |x: i32, y: i32| {
            let i = ((y as usize) * (width as usize) + x as usize) * 4;
            (pixels[i + 2], pixels[i + 1], pixels[i]) // (r, g, b)
        };
        let (r, g, b) = pixel(width / 2, height / 2);
        let center_green = r < 64 && g > 192 && b < 64;
        let (r, g, b) = pixel(width / 2, 2);
        let edge_magenta = r > 192 && g < 64 && b > 192;

        SelectObject(hdc_mem, previous);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
        let captured = blit.is_ok() && copied != 0;
        (captured && center_green, captured && edge_magenta)
    }
}
