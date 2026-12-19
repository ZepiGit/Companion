//! Windows process order: data directory, logging, one instance, the
//! in-process backend, then the Dioxus window.
//!
//! Decisions live in the sibling modules. This file only orders the steps and
//! owns the window.

use super::overlay_child;
use super::{
    cache_dir, is_show_request, navigation_allowed, pipe_missing_or_busy, registry_value,
    tray_action, webview_data_dir, win32_io_error, AutostartChange, InstanceRole, TrayAction,
    MENU_QUIT, MENU_SHOW, RUN_KEY_NAME, SHOW_MESSAGE,
};
use companion_backend::host::{
    Handle, Host, LoadingTarget, LoadingTargetProbe, LoadscreenWindow, RectPx,
};
use companion_backend::inproc::{InProcBackend, StandaloneParts};
use companion_backend::overlay_windows::OverlayWindows;
use companion_backend::paths;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::index::{index_html, WINDOW_HEIGHT, WINDOW_WIDTH};

pub struct Launch {
    pub smoke: bool,
    pub browser_args: Option<String>,
}

/// WebView2's DevTools port opens an unauthenticated endpoint any local
/// process could drive the page through. Only debug builds and the CI smoke
/// build (feature `cdp-smoke`) accept the flag; the shipped release exe
/// ignores it like any unknown argument.
const DEBUG_PORT_FLAG: bool = cfg!(any(debug_assertions, feature = "cdp-smoke"));

pub fn parse_args<I>(args: I) -> Launch
where
    I: IntoIterator<Item = String>,
{
    let mut smoke = false;
    let mut browser_args = None;
    for arg in args {
        if arg == "--smoke" {
            smoke = true;
        } else if DEBUG_PORT_FLAG && arg.starts_with("--remote-debugging-port=") {
            browser_args = Some(arg);
        }
    }
    Launch {
        smoke,
        browser_args,
    }
}

/// Data directory, logging, the single-instance check, then the backend.
/// A second start sends the show request and exits before any of that.
pub fn boot() -> Result<(Arc<InProcBackend>, PathBuf), String> {
    let data = paths::data_dir()?;
    // A file where the profile directory must be is a start error. Dioxus
    // would otherwise fall back to %LOCALAPPDATA%/<exe name>. The resolved
    // path travels to `window_config`, so the check exists once.
    let webview_data = webview_data_dir()?;
    let logs = paths::log_dir()?;
    logging::start(&logs);
    if instance::claim() == InstanceRole::Secondary {
        instance::ask_primary_to_show();
        std::process::exit(0);
    }
    instance::listen_for_show();
    let backend = Arc::new(build_backend(&data)?);
    // Before any task runs. The watcher polls reassert_and_check immediately,
    // and that reads this handle.
    let _ = PROCESS_HANDLE.set(backend.handle().clone());
    companion_win::win_overlay::bind_app_handle(backend.handle());
    let native =
        overlay_child::overlay_process_wanted(std::env::var("COMPANION_OVERLAY").ok().as_deref());
    if native {
        // Preserve window requests before the renderer owns any HWNDs.
        backend
            .handle()
            .backend()
            .native_windows
            .activate_with(None, None);
    }
    companion_backend::startup::start(&backend)?;
    if native {
        overlay::start(Arc::clone(&backend));
    }
    // autoStart_v1 is applied only when the user flips #auto-start. A stored
    // value, including one the old app wrote, must not touch the Run key here.
    Ok((backend, webview_data))
}

fn build_backend(data: &Path) -> Result<InProcBackend, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let handle = runtime.handle().clone();
    // The host keeps the runtime. Dropping the backend drops both.
    let runtime = Arc::new(runtime);
    let cache = cache_dir()?;
    std::fs::create_dir_all(&cache).map_err(|error| error.to_string())?;
    let host = DesktopHost {
        parts: StandaloneParts::default(),
        cache_dir: cache,
        runtime: handle.clone(),
        _runtime: runtime,
    };
    Ok(InProcBackend::new(
        Handle::new(host, handle),
        data.to_path_buf(),
        env!("CARGO_PKG_VERSION"),
    ))
}

struct DesktopHost {
    parts: StandaloneParts,
    cache_dir: PathBuf,
    runtime: tokio::runtime::Handle,
    /// Owns the runtime the handle was taken from. Dropping the host drops it.
    _runtime: Arc<tokio::runtime::Runtime>,
}

