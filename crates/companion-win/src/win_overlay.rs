//! Overlay visibility above the LoL game window. It uses only
//! legitimate Windows window manager and DWM mechanisms:
//!
//!   - Window flags (WS_EX_NOACTIVATE/TOOLWINDOW) keep the overlay from taking
//!     focus or showing up in Alt-Tab. `tao` rewrites the whole ex-style on every
//!     window change, so the hardening is reapplied on the UI thread after each
//!     mutation (`reassert_hardening`).
//!   - `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, …)` instead of plain timer polling.
//!     As soon as the LoL game window (class "RiotWindowClass") comes to the
//!     foreground, the overlay is moved back to the topmost band right away. This
//!     is the same toggle technique as the existing poll fallback in
//!     game_watcher::poll_live_client, but event-driven instead of delayed.
//!   - A hint about a possible fullscreen conflict, shown only after the reassert.
//!     The shell notification state and the z-order can indicate a problem, but
//!     they prove neither the presentation mode nor invisibility. For a
//!     monitor-filling game, one hint is shown per round.
//!
//! Deliberately NOT included (safety guardrail): no process injection, no
//! DirectX or Vulkan hooks, and no reading or writing in the LoL process. Every
//! call here is a plain window manager query (GetClassName, GetWindowRect,
//! EnumWindows, GetWindowLongPtrW), which screenshot, streaming and window
//! management software also does. No handle to the LoL process is ever opened
//! (no OpenProcess, no ReadProcessMemory).
//!
//! The window class "RiotWindowClass" (title "League of Legends (TM) Client",
//! process "League of Legends.exe", NOT the LCU client or lobby process) has been
//! stable for years. Many AutoHotkey community scripts reference it through
//! `ahk_class RiotWindowClass`.

use std::sync::OnceLock;

use companion_backend::events::EventBus;
use companion_backend::host::Handle;
use companion_backend::overlay_windows::OverlayWindows;
use companion_backend::state::AppState;
use companion_ipc::protocol::WindowTarget;
use companion_ipc::EventName;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, SetWindowLongPtrW, SetWindowPos,
    EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, HWND_TOPMOST, SET_WINDOW_POS_FLAGS, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_EX_TOOLWINDOW,
};

/// Window class of the LoL game render window. See the module doc.
const LEAGUE_GAME_WINDOW_CLASS: &str = "RiotWindowClass";

/// Screen rectangle in pixels. It is platform-independent, so comparisons can be
/// unit-tested without a real window or monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for RectPx {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadingTarget {
    pub hwnd: isize,
    pub pid: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingTargetProbe {
    Present {
        target: LoadingTarget,
        bounds: Option<RectPx>,
        foreground: bool,
    },
    Absent,
    Unknown,
}

// Selection never follows a random FindWindow hit. A previous target stays bound
// to its PID, so other game instances never supply data.
fn select_loading_target(
    previous: Option<LoadingTarget>,
    candidates: &[LoadingTarget],
    foreground: isize,
    uncertain: bool,
) -> Result<LoadingTarget, LoadingTargetProbe> {
    if let Some(previous) = previous {
        if let Some(&target) = candidates.iter().find(|target| **target == previous) {
            return Ok(target);
        }
        let mut same_pid = candidates
            .iter()
            .copied()
            .filter(|target| target.pid == previous.pid);
        if let Some(first) = same_pid.next() {
            if same_pid.next().is_none() {
                return Ok(first);
            }
            return candidates
                .iter()
                .copied()
                .find(|target| target.pid == previous.pid && target.hwnd == foreground)
                .ok_or(LoadingTargetProbe::Unknown);
        }
        return Err(if uncertain {
            LoadingTargetProbe::Unknown
        } else {
            LoadingTargetProbe::Absent
        });
    }
    if uncertain {
        return Err(LoadingTargetProbe::Unknown);
    }
    if candidates.len() == 1 {
        return Ok(candidates[0]);
    }
    candidates
        .iter()
        .copied()
        .find(|target| target.hwnd == foreground)
        .ok_or(LoadingTargetProbe::Unknown)
}

fn loading_topmost_flags() -> SET_WINDOW_POS_FLAGS {
    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE
}

