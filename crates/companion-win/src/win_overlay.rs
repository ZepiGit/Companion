//! Overlay visibility above the LoL game window. It uses only
//! legitimate Windows window manager and DWM mechanisms:
//!
//!   - Window flags (WS_EX_NOACTIVATE/TOOLWINDOW) keep the overlay from taking
//!     focus or showing up in Alt-Tab. The window framework rewrites the whole
//!     ex-style on every window change (the overlay process's winit applier
//!     re-applies its bits for the same reason), so the hardening is reapplied
//!     after each mutation (`reassert_hardening`).
//!   - `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, …)` instead of plain timer polling.
//!     As soon as the LoL game window (class "RiotWindowClass") comes to the
//!     foreground, the overlay is moved back to the topmost band right away. This
//!     is the same toggle technique as the existing poll fallback in
//!     game_watcher::poll_live_client, but event-driven instead of delayed.
//!     The hook exists only while the native overlay is demanded: it lives and
//!     is pumped on one dedicated thread owned by the `ForegroundHook` guard,
//!     and dropping the guard unhooks and ends that thread. Without the guard
//!     the per-second poll (`reassert_and_check`) is the only path.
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

use companion_backend::host::Handle;
use companion_backend::lock_ext::LockExt;
use companion_backend::overlay_window::{
    foreground_owner, log_foreground, may_host_harden_window, should_reshow_overlay,
    ForegroundOwner, FullscreenConfig,
};
use companion_backend::overlay_windows::OverlayWindows;
use companion_ipc::protocol::WindowTarget;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{
    SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK, WINEVENTPROC,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumWindows, FindWindowW, GetClassNameW, GetClientRect, GetForegroundWindow,
    GetMessageW, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow,
    PeekMessageW, PostThreadMessageW, SetWindowLongPtrW, TranslateMessage, EVENT_SYSTEM_FOREGROUND,
    GWL_EXSTYLE, MSG, PM_NOREMOVE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT,
    WS_EX_TOOLWINDOW,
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

#[derive(Default)]
struct LoadingWindows {
    candidates: Vec<LoadingTarget>,
    uncertain: bool,
}

/// `EnumWindows` callback of [`probe_loading_target`]: records every game
/// window, and marks the result uncertain when a window cannot be read.
///
/// # Safety
///
/// `lparam` must hold the address of a live `LoadingWindows` that nothing else
/// accesses while the call runs. `probe_loading_target` guarantees it: it
/// passes `&mut windows` of its own frame, `EnumWindows` calls back
/// synchronously before it returns, and the probe does not touch `windows`
/// until then.
unsafe extern "system" fn collect_loading_windows(
    hwnd: HWND,
    lparam: LPARAM,
) -> windows::core::BOOL {
    // SAFETY: per this function's contract, `lparam` is the address of a live,
    // otherwise unaliased `LoadingWindows` for the duration of the call.
    let out = unsafe { &mut *(lparam.0 as *mut LoadingWindows) };
    // SAFETY: a by-value state query on the enumerated handle.
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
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
        // SAFETY: `pid` is a live local the call writes once.
        if unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) } == 0 || pid == 0 {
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
    // SAFETY: `collect_loading_windows`' contract holds: the LPARAM is the
    // address of `windows`, a live local that is not touched until the
    // synchronous enumeration has returned.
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
    // SAFETY: a parameterless query of the foreground window.
    let foreground = unsafe { GetForegroundWindow() }.0 as isize;
    let target =
        match select_loading_target(previous, &windows.candidates, foreground, windows.uncertain) {
            Ok(target) => target,
            Err(probe) => return probe,
        };
    let hwnd = HWND(target.hwnd as *mut _);
    // Enumeration does not keep the window alive, so validate again before reading its geometry.
    let mut pid = 0;
    // SAFETY: a by-value state query; a window gone since the enumeration
    // yields FALSE.
    let exists = unsafe { IsWindow(Some(hwnd)).as_bool() };
    if !exists
        || !is_league_game_window_class(&window_class_name(hwnd))
        // SAFETY: `pid` is a live local the call writes once.
        || unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) } == 0
        || pid != target.pid
    {
        return LoadingTargetProbe::Unknown;
    }
    LoadingTargetProbe::Present {
        target,
        bounds: client_bounds(hwnd),
        // SAFETY: a parameterless query of the foreground window.
        foreground: unsafe { GetForegroundWindow() }.0 as isize == target.hwnd,
    }
}