impl Host for DesktopHost {
    fn backend(&self) -> companion_backend::backend::Backend<'_> {
        self.parts.backend()
    }

    fn shell_loadscreen_window(&self) -> &dyn LoadscreenWindow {
        &NO_WINDOW
    }

    fn shell_overlay_window(&self) -> &dyn OverlayWindows {
        &NO_WINDOW
    }

    fn probe_loading_target(&self, previous: Option<LoadingTarget>) -> LoadingTargetProbe {
        let previous = previous.map(|target| companion_win::win_overlay::LoadingTarget {
            hwnd: target.hwnd,
            pid: target.pid,
        });
        match companion_win::win_overlay::probe_loading_target(previous) {
            companion_win::win_overlay::LoadingTargetProbe::Present {
                target,
                bounds,
                foreground,
            } => LoadingTargetProbe::Present {
                target: LoadingTarget {
                    hwnd: target.hwnd,
                    pid: target.pid,
                },
                bounds: bounds.map(host_rect),
                foreground,
            },
            companion_win::win_overlay::LoadingTargetProbe::Absent => LoadingTargetProbe::Absent,
            companion_win::win_overlay::LoadingTargetProbe::Unknown => LoadingTargetProbe::Unknown,
        }
    }

    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
        let native = self.parts.backend().native_windows;
        if native.is_active() {
            OverlayWindows::primary_monitor(&native.overlay)
        } else {
            None
        }
    }

    fn run_on_main_thread_boxed(&self, job: Box<dyn FnOnce() + Send>) -> Result<(), String> {
        self.runtime.spawn_blocking(job);
        Ok(())
    }

    fn app_cache_dir(&self) -> Result<PathBuf, String> {
        Ok(self.cache_dir.clone())
    }

    fn reset_fullscreen_hint(&self) {
        self.parts.core.state.fullscreen_hint.reset();
    }

    fn league_game_is_foreground(&self) -> bool {
        companion_win::win_overlay::league_game_is_foreground()
    }

    fn reassert_and_check(&self) -> bool {
        PROCESS_HANDLE
            .get()
            .is_some_and(companion_win::win_overlay::reassert_and_check)
    }

    fn reassert_hardening(&self) {
        // No shell window paints the overlay. The overlay process hardens its
        // own windows; this host has none.
    }

    fn league_game_pid(&self) -> Option<u32> {
        companion_win::win_overlay::league_game_pid()
    }

    fn league_game_client_bounds(&self) -> Option<RectPx> {
        companion_win::win_overlay::league_game_client_bounds().map(host_rect)
    }

    fn league_monitor_rect(&self) -> Option<RectPx> {
        companion_win::win_overlay::league_monitor_rect().map(host_rect)
    }
}