/// Touches only our own HWND. No show flag, no activation, and no off-then-on
/// topmost toggle.
pub fn reassert_loading_topmost(app: &Handle) {
    let Some(hwnd) = hwnd_of(&*app.overlay_windows(), WindowTarget::Loadscreen) else {
        return;
    };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            loading_topmost_flags(),
        );
    }
}

#[derive(Default)]
struct LoadingWindows {
    candidates: Vec<LoadingTarget>,
    uncertain: bool,
}

unsafe extern "system" fn collect_loading_windows(
    hwnd: HWND,
    lparam: LPARAM,
) -> windows::core::BOOL {
    let out = &mut *(lparam.0 as *mut LoadingWindows);
    if !IsWindow(Some(hwnd)).as_bool() {
        out.uncertain = true;
        return windows::core::BOOL(1);
    }
    let class = window_class_name(hwnd);
    if class.is_empty() {
        out.uncertain = true;
        return windows::core::BOOL(1);
    }
    if is_league_game_window_class(&class) {
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0 || pid == 0 {
            out.uncertain = true;
        } else {
            out.candidates.push(LoadingTarget {
                hwnd: hwnd.0 as isize,
                pid,
            });
        }
    }
    windows::core::BOOL(1)
}

pub fn probe_loading_target(previous: Option<LoadingTarget>) -> LoadingTargetProbe {
    let mut windows = LoadingWindows::default();
    let enumerated = unsafe {
        EnumWindows(
            Some(collect_loading_windows),
            LPARAM(&mut windows as *mut _ as isize),
        )
    }
    .is_ok();
    if !enumerated {
        return LoadingTargetProbe::Unknown;
    }
    let foreground = unsafe { GetForegroundWindow() }.0 as isize;
    let target =
        match select_loading_target(previous, &windows.candidates, foreground, windows.uncertain) {
            Ok(target) => target,
            Err(probe) => return probe,
        };
    let hwnd = HWND(target.hwnd as *mut _);
    // Enumeration does not keep the window alive, so validate again before reading its geometry.
    let mut pid = 0;
    if !unsafe { IsWindow(Some(hwnd)).as_bool() }
        || !is_league_game_window_class(&window_class_name(hwnd))
        || unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) } == 0
        || pid != target.pid
    {
        return LoadingTargetProbe::Unknown;
    }
    LoadingTargetProbe::Present {
        target,
        bounds: client_bounds(hwnd),
        foreground: unsafe { GetForegroundWindow() }.0 as isize == target.hwnd,
    }
}

/// Does `win` cover the whole monitor `mon`? That makes it a fullscreen candidate.
/// `tolerance_px` absorbs rounding and DPI off-by-one differences. In practice
/// that is 0 to 2 px when scaling is not 100 %.
pub fn rect_covers_monitor(win: RectPx, mon: RectPx, tolerance_px: i32) -> bool {
    win.left <= mon.left + tolerance_px
        && win.top <= mon.top + tolerance_px
        && win.right >= mon.right - tolerance_px
        && win.bottom >= mon.bottom - tolerance_px
}

/// Is `class_name` the window class of the LoL game window?
pub fn is_league_game_window_class(class_name: &str) -> bool {
    class_name.eq_ignore_ascii_case(LEAGUE_GAME_WINDOW_CLASS)
}

/// Derives a possible fullscreen conflict from two signals. The shell state is
/// system-wide, and the z-order does not describe the actual output. The result
/// is therefore only a hint, not proof of exclusive fullscreen.
pub fn exclusive_fullscreen_signal(
    quns_is_d3d_fullscreen: bool,
    overlay_reachable: Option<bool>,
) -> bool {
    quns_is_d3d_fullscreen || overlay_reachable == Some(false)
}

/// Is `overlay` above `target` in the z-order (topmost first, as `EnumWindows`
/// returns it)? Returns `None` if either window is missing from the list, for
/// example because it already closed. No answer is possible in that case, and
/// it must not be reported as `false`.
pub fn overlay_above_target<T: PartialEq>(
    z_order_top_to_bottom: &[T],
    overlay: &T,
    target: &T,
) -> Option<bool> {
    let overlay_idx = z_order_top_to_bottom.iter().position(|w| w == overlay)?;
    let target_idx = z_order_top_to_bottom.iter().position(|w| w == target)?;
    Some(overlay_idx < target_idx)
}

static APP_HANDLE: OnceLock<Handle> = OnceLock::new();

