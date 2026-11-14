//! The Tauri side of the seam `companion-backend` defines in `host`.
//!
//! The backend modules know nothing of Tauri; everything they need from the
//! shell (its windows, the Win32 layer in `companion-win`, its directories) is
//! answered here by delegating to Tauri or to `companion-win`. No decision
//! lives in this file.

use companion_backend::backend::Backend;
use companion_backend::host::{
    Handle, Host, LoadingTarget, LoadingTargetProbe, LoadscreenWindow, RectPx,
};
use companion_backend::overlay_windows::OverlayWindows;
use companion_ipc::protocol::WindowTarget;
use companion_win::win_overlay;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::{AppHandle, Listener, Manager};

/// Builds the backend handle once, after the managed states exist, and manages
/// it so the commands can hand it to the backend modules.
pub(crate) fn install(app: &AppHandle) {
    let host = TauriHost {
        app: app.clone(),
        loadscreen: TauriLoadscreen { app: app.clone() },
        overlay: TauriOverlay { app: app.clone() },
    };
    app.manage(Handle::new(
        host,
        tauri::async_runtime::handle().inner().clone(),
    ));
}

/// The managed handle, for shell code that calls into the backend modules.
pub(crate) fn handle(app: &AppHandle) -> Handle {
    app.state::<Handle>().inner().clone()
}

struct TauriHost {
    app: AppHandle,
    loadscreen: TauriLoadscreen,
    overlay: TauriOverlay,
}

/// The `loadscreen` webview window and the Win32 probe next to it.
struct TauriLoadscreen {
    app: AppHandle,
}

impl TauriLoadscreen {
    fn window(&self) -> Option<tauri::WebviewWindow> {
        self.app.get_webview_window("loadscreen")
    }
}