/// A NUL-terminated UTF-16 copy of `text`, the form the wide Win32 calls take.
fn wide_nul_terminated(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn host_rect(rect: companion_win::win_overlay::RectPx) -> RectPx {
    RectPx {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

static NO_WINDOW: NoShellWindow = NoShellWindow;

/// Set once `boot` has the handle the tasks share. The poll path reads it.
static PROCESS_HANDLE: OnceLock<Handle> = OnceLock::new();

struct NoShellWindow;

impl OverlayWindows for NoShellWindow {
    fn exists(&self) -> bool {
        false
    }
    fn is_visible(&self) -> Option<bool> {
        None
    }
    fn outer_position(&self) -> Option<(i32, i32)> {
        None
    }
    fn outer_size(&self) -> Option<(u32, u32)> {
        None
    }
    fn set_position(&self, _: i32, _: i32) {}
    fn set_size(&self, _: u32, _: u32) {}
    fn set_focusable(&self, _: bool) {}
    fn set_ignore_cursor_events(&self, _: bool) {}
    fn show(&self) {}
    fn hide(&self) {}
    fn reassert_topmost(&self) {}
    fn hwnd(&self, _: companion_ipc::protocol::WindowTarget) -> Option<isize> {
        None
    }
    fn primary_monitor(&self) -> Option<(i32, i32, u32, u32)> {
        None
    }
}

impl LoadscreenWindow for NoShellWindow {
    fn probe_loading_target(&self, _previous: Option<LoadingTarget>) -> LoadingTargetProbe {
        LoadingTargetProbe::Unknown
    }
    fn exists(&self) -> bool {
        false
    }
    fn outer_position(&self) -> Option<(i32, i32)> {
        None
    }
    fn inner_size(&self) -> Option<(u32, u32)> {
        None
    }
    fn outer_size(&self) -> Option<(u32, u32)> {
        None
    }
    fn is_visible(&self) -> Option<bool> {
        None
    }
    fn set_position(&self, _: i32, _: i32) {}
    fn set_size(&self, _: u32, _: u32) {}
    fn set_ignore_cursor_events(&self, _: bool) {}
    fn show(&self) -> Result<(), String> {
        Ok(())
    }
    fn hide(&self) {}
    fn reassert_topmost(&self) {}
    fn reassert_hardening(&self) {}
}

pub fn window_config(launch: &Launch, webview_data: std::path::PathBuf) -> dioxus::desktop::Config {
    let window = dioxus::desktop::WindowBuilder::new()
        .with_title("LoL Companion")
        .with_decorations(false)
        .with_inner_size(dioxus::desktop::LogicalSize::new(
            WINDOW_WIDTH,
            WINDOW_HEIGHT,
        ))
        .with_min_inner_size(dioxus::desktop::LogicalSize::new(
            WINDOW_WIDTH,
            WINDOW_HEIGHT,
        ));
    // `boot` resolved and created the profile directory already; a second
    // `expect` on the same path was one failure mode, not two.
    let dir = webview_data;
    let mut config = dioxus::desktop::Config::new()
        .with_window(window)
        .with_close_behaviour(dioxus::desktop::WindowCloseBehaviour::WindowHides)
        .with_disable_context_menu(true)
        .with_custom_index(index_html())
        .with_root_name("dioxus-root")
        .with_data_directory(dir)
        .with_navigation_handler(navigation_allowed);
    if let Some(args) = &launch.browser_args {
        config = config.with_windows_browser_args(args);
    }
    config
}

pub fn on_tray(id: &str) -> Option<TrayAction> {
    tray_action(id)
}

pub fn menu_ids() -> (&'static str, &'static str) {
    (MENU_SHOW, MENU_QUIT)
}

pub fn apply_autostart(enabled: bool) -> Result<(), String> {
    autostart::apply(if enabled {
        AutostartChange::Set
    } else {
        AutostartChange::Remove
    })
}

pub fn install_show_wake(wake: impl Fn() + Send + 'static) {
    instance::install_wake(wake);
}

pub fn take_show_request() -> bool {
    instance::take_show()
}

mod logging {
    use std::path::Path;

    pub fn start(directory: &Path) {
        use tracing_subscriber::fmt::writer::MakeWriterExt;
        let file = tracing_appender::rolling::RollingFileAppender::builder()
            .rotation(tracing_appender::rolling::Rotation::DAILY)
            .filename_prefix("companion")
            .filename_suffix("log")
            .max_log_files(5)
            .build(directory)
            .ok();
        let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
            tracing_subscriber::EnvFilter::new(format!(
                "off,companion_app=info,overlay_child=info,{}",
                companion_backend::LOG_DIRECTIVE
            ))
        });
        let built = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false);
        if let Some(file) = file {
            let _ = built.with_writer(file.and(std::io::stdout)).try_init();
        } else {
            let _ = built.try_init();
        }
    }
}

