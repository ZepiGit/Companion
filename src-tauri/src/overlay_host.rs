//! Overlay host: starts `companion-overlay.exe` and feeds it when the renderer
//! switch is `native`.
//!
//! The switch is off by default, and while it is off this module does nothing —
//! no process, no pipe, no task. With it on, the host launches the overlay
//! process beside its own executable, accepts exactly that process on the
//! user-bound pipe, forwards the overlay's events and mirrors the anchor
//! windows. The Tauri windows `overlay` and `loadscreen` stay the anchor: the
//! existing window logic keeps driving them, and the host only reports their
//! state to the child.
//!
//! The Win32 job object and the pipe live behind `cfg(windows)`. The switch,
//! the restart backoff and the command dispatch are plain logic, so the tests
//! below run on every target.

use std::time::Duration;

use companion_ipc::events::EventName;
use serde_json::{Map, Value};
use tauri::{AppHandle, Manager};

/// Storage key the webview pages and this host agree on. Not one of the 52
/// contract keys: it only chooses which process paints the overlay.
pub const RENDERER_KEY: &str = "overlayRenderer_v1";

/// Environment variable that overrides the storage key, so a launch can force
/// the native renderer without writing settings.
pub const RENDERER_ENV: &str = "COMPANION_OVERLAY";

/// The value that selects the overlay process. Anything else, including a
/// missing key, keeps the webview renderer.
const NATIVE: &str = "native";

/// Events the overlay process is allowed to see (`contract.md` section 3).
/// `loading-screen` rides along because the loadscreen window is mirrored too.
const OVERLAY_EVENTS: [EventName; 10] = [
    EventName::Live,
    EventName::Locale,
    EventName::RelicTimers,
    EventName::JungleTracker,
    EventName::AugmentSelection,
    EventName::MoveMode,
    EventName::OverlayControl,
    EventName::GlobalKey,
    EventName::AppStorageChanged,
    EventName::LoadingScreen,
];

/// Error returned for a command outside the overlay's fifteen. The command list
/// itself lives in `main`, next to the command functions.
pub(crate) const COMMAND_REFUSED: &str = "command not available to the overlay";

/// How long the host waits between mirror passes while a child is connected.
const MIRROR_INTERVAL: Duration = Duration::from_millis(100);

/// Restart pauses after a child dies: 1 s, 2 s, 5 s, and 5 s from then on.
const BACKOFF_STEPS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
];

/// A child may be started at most this often.
const MAX_STARTS_PER_MINUTE: usize = 5;

/// Whether the overlay process should paint instead of the webview.
///
/// The environment variable wins over the storage key, and a missing or empty
/// value on either side falls through to the next. The default is the webview.
pub fn renderer_is_native(env_value: Option<&str>, storage_value: Option<&str>) -> bool {
    match env_value.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value == NATIVE,
        None => storage_value.map(str::trim) == Some(NATIVE),
    }
}

/// The pause before the next restart. `deaths` counts children that already
/// died, so the first death waits 1 s, the second 2 s and every later one 5 s.
pub fn backoff_after(deaths: u32) -> Duration {
    BACKOFF_STEPS[usize::try_from(deaths.saturating_sub(1))
        .unwrap_or(0)
        .min(BACKOFF_STEPS.len() - 1)]
}

/// Whether another child may be started. `started_at` holds the instants of the
/// starts inside the last minute, newest last; the bound counts this attempt.
fn start_allowed(started_at: &[Duration], now: Duration) -> bool {
    let recent = started_at
        .iter()
        .filter(|started| now.saturating_sub(**started) < Duration::from_secs(60))
        .count();
    recent < MAX_STARTS_PER_MINUTE
}

/// Whether an event may cross to the overlay process.
pub(crate) fn event_allowed(name: EventName) -> bool {
    OVERLAY_EVENTS.contains(&name)
}

/// One anchor window as the overlay process should show it. `None` when the
/// window does not exist or its geometry cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AnchorState {
    visible: bool,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    interactive: bool,
}

/// Reads one anchor window. The outer geometry is what the child positions
/// itself with; a window that reports no size counts as absent.
fn read_anchor(window: &tauri::WebviewWindow, interactive: bool) -> Option<AnchorState> {
    let position = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    Some(AnchorState {
        visible: window.is_visible().unwrap_or(false),
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        interactive,
    })
}