/// Does `win` cover the whole monitor `mon`? That makes it a fullscreen candidate.
/// `tolerance_px` absorbs rounding and DPI off-by-one differences. In practice
/// that is 0 to 2 px when scaling is not 100 %.
fn rect_covers_monitor(win: RectPx, mon: RectPx, tolerance_px: i32) -> bool {
    win.left <= mon.left + tolerance_px
        && win.top <= mon.top + tolerance_px
        && win.right >= mon.right - tolerance_px
        && win.bottom >= mon.bottom - tolerance_px
}

/// Is `class_name` the window class of the LoL game window?
fn is_league_game_window_class(class_name: &str) -> bool {
    class_name.eq_ignore_ascii_case(LEAGUE_GAME_WINDOW_CLASS)
}

/// Is `overlay` above `target` in the z-order (topmost first, as `EnumWindows`
/// returns it)? Returns `None` if either window is missing from the list, for
/// example because it already closed. No answer is possible in that case, and
/// it must not be reported as `false`.
fn overlay_above_target<T: PartialEq>(
    z_order_top_to_bottom: &[T],
    overlay: &T,
    target: &T,
) -> Option<bool> {
    let overlay_idx = z_order_top_to_bottom.iter().position(|w| w == overlay)?;
    let target_idx = z_order_top_to_bottom.iter().position(|w| w == target)?;
    Some(overlay_idx < target_idx)
}

static APP_HANDLE: OnceLock<Handle> = OnceLock::new();

/// Makes `app` reachable for the handle-less queries (`league_game_is_foreground`,
/// the hook callback). First binding wins; the process has one handle. Called by
/// `install_foreground_hook` and by every poll, so no query depends on a hook
/// ever having been installed.
pub fn bind_app_handle(app: &Handle) {
    APP_HANDLE.get_or_init(|| app.clone());
}

fn hwnd_of(windows: &dyn OverlayWindows, target: WindowTarget) -> Option<HWND> {
    windows.hwnd(target).map(|hwnd| HWND(hwnd as *mut _))
}

/// Sets WS_EX_TOOLWINDOW, so the window stays out of the Alt-Tab switcher.
///
/// Why only this one bit: the window framework owns the ex-style and rewrites
/// it on window changes, computing it from its own flags. Any bit we set by
/// hand is cleared again by the next show or style change, so every bit the
/// framework knows stays under its control, driven by the window
/// configuration:
///
///   - TOPMOST comes from the always-on-top setting.
///   - NOACTIVATE comes from `focusable: false`, which prevents focus theft.
///     Move mode clears it on purpose with `set_focusable(true)`. A NOACTIVATE
///     set by hand here would break exactly that.
///   - LAYERED and TRANSPARENT come from `set_ignore_cursor_events(true)`. Setting
///     LAYERED by hand without `SetLayeredWindowAttributes` stops Windows from
///     drawing the window at all.
///
/// The framework does not know TOOLWINDOW for app windows at all, and hiding
/// the taskbar entry does not hide the Alt-Tab entry. This bit is therefore
/// the only reason the hardening must run AGAIN after every window change (see
/// `reassert_hardening`).
///
/// Only host-owned shell windows may be hardened. The overlay process alone
/// owns its style and topmost writes; its HWND is retained only for probes.
fn harden_overlay_window(windows: &dyn OverlayWindows, target: WindowTarget) {
    let Some(hwnd) = hwnd_of(windows, target) else {
        return;
    };
    let mut pid = 0;
    // SAFETY: `pid` is a live local the call writes once.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if !may_host_harden_window(pid, std::process::id()) {
        return;
    }
    // SAFETY: the handle and style bits are passed by value; no pointers. The
    // window belongs to this process (checked above), and a window destroyed
    // meanwhile only makes the calls fail.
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
/// MUST run after the window change that triggered it, on the thread that
/// owns the windows: only there does the framework's style rewriter run right
/// away. Anywhere else the correction can be overtaken by a queued style
/// rewrite. From an async task, always queue through `run_on_main_thread`.
fn reassert_hardening(app: &Handle) {
    if app.backend().native_windows.is_active() {
        return;
    }
    let windows = app.overlay_windows();
    for target in [WindowTarget::Overlay, WindowTarget::Loadscreen] {
        harden_overlay_window(&*windows, target);
    }
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: the windows crate passes `buf`'s pointer with its length, so the
    // call writes at most 256 u16 and returns the count it copied.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn window_rect(hwnd: HWND) -> Option<RectPx> {
    let mut r = RECT::default();
    // SAFETY: `r` is a live RECT local the call writes once.
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    Some(r.into())
}