mod instance {
    use super::{
        is_show_request, pipe_missing_or_busy, wide_nul_terminated, win32_io_error, InstanceRole,
        SHOW_MESSAGE,
    };
    use crate::desktop::{instance_names, retry_show, single_instance::SHOW_RETRY, SHOW_ATTEMPTS};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    /// The mutex and show-pipe names of this start, read once.
    fn names() -> &'static (String, String) {
        static NAMES: OnceLock<(String, String)> = OnceLock::new();
        NAMES.get_or_init(|| instance_names(std::env::var("COMPANION_DATA_DIR").ok().as_deref()))
    }

    /// The show pipe set this. The shell effect, which runs inside the Dioxus
    /// scope, consumes it. The pipe thread itself never calls `window()`.
    static SHOW_PENDING: AtomicBool = AtomicBool::new(false);
    /// Wakes the event loop. The installed closure calls
    /// `Window::request_redraw`; the loop turns that into `WM_PAINT`, delivers
    /// it to the Dioxus wry handler, and the handler consumes
    /// [`SHOW_PENDING`]. A raw handler cannot name that event type, so the
    /// closure is installed from inside the Dioxus scope (`main.rs`).
    static WAKE: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

    pub fn install_wake(wake: impl Fn() + Send + 'static) {
        if let Ok(mut slot) = WAKE.lock() {
            if slot.is_none() {
                *slot = Some(Box::new(wake));
            }
        }
    }

    pub fn take_show() -> bool {
        SHOW_PENDING.swap(false, Ordering::AcqRel)
    }

    fn poke() {
        if let Ok(slot) = WAKE.lock() {
            if let Some(wake) = slot.as_ref() {
                wake();
            }
        }
    }

    pub fn claim() -> InstanceRole {
        // `CreateMutex` reports whether this call created the mutex; only
        // the creator is the primary instance.
        if create_mutex() {
            InstanceRole::Primary
        } else {
            InstanceRole::Secondary
        }
    }

    fn create_mutex() -> bool {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;
        let wide = wide_nul_terminated(&names().0);
        // SAFETY: `wide` is an owned, NUL-terminated UTF-16 buffer that lives
        // until the end of this function, so the name pointer is valid for
        // the call; no security attributes are passed. The returned handle is
        // deliberately never closed: the named mutex must exist for as long
        // as this process is the primary instance.
        let created = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) };
        // SAFETY: GetLastError takes no arguments and only reads this
        // thread's last-error value, which CreateMutexW just set (it sets
        // ERROR_ALREADY_EXISTS on success when the mutex existed).
        created.is_ok() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
    }

    pub fn ask_primary_to_show() {
        // The primary creates the mutex before the pipe exists, and the pipe
        // has one instance. One failed open would exit without a show request.
        for attempt in 0..SHOW_ATTEMPTS {
            match write_show() {
                Ok(()) => return,
                Err(error) if retry_show(attempt, pipe_missing_or_busy(&error)) => {
                    std::thread::sleep(SHOW_RETRY);
                }
                Err(error) => {
                    tracing::warn!(%error, "running instance did not answer the show request");
                    return;
                }
            }
        }
    }

    pub fn listen_for_show() {
        std::thread::spawn(|| loop {
            match read_show() {
                Some(bytes) if is_show_request(&bytes) => {
                    SHOW_PENDING.store(true, Ordering::Release);
                    poke();
                }
                // A failed accept must not end the listener. The next start
                // still has to reach this process.
                _ => std::thread::sleep(std::time::Duration::from_millis(200)),
            }
        });
    }

    fn write_show() -> std::io::Result<()> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE};
        use windows::Win32::Storage::FileSystem::{
            CreateFileW, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING,
        };
        let wide = wide_nul_terminated(&names().1);
        // SAFETY: `wide` is an owned, NUL-terminated UTF-16 pipe name alive
        // across the call; security attributes and the template handle are
        // None. The returned handle is owned here and closed below.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
        .map_err(|error| win32_io_error(error.code().0))?;
        let bytes = SHOW_MESSAGE.as_bytes();
        let mut written = 0_u32;
        // SAFETY: `handle` is the pipe CreateFileW just opened (the error
        // case returned above). It was opened without FILE_FLAG_OVERLAPPED
        // and no OVERLAPPED is passed, so the write is synchronous and the
        // API is done with `bytes` (a 'static str) and `written` (a live
        // local) when it returns; the slice carries its own length.
        let wrote = unsafe { WriteFile(handle, Some(bytes), Some(&mut written), None) };
        // SAFETY: `handle` is owned by this function, closed exactly once
        // here and not used afterwards.
        let _ = unsafe { CloseHandle(handle) };
        wrote.map_err(|error| win32_io_error(error.code().0))?;
        Ok(())
    }

    fn read_show() -> Option<Vec<u8>> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_PIPE_CONNECTED};
        use windows::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
        use windows::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_TYPE_BYTE, PIPE_WAIT,
        };
        let wide = wide_nul_terminated(&names().1);
        // SAFETY: `wide` is an owned, NUL-terminated UTF-16 pipe name alive
        // across the call; no security attributes are passed. The returned
        // handle is checked for INVALID_HANDLE_VALUE below and then owned
        // (and closed) by this function.
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide.as_ptr()),
                PIPE_ACCESS_INBOUND,
                // A remote client (same credentials, SMB pipe access) must not
                // be able to write "show" and pop the overlay up.
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64,
                64,
                0,
                None,
            )
        };
        if handle.is_invalid() {
            return None;
        }
        // SAFETY: `handle` is the valid pipe created above. The pipe was
        // created without FILE_FLAG_OVERLAPPED and no OVERLAPPED is passed,
        // so the call blocks until a client connects and keeps no pointer.
        let connected = unsafe { ConnectNamedPipe(handle, None) };
        // A client that connected between create and connect is success.
        // SAFETY: GetLastError takes no arguments and reads this thread's
        // last-error value, which the failed ConnectNamedPipe just set.
        let already = connected.is_err() && unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
        if connected.is_err() && !already {
            // SAFETY: `handle` is owned here, closed once on this early
            // return and not used afterwards.
            let _ = unsafe { CloseHandle(handle) };
            return None;
        }
        let mut buf = [0_u8; 16];
        let mut read = 0_u32;
        // SAFETY: `handle` is the connected pipe from above. The read is
        // synchronous (no overlapped mode, no OVERLAPPED), so the API writes
        // at most `buf.len()` bytes into the live stack array `buf` (the
        // slice passes its own length) and the count into the live local
        // `read`, and keeps neither pointer after it returns.
        let got = unsafe { ReadFile(handle, Some(&mut buf), Some(&mut read), None) };
        // SAFETY: `handle` is owned here, closed exactly once and not used
        // afterwards.
        let _ = unsafe { CloseHandle(handle) };
        got.ok()?;
        Some(buf[..read as usize].to_vec())
    }
}