/// Call before each new round (on entering champ select), so the fullscreen hint
/// can fire again for the next match.
///
/// Takes the caller's Handle instead of reading `APP_HANDLE`. That static is
/// only set by `install_foreground_hook`, and the watcher starts a few statements
/// earlier in `setup`. Passing the handle means the reset cannot land on an unset
/// static, and the function does not depend on a static that only the Win32
/// callback needs.
pub fn reset_fullscreen_hint(app: &Handle) {
    app.backend().state.fullscreen_hint.reset();
}

fn hwnd_of(windows: &dyn OverlayWindows, target: WindowTarget) -> Option<HWND> {
    windows.hwnd(target).map(|hwnd| HWND(hwnd as *mut _))
}

/// Sets WS_EX_TOOLWINDOW, so the window stays out of the Alt-Tab switcher.
///
/// Why only this one bit: `tao` owns the window's ex-style and
/// rewrites it COMPLETELY on every window change. `WindowState::apply_diff` ends
/// in `SetWindowLongW(hwnd, GWL_EXSTYLE, style_ex)`, and `style_ex` is computed
/// only from tao's own `WindowFlags` (tao 0.35.3, window_state.rs). Any bit we
/// set by hand is cleared again by the next `show()`, `set_always_on_top()` or
/// `set_ignore_cursor_events()`. So every bit that tao knows stays under tao's
/// control, driven by the window configuration:
///
///   - TOPMOST comes from `alwaysOnTop: true`.
///   - NOACTIVATE comes from `focusable: false`, which prevents focus theft.
///     Move mode clears it on purpose with `set_focusable(true)`. A NOACTIVATE
///     set by hand here would break exactly that.
///   - LAYERED and TRANSPARENT come from `set_ignore_cursor_events(true)`. Setting
///     LAYERED by hand without `SetLayeredWindowAttributes` stops Windows from
///     drawing the window at all.
///
/// tao does not know TOOLWINDOW for app windows at all, and `skipTaskbar` only
/// hides the taskbar entry, not the Alt-Tab switcher. This bit is therefore the
/// only reason the hardening must run AGAIN after every window change (see
/// `reassert_hardening`).
///
/// Only the GWL_EXSTYLE bit of our OWN window is changed. No other process is touched.
pub fn harden_overlay_window(windows: &dyn OverlayWindows, target: WindowTarget) {
    let Some(hwnd) = hwnd_of(windows, target) else {
        return;
    };
    unsafe {
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let want = cur | (WS_EX_TOOLWINDOW.0 as isize);
        if want != cur {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want);
        }
    }
}

/// Reapplies the hardening to both the overlay and the loading screen.
///
/// MUST run on the Tauri event loop thread and AFTER the window change that
/// triggered it. Only there does tao's `ThreadExecutor::execute_in_thread` run the
/// style rewriter right away. Anywhere else it is queued with `PostMessageW` and
/// overtakes our correction. From an async task, always queue through
/// `run_on_main_thread`.
pub fn reassert_hardening(app: &Handle) {
    let windows = app.overlay_windows();
    for target in [WindowTarget::Overlay, WindowTarget::Loadscreen] {
        harden_overlay_window(&*windows, target);
    }
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn window_rect(hwnd: HWND) -> Option<RectPx> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    Some(r.into())
}

fn monitor_rect_for(hwnd: HWND) -> Option<RectPx> {
    unsafe {
        let hmon: HMONITOR = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut info).as_bool() {
            return None;
        }
        Some(info.rcMonitor.into())
    }
}

unsafe extern "system" fn collect_z_order(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let out = &mut *(lparam.0 as *mut Vec<isize>);
    out.push(hwnd.0 as isize);
    windows::core::BOOL(1)
}

/// All top-level windows in z-order, topmost first. Window manager query only.
fn z_order_snapshot() -> Vec<isize> {
    let mut out: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect_z_order),
            LPARAM(&mut out as *mut Vec<isize> as isize),
        );
    }
    out
}