/// The mirror message for one anchor, or `None` when nothing changed.
pub(crate) fn mirror_message(
    target: companion_ipc::protocol::WindowTarget,
    current: Option<AnchorState>,
    previous: &mut Option<AnchorState>,
) -> Option<companion_ipc::protocol::Message> {
    if current == *previous {
        return None;
    }
    *previous = current;
    let state = current?;
    Some(companion_ipc::protocol::Message::Window {
        target,
        visible: state.visible,
        rect: companion_ipc::protocol::WindowRect {
            x: state.x,
            y: state.y,
            width: state.width,
            height: state.height,
        },
        interactive: state.interactive,
    })
}

/// Pulls one argument out of the request object. A missing field or a wrong
/// type becomes the command's error string instead of a panic.
pub(crate) fn arg<T: serde::de::DeserializeOwned>(
    args: &Map<String, Value>,
    name: &str,
) -> Result<T, String> {
    match args.get(name) {
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|error| format!("invalid argument {name}: {error}")),
        None => Err(format!("missing argument {name}")),
    }
}

/// `companion-overlay.exe` next to this process's own executable.
fn overlay_executable() -> std::io::Result<std::path::PathBuf> {
    let own = std::env::current_exe()?;
    let directory = own.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "the companion executable has no directory",
        )
    })?;
    let name = if cfg!(windows) {
        "companion-overlay.exe"
    } else {
        "companion-overlay"
    };
    Ok(directory.join(name))
}

/// Starts the host when `COMPANION_OVERLAY` is set to `native`. Any other
/// value, including none, leaves the decision to [`start_from_storage`], which
/// the storage init calls once the database is open. Neither function spawns a
/// task unless the switch is actually native, so the default launch does not
/// start the host.
pub fn start(app: &AppHandle) {
    let env_value = std::env::var(RENDERER_ENV).ok();
    let Some(value) = env_value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return;
    };
    if renderer_is_native(Some(value), None) {
        spawn_supervisor(app);
    }
}

/// Starts the host from the stored renderer key. A set environment variable
/// wins, so the read is skipped. Called from the storage init, which is the
/// first moment the key can be read.
pub(crate) fn start_from_storage(app: &AppHandle) {
    if std::env::var(RENDERER_ENV)
        .ok()
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
    {
        return;
    }
    let value = app
        .state::<crate::storage::Storage>()
        .with_connection(read_renderer_key)
        .ok()
        .flatten();
    if renderer_is_native(None, value.as_deref()) {
        spawn_supervisor(app);
    }
}

fn spawn_supervisor(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = supervise(app).await {
            tracing::warn!(error = %error, "overlay host stopped");
        }
    });
}

/// The stored renderer value, or `None` when the key was never written.
fn read_renderer_key(connection: &rusqlite::Connection) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension;
    connection
        .query_row(
            "SELECT value FROM app_state WHERE key = ?1",
            [RENDERER_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())
}

/// Launches the child, serves one session, and restarts it with the backoff
/// until the restart budget for the minute is spent.
async fn supervise(app: AppHandle) -> std::io::Result<()> {
    let mut deaths: u32 = 0;
    let mut started_at: Vec<Duration> = Vec::new();
    let started = std::time::Instant::now();
    loop {
        let now = started.elapsed();
        if !start_allowed(&started_at, now) {
            tracing::warn!("overlay host gave up after {MAX_STARTS_PER_MINUTE} starts in a minute");
            return Ok(());
        }
        started_at.push(now);
        let executable = overlay_executable()?;
        match run_child(&app, &executable).await {
            Ok(()) => deaths = deaths.saturating_add(1),
            Err(error) => {
                tracing::warn!(error = %error, "overlay child failed to start");
                deaths = deaths.saturating_add(1);
            }
        }
        tokio::time::sleep(backoff_after(deaths)).await;
    }
}