mod autostart {
    use super::{registry_value, AutostartChange, RUN_KEY_NAME};
    use std::os::windows::ffi::OsStrExt;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn apply(change: AutostartChange) -> Result<(), String> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_SET_VALUE, REG_SZ,
        };
        // Read the executable before the key is open. The `?` here is the one
        // early return that would otherwise leave `key` open.
        let executable = match change {
            AutostartChange::Remove => None,
            AutostartChange::Set => {
                let exe = std::env::current_exe().map_err(|error| error.to_string())?;
                Some(exe)
            }
        };
        let mut key = HKEY::default();
        // SAFETY: HKEY_CURRENT_USER is a predefined key that needs no open.
        // The subkey name is an HSTRING temporary that lives until the end of
        // this statement, i.e. across the call, and `key` is a live local the
        // API writes the opened handle into.
        let opened = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(RUN_KEY),
                None,
                KEY_SET_VALUE,
                &mut key,
            )
        };
        if opened != ERROR_SUCCESS {
            return Err(format!("autostart key: {opened:?}"));
        }
        let name = HSTRING::from(RUN_KEY_NAME);
        let result = match change {
            // SAFETY: `key` was opened above with KEY_SET_VALUE (the error
            // case returned) and is closed only after this call; `name` is an
            // owned HSTRING alive across it.
            AutostartChange::Remove => unsafe { RegDeleteValueW(key, &name) },
            AutostartChange::Set => {
                let exe = executable
                    .as_deref()
                    .expect("Set has read the executable path");
                // REG_SZ data is the UTF-16 string including its NUL, as
                // bytes in memory order. Encoding the OsString keeps a path
                // that is not valid Unicode exactly as the file system has it.
                let data: Vec<u8> = registry_value(exe)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .flat_map(u16::to_ne_bytes)
                    .collect();
                // SAFETY: `key` was opened above with KEY_SET_VALUE and is
                // closed only after this call; `name` is an owned HSTRING and
                // `data` an owned buffer, both alive for the whole call. The
                // slice passes its own pointer and length, so the API reads
                // exactly `data.len()` initialised bytes.
                unsafe { RegSetValueExW(key, &name, None, REG_SZ, Some(&data)) }
            }
        };
        // SAFETY: `key` is the handle RegOpenKeyExW opened above; it is
        // closed exactly once here and not used afterwards.
        let _ = unsafe { RegCloseKey(key) };
        // Removing a name that is not there is the wanted state.
        let gone = matches!(change, AutostartChange::Remove) && result == ERROR_FILE_NOT_FOUND;
        if result == ERROR_SUCCESS || gone {
            Ok(())
        } else {
            Err(format!("autostart value: {result:?}"))
        }
    }
}

mod overlay {
    use super::Arc;
    use companion_backend::host::Handle;
    use companion_backend::inproc::InProcBackend;
    use companion_backend::overlay_windows::ChildProcess;
    use companion_ipc::backend::Backend;
    use companion_ipc::{AppEvent, CommandName, EventName};
    use companion_overlay::cli::OVERLAY_TITLE;
    use companion_overlay::window::LOADSCREEN_TITLE;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;

    static STOPPING: AtomicBool = AtomicBool::new(false);
    static BACKEND: OnceLock<Arc<InProcBackend>> = OnceLock::new();
    /// The job the running child is in. Quit drops it, which is what ends the
    /// child. The same lock serializes child creation with shutdown.
    static JOB: std::sync::Mutex<Option<KillOnCloseJob>> = std::sync::Mutex::new(None);

    /// The raw value of a Win32 `HANDLE`. The windows type is a pointer and
    /// is not `Send`, so a static job slot cannot hold it. Drop closes that
    /// value; nothing else reads it.
    struct KillOnCloseJob(usize);