/// Moves the overlay and the loading screen (if visible) back to the top of the
/// topmost band right away, using the same toggle as the existing poll fallback.
/// Then it checks whether that is enough.
fn on_league_foreground(app: &Handle, game_hwnd: HWND) {
    // Window changes are batched on the UI thread, so the hardening runs right
    // AFTER tao's style rewriter (see `reassert_hardening`). Callers are the
    // foreground hook (already on the UI thread) and the live poll (async task).
    // Only the queued variant is correct for both.
    let handle = app.clone();
    let game_window_id = game_hwnd.0 as isize;
    let _ = app.run_on_main_thread(move || {
        let Some(w) = handle.overlay_window() else {
            return;
        };
        let state = handle.backend().state;
        if !state.overlays_enabled()
            || !league_game_is_foreground()
            || state
                .overlay_move_mode
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        if state
            .game_started
            .load(std::sync::atomic::Ordering::Acquire)
            && companion_backend::game_watcher::in_game(state)
            && !w.is_visible().unwrap_or(false)
        {
            companion_backend::overlay_window::log_decision(true, "foreground_hook");
            w.show();
        }
        w.reassert_topmost();
        reassert_hardening(&handle);
        // Check only after the window changes. Before them, the z-order state we
        // just fixed could still trigger a false hint.
        let game_hwnd = HWND(game_window_id as *mut _);
        if unsafe { GetForegroundWindow() } == game_hwnd
            && state
                .game_started
                .load(std::sync::atomic::Ordering::Acquire)
            && companion_backend::game_watcher::in_game(state)
            && w.is_visible().unwrap_or(false)
        {
            check_exclusive_fullscreen(&handle, &*w, game_hwnd);
        }
    });

    companion_backend::loadscreen_manager::sync_window(app);
}

fn on_league_background(app: &Handle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if league_game_is_foreground() {
            return;
        }
        // Preview and move mode are explicit user choices and stay visible outside
        // a match. Read the runtime flags here, so an older hook task cannot
        // overtake a newer mode.
        let state = handle.backend().state;
        if !state.overlays_enabled()
            || (!state
                .overlay_move_mode
                .load(std::sync::atomic::Ordering::Acquire)
                && !state
                    .overlay_preview
                    .load(std::sync::atomic::Ordering::Acquire))
        {
            companion_backend::overlay_window::log_decision(
                false,
                if state.overlays_enabled() {
                    "not_foreground"
                } else {
                    "master_off"
                },
            );
            if let Some(w) = handle.overlay_window() {
                w.hide();
            }
        }
        companion_backend::loadscreen_manager::sync_window(&handle);
        reassert_hardening(&handle);
    });
}

/// Shows a possible conflict once per round. Monitor size, shell state and z-order
/// cannot reliably tell real exclusive fullscreen apart from Fullscreen
/// Optimizations or other overlays.
fn check_exclusive_fullscreen(app: &Handle, overlay_win: &dyn OverlayWindows, game_hwnd: HWND) {
    if !app.backend().state.overlays_enabled() {
        return;
    }
    let Some(game_rect) = window_rect(game_hwnd) else {
        return;
    };
    let Some(mon_rect) = monitor_rect_for(game_hwnd) else {
        return;
    };
    if !rect_covers_monitor(game_rect, mon_rect, 2) {
        return; // Not a monitor-filling window, so it is no candidate for this hint.
    }
    // System-wide notification state. It is not tied to this HWND.
    let quns_d3d = unsafe { SHQueryUserNotificationState() }
        .map(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
        .unwrap_or(false);
    publish_fullscreen_hint(
        app.backend().state,
        app.backend().events,
        quns_d3d,
        hwnd_of(overlay_win, WindowTarget::Overlay),
        game_hwnd,
        z_order_snapshot,
    );
}

/// The signals of the fullscreen check once the game covers its monitor, and the
/// hint once per round. Only the secondary signal needs the overlay's own handle:
/// the overlay process's windows have none on this side, so there the z-order
/// stays unknown and the shell state alone decides.
fn publish_fullscreen_hint(
    state: &AppState,
    events: &EventBus,
    quns_d3d: bool,
    overlay_hwnd: Option<HWND>,
    game_hwnd: HWND,
    z_order_snapshot: impl FnOnce() -> Vec<isize>,
) {
    // The secondary signal (z-order of all top-level windows) is needed only if
    // the primary signal has not already decided.
    let reachable = if quns_d3d {
        None
    } else {
        overlay_hwnd.and_then(|overlay_hwnd| {
            let order = z_order_snapshot();
            overlay_above_target(&order, &(overlay_hwnd.0 as isize), &(game_hwnd.0 as isize))
        })
    };
    if exclusive_fullscreen_signal(quns_d3d, reachable) && state.fullscreen_hint.try_emit() {
        let _ = events.publish_sync(
            EventName::OverlayHint,
            serde_json::json!({ "kind": "exclusive_fullscreen" }),
        );
    }
}

/// Finds the LoL game window by its window class. Window manager query only
/// (FindWindowW).
fn find_league_game_window() -> Option<HWND> {
    let class: Vec<u16> = LEAGUE_GAME_WINDOW_CLASS
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let hwnd = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) }.ok()?;
    (!hwnd.0.is_null()).then_some(hwnd)
}