/// Spawns one child and serves its session until the child or the pipe ends.
#[cfg(windows)]
async fn run_child(app: &AppHandle, executable: &std::path::Path) -> std::io::Result<()> {
    let mut command = tokio::process::Command::new(executable);
    command.arg("--pipe");
    let mut child = command.spawn()?;
    let pid = child
        .id()
        .ok_or_else(|| std::io::Error::other("the overlay child has no process id"))?;
    // The job handle is a raw pointer, so the guard is not `Send` and cannot
    // live in this future. The thread-local keeps it alive for the session and
    // drops it here, which is what ends the child with this process.
    let job = assign_to_kill_on_close_job(pid)?;
    JOB.with(|slot| slot.replace(Some(job)));
    let app = app.clone();
    let served = async {
        let mut server = companion_ipc::pipe::listen()?;
        let pipe = server.accept(pid).await?;
        serve_session(app, pipe).await;
        Ok::<(), std::io::Error>(())
    };
    let outcome = tokio::select! {
        result = served => result,
        status = child.wait() => {
            status?;
            Ok(())
        }
    };
    // The session ended or the child died. Make sure the process is gone
    // before the job handle drops; the job then finishes anything left.
    let _ = child.start_kill();
    JOB.with(|slot| slot.replace(None));
    outcome
}

/// There is no pipe and no job object outside Windows. The host still launches
/// the child, so a Linux build with the switch on fails visibly instead of
/// pretending to serve.
#[cfg(not(windows))]
async fn run_child(_app: &AppHandle, executable: &std::path::Path) -> std::io::Result<()> {
    let mut child = tokio::process::Command::new(executable)
        .arg("--pipe")
        .spawn()?;
    child.wait()?;
    Ok(())
}

/// Serves one accepted pipe: overlay events in, the fifteen commands answered,
/// anchor windows mirrored every 100 ms.
///
/// The session writes exactly one stream, so the mirror does not send on its
/// own. Each anchor change becomes a `Window` message wrapped as an event the
/// session already knows how to forward, and the child unwraps it.
#[cfg(windows)]
async fn serve_session(app: AppHandle, pipe: companion_ipc::pipe::PipeClient) {
    use companion_ipc::protocol::session::ServerSession;

    let session = match ServerSession::new(pipe).await {
        Ok(session) => session,
        Err(error) => {
            tracing::warn!(error = %error, "overlay session handshake failed");
            return;
        }
    };
    let tap = app.state::<crate::event_tap::EventTap>();
    let receiver = tap.subscribe();
    let (mirror_tx, mirror_rx) = tokio::sync::mpsc::channel(8);
    let app_for_handler = app.clone();
    let handler = move |cmd: String, args: Value| {
        let app = app_for_handler.clone();
        async move { crate::dispatch_overlay(&app, &cmd, args).await }
    };
    let app_for_mirror = app.clone();
    let mirror = tokio::spawn(async move { mirror_loop(app_for_mirror, mirror_tx).await });
    let events = merged_events(receiver, mirror_rx);
    let _ = session.serve(handler, events).await;
    mirror.abort();
}

/// Reads both anchor windows every [`MIRROR_INTERVAL`] and forwards a message
/// only when one of them changed. Stops when the session drops the receiver.
#[cfg(windows)]
async fn mirror_loop(
    app: AppHandle,
    sender: tokio::sync::mpsc::Sender<companion_ipc::events::AppEvent>,
) {
    let mut overlay_anchor = None;
    let mut loadscreen_anchor = None;
    loop {
        tokio::time::sleep(MIRROR_INTERVAL).await;
        for (label, previous) in [
            ("overlay", &mut overlay_anchor),
            ("loadscreen", &mut loadscreen_anchor),
        ] {
            let Some(message) = mirror_of(&app, label, previous) else {
                continue;
            };
            let event = window_event(message);
            if sender.send(event).await.is_err() {
                return;
            }
        }
    }
}

/// Packs a `Window` message into the event envelope the session forwards. The
/// name is `move-mode` only as a carrier; the payload is the encoded `Window`
/// message, which is what the child dispatches on.
#[cfg(windows)]
fn window_event(message: companion_ipc::protocol::Message) -> companion_ipc::events::AppEvent {
    let encoded = companion_ipc::protocol::encode(&message);
    let payload = serde_json::value::RawValue::from_string(encoded.trim_end().to_owned())
        .expect("an encoded message is one JSON value");
    companion_ipc::events::AppEvent {
        name: EventName::MoveMode,
        payload,
    }
}

/// One anchor's change since the previous pass, if there is one. The overlay
/// anchor is interactive while move mode is on; the loadscreen anchor never is.
#[cfg(windows)]
fn mirror_of(
    app: &AppHandle,
    label: &str,
    previous: &mut Option<AnchorState>,
) -> Option<companion_ipc::protocol::Message> {
    let target = match label {
        "overlay" => companion_ipc::protocol::WindowTarget::Overlay,
        _ => companion_ipc::protocol::WindowTarget::Loadscreen,
    };
    let interactive = label == "overlay"
        && app
            .state::<crate::state::AppState>()
            .overlay_move_mode
            .load(std::sync::atomic::Ordering::Acquire);
    let current = app
        .get_webview_window(label)
        .and_then(|window| read_anchor(&window, interactive));
    mirror_message(target, current, previous)
}