fn monitor_rect_for(hwnd: HWND) -> Option<RectPx> {
    // SAFETY: with MONITOR_DEFAULTTONEAREST the monitor handle is always
    // valid; `info` is a live MONITORINFO whose `cbSize` names exactly that
    // struct, so the call writes no further than its end.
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

/// `EnumWindows` callback of [`z_order_snapshot`]: appends every top-level
/// window handle in enumeration (z) order.
///
/// # Safety
///
/// `lparam` must hold the address of a live `Vec<isize>` that nothing else
/// accesses while the call runs; `z_order_snapshot` passes its own local and
/// the enumeration calls back synchronously.
unsafe extern "system" fn collect_z_order(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    // SAFETY: per this function's contract, `lparam` is the address of a live,
    // otherwise unaliased `Vec<isize>` for the duration of the call.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
    out.push(hwnd.0 as isize);
    windows::core::BOOL(1)
}

/// All top-level windows in z-order, topmost first. Window manager query only.
fn z_order_snapshot() -> Vec<isize> {
    let mut out: Vec<isize> = Vec::new();
    // SAFETY: `collect_z_order`'s contract holds: the LPARAM is the address of
    // `out`, a live local that is not touched until the synchronous
    // enumeration has returned.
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
    // AFTER the framework's style rewriter (see `reassert_hardening`). Callers are the
    // foreground hook thread and the live poll (async task); neither owns the
    // windows. Only the queued variant is correct for both.
    let handle = app.clone();
    let game_window_id = game_hwnd.0 as isize;
    let _ = app.run_on_main_thread(move || {
        let w = handle.overlay_windows();
        let state = handle.backend().state;
        if !state.overlays_enabled()
            || !league_game_is_foreground()
            || state
                .overlay_move_mode
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        // The loading screen owns game_started; live evidence also admits late
        // attach without changing the loading screen's independent lifecycle.
        if !state.overlay_interactive()
            && should_reshow_overlay(
                companion_backend::game_watcher::in_game(state),
                w.is_visible().unwrap_or(false),
            )
        {
            companion_backend::overlay_window::place_and_show_overlay(&handle, &*w);
            let native = handle.backend().native_windows;
            let missing = !w.exists() || (native.is_active() && native.child_pid().is_none());
            companion_backend::overlay_window::log_decision(
                !missing,
                if missing {
                    "no_overlay_process"
                } else {
                    "foreground_hook"
                },
            );
        }
        w.reassert_topmost();
        reassert_hardening(&handle);
        // Check only after the window changes. Before them, the z-order state we
        // just fixed could still trigger a false hint.
        let game_hwnd = HWND(game_window_id as *mut _);
        if league_game_is_foreground() && companion_backend::game_watcher::in_game(state) {
            check_exclusive_fullscreen(&handle, &*w, game_hwnd);
        }
    });

    companion_backend::loadscreen_manager::sync_window(app);
}

fn on_league_background(app: &Handle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // SAFETY: a parameterless query of the foreground window.
        let foreground = unsafe { GetForegroundWindow() };
        let (pid, owner) = foreground_window_owner(Some(&handle), foreground);
        log_foreground(window_class_name(foreground), pid, owner);
        if owner.keeps_game_foreground() {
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

static FULLSCREEN_CONFIG: std::sync::Mutex<FullscreenConfig> =
    std::sync::Mutex::new(FullscreenConfig::new());

fn configured_fullscreen(app: &Handle, game_hwnd: HWND) -> Option<bool> {
    let session = (
        app.backend()
            .state
            .queue_generation
            .load(std::sync::atomic::Ordering::Acquire),
        game_hwnd.0 as isize,
    );
    let mut cache = FULLSCREEN_CONFIG.lock_recover();
    if !cache.request(session) {
        return cache.value();
    }
    drop(cache);
    // Path discovery can scan drives. Neither the hook nor the UI thread may
    // do that work, and each game session gets at most one attempt.
    let spawned = std::thread::Builder::new()
        .name("overlay-config".into())
        .spawn(move || {
            // A panic while reading must still free the slot, or no later game
            // could ask for the config again until the app restarts.
            let value = std::panic::catch_unwind(|| {
                companion_backend::game_config::cached_lol_config_path()
                    .ok()
                    .and_then(|path| companion_backend::game_config::parse_game_config(&path).ok())
                    .map(|config| config.window_mode == 0)
            })
            .unwrap_or(None);
            FULLSCREEN_CONFIG.lock_recover().complete(session, value);
        });
    if spawned.is_err() {
        FULLSCREEN_CONFIG.lock_recover().complete(session, None);
    }
    None
}

/// Shell state and z-order are live signals; game.cfg is only an off-thread,
/// once-per-game fallback when the overlay's reachability is unknown.
fn check_exclusive_fullscreen(app: &Handle, overlay_win: &dyn OverlayWindows, game_hwnd: HWND) {
    let state = app.backend().state;
    if !state.overlays_enabled() {
        return;
    }
    let Some(game_rect) = window_rect(game_hwnd) else {
        return;
    };
    let Some(mon_rect) = monitor_rect_for(game_hwnd) else {
        return;
    };
    if !rect_covers_monitor(game_rect, mon_rect, 2) {
        companion_backend::overlay_window::publish_fullscreen_hint(
            state,
            app.backend().events,
            false,
            None,
            Some(false),
            true,
        );
        return;
    }
    // System-wide notification state. It is not tied to this HWND.
    // SAFETY: a parameterless query of the shell's notification state.
    let quns_d3d = unsafe { SHQueryUserNotificationState() }
        .map(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
        .unwrap_or(false);
    let reachable = if quns_d3d {
        None
    } else {
        hwnd_of(overlay_win, WindowTarget::Overlay).and_then(|overlay| {
            overlay_above_target(
                &z_order_snapshot(),
                &(overlay.0 as isize),
                &(game_hwnd.0 as isize),
            )
        })
    };
    let session = (
        state
            .queue_generation
            .load(std::sync::atomic::Ordering::Acquire),
        game_hwnd.0 as isize,
    );
    let probes_evaluated = FULLSCREEN_CONFIG.lock_recover().evaluate_probes(session);
    let configured = if !quns_d3d && reachable.is_none() {
        configured_fullscreen(app, game_hwnd)
    } else {
        None
    };
    companion_backend::overlay_window::publish_fullscreen_hint(
        state,
        app.backend().events,
        quns_d3d,
        reachable,
        configured,
        probes_evaluated,
    );
}

/// Finds the LoL game window by its window class. Window manager query only
/// (FindWindowW).
fn find_league_game_window() -> Option<HWND> {
    let class: Vec<u16> = LEAGUE_GAME_WINDOW_CLASS
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `class` is a NUL-terminated wide string that outlives the call;
    // the null title matches any title.
    let hwnd = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) }.ok()?;
    (!hwnd.0.is_null()).then_some(hwnd)
}

/// PID of the process that owns the LoL game window, or `None` if no window is found.
pub fn league_game_pid() -> Option<u32> {
    let hwnd = find_league_game_window()?;
    let mut pid = 0;
    // SAFETY: `pid` is a live local the call writes once.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// Client-area rectangle of the LoL game window in screen pixels. Read-only
/// window geometry. In windowed mode this is the client area, not the monitor.
pub fn league_game_client_bounds() -> Option<RectPx> {
    client_bounds(find_league_game_window()?)
}

fn client_bounds(hwnd: HWND) -> Option<RectPx> {
    // SAFETY: a by-value state query on the handle.
    if unsafe { IsIconic(hwnd).as_bool() } {
        return None;
    }
    let mut rect = RECT::default();
    // SAFETY: `rect` is a live RECT local the call writes once.
    unsafe {
        GetClientRect(hwnd, &mut rect).ok()?;
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: `origin` is a live POINT local the call converts in place.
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

fn foreground_window_owner(app: Option<&Handle>, hwnd: HWND) -> (u32, ForegroundOwner) {
    let mut pid = 0;
    // SAFETY: `pid` is a live local the call writes once.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    let overlay_pid = app.and_then(|app| app.backend().native_windows.child_pid());
    let game = find_league_game_window();
    // SAFETY: a by-value state query on the handle.
    let game_available = game.is_some_and(|game| !unsafe { IsIconic(game).as_bool() });
    let game_pid = game.and_then(|game| {
        let mut pid = 0;
        // SAFETY: `pid` is a live local the call writes once.
        unsafe {
            GetWindowThreadProcessId(game, Some(&mut pid));
        }
        (pid != 0).then_some(pid)
    });
    (
        pid,
        foreground_owner(
            pid,
            std::process::id(),
            game_pid,
            overlay_pid,
            game_available,
        ),
    )
}

pub fn league_game_is_foreground() -> bool {
    matches!(
        // SAFETY: a parameterless query of the foreground window.
        foreground_window_owner(APP_HANDLE.get(), unsafe { GetForegroundWindow() }).1,
        ForegroundOwner::Game | ForegroundOwner::Overlay
    )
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
/// path, the reassert and the fullscreen check would never run. It is also the
/// only path while no `ForegroundHook` exists.
/// Returns false if no game window is found. The caller can then fall back to its
/// existing topmost toggle.
pub fn reassert_and_check(app: &Handle) -> bool {
    // `league_game_is_foreground` has no handle parameter and reads this static to
    // tell the overlay process from a foreign window. The hook used to set it at
    // boot; without a hook the poll must bind it.
    bind_app_handle(app);
    let Some(game_hwnd) = find_league_game_window() else {
        return false;
    };
    if matches!(
        // SAFETY: a parameterless query of the foreground window.
        foreground_window_owner(Some(app), unsafe { GetForegroundWindow() }).1,
        ForegroundOwner::Game | ForegroundOwner::Overlay
    ) {
        on_league_foreground(app, game_hwnd);
    } else {
        on_league_background(app);
    }
    true
}

/// Set once a hook callback has panicked, so a panic that repeats on every
/// foreground change is reported once instead of flooding the log.
static HOOK_PANICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The `WINEVENTPROC` that `SetWinEventHook` calls on the hook thread for each
/// foreground change on the desktop.
///
/// # Safety
///
/// Only USER32 calls this, through the hook installed in [`hook_thread`], with
/// the arguments of one `EVENT_SYSTEM_FOREGROUND` event. The body itself holds
/// no unsafe precondition: it only reads its by-value arguments.
unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // A panic must not reach this `extern "system"` frame: Rust aborts the
    // whole process there (main window, in-process backend and, through the
    // kill-on-close job, the overlay child). Losing one event is harmless; the
    // per-second poll (`reassert_and_check`) covers the same job.
    let handled =
        std::panic::catch_unwind(|| on_foreground_event(event, hwnd, id_object, id_child));
    if handled.is_err() && !HOOK_PANICKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!(
            "companion-win: the foreground hook callback panicked; the event is dropped and the per-second poll takes over"
        );
    }
}

fn on_foreground_event(event: u32, hwnd: HWND, id_object: i32, id_child: i32) {
    // id_object == 0 (OBJID_WINDOW) and id_child == 0 (CHILDID_SELF) mean a real
    // top-level window change, not an internal control event.
    if event != EVENT_SYSTEM_FOREGROUND || id_object != 0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }
    if let Some(app) = APP_HANDLE.get() {
        match foreground_window_owner(Some(app), hwnd).1 {
            owner if owner.keeps_game_foreground() => {
                if let Some(game) = find_league_game_window() {
                    on_league_foreground(app, game);
                }
            }
            _ => on_league_background(app),
        }
    }
}

/// Owner of the foreground hook. While it lives, one dedicated thread holds the
/// hook and pumps its messages; dropping it unhooks and ends that thread. It is
/// `Send`, so it may be dropped from any tokio thread: the unhook never runs on
/// the dropping thread, it runs on the thread that installed the hook (the
/// only one Windows allows to remove it).
pub struct ForegroundHook {
    thread: Option<std::thread::JoinHandle<bool>>,
    /// Set only while the hook is installed. A failed install leaves `None`, so
    /// `stop` never posts `WM_QUIT` to a thread id that may already be reused.
    thread_id: Option<u32>,
}

impl ForegroundHook {
    /// Posts `WM_QUIT` and waits for the hook thread. Returns whether the hook was
    /// removed again on the thread that installed it. A second call does nothing.
    fn stop(&mut self) -> bool {
        let Some(thread) = self.thread.take() else {
            return false;
        };
        if let Some(thread_id) = self.thread_id.take() {
            // The queue exists (created before the install was reported), so a quit
            // posted at any time is kept until the pump reads it.
            // SAFETY: plain values only. `thread_id` names the hook thread,
            // which is still alive: it is joined only below.
            unsafe {
                let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        // Bounded: the pump only dispatches `win_event_proc`, which queues work
        // and never waits for the dropping thread.
        thread.join().unwrap_or(false)
    }
}

impl Drop for ForegroundHook {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Body of the hook thread. Installs, pumps and unhooks on this one thread:
/// `WINEVENT_OUTOFCONTEXT` callbacks arrive only through the message loop of the
/// installing thread, and `UnhookWinEvent` fails on any other thread.
fn hook_thread(
    event_min: u32,
    event_max: u32,
    event_proc: WINEVENTPROC,
    flags: u32,
    ready: std::sync::mpsc::Sender<Option<u32>>,
) -> bool {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a live local every message call reads or writes on this
    // thread. `event_proc` is an `extern "system"` fn with the WINEVENTPROC
    // signature and lives for the whole program. The hook is installed,
    // pumped and removed on this one thread, as `WINEVENT_OUTOFCONTEXT` and
    // `UnhookWinEvent` require.
    unsafe {
        // Creates the message queue before `ready`, so a `WM_QUIT` posted right
        // after the install report is not lost.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let hook = SetWinEventHook(event_min, event_max, None, event_proc, 0, 0, flags);
        if hook.0.is_null() {
            let _ = ready.send(None);
            return false;
        }
        let _ = ready.send(Some(GetCurrentThreadId()));
        // 0 is WM_QUIT, -1 an error: either way the pump ends and the hook goes.
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnhookWinEvent(hook).as_bool()
    }
}

fn spawn_hook(
    event_min: u32,
    event_max: u32,
    event_proc: WINEVENTPROC,
    flags: u32,
) -> ForegroundHook {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("foreground-hook".into())
        .spawn(move || hook_thread(event_min, event_max, event_proc, flags, ready_tx))
        .ok();
    // A failed install or spawn is not an error for the caller: the per-second
    // poll (`reassert_and_check`) covers the same job, just later.
    let thread_id = thread.as_ref().and_then(|_| ready_rx.recv().ok().flatten());
    ForegroundHook { thread, thread_id }
}

fn spawn_foreground_hook(event_proc: WINEVENTPROC, flags: u32) -> ForegroundHook {
    spawn_hook(
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_FOREGROUND,
        event_proc,
        flags,
    )
}

/// Installs the foreground hook for as long as the returned guard lives. Call it
/// only while the native overlay is demanded and drop the guard when it is not;
/// without a guard no hook, no thread and no message pump exist. This is the
/// event-driven complement to the timer poll in `game_watcher::poll_live_client`.
/// It reacts at once when the LoL game window comes to the foreground, instead
/// of waiting for the next tick, and the poll stays the fallback either way.
/// Callable from any thread. The callback runs on the hook's own thread and only
/// queues work through `run_on_main_thread`. Two live guards install two hooks,
/// so keep one.
pub fn install_foreground_hook(app: Handle) -> ForegroundHook {
    bind_app_handle(&app);
    spawn_foreground_hook(
        Some(win_event_proc),
        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, ShowWindow, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE,
        WS_EX_NOACTIVATE, WS_POPUP,
    };

    const TEST_EVENT_OBJECT_SHOW: u32 = 0x8002;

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

    // Keep separate counters: NotifyWinEvent reaches every hook in the process.
    static HOOK_EVENTS: AtomicUsize = AtomicUsize::new(0);
    static HOOK_EVENTS_OTHER_THREAD: AtomicUsize = AtomicUsize::new(0);

    /// Test WINEVENTPROC: counts the events it receives.
    ///
    /// # Safety
    ///
    /// Only USER32 calls this, through a test hook; the body only bumps a
    /// static counter and reads none of its arguments.
    unsafe extern "system" fn count_events(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        HOOK_EVENTS.fetch_add(1, Ordering::SeqCst);
    }

    /// Second test WINEVENTPROC with its own counter.
    ///
    /// # Safety
    ///
    /// As for [`count_events`]: called only by USER32, and the body reads none
    /// of its arguments.
    unsafe extern "system" fn count_events_other_thread(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        HOOK_EVENTS_OTHER_THREAD.fetch_add(1, Ordering::SeqCst);
    }

    /// Create and show a window so USER32 emits a real object-show event.
    fn notify_foreground() {
        // SAFETY: the class and title are static `w!` literals and no parent,
        // menu or creation data is passed; the window is shown and destroyed
        // on the thread that created it.
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_NOACTIVATE.0),
                w!("STATIC"),
                w!("Companion hook test"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .expect("test window");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = DestroyWindow(hwnd);
        }
    }

    fn spawn_test_hook(callback: WINEVENTPROC) -> ForegroundHook {
        spawn_hook(
            TEST_EVENT_OBJECT_SHOW,
            TEST_EVENT_OBJECT_SHOW,
            callback,
            WINEVENT_OUTOFCONTEXT,
        )
    }

    fn wait_for(counter: &AtomicUsize, at_least: usize) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if counter.load(Ordering::SeqCst) >= at_least {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn foreground_hook_delivers_only_while_the_guard_lives() {
        let mut hook = spawn_test_hook(Some(count_events));

        assert!(hook.thread_id.is_some(), "hook not installed");
        notify_foreground();
        assert!(wait_for(&HOOK_EVENTS, 1), "event never reached the hook");

        assert!(hook.stop(), "unhook failed on the installing thread");
        assert!(hook.thread.is_none() && hook.thread_id.is_none());
        let seen = HOOK_EVENTS.load(Ordering::SeqCst);
        notify_foreground();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(HOOK_EVENTS.load(Ordering::SeqCst), seen);

        assert!(!hook.stop());
    }

    #[test]
    fn foreground_hook_dropped_on_another_thread_unhooks_on_its_own_thread() {
        let hook = spawn_test_hook(Some(count_events_other_thread));
        assert!(hook.thread_id.is_some(), "hook not installed");
        notify_foreground();
        assert!(wait_for(&HOOK_EVENTS_OTHER_THREAD, 1));
        // UnhookWinEvent must still run on the installing thread.
        let unhooked = std::thread::spawn(move || {
            let mut hook = hook;
            hook.stop()
        })
        .join()
        .unwrap();
        assert!(unhooked);
        let seen = HOOK_EVENTS_OTHER_THREAD.load(Ordering::SeqCst);
        notify_foreground();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(HOOK_EVENTS_OTHER_THREAD.load(Ordering::SeqCst), seen);
    }

    #[test]
    fn overlay_above_target_none_when_window_missing() {
        let order = vec![10i64, 20, 30];
        assert_eq!(overlay_above_target(&order, &10, &999), None);
        assert_eq!(overlay_above_target(&order, &999, &10), None);
    }
}