/// PID of the process that owns the LoL game window, or `None` if no window is found.
pub fn league_game_pid() -> Option<u32> {
    let hwnd = find_league_game_window()?;
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// Client-area rectangle of the LoL game window in screen pixels. Read-only
/// window geometry. In windowed mode this is the client area, not the monitor.
pub fn league_game_client_bounds() -> Option<RectPx> {
    client_bounds(find_league_game_window()?)
}

fn client_bounds(hwnd: HWND) -> Option<RectPx> {
    if unsafe { IsIconic(hwnd).as_bool() } {
        return None;
    }
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect).ok()?;
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    let mut origin = POINT { x: 0, y: 0 };
    if !unsafe { ClientToScreen(hwnd, &mut origin).as_bool() } {
        return None;
    }
    Some(RectPx {
        left: origin.x,
        top: origin.y,
        right: origin.x + rect.right - rect.left,
        bottom: origin.y + rect.bottom - rect.top,
    })
}

pub fn league_game_is_foreground() -> bool {
    find_league_game_window().is_some_and(|game| unsafe { GetForegroundWindow() } == game)
}

/// Monitor rectangle (physical pixels) of the screen that shows the LoL game
/// window. Overlay and loading screen land on the right monitor, since LoL does
/// not have to run on the primary one. Returns `None` if no game window is found,
/// and the caller then falls back to the primary monitor. Window manager query only.
pub fn league_monitor_rect() -> Option<RectPx> {
    monitor_rect_for(find_league_game_window()?)
}

/// Called from the per-second poll during a match (game_watcher). The foreground
/// hook fires only on focus CHANGES. In the normal flow the game window becomes
/// foreground BEFORE the overlay is visible and stays there. Without this poll
/// path, the reassert and the fullscreen check would never run.
/// Returns false if no game window is found. The caller can then fall back to its
/// existing topmost toggle.
pub fn reassert_and_check(app: &Handle) -> bool {
    let Some(game_hwnd) = find_league_game_window() else {
        return false;
    };
    if unsafe { GetForegroundWindow() } == game_hwnd {
        on_league_foreground(app, game_hwnd);
    } else {
        on_league_background(app);
    }
    true
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // id_object == 0 (OBJID_WINDOW) and id_child == 0 (CHILDID_SELF) mean a real
    // top-level window change, not an internal control event.
    if event != EVENT_SYSTEM_FOREGROUND || id_object != 0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }
    if !is_league_game_window_class(&window_class_name(hwnd)) {
        if let Some(app) = APP_HANDLE.get() {
            on_league_background(app);
        }
        return;
    }
    if let Some(app) = APP_HANDLE.get() {
        on_league_foreground(app, hwnd);
    }
}