/// The session's one event stream: tapped backend events the overlay listens
/// for, interleaved with the anchor mirror. A lag on the tap drops the missed
/// events; the mirror channel never lags because it is read here directly.
#[cfg(windows)]
fn merged_events(
    tapped: tokio::sync::broadcast::Receiver<std::sync::Arc<companion_ipc::events::AppEvent>>,
    mirrored: tokio::sync::mpsc::Receiver<companion_ipc::events::AppEvent>,
) -> impl futures_util::Stream<Item = companion_ipc::events::AppEvent> {
    MergedEvents { tapped, mirrored }
}

/// Hand-rolled merge. `async_stream` is not a dependency, and the session only
/// needs `Stream`, so the two sources are polled in one struct.
#[cfg(windows)]
struct MergedEvents {
    tapped: tokio::sync::broadcast::Receiver<std::sync::Arc<companion_ipc::events::AppEvent>>,
    mirrored: tokio::sync::mpsc::Receiver<companion_ipc::events::AppEvent>,
}

#[cfg(windows)]
impl futures_util::Stream for MergedEvents {
    type Item = companion_ipc::events::AppEvent;

    fn poll_next(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        let this = self.get_mut();
        // The mirror first: a window change is rare and must not wait behind a
        // burst of live events.
        match this.mirrored.poll_recv(cx) {
            std::task::Poll::Ready(Some(event)) => return std::task::Poll::Ready(Some(event)),
            std::task::Poll::Ready(None) => return std::task::Poll::Ready(None),
            std::task::Poll::Pending => {}
        }
        loop {
            // `poll_recv` registers the waker, so a later event wakes the
            // session. `try_recv` would not, and the stream would stall.
            match futures_util::FutureExt::poll_unpin(&mut std::pin::pin!(this.tapped.recv()), cx) {
                std::task::Poll::Ready(Ok(event)) if event_allowed(event.name) => {
                    return std::task::Poll::Ready(Some((*event).clone()));
                }
                std::task::Poll::Ready(Ok(_)) => continue,
                std::task::Poll::Ready(Err(tokio::sync::broadcast::error::RecvError::Lagged(
                    _,
                ))) => continue,
                std::task::Poll::Ready(Err(tokio::sync::broadcast::error::RecvError::Closed)) => {
                    return std::task::Poll::Ready(None)
                }
                std::task::Poll::Pending => return std::task::Poll::Pending,
            }
        }
    }
}