    impl Drop for KillOnCloseJob {
        fn drop(&mut self) {
            let handle = windows::Win32::Foundation::HANDLE(self.0 as *mut std::ffi::c_void);
            // SAFETY: the only constructor (`bind_child`) stores the handle a
            // successful CreateJobObjectW returned. The type is neither Clone
            // nor Copy and nothing else closes the value, so this Drop closes
            // a live handle exactly once.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };
        }
    }

    // Clear the identity even when a child attempt fails or its future is cancelled.
    struct ChildRegistration<'a>(&'a Handle);

    impl Drop for ChildRegistration<'_> {
        fn drop(&mut self) {
            self.0.backend().native_windows.set_child(None);
        }
    }

    pub fn end() {
        STOPPING.store(true, Ordering::Release);
        forget_job();
    }

    pub fn start(backend: Arc<InProcBackend>) {
        let handle = backend.handle().clone();
        let _ = BACKEND.set(backend);
        handle.runtime().spawn(async move {
            supervise(handle).await;
        });
    }

    async fn supervise(handle: Handle) {
        let mut deaths = 0_u32;
        let mut quick_deaths = 0_u32;
        while !STOPPING.load(Ordering::Acquire) {
            handle.wait_renderer_change(false).await;
            let started = std::time::Instant::now();
            let hook = companion_win::win_overlay::install_foreground_hook(handle.clone());
            let mut retired = false;
            let outcome = run_child(&handle, &mut retired).await;
            drop(hook);
            if retired {
                deaths = 0;
                quick_deaths = 0;
                continue;
            }
            if let Err(error) = outcome {
                tracing::warn!(error = %error, "overlay child failed");
            }
            let Some(pause) = super::overlay_child::respawn_pause(
                &mut deaths,
                &mut quick_deaths,
                started.elapsed(),
                STOPPING.load(Ordering::Acquire),
            ) else {
                if !STOPPING.load(Ordering::Acquire) {
                    tracing::error!(
                        "overlay process is not restarted until Companion is restarted"
                    );
                }
                return;
            };
            tokio::select! {
                () = handle.wait_renderer_change(true) => {
                    deaths = 0;
                    quick_deaths = 0;
                }
                () = tokio::time::sleep(pause) => {}
            }
        }
    }

    async fn run_child(handle: &Handle, retired: &mut bool) -> std::io::Result<()> {
        use tokio::io::AsyncBufReadExt;

        let child_registration = ChildRegistration(handle);
        // One shipped exe: the child is this binary with the overlay
        // subcommand, so no companion-overlay.exe has to sit beside it.
        let own = std::env::current_exe()?;
        let mut child = {
            // end() waits for this lock, so it also kills a child created concurrently.
            let mut job = JOB
                .lock()
                .map_err(|_| std::io::Error::other("overlay child job lock poisoned"))?;
            if STOPPING.load(Ordering::Acquire) {
                return Ok(());
            }
            let child = tokio::process::Command::new(own)
                .arg(companion_overlay::cli::SUBCOMMAND)
                .arg("--pipe")
                // The child keeps the pipe only when this process serves it.
                .arg("--host-pid")
                .arg(std::process::id().to_string())
                .stderr(std::process::Stdio::piped())
                // A failed job bind must not leave the half-started child alive.
                .kill_on_drop(true)
                .spawn()?;
            let pid = child
                .id()
                .ok_or_else(|| std::io::Error::other("overlay child has no pid"))?;
            *job = Some(bind_child(pid)?);
            child
        };
        let started = std::time::Instant::now();
        let pid = child
            .id()
            .ok_or_else(|| std::io::Error::other("overlay child has no pid"))?;
        tracing::info!(pid, "overlay child started");
        let stderr = child.stderr.take();
        let forward_stderr = async move {
            if let Some(stderr) = stderr {
                let mut reader = tokio::io::BufReader::new(stderr);
                let mut bytes = Vec::new();
                loop {
                    bytes.clear();
                    match reader.read_until(b'\n', &mut bytes).await {
                        Ok(0) => break,
                        Ok(_) => {
                            let line = String::from_utf8_lossy(&bytes);
                            let line = line.trim_end_matches(['\r', '\n']);
                            tracing::info!(target: "overlay_child", "{line}");
                        }
                        Err(error) => {
                            tracing::warn!(error = %error, "overlay child stderr failed");
                            break;
                        }
                    }
                }
            }
        };
        let lifecycle = async {
            let outcome = async {
                let served = async {
                    let mut server = companion_ipc::pipe::listen()?;
                    let pipe = server.accept(pid).await?;
                    let session = companion_ipc::protocol::session::ServerSession::new(pipe)
                        .await
                        .map_err(|error| std::io::Error::other(format!("{error:?}")))?;
                    {
                        // Serialize with end(): a completed handshake must not restore a stopped child.
                        let job = JOB.lock().map_err(|_| {
                            std::io::Error::other("overlay child job lock poisoned")
                        })?;
                        if STOPPING.load(Ordering::Acquire) || job.is_none() {
                            return Ok(());
                        }
                        handle
                            .backend()
                            .native_windows
                            .set_child(Some(ChildProcess {
                                pid,
                                overlay_title: OVERLAY_TITLE.into(),
                                loadscreen_title: LOADSCREEN_TITLE.into(),
                            }));
                    }
                    let events = events_of(handle);
                    let windows = handle.backend().native_windows.messages();
                    tokio::select! {
                        result = session.serve_with_windows(dispatch, events, windows) =>
                            result.map_err(|error| std::io::Error::other(format!("{error:?}"))),
                        () = companion_backend::hold_keys::monitor(handle) => Ok(()),
                    }
                };
                tokio::select! {
                    biased;
                    () = handle.wait_renderer_change(true) => {
                        *retired = true;
                        Ok(())
                    }
                    result = served => result,
                    status = child.wait() => status.map(|_| ()),
                }
            }
            .await;
            drop(child_registration);
            let _ = child.start_kill();
            // Closing the job also closes inherited stderr handles in any
            // surviving descendants, so the reader can finish at EOF.
            forget_job();
            let status = child.wait().await;
            let lived_ms = started.elapsed().as_millis();
            if *retired {
                tracing::info!(lived_ms, "overlay child stopped: no consumer");
            } else {
                tracing::warn!(?status, lived_ms, "overlay child exited");
            }
            outcome.and(status.map(|_| ()))
        };
        // An inherited pipe handle must not hold up the next child attempt.
        tokio::pin!(lifecycle, forward_stderr);
        tokio::select! {
            outcome = &mut lifecycle => {
                if tokio::time::timeout(
                    std::time::Duration::from_millis(250),
                    &mut forward_stderr,
                )
                .await
                .is_err()
                {
                    tracing::warn!("overlay child stderr did not close after exit");
                }
                outcome
            }
            () = &mut forward_stderr => lifecycle.await,
        }
    }

    fn bind_child(pid: u32) -> std::io::Result<KillOnCloseJob> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };
        // The guard owns the job from here on: every early return below
        // drops it and closes the handle, exactly as the manual closes did.
        let job = KillOnCloseJob(
            // SAFETY: an anonymous job with default security: both arguments
            // are None, so no pointer is passed.
            unsafe { CreateJobObjectW(None, None) }
                .map_err(|error| std::io::Error::other(error.to_string()))?
                .0 as usize,
        );
        let job_handle = windows::Win32::Foundation::HANDLE(job.0 as *mut std::ffi::c_void);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `job_handle` is the live job owned by `job`. The info
        // pointer is to the local `limits`, which lives across the call, is
        // the JOBOBJECT_EXTENDED_LIMIT_INFORMATION the info class names, and
        // the length is its exact size (a small constant, so the u32
        // conversion never takes the fallback). The API only reads it.
        let set = unsafe {
            SetInformationJobObject(
                job_handle,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                u32::try_from(std::mem::size_of_val(&limits)).unwrap_or(u32::MAX),
            )
        };
        if let Err(error) = set {
            return Err(std::io::Error::other(error.to_string()));
        }
        // SAFETY: plain values only (access mask, no inheritance, pid); the
        // returned handle is owned here and closed below.
        let process = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) }
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        // SAFETY: `job_handle` is the live job owned by `job` and `process`
        // the handle OpenProcess just returned (the error case returned).
        let assigned = unsafe { AssignProcessToJobObject(job_handle, process) };
        // SAFETY: `process` is owned here, closed exactly once and not used
        // afterwards; the job keeps its own reference to the process.
        let _ = unsafe { CloseHandle(process) };
        if let Err(error) = assigned {
            return Err(std::io::Error::other(error.to_string()));
        }
        // Bound before accept. A child that dies in that window ends the
        // select below on `child.wait`, so the next start is not waiting on
        // that pid.
        Ok(job)
    }

    fn forget_job() {
        let slot = JOB.lock();
        if let Some(backend) = BACKEND.get() {
            backend.handle().backend().native_windows.set_child(None);
        }
        if let Ok(mut slot) = slot {
            *slot = None;
        }
    }

    fn events_of(
        handle: &Handle,
    ) -> std::pin::Pin<Box<dyn futures_util::Stream<Item = AppEvent> + Send>> {
        let queue = handle.backend().events.subscribe_lossless();
        use futures_util::StreamExt;
        // Only the new child needs the move-mode edge sent before its handshake.
        let initial = handle
            .backend()
            .state
            .overlay_interactive()
            .then(|| AppEvent {
                name: EventName::MoveMode,
                payload: serde_json::value::to_raw_value(&serde_json::json!({"on":true}))
                    .expect("move mode serializes"),
            });
        Box::pin(
            futures_util::stream::iter(initial).chain(futures_util::stream::unfold(
                queue,
                |mut queue| async move {
                    loop {
                        let event = queue.recv().await?;
                        if allowed(event.name)
                            && (event.name != EventName::AppStorageChanged
                                || storage_change_allowed(event.payload.get()))
                        {
                            // The payload already is a raw JSON value; it crosses
                            // untouched.
                            return Some((
                                AppEvent {
                                    name: event.name,
                                    payload: event.payload.clone(),
                                },
                                queue,
                            ));
                        }
                    }
                },
            )),
        )
    }

    fn allowed(name: EventName) -> bool {
        use EventName::*;
        matches!(
            name,
            Live | Locale
                | RelicTimers
                | JungleTracker
                | ScoreboardGeometry
                | AugmentSelection
                | MoveMode
                | OverlayControl
                | GlobalKey
                | AppStorageChanged
                | LoadingScreen
        )
    }

    /// A storage change crosses only for a key the overlay reads; the API
    /// keys and the other main-window settings stay in this process.
    fn storage_change_allowed(payload: &str) -> bool {
        serde_json::from_str::<companion_ipc::AppStorageChangedPayload>(payload)
            .is_ok_and(|change| companion_overlay::store::reads_storage_key(&change.key))
    }

    /// The `storage_initialize` answer as the overlay gets it: only the keys
    /// it reads. The kept entries cross unchanged.
    fn overlay_storage(mut answer: serde_json::Value) -> serde_json::Value {
        if let Some(entries) = answer.as_object_mut() {
            entries.retain(|key, _| companion_overlay::store::reads_storage_key(key));
        }
        answer
    }

    async fn dispatch(cmd: String, args: serde_json::Value) -> Result<serde_json::Value, String> {
        const ALLOWED: [CommandName; 16] = [
            CommandName::GetOverlayControl,
            CommandName::SetOverlayMoveMode,
            CommandName::PublishNativeOverlayMinimap,
            CommandName::GetJungleRoute,
            CommandName::GetRelicTimersSnapshot,
            CommandName::GetJungleTrackerSnapshot,
            CommandName::SetJungleTrackerConfig,
            CommandName::GetAugmentSelectionSnapshot,
            CommandName::StorageInitialize,
            CommandName::StorageSet,
            CommandName::StorageRemove,
            CommandName::ReplayRuntimeSnapshot,
            CommandName::GetItemDb,
            CommandName::GetStaticMeta,
            CommandName::GetImage,
            CommandName::GetDataDragonVersion,
        ];
        // Unknown names and known-but-not-allowed names get the same refusal
        // the string allowlist gave both.
        let name = cmd
            .parse::<CommandName>()
            .map_err(|_| "command not available to the overlay".to_owned())?;
        if !ALLOWED.contains(&name) {
            return Err("command not available to the overlay".to_owned());
        }
        let Some(backend) = BACKEND.get() else {
            return Err("overlay dispatch before the backend exists".to_owned());
        };
        let answer = backend.invoke(name, args).await?;
        Ok(if name == CommandName::StorageInitialize {
            overlay_storage(answer)
        } else {
            answer
        })
    }
}

static INSTALLED: OnceLock<Arc<InProcBackend>> = OnceLock::new();

/// Stops overlay restarts and drops the running child's job, including
/// a child that never finished the handshake.
pub fn end_overlay() {
    overlay::end();
}

/// Hands the booted backend to the shell component. Called once, before launch.
pub fn install(backend: Arc<InProcBackend>) {
    let _ = INSTALLED.set(backend);
}

/// The backend `boot` installed, for the window to hold.
pub fn installed() -> Arc<InProcBackend> {
    Arc::clone(
        INSTALLED
            .get()
            .expect("boot installs the backend before launch"),
    )
}

/// `Some` after `install`. Headless tests never call it, and they must not
/// panic on the missing process-global.
pub fn booted() -> Option<Arc<InProcBackend>> {
    INSTALLED.get().map(Arc::clone)
}