fn to_rect(rect: win_overlay::RectPx) -> RectPx {
    RectPx {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn to_target(target: win_overlay::LoadingTarget) -> LoadingTarget {
    LoadingTarget {
        hwnd: target.hwnd,
        pid: target.pid,
    }
}

fn from_target(target: LoadingTarget) -> win_overlay::LoadingTarget {
    win_overlay::LoadingTarget {
        hwnd: target.hwnd,
        pid: target.pid,
    }
}

impl LoadscreenWindow for TauriLoadscreen {
    fn probe_loading_target(&self, previous: Option<LoadingTarget>) -> LoadingTargetProbe {
        match win_overlay::probe_loading_target(previous.map(from_target)) {
            win_overlay::LoadingTargetProbe::Present {
                target,
                bounds,
                foreground,
            } => LoadingTargetProbe::Present {
                target: to_target(target),
                bounds: bounds.map(to_rect),
                foreground,
            },
            win_overlay::LoadingTargetProbe::Absent => LoadingTargetProbe::Absent,
            win_overlay::LoadingTargetProbe::Unknown => LoadingTargetProbe::Unknown,
        }
    }

    fn exists(&self) -> bool {
        self.window().is_some()
    }

    fn outer_position(&self) -> Option<(i32, i32)> {
        let position = self.window()?.outer_position().ok()?;
        Some((position.x, position.y))
    }

    fn inner_size(&self) -> Option<(u32, u32)> {
        let size = self.window()?.inner_size().ok()?;
        Some((size.width, size.height))
    }

    fn outer_size(&self) -> Option<(u32, u32)> {
        let size = self.window()?.outer_size().ok()?;
        Some((size.width, size.height))
    }

    fn is_visible(&self) -> Option<bool> {
        self.window()?.is_visible().ok()
    }

    fn set_position(&self, x: i32, y: i32) {
        if let Some(window) = self.window() {
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        }
    }

    fn set_size(&self, width: u32, height: u32) {
        if let Some(window) = self.window() {
            let _ = window.set_size(tauri::PhysicalSize::new(width, height));
        }
    }

    fn set_ignore_cursor_events(&self, ignore: bool) {
        if let Some(window) = self.window() {
            let _ = window.set_ignore_cursor_events(ignore);
        }
    }

    fn show(&self) -> Result<(), String> {
        match self.window() {
            Some(window) => window.show().map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }

    fn hide(&self) {
        if let Some(window) = self.window() {
            let _ = window.hide();
        }
    }

    fn reassert_topmost(&self) {
        win_overlay::reassert_loading_topmost(&handle(&self.app));
    }

    fn reassert_hardening(&self) {
        win_overlay::reassert_hardening(&handle(&self.app));
    }
}

/// The `overlay` webview window. Each call is the Tauri window call the window
/// logic made before it went through `OverlayWindows`.
struct TauriOverlay {
    app: AppHandle,
}

impl TauriOverlay {
    fn window(&self) -> Option<tauri::WebviewWindow> {
        self.app.get_webview_window("overlay")
    }
}

impl OverlayWindows for TauriOverlay {
    fn exists(&self) -> bool {
        self.window().is_some()
    }

    fn is_visible(&self) -> Option<bool> {
        self.window()?.is_visible().ok()
    }

    fn outer_position(&self) -> Option<(i32, i32)> {
        let position = self.window()?.outer_position().ok()?;
        Some((position.x, position.y))
    }

    fn outer_size(&self) -> Option<(u32, u32)> {
        let size = self.window()?.outer_size().ok()?;
        Some((size.width, size.height))
    }

    fn set_position(&self, x: i32, y: i32) {
        if let Some(window) = self.window() {
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        }
    }

    fn set_size(&self, width: u32, height: u32) {
        if let Some(window) = self.window() {
            let _ = window.set_size(tauri::PhysicalSize::new(width, height));
        }
    }

    fn set_focusable(&self, focusable: bool) {
        if let Some(window) = self.window() {
            let _ = window.set_focusable(focusable);
        }
    }

    fn set_ignore_cursor_events(&self, ignore: bool) {
        if let Some(window) = self.window() {
            let _ = window.set_ignore_cursor_events(ignore);
        }
    }

    fn show(&self) {
        if let Some(window) = self.window() {
            let _ = window.show();
        }
    }

    fn hide(&self) {
        if let Some(window) = self.window() {
            let _ = window.hide();
        }
    }

    fn reassert_topmost(&self) {
        if let Some(window) = self.window() {
            let _ = window.set_always_on_top(false);
            let _ = window.set_always_on_top(true);
        }
    }

    fn hwnd(&self, target: WindowTarget) -> Option<isize> {
        let label = match target {
            WindowTarget::Overlay => "overlay",
            WindowTarget::Loadscreen => "loadscreen",
        };
        let window = self.app.get_webview_window(label)?;
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
            _ => None,
        }
    }

    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
        let mon = self.window()?.primary_monitor().ok()??;
        let pos = mon.position();
        let size = mon.size();
        Some((pos.x, pos.y, size.width, size.height))
    }
}

impl Host for TauriHost {
    fn backend(&self) -> Backend<'_> {
        crate::commands::backend(&self.app)
    }

    fn shell_loadscreen_window(&self) -> &dyn LoadscreenWindow {
        &self.loadscreen
    }

    fn shell_overlay_window(&self) -> &dyn OverlayWindows {
        &self.overlay
    }

    fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String> {
        self.app
            .run_on_main_thread(job)
            .map_err(|error| error.to_string())
    }

    fn on_app_storage_changed_boxed(&self, handler: Box<dyn Fn(&str) + Send + Sync>) {
        self.app
            .listen("app-storage-changed", move |event| handler(event.payload()));
    }

    fn app_cache_dir(&self) -> Result<std::path::PathBuf, String> {
        self.app
            .path()
            .app_cache_dir()
            .map_err(|error| error.to_string())
    }

    fn reset_fullscreen_hint(&self) {
        win_overlay::reset_fullscreen_hint(&handle(&self.app));
    }

    fn league_game_is_foreground(&self) -> bool {
        win_overlay::league_game_is_foreground()
    }

    fn reassert_and_check(&self) -> bool {
        win_overlay::reassert_and_check(&handle(&self.app))
    }

    fn reassert_hardening(&self) {
        win_overlay::reassert_hardening(&handle(&self.app));
    }

    fn league_game_pid(&self) -> Option<u32> {
        win_overlay::league_game_pid()
    }

    fn league_game_client_bounds(&self) -> Option<RectPx> {
        win_overlay::league_game_client_bounds().map(to_rect)
    }

    fn league_monitor_rect(&self) -> Option<RectPx> {
        win_overlay::league_monitor_rect().map(to_rect)
    }
}