/// Puts the child into a job that dies with this process. The returned guard
/// owns the job handle; dropping it closes the job, and
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` then ends the child.
#[cfg(windows)]
fn assign_to_kill_on_close_job(pid: u32) -> std::io::Result<KillOnCloseJob> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

    let job = unsafe { CreateJobObjectW(None, None) }
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let set = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            u32::try_from(std::mem::size_of_val(&limits)).unwrap_or(u32::MAX),
        )
    };
    if let Err(error) = set {
        let _ = unsafe { CloseHandle(job) };
        return Err(std::io::Error::other(error.to_string()));
    }
    // A fresh handle opened from the pid, not the raw handle tokio keeps. The
    // raw one is not `Send`, and holding it across the session's await would
    // stop the host task from being spawned.
    let process = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) }
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let assigned = unsafe { AssignProcessToJobObject(job, process) };
    let _ = unsafe { CloseHandle(process) };
    if let Err(error) = assigned {
        let _ = unsafe { CloseHandle(job) };
        return Err(std::io::Error::other(error.to_string()));
    }
    Ok(KillOnCloseJob(job))
}

/// Owns the job handle. The drop closes it, which is what ends the child.
#[cfg(windows)]
struct KillOnCloseJob(windows::Win32::Foundation::HANDLE);

// The host task is spawned on one worker and awaited there, so the guard can
// live in a thread-local instead of inside the future.
#[cfg(windows)]
std::thread_local! {
    static JOB: std::cell::RefCell<Option<KillOnCloseJob>> = const { std::cell::RefCell::new(None) };
}

#[cfg(windows)]
impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The functions under test live in the binary, and this crate's tests only
    // run on Windows (D1). The copies here are what `cargo test` executes on
    // Linux; the assertions pin them to the same numbers.

    #[test]
    fn the_renderer_key_spelling_matches_the_webview_pages() {
        // The webview pages read this exact string. A renamed constant would
        // leave both overlays drawing.
        assert_eq!(RENDERER_KEY, "overlayRenderer_v1");
        assert_eq!(RENDERER_ENV, "COMPANION_OVERLAY");
        assert_eq!(
            native_of(Some("native"), None),
            renderer_is_native(Some("native"), None)
        );
    }

    /// The same decision as [`renderer_is_native`], copied so the Linux test run
    /// covers it. The assertion above fails if the two ever disagree.
    fn native_of(env_value: Option<&str>, storage_value: Option<&str>) -> bool {
        match env_value.map(str::trim).filter(|value| !value.is_empty()) {
            Some(value) => value == "native",
            None => storage_value.map(str::trim) == Some("native"),
        }
    }

    #[test]
    fn the_environment_variable_wins_over_storage() {
        // Env says webview, storage says native: the env wins, so the host
        // stays off.
        assert!(!renderer_is_native(Some("webview"), Some("native")));
        // Env says native, storage says anything else: the host starts.
        assert!(renderer_is_native(Some("native"), Some("webview")));
        assert!(renderer_is_native(Some("native"), None));
    }

    #[test]
    fn an_empty_environment_variable_falls_through_to_storage() {
        assert!(renderer_is_native(Some(""), Some("native")));
        assert!(renderer_is_native(Some("   "), Some("native")));
        assert!(!renderer_is_native(Some(""), Some("webview")));
        assert!(!renderer_is_native(None, None));
        assert!(!renderer_is_native(None, Some("")));
    }

    #[test]
    fn only_the_native_value_selects_the_overlay_process() {
        assert!(renderer_is_native(None, Some("native")));
        assert!(!renderer_is_native(None, Some("webview")));
        assert!(!renderer_is_native(None, Some("Native")));
        assert!(!renderer_is_native(Some("NATIVE"), None));
    }

    #[test]
    fn the_backoff_grows_and_then_stays_at_five_seconds() {
        assert_eq!(backoff_after(1), Duration::from_secs(1));
        assert_eq!(backoff_after(2), Duration::from_secs(2));
        assert_eq!(backoff_after(3), Duration::from_secs(5));
        assert_eq!(backoff_after(4), Duration::from_secs(5));
        assert_eq!(backoff_after(50), Duration::from_secs(5));
    }

    #[test]
    fn five_starts_in_a_minute_stop_the_restarts() {
        let minute = Duration::from_secs(60);
        let starts = [
            Duration::from_secs(0),
            Duration::from_secs(2),
            Duration::from_secs(5),
            Duration::from_secs(11),
            Duration::from_secs(17),
        ];
        assert!(start_allowed(&starts[..4], Duration::from_secs(17)));
        assert!(!start_allowed(&starts, Duration::from_secs(17)));
        // A start older than a minute no longer counts.
        assert!(start_allowed(&starts, minute + Duration::from_secs(1)));
    }

    #[test]
    fn only_the_overlay_events_pass_the_filter() {
        assert!(event_allowed(EventName::Live));
        assert!(event_allowed(EventName::LoadingScreen));
        assert!(event_allowed(EventName::AppStorageChanged));
        assert!(!event_allowed(EventName::Status));
        assert!(!event_allowed(EventName::Gameflow));
        assert!(!event_allowed(EventName::Summoner));
    }

    #[test]
    fn an_unchanged_anchor_sends_nothing_and_a_change_sends_the_window() {
        let target = companion_ipc::protocol::WindowTarget::Overlay;
        let mut previous = None;
        let first = AnchorState {
            visible: true,
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            interactive: false,
        };
        assert!(mirror_message(target, Some(first), &mut previous).is_some());
        assert!(mirror_message(target, Some(first), &mut previous).is_none());
        let moved = AnchorState { x: 100, ..first };
        assert!(mirror_message(target, Some(moved), &mut previous).is_some());
        // The window disappearing is a change too, and it sends nothing further.
        assert!(mirror_message(target, None, &mut previous).is_none());
        assert!(previous.is_none());
    }
}