/// Call once at app start, on the same thread as the Tauri event loop. Otherwise
/// the hook receives no callbacks. This is the event-driven complement to the
/// timer poll in `game_watcher::poll_live_client`. It reacts at once when the LoL
/// game window comes to the foreground, instead of waiting for the next tick. The
/// hook is never unhooked on purpose. It lives for the whole process, and Windows
/// removes it when the process exits.
pub fn install_foreground_hook(app: Handle) {
    let _ = APP_HANDLE.set(app);
    unsafe {
        let _ = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RectPx {
        RectPx {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn loadscreen_target_probe_preserves_bound_pid() {
        let old = LoadingTarget { hwnd: 11, pid: 7 };
        let foreign = LoadingTarget { hwnd: 22, pid: 8 };
        let replacement = LoadingTarget { hwnd: 33, pid: 7 };
        assert_eq!(
            select_loading_target(Some(old), &[foreign, old], 22, false),
            Ok(old)
        );
        assert_eq!(
            select_loading_target(Some(old), &[foreign, replacement], 22, false),
            Ok(replacement)
        );
        assert_eq!(
            select_loading_target(Some(old), &[foreign], 22, false),
            Err(LoadingTargetProbe::Absent)
        );
        assert_eq!(
            select_loading_target(Some(old), &[foreign], 22, true),
            Err(LoadingTargetProbe::Unknown)
        );
        assert_eq!(
            select_loading_target(None, &[], 0, false),
            Err(LoadingTargetProbe::Unknown)
        );
        assert_eq!(
            select_loading_target(None, &[old, foreign], 0, false),
            Err(LoadingTargetProbe::Unknown)
        );
        assert_eq!(
            select_loading_target(None, &[old, foreign], 22, false),
            Ok(foreign)
        );
    }

    #[test]
    fn loadscreen_topmost_is_noactivate_geometry_noop() {
        assert_eq!(
            loading_topmost_flags(),
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE
        );
        assert_eq!(
            loading_topmost_flags().0 & windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW.0,
            0
        );
    }

    #[test]
    fn rect_covers_monitor_exact_match() {
        let mon = rect(0, 0, 1920, 1080);
        assert!(rect_covers_monitor(mon, mon, 0));
    }

    #[test]
    fn rect_covers_monitor_within_tolerance() {
        let mon = rect(0, 0, 1920, 1080);
        // A 1 px rounding difference on every side must still count as fullscreen.
        let win = rect(-1, -1, 1921, 1081);
        assert!(rect_covers_monitor(win, mon, 2));
        let win_off = rect(1, 1, 1919, 1079); // 1 px too small
        assert!(rect_covers_monitor(win_off, mon, 2));
    }

    #[test]
    fn rect_covers_monitor_rejects_windowed_size() {
        let mon = rect(0, 0, 1920, 1080);
        let win = rect(100, 100, 1500, 900); // Much smaller, so windowed mode
        assert!(!rect_covers_monitor(win, mon, 2));
    }

    #[test]
    fn rect_covers_monitor_rejects_second_monitor_size_mismatch() {
        // The game window sits on a SMALLER second monitor than the reference monitor
        // passed in, so it is not a fullscreen match.
        let mon = rect(1920, 0, 3840, 1080); // 1920x1080 second monitor
        let win = rect(0, 0, 1280, 720); // Actually on monitor 1, much smaller
        assert!(!rect_covers_monitor(win, mon, 2));
    }

    #[test]
    fn league_window_class_matches_case_insensitive() {
        assert!(is_league_game_window_class("RiotWindowClass"));
        assert!(is_league_game_window_class("riotwindowclass"));
        assert!(is_league_game_window_class("RIOTWINDOWCLASS"));
    }

    #[test]
    fn league_window_class_rejects_other_classes() {
        // For example the LCU client (CEF-based) or unrelated windows
        assert!(!is_league_game_window_class("Chrome_WidgetWin_1"));
        assert!(!is_league_game_window_class(""));
        assert!(!is_league_game_window_class("RiotWindowClassExtra"));
    }

    #[test]
    fn overlay_above_target_true_when_overlay_earlier_in_z_order() {
        // EnumWindows returns the topmost window first.
        let order = vec![10i64, 20, 30, 40];
        assert_eq!(overlay_above_target(&order, &10, &30), Some(true));
    }

    #[test]
    fn overlay_above_target_false_when_overlay_later_in_z_order() {
        let order = vec![10i64, 20, 30, 40];
        assert_eq!(overlay_above_target(&order, &30, &10), Some(false));
    }

    #[test]
    fn overlay_above_target_none_when_window_missing() {
        let order = vec![10i64, 20, 30];
        assert_eq!(overlay_above_target(&order, &10, &999), None);
        assert_eq!(overlay_above_target(&order, &999, &10), None);
    }

    #[test]
    fn once_latch_fires_exactly_once_until_reset() {
        let latch = companion_backend::state::OnceLatch::default();
        assert!(latch.try_emit(), "erster Aufruf muss feuern");
        assert!(!latch.try_emit(), "zweiter Aufruf darf nicht erneut feuern");
        assert!(!latch.try_emit(), "bleibt stumm bis reset()");
        latch.reset();
        assert!(latch.try_emit(), "nach reset() muss er wieder feuern");
    }

    #[test]
    fn exclusive_fullscreen_when_quns_reports_d3d_fullscreen() {
        // The primary signal (SHQueryUserNotificationState) always wins, whatever
        // the z-order says, even if the overlay is reachable there.
        assert!(exclusive_fullscreen_signal(true, Some(true)));
        assert!(exclusive_fullscreen_signal(true, Some(false)));
        assert!(exclusive_fullscreen_signal(true, None));
    }

    #[test]
    fn exclusive_fullscreen_when_overlay_unreachable_despite_quns_negative() {
        // Secondary signal: QUNS reports no fullscreen, but the overlay is still NOT
        // above the game after the reassert, so DWM no longer composites it.
        assert!(exclusive_fullscreen_signal(false, Some(false)));
    }

    #[test]
    fn no_exclusive_fullscreen_when_neither_signal_fires() {
        // Overlay reachable (above the game) and QUNS negative: everything is normal.
        assert!(!exclusive_fullscreen_signal(false, Some(true)));
        // No z-order answer is possible (window missing) and QUNS negative: do not
        // assume fullscreen.
        assert!(!exclusive_fullscreen_signal(false, None));
    }

    const HINT: &str = r#"{"kind":"exclusive_fullscreen"}"#;

    /// The `overlay-hint` events (name and payload text) `run` published.
    fn published(events: &EventBus, run: impl FnOnce()) -> Vec<(EventName, String)> {
        let mut receiver = events.subscribe();
        run();
        let mut seen = Vec::new();
        while let Ok(event) = receiver.try_recv() {
            seen.push((event.name, event.payload.to_string()));
        }
        seen
    }

    fn hwnd(id: isize) -> HWND {
        HWND(id as *mut _)
    }

    /// The native renderer: the overlay process's window has no handle here.
    /// The shell state reports D3D fullscreen, so the hint goes out anyway,
    /// with the event name and payload of the webview path.
    #[test]
    fn the_shell_state_alone_publishes_the_hint_without_an_overlay_handle() {
        let state = AppState::default();
        let events = EventBus::default();
        let no_z_order = || -> Vec<isize> { panic!("the shell state already decided") };
        let seen = published(&events, || {
            publish_fullscreen_hint(&state, &events, true, None, hwnd(30), no_z_order)
        });
        assert_eq!(seen, [(EventName::OverlayHint, HINT.to_owned())]);
        // Once per round: a second check stays silent until the next match
        // re-arms the latch.
        let seen = published(&events, || {
            publish_fullscreen_hint(&state, &events, true, None, hwnd(30), no_z_order)
        });
        assert!(seen.is_empty());
        state.fullscreen_hint.reset();
        let seen = published(&events, || {
            publish_fullscreen_hint(&state, &events, true, None, hwnd(30), no_z_order)
        });
        assert_eq!(seen, [(EventName::OverlayHint, HINT.to_owned())]);
    }

    /// Without the overlay's handle the z-order is not read: it stays unknown,
    /// and unknown is never a conflict.
    #[test]
    fn without_an_overlay_handle_the_z_order_stays_unknown() {
        let state = AppState::default();
        let events = EventBus::default();
        let seen = published(&events, || {
            publish_fullscreen_hint(&state, &events, false, None, hwnd(30), || {
                panic!("no handle, no z-order")
            })
        });
        assert!(seen.is_empty());
        assert!(state.fullscreen_hint.try_emit(), "the latch was not spent");
    }

    /// With the handle (webview renderer) the secondary signal works as before:
    /// read only when the shell state did not decide, a hint only when the
    /// overlay is below the game.
    #[test]
    fn with_the_overlay_handle_the_z_order_decides_as_before() {
        let state = AppState::default();
        let events = EventBus::default();
        let seen = published(&events, || {
            publish_fullscreen_hint(&state, &events, false, Some(hwnd(10)), hwnd(30), || {
                vec![10, 20, 30]
            })
        });
        assert!(seen.is_empty(), "the overlay is above the game");
        let seen = published(&events, || {
            publish_fullscreen_hint(&state, &events, false, Some(hwnd(10)), hwnd(30), || {
                vec![30, 20, 10]
            })
        });
        assert_eq!(seen, [(EventName::OverlayHint, HINT.to_owned())]);
        state.fullscreen_hint.reset();
        let seen = published(&events, || {
            publish_fullscreen_hint(&state, &events, true, Some(hwnd(10)), hwnd(30), || {
                panic!("the shell state already decided")
            })
        });
        assert_eq!(seen, [(EventName::OverlayHint, HINT.to_owned())]);
    }
}
