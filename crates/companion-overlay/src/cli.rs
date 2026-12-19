//! The overlay process's command-line surface, in the library because the
//! single shipped Windows exe serves it too.
//!
//! Normal start connects to the main process over the user-bound named pipe,
//! pulls the storage snapshot, the master switch and a runtime replay, and
//! paints from the events that follow. `--preview <scenario>` skips the pipe
//! and plays a recorded scenario into the same shell, in a normal opaque
//! window. `--selftest` (Windows only) probes the window styles,
//! `--selftest-speech` synthesizes one callout without playing it. `--licenses`
//! prints the license of the embedded font.
//!
//! The dev binary `companion-overlay.exe` forwards here verbatim; the shipped
//! app exe dispatches its first argument ([`SUBCOMMAND`]) here before
//! single-instance, backend or Dioxus start.
//!
//! The default renderer is `glow`, the only eframe backend that composites
//! per-pixel alpha on Windows: the wgpu surface of an HWND is a DXGI flip swap
//! chain that advertises `CompositeAlphaMode::Opaque` only, while the measured
//! glow path keeps the clear colour transparent. `--renderer wgpu` selects the
//! other backend, and a glow start that cannot create its GL context retries
//! with wgpu (opaque, one log line) instead of aborting: a machine without an
//! OpenGL driver still has to show the overlay.

use std::path::PathBuf;

#[cfg(windows)]
use std::sync::{Arc, OnceLock};
#[cfg(windows)]
use std::time::Duration;

use crate::app::OverlayApp;
use crate::preview;
use crate::renderer::is_glow_initialisation_error;
pub(crate) use crate::renderer::RendererChoice;
use crate::store::OverlayState;
use eframe::egui;

#[cfg(windows)]
use crate::app::{receive_event, Shell};
#[cfg(windows)]
use crate::catalog::{CatalogSync, LoadTicket};
#[cfg(windows)]
use crate::window::LOADSCREEN_TITLE;
#[cfg(windows)]
use companion_core::overlay::jungle_route::{RouteRequest, Side};
#[cfg(windows)]
use companion_core::overlay::jungler_page::HydrationId;
#[cfg(windows)]
use companion_core::overlay::next_buy::in_game;
#[cfg(windows)]
use companion_core::prefs::{Mutation, WriteCommand};
#[cfg(windows)]
use companion_ipc::commands::{
    CommandName, GetJungleRouteArgs, JungleRouteSide, SetOverlayMoveModeArgs,
    StorageInitializeArgs, StorageRemoveArgs, StorageSetArgs,
};
#[cfg(windows)]
use companion_ipc::events::EventName;
#[cfg(any(windows, test))]
use companion_ipc::protocol::message::WindowTarget;
#[cfg(any(windows, test))]
use companion_ipc::protocol::session::WindowMessage;
#[cfg(windows)]
use companion_ipc::protocol::session::{ClientSession, Ordered};

/// Window title of the main overlay viewport.
pub const OVERLAY_TITLE: &str = "LoL Companion Overlay";

fn start_record(
    pid: u32,
    host_pid: Option<u32>,
    renderer: RendererChoice,
    version: &str,
) -> String {
    format!(
        "overlay: start pid={pid} host_pid={} renderer={} version={version}",
        host_pid.unwrap_or(0),
        renderer.name()
    )
}

#[cfg(any(windows, test))]
fn pipe_record(state: &str) -> String {
    format!("overlay: pipe state={state}")
}

#[cfg(any(windows, test))]
fn window_record(command: &WindowMessage) -> String {
    let target = match command.target {
        WindowTarget::Overlay => "overlay",
        WindowTarget::Loadscreen => "loadscreen",
    };
    let rect = command.rect;
    format!(
        "overlay: window target={target} visible={} x={} y={} w={} h={} interactive={}",
        command.visible, rect.x, rect.y, rect.width, rect.height, command.interactive
    )
}

fn renderer_fallback_record(reason: &str) -> String {
    format!(
        "overlay: renderer_fallback reason={}",
        serde_json::Value::String(reason.to_owned())
    )
}

/// The pref-store identity the shell writes under. The store ignores an echo
/// of its own source, so a drag's position write must leave through `Shell`
/// instead of waiting for the `app-storage-changed` event.
#[cfg(windows)]
const OVERLAY_SOURCE_ID: &str = "overlay";

/// How often a pending `Window` command is retried while the eframe window
/// is still being created.
#[cfg(windows)]
const WINDOW_RETRY: Duration = Duration::from_millis(200);

/// Maximum number of failed reads before a conflict is released locally.
#[cfg(any(windows, test))]
const STORAGE_CONFLICT_RETRY_LIMIT: u8 = 5;

/// Decides whether another fresh storage read is useful after a failure.
/// Keeping the boundary pure makes the retry policy independent from the pipe
/// task and prevents a permanent storage outage from holding a profile write.
#[cfg(any(windows, test))]
fn retry_storage_conflict(failed_reads: u8) -> bool {
    failed_reads < STORAGE_CONFLICT_RETRY_LIMIT
}

/// How long the last live tick still means a game is running. The host polls
/// the live client several times a second, so a gap this long means the game
/// ended or its API went away.
#[cfg(windows)]
const LIVE_FRESH: Duration = Duration::from_secs(5);

/// Whether the overlay's native window stays shown although the host asked to
/// hide it. Showing or hiding a full-screen layered window over the game makes
/// Windows rebuild its display planes, and League's `Present` blocks for
/// 18-32 ms each time (PresentMon, 5v5 game, 2026-12-08) — once per focus
/// change. During a game a hide therefore only empties the window: the store's
/// visibility gates every panel off and the frame clears to transparent, while
/// the click-through window stays where it is. Outside a game, or before the
/// window was shown at all, a hide is a real hide.
#[cfg(any(windows, test))]
pub(crate) fn keep_window_shown(wanted: bool, game_live: bool, shown_now: bool) -> bool {
    wanted || (game_live && shown_now)
}

/// A game is running: the last live tick reports one and is recent.
#[cfg(windows)]
fn game_live(state: &OverlayState) -> bool {
    state.live().is_some_and(|live| {
        in_game(&live.value.raw)
            && state.evidence_now().saturating_sub(live.received_at) < LIVE_FRESH
    })
}

struct Args {
    selftest: bool,
    /// `--selftest-speech`: synthesize one callout, play nothing, report.
    selftest_speech: bool,
    renderer: RendererChoice,
    /// `--preview <scenario>`: play a recorded scenario instead of connecting.
    preview: Option<String>,
    /// `--fixtures <dir>`: where the scenario files live.
    fixtures: Option<PathBuf>,
    /// `--pipe --host-pid <pid>`: the host, process `<pid>`, started this
    /// process, and it should connect to the user-bound pipe that the host
    /// serves; a pipe any other process serves is refused. Without `--pipe`
    /// and without `--preview` the process exits, so a stray launch never
    /// opens an empty window.
    pipe: Option<u32>,
    /// `--licenses`: print the license of the embedded font and exit.
    licenses: bool,
}

fn parse_args<I: Iterator<Item = String>>(mut args: I) -> Result<Args, String> {
    let mut parsed = Args {
        selftest: false,
        selftest_speech: false,
        renderer: RendererChoice::default(),
        preview: None,
        fixtures: None,
        pipe: None,
        licenses: false,
    };
    let mut pipe = false;
    let mut host_pid = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--selftest" => parsed.selftest = true,
            "--selftest-speech" => parsed.selftest_speech = true,
            "--licenses" => parsed.licenses = true,
            "--renderer" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--renderer needs a value (wgpu|glow)".to_string())?;
                parsed.renderer = RendererChoice::parse(&value)
                    .ok_or_else(|| format!("unknown renderer {value:?}: use wgpu or glow"))?;
            }
            "--preview" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--preview needs a scenario name".to_string())?;
                parsed.preview = Some(value);
            }
            "--pipe" => pipe = true,
            "--host-pid" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--host-pid needs a process id".to_string())?;
                host_pid = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| format!("--host-pid {value:?} is not a process id"))?,
                );
            }
            "--fixtures" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--fixtures needs a directory".to_string())?;
                parsed.fixtures = Some(PathBuf::from(value));
            }
            other => {
                return Err(format!(
                    "unknown argument {other:?}: use --selftest, --selftest-speech, --renderer wgpu|glow, --pipe --host-pid <pid>, --preview <scenario>, --fixtures <dir>, --licenses"
                ))
            }
        }
    }
    if pipe {
        parsed.pipe = Some(host_pid.ok_or_else(|| {
            "--pipe needs --host-pid <pid>: the pipe is kept only when that process serves it"
                .to_string()
        })?);
    }
    Ok(parsed)
}

/// The first argument that makes the app exe run as the overlay process
/// instead of the main window shell.
pub const SUBCOMMAND: &str = "overlay";

/// Re-attaches the parent's console in a GUI-subsystem process.
///
/// The shipped exe builds with `windows_subsystem = "windows"`: a report mode
/// (`--selftest`, `--selftest-speech`, `--licenses`) started from a terminal
/// would otherwise print into the void, and CI would lose its evidence.
/// `AttachConsole` binds the parent's console, and the standard handles are
/// re-opened onto it because attaching does not set them. A handle the
/// process already holds — redirected to a file or pipe (`> report.json`, a
/// test capturing `output()`), or a console binary's own console — is kept:
/// re-opening it onto `CONOUT$` would send the report past the caller. This
/// runs before any print — Rust caches the standard handles on first use. A
/// GUI launch (Explorer, the app's spawn) has no console to attach and the
/// calls fail harmlessly.
#[cfg(windows)]
fn attach_parent_console() {
    use windows::core::w;
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
        STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    // SAFETY: every call takes plain values or `w!` literals (static
    // NUL-terminated wide strings); no security attributes or template are
    // passed to CreateFileW. The handles it opens are given to the process's
    // standard slots for the rest of its life, so none is closed here.
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        for (id, name) in [
            (STD_OUTPUT_HANDLE, w!("CONOUT$")),
            (STD_ERROR_HANDLE, w!("CONOUT$")),
            (STD_INPUT_HANDLE, w!("CONIN$")),
        ] {
            if GetStdHandle(id).is_ok_and(|handle| !handle.is_invalid()) {
                continue;
            }
            if let Ok(handle) = CreateFileW(
                name,
                GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            ) {
                let _ = SetStdHandle(id, handle);
            } else {
                // Fall back to whatever GetStdHandle now reports, so at least
                // a console that Windows attached itself keeps working.
                if let Ok(handle) = GetStdHandle(id) {
                    let _ = SetStdHandle(id, handle);
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

/// Runs the CLI with the arguments after the optional subcommand. The dev
/// binary forwards `std::env::args().skip(1)`; the app exe forwards the args
/// after it has consumed [`SUBCOMMAND`].
pub fn run<I: IntoIterator<Item = String>>(args: I) -> eframe::Result<()> {
    let parsed = parse_args(args.into_iter());
    // The host owns stderr in pipe mode; never attach or reopen its handle.
    if !parsed.as_ref().is_ok_and(|args| args.pipe.is_some()) {
        attach_parent_console();
    }
    let args = match parsed {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };

    if args.licenses {
        println!("{}", crate::theme::FONT_LICENSE);
        return Ok(());
    }

    if args.selftest_speech {
        std::process::exit(selftest_speech());
    }

    if args.selftest {
        // Windows builds the probe windows and prints the JSON report;
        // elsewhere the run only proves which renderer starts (see
        // `selftest::run`).
        let code = crate::selftest::run(args.renderer);
        std::process::exit(code);
    }

    let (app, opaque) = match (&args.preview, args.pipe) {
        (Some(scenario), _) => (preview_app(&args, scenario), true),
        // `--pipe` is how the host starts this process. Without it and without
        // a scenario there is nothing to connect to, so stop instead of
        // opening a window that never hears from anyone.
        (None, Some(host_pid)) => (pipe_app(host_pid), false),
        (None, None) => {
            eprintln!("nothing to show: pass --pipe --host-pid <pid> or --preview <scenario>");
            std::process::exit(2);
        }
    };

    let options = eframe::NativeOptions {
        viewport: if opaque {
            preview_builder(OVERLAY_TITLE).with_inner_size(preview_window_size(
                args.preview.as_deref().unwrap_or_default(),
                &preview::fixtures_dir(args.fixtures.as_deref()),
            ))
        } else {
            overlay_builder(OVERLAY_TITLE)
        },
        ..Default::default()
    };
    let (result, _) = run_native_with_fallback(
        "companion-overlay",
        options,
        args.renderer,
        app,
        &crate::theme::install_overlay_fonts,
        args.pipe,
    );
    result
}

/// Context setup of the app creator: the shell needs the embedded font before
/// the first frame, the selftest paints with the stock faces. A `dyn` closure,
/// not a fn pointer: the selftest's setup captures its checks and runs the
/// hidden-start probe from inside the creator, the one moment between window
/// creation and eframe's first-paint show.
type ContextSetup<'a> = &'a dyn Fn(&egui::Context);

/// Starts eframe with `requested` and reports the renderer that actually ran,
/// which is a different one after a glow fallback.
///
/// `glow` cannot initialise where there is no OpenGL context or driver: eframe
/// returns that error from `run_native` instead of painting, and a machine like
/// that must still show the overlay. The app is therefore handed to the creator
/// through a slot: a failed attempt that never reached the creator leaves it in
/// place, and the retry with `wgpu` reuses the same instance (the pipe side has
/// already spawned its reader and must not start twice). One log line names the
/// reason and the opaque result.
pub(crate) fn run_native_with_fallback<A: eframe::App + 'static>(
    app_name: &str,
    mut options: eframe::NativeOptions,
    requested: RendererChoice,
    app: A,
    setup: ContextSetup<'_>,
    host_pid: Option<u32>,
) -> (eframe::Result<()>, RendererChoice) {
    // A renderer failure must come back as an error to be retried; with
    // `run_and_return: false` eframe ends the process inside the event loop and
    // the fallback could never run.
    options.run_and_return = true;
    let mut pending = Some(app);
    let mut renderer = requested;
    loop {
        options.renderer = renderer.into_eframe();
        let result = eframe::run_native(
            app_name,
            options.clone(),
            Box::new(|cc| {
                let app = pending
                    .take()
                    .ok_or("the overlay app was already created")?;
                eprintln!(
                    "{}",
                    start_record(
                        std::process::id(),
                        host_pid,
                        renderer,
                        env!("CARGO_PKG_VERSION")
                    )
                );
                setup(&cc.egui_ctx);
                Ok(Box::new(app) as Box<dyn eframe::App>)
            }),
        );
        match result {
            Ok(()) => return (Ok(()), renderer),
            Err(error) if renderer == RendererChoice::Glow && pending.is_some() => {
                if !is_glow_initialisation_error(&error) {
                    // Nothing renderer-specific failed: without an event loop or
                    // window there is nothing wgpu could paint on, and winit
                    // refuses to build a second event loop after a failed one.
                    return (Err(error), renderer);
                }
                eprintln!("{}", renderer_fallback_record(&error.to_string()));
                renderer = RendererChoice::Wgpu;
            }
            Err(error) => return (Err(error), renderer),
        }
    }
}

/// Prints what `speech::selftest` found: 0 when a callout was synthesized or
/// the engine reports no installed voice, 1 on any error. Without Windows
/// there is nothing to probe.
fn selftest_speech() -> i32 {
    #[cfg(not(windows))]
    {
        println!("selftest requires Windows");
        0
    }
    #[cfg(windows)]
    {
        let (lines, code) = crate::speech::selftest_output(crate::speech::selftest());
        for line in lines {
            println!("{line}");
        }
        code
    }
}

/// Development path: the recorded scenarios are test fixtures of
/// `companion-core` and are not part of the shipped package, so the default
/// folder only exists in the source tree. A package that wants `--preview`
/// passes `--fixtures <dir>`; the packaged start path is `--pipe`.
fn preview_app(args: &Args, scenario: &str) -> OverlayApp {
    let dir = preview::fixtures_dir(args.fixtures.as_deref());
    // The browser preview's round of the scenario, when it was recorded; the
    // scenario file alone otherwise.
    let runtime = match preview::PreviewRuntime::load(&dir) {
        Ok(runtime) => Some(runtime),
        Err(error) => {
            eprintln!("{error}; playing the scenario file alone");
            None
        }
    };
    // Clocks are not installed here. The first frame samples `Instant::now`;
    // a recorded runtime takes its own wall baseline, a scenario file the
    // system clock. Counting from this function would spend the 1.2 s
    // evidence lifetime while the window was still being built.
    preview::preview_app_at(
        &dir,
        runtime.as_ref(),
        scenario,
        OverlayState::new(),
        std::time::Instant::now,
    )
    .unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    })
}

/// The pipe connect is Windows-only. On any other target there is no main
/// process to talk to, so the shell starts empty; `--preview` is the way to
/// see panels without it.
#[cfg(windows)]
fn pipe_app(host_pid: u32) -> OverlayApp {
    spawn_pipe_app(host_pid)
}

#[cfg(not(windows))]
fn pipe_app(_host_pid: u32) -> OverlayApp {
    eprintln!("no named pipe on this platform; start with --preview <scenario>");
    OverlayApp::new(OverlayState::new(), false)
}

/// The chain's host calls ride the live session, one boxed future per write.
#[cfg(windows)]
struct SessionWriteHost {
    session: ClientSession<companion_ipc::pipe::PipeClient>,
}

#[cfg(windows)]
impl crate::writes::WriteHost for SessionWriteHost {
    fn invoke(
        &self,
        command: &'static str,
        args: serde_json::Value,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<serde_json::Value, String>> + Send>,
    > {
        let session = self.session.clone();
        Box::pin(async move {
            session.invoke(command, args).await.map_err(|error| {
                // A host refusal travels as its bare message: the storage
                // conflict answer must compare exactly against
                // `STORAGE_CONFLICT_PREFIX` + key, which the formatted
                // `command failed: …` display would never match.
                match error {
                    companion_ipc::protocol::session::SessionError::Command(message) => message,
                    other => other.to_string(),
                }
            })
        })
    }
}

/// The host commands of the overlay shell. The storage writes go through the
/// FIFO chain (one out at a time, in issue order — ui/storage.js:133-160),
/// the finish button is fire-and-forget like the JS `invoke`
/// (ui/overlay.js:1127) and stays a plain session call.
#[cfg(windows)]
struct PipeShell {
    writes: crate::writes::WriteChain,
    session: ClientSession<companion_ipc::pipe::PipeClient>,
    runtime: tokio::runtime::Handle,
    /// Minimap frames, published one after the other in render order.
    minimap: tokio::sync::mpsc::UnboundedSender<serde_json::Value>,
    /// The store a route answer is committed to.
    shared: Arc<std::sync::Mutex<OverlayState>>,
    /// The snapshot calls whose answers the event loop meets in the event
    /// queue, at the place the host sent them.
    open: crate::hydration::OpenCalls,
}

#[cfg(windows)]
impl PipeShell {
    /// Queues one storage write on the FIFO chain; `expected` rides only
    /// on a guarded `storage_set` (the profile-document drop), every
    /// other write keeps its pre-contract wire shape.
    fn enqueue(
        &self,
        mutation: Mutation,
        expected: Option<companion_ipc::commands::StorageExpected>,
    ) {
        let (cmd, args) = match &mutation.write {
            WriteCommand::Set { key, value } => (
                mutation.write.command(),
                serde_json::to_value(StorageSetArgs {
                    key: key.clone(),
                    value: value.clone(),
                    source_id: OVERLAY_SOURCE_ID.to_owned(),
                    expected,
                })
                .expect("storage_set args serialize"),
            ),
            WriteCommand::Remove { key } => (
                mutation.write.command(),
                serde_json::to_value(StorageRemoveArgs {
                    key: key.clone(),
                    source_id: OVERLAY_SOURCE_ID.to_owned(),
                })
                .expect("storage_remove args serialize"),
            ),
        };
        if let Err(write) = self.writes.push(crate::writes::QueuedWrite {
            command: cmd,
            args,
            ticket: mutation.ticket,
        }) {
            // No rollback here: every caller of `save_pref`
            // already holds the store lock (`shared`) when it reaches this
            // shell, and `Mutex` is not re-entrant, so locking it again
            // would hang the frame thread. The push only fails while the
            // process is shutting down, where dropping the write is the old
            // behavior.
            eprintln!(
                "storage write chain ended; dropping the {} write",
                write.command
            );
        }
    }
}

#[cfg(windows)]
impl Shell for PipeShell {
    fn save_pref(&self, mutation: Mutation) {
        self.enqueue(mutation, None);
    }

    fn save_pref_with_expected(&self, mutation: Mutation, expected: Option<String>) {
        self.enqueue(
            mutation,
            Some(companion_ipc::commands::StorageExpected { value: expected }),
        );
    }

    fn finish_move_mode(&self) {
        let session = self.session.clone();
        self.runtime.spawn(async move {
            if let Err(error) = session
                .invoke(
                    CommandName::SetOverlayMoveMode.as_str(),
                    serde_json::to_value(SetOverlayMoveModeArgs { enable: false })
                        .expect("set_overlay_move_mode args serialize"),
                )
                .await
            {
                eprintln!("set_overlay_move_mode failed: {error}");
            }
        });
    }

    fn publish_minimap(&self, frame: serde_json::Value) {
        // The task that drains this channel ends only with the session.
        let _ = self.minimap.send(frame);
    }

    fn fetch_jungle_route(&self, request: RouteRequest) {
        let session = self.session.clone();
        let shared = Arc::clone(&self.shared);
        // `invoke("get_jungle_route", …)` of ui/overlay.js:38: the event loop
        // never waits for the answer. The store matches it to its request by
        // id, so two answers arriving in any order leave the newest route.
        self.runtime.spawn(async move {
            let args = serde_json::to_value(GetJungleRouteArgs {
                champion_key: request.champion_key,
                side: match request.side {
                    Side::Blue => JungleRouteSide::Blue,
                    Side::Red => JungleRouteSide::Red,
                },
            })
            .expect("get_jungle_route args serialize");
            let answer = session
                .invoke(CommandName::GetJungleRoute.as_str(), args)
                .await
                .map_err(|error| error.to_string());
            shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .commit_jungle_route(request.id, answer);
        });
    }

    fn fetch_jungler_snapshot(&self, id: HydrationId) {
        // The event loop never waits for the answer, and a failed call is the
        // tracker's to ask again after its retry time.
        crate::hydration::send(
            &self.session,
            &self.runtime,
            &self.open,
            crate::hydration::Call::Jungler(id),
        );
    }

    fn fetch_snapshot(&self, request: crate::hydration::Snapshot) {
        // A failed call leaves the relic state unknown and lets the augment
        // consumer draw once; the page asks again only on its own triggers.
        crate::hydration::send(
            &self.session,
            &self.runtime,
            &self.open,
            crate::hydration::Call::Snapshot(request),
        );
    }
}

/// The shell commands reach the session only after the pipe connect, but the
/// app is built before that; the trait object forwards once the pipe side
/// installs the real shell.
#[cfg(windows)]
struct LateShell {
    inner: OnceLock<Arc<dyn Shell>>,
}

#[cfg(windows)]
impl Shell for LateShell {
    fn save_pref(&self, mutation: Mutation) {
        if let Some(shell) = self.inner.get() {
            shell.save_pref(mutation);
        }
    }

    fn save_pref_with_expected(&self, mutation: Mutation, expected: Option<String>) {
        if let Some(shell) = self.inner.get() {
            shell.save_pref_with_expected(mutation, expected);
        }
    }

    fn finish_move_mode(&self) {
        if let Some(shell) = self.inner.get() {
            shell.finish_move_mode();
        }
    }

    fn publish_minimap(&self, frame: serde_json::Value) {
        if let Some(shell) = self.inner.get() {
            shell.publish_minimap(frame);
        }
    }

    fn fetch_jungle_route(&self, request: RouteRequest) {
        if let Some(shell) = self.inner.get() {
            shell.fetch_jungle_route(request);
        }
    }

    fn fetch_jungler_snapshot(&self, id: HydrationId) {
        if let Some(shell) = self.inner.get() {
            shell.fetch_jungler_snapshot(id);
        }
    }

    fn fetch_snapshot(&self, request: crate::hydration::Snapshot) {
        if let Some(shell) = self.inner.get() {
            shell.fetch_snapshot(request);
        }
    }
}

#[cfg(windows)]
fn apply_live_window(
    pending: &mut Option<WindowMessage>,
    title: &str,
    shared: &std::sync::Mutex<OverlayState>,
    last: &mut Option<WindowMessage>,
) {
    if let Some((command, hwnd)) = (*pending)
        .and_then(|command| crate::window::hwnd_by_title(title).map(|hwnd| (command, hwnd)))
    {
        let mut state = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut native = command;
        match command.target {
            WindowTarget::Overlay => {
                state.set_window_visible(command.visible);
                if keep_window_shown(
                    command.visible,
                    game_live(&state),
                    crate::window::is_visible(hwnd),
                ) && !command.visible
                {
                    native.visible = true;
                    // The emptied frame still has to reach the screen.
                    state.request_event_repaint();
                }
            }
            WindowTarget::Loadscreen => {
                state.set_loadscreen_shown(command.visible);
                if command.visible {
                    state.request_event_repaint();
                }
            }
        }
        drop(state);
        crate::window::apply(hwnd, &native);
        *pending = None;
        if *last != Some(command) {
            if native.visible == command.visible {
                eprintln!("{}", window_record(&command));
            } else {
                eprintln!("{} kept_shown=true", window_record(&command));
            }
            *last = Some(command);
        }
    }
}

/// Re-asserts the wanted visibility of the root overlay window by query, not
/// by command: only a window whose actual state disagrees with `desired` gets
/// a `ShowWindow`, so a tick that finds nothing to do sends nothing.
///
/// eframe shows the root window once after the first painted frame whatever
/// the builder said (eframe 0.37 `epi_integration.rs` `post_rendering`), and
/// the host's `Window` messages are applied once, when the HWND first exists.
/// Either alone would leave a hidden overlay visible forever; this is the
/// reconciliation that ends it. Show without activation, like
/// `window::apply` — the overlay never takes focus from the game.
///
/// Returns the window's visibility after the call, `None` when no window
/// carries `title` yet (the selftest asserts on the answer).
#[cfg(windows)]
pub(crate) fn reassert_root_visibility(title: &str, desired: bool) -> Option<bool> {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};
    let hwnd = crate::window::hwnd_by_title(title)?;
    if crate::window::is_visible(hwnd) == desired {
        return Some(desired);
    }
    // SAFETY: the handle is passed by value; a window that has gone since
    // the lookup only makes the call fail.
    unsafe {
        let _ = ShowWindow(hwnd, if desired { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
    Some(crate::window::is_visible(hwnd))
}

/// `<data dir>/voice`, where a user's recorded callouts live. The data dir
/// follows `companion_backend::paths::data_dir` (the overlay crate does not
/// depend on the backend): `COMPANION_DATA_DIR`, else
/// `%APPDATA%\dev.miche.lolcompanion`. Read only, never created.
#[cfg(windows)]
fn voice_folder() -> Option<std::path::PathBuf> {
    let base = match std::env::var_os("COMPANION_DATA_DIR") {
        Some(root) => std::path::PathBuf::from(root),
        None => {
            std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("dev.miche.lolcompanion")
        }
    };
    Some(base.join(crate::speech::clips::FOLDER))
}

#[cfg(any(windows, test))]
#[derive(Default, Debug, PartialEq, Eq)]
struct Consumers {
    items: bool,
    champions: bool,
    speech: bool,
}

#[cfg(any(windows, test))]
impl Consumers {
    fn of(state: &OverlayState) -> Self {
        use crate::gate::Panel;
        use companion_core::prefs::keys;
        if !state.window_visible()
            || !state.overlays_allowed()
            || !state
                .live()
                .is_some_and(|live| companion_core::overlay::next_buy::in_game(&live.value.raw))
        {
            return Self::default();
        }
        let hotkeys = state
            .prefs()
            .get(keys::BUILD_HOTKEYS_V1)
            .is_some_and(|raw| {
                let (prev, next) = companion_core::overlay_cards::hold::build_hotkeys(Some(raw));
                !prev.is_empty() || !next.is_empty()
            });
        let jungler = state.panel_demand(Panel::Jungler);
        let items = hotkeys
            || state.panel_demand(Panel::Items)
            || state.panel_demand(Panel::ItemDiff)
            || state.panel_demand(Panel::Wards);
        Self {
            items,
            // Champion-specific items are resolved against champion slugs.
            champions: items || jungler || state.panel_demand(Panel::Skills),
            speech: jungler
                && state
                    .prefs()
                    .get_json::<serde_json::Value>(keys::JUNGLE_TRACKER_V1)
                    .is_some_and(|cfg| cfg["calloutsEnabled"] != false),
        }
    }
}

#[cfg(windows)]
fn sync_resources(
    shared: &Arc<std::sync::Mutex<OverlayState>>,
    sync: &CatalogSync,
    previous: &mut Consumers,
    locale_changed: bool,
    tick: bool,
) {
    let mut state = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let next = Consumers::of(&state);
    if next.speech != previous.speech {
        let speaker = next.speech.then(|| {
            let weak = Arc::downgrade(shared);
            let errors = Arc::new(move |reason: String| {
                if let Some(state) = weak.upgrade() {
                    state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .speech_error(Some(&reason));
                }
            });
            Arc::new(crate::speech::Deferred::new(move || {
                crate::speech::system(errors, voice_folder().as_deref())
            })) as Arc<dyn crate::speech::Speaker>
        });
        state.set_speaker(speaker);
    }
    let changed =
        locale_changed || next.items != previous.items || next.champions != previous.champions;
    if changed || (tick && (next.items || next.champions)) {
        let locale = state
            .locale()
            .and_then(|event| event.value.locale.as_deref());
        spawn_catalog_load(
            sync,
            sync.for_consumers(locale, next.items, next.champions, changed),
        );
    }
    *previous = next;
}

/// Connects in the background and pushes every accepted event into the shared
/// state, and every mirrored `Window` message onto the window of its target
/// (overlay or loadscreen). The app reads that state each frame. The pipe is
/// kept only when process `host_pid` serves it.
#[cfg(windows)]
fn spawn_pipe_app(host_pid: u32) -> OverlayApp {
    let state = std::sync::Arc::new(std::sync::Mutex::new(OverlayState::new()));
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_window_visible(false);
    let shared = std::sync::Arc::clone(&state);
    // The app is built before the connect; the pipe side installs the real
    // shell into this slot once the session exists.
    let late_shell = Arc::new(LateShell {
        inner: OnceLock::new(),
    });
    let shell_for_pipe = Arc::clone(&late_shell);
    // The item table and the icons come from the host once the pipe is up.
    let catalog = crate::catalog::ItemCatalog::new();
    let catalog_for_pipe = catalog.clone();
    // Events can reach the store before the first frame: the page asks for a
    // champion's icon when it builds the card.
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_icon_lookup(catalog.champion_icon_lookup());
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_speaker(None);
    let (icons, icon_requests) = crate::icons::IconCache::new();
    let icons_for_pipe = icons.clone();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("the overlay runtime starts");
        // The handle is cloned before block_on consumes the runtime, so the
        // spawned shell tasks can re-enter it while block_on runs the loop.
        let handle = runtime.handle().clone();
        runtime.block_on(async move {
            // This client attempts one connection; the host supervises a new process on failure.
            eprintln!("{}", pipe_record("reconnecting"));
            let pipe = match companion_ipc::pipe::connect(host_pid).await {
                Ok(pipe) => pipe,
                Err(error) => {
                    eprintln!("{}", pipe_record("disconnected"));
                    eprintln!("pipe connect failed: {error}");
                    // Without a session nothing will ever arrive; close the
                    // window instead of leaving an invisible zombie that
                    // repaints an empty store forever.
                    shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .note_host_eof();
                    return;
                }
            };
            // Handshake only. The startup commands need the store, and they
            // must run exactly once.
            let session = match ClientSession::new(pipe).await {
                Ok(session) => session,
                Err(error) => {
                    eprintln!("{}", pipe_record("disconnected"));
                    eprintln!("pipe session failed: {error}");
                    shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .note_host_eof();
                    return;
                }
            };
            eprintln!("{}", pipe_record("connected"));
            // The storage write chain (ui/storage.js:133-160): writes leave
            // one at a time, in issue order, each settled before the next
            // goes out. The confirm reports the ticket through the pref
            // store: success settles the queue, failure rolls the value back.
            let (write_chain, write_receiver) = crate::writes::WriteChain::new();
            let write_host = Arc::new(SessionWriteHost {
                session: session.clone(),
            });
            // Icons and the item table ride the same session. The table loads
            // on its own task: the first fetch can take seconds, and the event
            // loop below must not wait for it. It loads once with the host's
            // stored locale and again for every `locale` event that changes it.
            tokio::spawn(icons_for_pipe.serve(icon_requests, Arc::clone(&write_host) as _));
            let catalog_sync = CatalogSync::new(catalog_for_pipe, Arc::clone(&write_host) as _);
            let mut consumers = Consumers::default();
            let shared_for_writer = Arc::clone(&shared);
            // A conflict loser re-adopts its key from a fresh snapshot,
            // which needs the session inside the sync confirm callback.
            let conflict_session = session.clone();
            let conflict_shared = Arc::clone(&shared);
            tokio::spawn(crate::writes::WriteChain::run(
                write_receiver,
                write_host,
                move |ticket, outcome| {
                    // The lock scope ends before the adoption spawns, so
                    // the spawned task never waits on this callback.
                    let revision = shared_for_writer
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .finish_write(ticket, outcome);
                    if let Some(revision) = revision {
                        let key = ticket.key().to_owned();
                        let session = conflict_session.clone();
                        let shared = conflict_shared.clone();
                        tokio::spawn(async move {
                            // Only retry the read, never the rejected write. A newer
                            // event satisfies the read without applying a stale snapshot.
                            let mut failed_reads: u8 = 0;
                            loop {
                                let snapshot = session
                                    .invoke(
                                        CommandName::StorageInitialize.as_str(),
                                        serde_json::to_value(StorageInitializeArgs::default())
                                            .expect("storage args serialize"),
                                    )
                                    .await;
                                {
                                    let mut state = shared
                                        .lock()
                                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                                    if state.host_eof() {
                                        return;
                                    }
                                    if state.prefs().key_revision(&key) != revision {
                                        state.adopt_conflict_value(&key, revision, None);
                                        return;
                                    }
                                    match snapshot {
                                        Ok(snapshot) => {
                                            let winner = snapshot
                                                .get(&key)
                                                .and_then(serde_json::Value::as_str)
                                                .map(str::to_owned);
                                            state.adopt_conflict_value(&key, revision, Some(winner));
                                            return;
                                        }
                                        Err(error) => {
                                            failed_reads = failed_reads.saturating_add(1);
                                            if !retry_storage_conflict(failed_reads) {
                                                eprintln!(
                                                    "overlay: releasing storage conflict for {key} after {failed_reads} failed re-imports: {error}"
                                                );
                                                state.adopt_conflict_value(&key, revision, None);
                                                return;
                                            }
                                            eprintln!(
                                                "overlay: storage conflict re-import for {key} failed ({failed_reads}/{STORAGE_CONFLICT_RETRY_LIMIT}): {error}"
                                            );
                                        }
                                    }
                                }
                                tokio::time::sleep(Duration::from_secs(2)).await;
                            }
                        });
                    }
                },
            ));
            // `invoke("publish_native_overlay_minimap", { frame })` of
            // ui/overlay.js:1138, in the order the renders made the frames. A
            // refusal clears the bridge memory, so the next render sends the
            // same frame again, as the page's `.catch` does.
            let shared_for_minimap = Arc::clone(&shared);
            let minimap_tx =
                crate::bridge_frame::spawn_sender(session.clone(), move || {
                    shared_for_minimap
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .minimap_publisher_mut()
                        .rejected();
                });
            let open_calls = crate::hydration::OpenCalls::default();
            let _ = shell_for_pipe.inner.set(Arc::new(PipeShell {
                writes: write_chain,
                session: session.clone(),
                runtime: handle,
                minimap: minimap_tx,
                shared: Arc::clone(&shared),
                open: open_calls.clone(),
            }));
            // The events below are applied with this shell: a build hotkey
            // saves its target when its key event arrives, into the same
            // write chain the frame's own writes use.
            let shell: &dyn Shell = &*shell_for_pipe;
            // The await stays outside the lock: the host's reply can take the
            // invoke timeout, and a held guard would stall the frame thread.
            match crate::backend_pipe::startup_snapshots(&session).await {
                Ok(snapshots) => {
                    let mut state = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    snapshots.apply(&mut state);
                }
                Err(error) => eprintln!("pipe startup failed: {error}"),
            }
            // Both streams are taken here, together: a missing one means the
            // session already ended, and a stream left untaken would end the
            // session on its first message.
            let (mut events, mut windows) = match (session.events(), session.windows()) {
                (Some(events), Some(windows)) => (events, windows),
                _ => {
                    eprintln!("{}", pipe_record("disconnected"));
                    shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).note_host_eof();
                    return;
                },
            };
            // The consumers listen now and ask the host for the snapshots it
            // holds: the host replays no `jungle-tracker`, `augment-selection`
            // or `relic-timers` event, so without this a game that is already
            // running shows nothing of them until the next publication. The
            // calls leave from tasks of their own, so the lock is released
            // before an answer can come back.
            {
                let mut state = shared
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                crate::app::connect_consumers(&mut state, shell);
            }
            // The latest `Window` message per window, retried until that
            // window exists.
            let mut pending_window: Option<WindowMessage> = None;
            let mut pending_loadscreen: Option<WindowMessage> = None;
            // The latest visibility the host asked for. The window starts
            // hidden (overlay_builder) and only the host's messages may show
            // it; the retry tick re-asserts this against the real window.
            let mut desired_visible = false;
            let mut applied_overlay = None;
            let mut applied_loadscreen = None;
            let mut settle_root = true;
            let mut expiry = None;
            // Everything an event decides is decided here, in the order the
            // events arrive and under the store's lock: the hotkeys against
            // the table of this moment (main.js:5889), their writes into the
            // chain, and the load tickets.
            let handle_event = |event: companion_ipc::events::AppEvent| {
                let mut state = shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    receive_event(
                        &mut state,
                        &event,
                        catalog_sync.catalog().get().as_deref(),
                        shell,
                    );
                    if state.window_visible() || state.loadscreen_shown() {
                        state.request_event_repaint();
                    }
            };
            loop {
                let mut tick = false;
                let mut locale_changed = false;
                let retry = pending_window.is_some() || pending_loadscreen.is_some() || settle_root;
                let wake = if retry {Some(tokio::time::Instant::now()+WINDOW_RETRY)} else {expiry};
                tokio::select! {
                    // Events and the answers of the snapshot calls come from
                    // one queue, in the order the host sent them, as the page
                    // meets them.
                    item = events.next_ordered() => match item {
                        Some(Ok(Ordered::Event(event))) => {
                            tick = event.name == EventName::Live;
                            locale_changed = event.name == EventName::Locale;
                            handle_event(event);
                        },
                        Some(Ok(Ordered::Response { id, outcome })) => {
                            if let Some((call, answer)) = open_calls.answered(id, outcome) {
                                let mut state = shared
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                crate::app::commit_call(&mut state, call, answer, shell);
                            }
                        }
                        _ => {
                            // EOF, or a stream that never started. The frame
                            // copies this store and closes the window. A
                            // thread that only returns would leave it up.
                            shared
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .note_host_eof();
                            break;
                        }
                    },
                    item = windows.next() => match item {
                        Some(Ok(window)) => match window.target {
                            WindowTarget::Overlay => {
                                // The page's `visibilitychange`: a shown or
                                // hidden overlay window draws the augment
                                // plates again (ui/overlay.js:909).
                                desired_visible = window.visible;
                                settle_root = true;
                                pending_window = Some(window);
                                apply_live_window(&mut pending_window, OVERLAY_TITLE, &shared, &mut applied_overlay);
                            }
                            // Always click-through, whatever the host mirrors.
                            WindowTarget::Loadscreen => {
                                // apply_live_window updates the store before
                                // showing the HWND, so its first paint sees
                                // the current loadscreen visibility.
                                pending_loadscreen =
                                    Some(crate::window::loadscreen_message(&window));
                                apply_live_window(&mut pending_loadscreen, LOADSCREEN_TITLE, &shared, &mut applied_loadscreen);
                            }
                        },
                        _ => {
                            // Both streams die together (one session, one
                            // reader task), and `select!` may pick this arm
                            // first. Without the EOF note the frame keeps the
                            // last store up as a topmost zombie.
                            shared
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .note_host_eof();
                            break;
                        }
                    },
                    _ = async { if let Some(at) = wake {tokio::time::sleep_until(at).await;} }, if wake.is_some() => {
                        apply_live_window(&mut pending_window, OVERLAY_TITLE, &shared, &mut applied_overlay);
                        apply_live_window(&mut pending_loadscreen, LOADSCREEN_TITLE, &shared, &mut applied_loadscreen);
                        // eframe shows the root window once after the first
                        // painted frame, whatever the builder said; the host's
                        // messages are applied once when the HWND first
                        // exists. Without this re-assert a hidden overlay
                        // would come back visible for good (the desktop
                        // outline). The query gates the ShowWindow call, so a
                        // window in the wanted state sends nothing.
                        // During a game an emptied window stays shown (see
                        // keep_window_shown); once the game is over the next
                        // tick hides it for real.
                        let state = shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                        let live = game_live(&state);
                        settle_root = !state.first_frame_seen();
                        drop(state);
                        let shown_now = crate::window::hwnd_by_title(OVERLAY_TITLE)
                            .is_some_and(crate::window::is_visible);
                        let keep = keep_window_shown(desired_visible, live, shown_now);
                        reassert_root_visibility(OVERLAY_TITLE,keep);
                        expiry = (keep && !desired_visible).then(||tokio::time::Instant::now()+LIVE_FRESH);
                    }
                }
                if tick && expiry.is_some() {
                    expiry = Some(tokio::time::Instant::now()+LIVE_FRESH);
                }
                sync_resources(&shared,&catalog_sync,&mut consumers,locale_changed,tick);
            }
            eprintln!("{}", pipe_record("disconnected"));
        });
    });
    // The app copies the shared state in each frame. Until the first event
    // arrives it paints nothing, which is what the JS does before overlayReady.
    OverlayApp::new(OverlayState::new(), false)
        .with_shared(state)
        .with_shell(late_shell)
        .with_loadscreen_window()
        .with_catalog(catalog)
        .with_icons(icons)
}

/// Fetches the table `ticket` asks for on a task of its own. The ticket was
/// taken where the event arrived, in the order of the events; tasks can start in
/// any order on the multi-thread runtime, and the ticket is what keeps the
/// newest request. No ticket (the locale already asked for, no retry due) does
/// nothing.
#[cfg(windows)]
fn spawn_catalog_load(sync: &CatalogSync, ticket: Option<LoadTicket>) {
    let Some(ticket) = ticket else {
        return;
    };
    let sync = sync.clone();
    tokio::spawn(async move {
        if let Err(error) = sync.load(&ticket).await {
            eprintln!("get_item_db failed: {error}");
        }
    });
}

/// The largest recorded `hud.gameClientRectPx` of `scenario`, else 1920×1080.
/// The window stays resizable; a smaller screen maximises it.
fn preview_window_size(scenario: &str, dir: &preview::FixturesDir) -> egui::Vec2 {
    let fallback = egui::vec2(1920.0, 1080.0);
    let Ok(runtime) = preview::PreviewRuntime::load(dir) else {
        return fallback;
    };
    let Some(events) = runtime.scenario(scenario).map(|scenario| scenario.events()) else {
        return fallback;
    };
    let mut largest = fallback;
    let mut area = 1920.0 * 1080.0;
    for event in events {
        let Ok(payload) = serde_json::from_str::<serde_json::Value>(event.payload.get()) else {
            continue;
        };
        let Some(rect) = payload.pointer("/hud/gameClientRectPx") else {
            continue;
        };
        let (Some(width), Some(height)) = (rect["width"].as_f64(), rect["height"].as_f64()) else {
            continue;
        };
        if width * height > area {
            area = width * height;
            largest = egui::vec2(width as f32, height as f32);
        }
    }
    largest
}

/// Preview window: normal, opaque, not click-through. The live overlay keeps
/// the hardening; the preview has to be readable on its own.
fn preview_builder(title: &str) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(format!("{title} (preview)"))
        .with_decorations(true)
        .with_resizable(true)
        .with_transparent(false)
}

/// Borderless, transparent, topmost, no taskbar entry, click-through: the
/// minimal rebuild of the hardening `src-tauri` applies to its `overlay`
/// window (win_overlay.rs).
///
/// The window starts hidden: the host's first `Window` message decides when
/// the overlay shows, and an unpainted, unplaced window must never flash up
/// on the desktop. eframe re-shows the root window once after the first
/// painted frame regardless of this flag (eframe 0.37
/// `epi_integration.rs` `post_rendering`), so the pipe loop re-asserts the
/// host's latest visibility on its retry tick.
pub(crate) fn overlay_builder(title: &str) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(egui::vec2(320.0, 140.0))
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(true)
        .with_has_shadow(false) // no ghosting artifacts around transparent overlays
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(false) // never steal focus from the game
        .with_visible(false)
        .with_mouse_passthrough(true)
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;
    use companion_ipc::protocol::WindowRect;

    #[test]
    fn hidden_or_timer_only_sessions_need_no_catalog_or_voice() {
        use companion_core::prefs::keys;
        let mut state = OverlayState::new();
        state.apply_control_snapshot(&serde_json::json!({"enabled":true,"revision":1}));
        state.apply_storage_snapshot([
            (keys::ITEM_PROGRESS_V1, "0"),
            (keys::ITEMDIFF_V1, "0"),
            (keys::SKILLS_V1, "0"),
            (keys::TIMERS_V1, "1"),
        ]);
        let event = companion_ipc::events::AppEvent {
            name: companion_ipc::events::EventName::Live,
            payload: serde_json::value::to_raw_value(
                &serde_json::json!({"inGame":true,"gameMode":"CLASSIC","mapId":11,"queueId":420}),
            )
            .unwrap(),
        };
        state.apply(&event, std::time::Duration::ZERO);
        state.set_window_visible(true);
        assert_eq!(Consumers::of(&state), Consumers::default());
        state.prefs_mut().set_item(keys::SKILLS_V1, "1");
        assert_eq!(
            Consumers::of(&state),
            Consumers {
                champions: true,
                ..Consumers::default()
            }
        );
        state.prefs_mut().set_item(
            keys::JUNGLE_TRACKER_V1,
            r#"{"enabled":true,"calloutsEnabled":true}"#,
        );
        assert!(Consumers::of(&state).speech);
        state.set_window_visible(false);
        assert_eq!(Consumers::of(&state), Consumers::default());
    }

    #[test]
    fn storage_conflict_retry_releases_after_bounded_failures() {
        assert!(retry_storage_conflict(0));
        assert!(retry_storage_conflict(STORAGE_CONFLICT_RETRY_LIMIT - 1));
        assert!(!retry_storage_conflict(STORAGE_CONFLICT_RETRY_LIMIT));
        assert!(!retry_storage_conflict(u8::MAX));
    }

    #[test]
    fn a_hide_during_a_game_keeps_the_shown_window_and_is_real_otherwise() {
        // Shown in a game: the hide only empties the window.
        assert!(keep_window_shown(false, true, true));
        // Never shown yet: nothing to keep, the window stays hidden.
        assert!(!keep_window_shown(false, true, false));
        // Game over: the hide is real.
        assert!(!keep_window_shown(false, false, true));
        // A show is always a show.
        assert!(keep_window_shown(true, false, false));
    }

    #[test]
    fn records_are_single_line_and_have_stable_fields() {
        assert_eq!(
            start_record(12, Some(34), RendererChoice::Glow, "1.2.3"),
            "overlay: start pid=12 host_pid=34 renderer=glow version=1.2.3"
        );
        assert_eq!(
            start_record(12, None, RendererChoice::Wgpu, "1.2.3"),
            "overlay: start pid=12 host_pid=0 renderer=wgpu version=1.2.3"
        );
        for state in ["connected", "disconnected", "reconnecting"] {
            assert_eq!(pipe_record(state), format!("overlay: pipe state={state}"));
        }
        let mut command = WindowMessage {
            target: WindowTarget::Overlay,
            visible: true,
            rect: WindowRect {
                x: -40,
                y: 20,
                width: 1920,
                height: 1080,
            },
            interactive: false,
        };
        assert_eq!(window_record(&command), "overlay: window target=overlay visible=true x=-40 y=20 w=1920 h=1080 interactive=false");
        command.target = WindowTarget::Loadscreen;
        command.visible = false;
        command.interactive = true;
        assert_eq!(window_record(&command), "overlay: window target=loadscreen visible=false x=-40 y=20 w=1920 h=1080 interactive=true");
        assert_eq!(
            renderer_fallback_record("driver\nfailed"),
            r#"overlay: renderer_fallback reason="driver\nfailed""#
        );
    }

    #[test]
    fn preview_window_size_reads_the_given_fixtures_directory() {
        let root = std::env::temp_dir().join(format!(
            "companion-overlay-preview-size-{}",
            std::process::id()
        ));
        let dir = root.join("scenarios");
        let cleanup = |root: &std::path::Path| {
            let _ = std::fs::remove_dir_all(root);
        };
        cleanup(&root);
        std::fs::create_dir_all(&dir).expect("the fixtures directory");
        std::fs::write(
            root.join("preview-runtime.json"),
            serde_json::json!({
                "wallClockMs": 0,
                "staticMeta": {},
                "jungleRoutes": {},
                "scenarios": {
                    "big": {
                        "storage": {},
                        "overlayControl": {},
                        "visible": [],
                        "events": [[
                            "live",
                            { "hud": { "gameClientRectPx": { "width": 2560.0, "height": 1440.0 } } }
                        ]]
                    }
                }
            })
            .to_string(),
        )
        .expect("the runtime fixture");
        std::fs::write(root.join("item-db-preview-16.18.1.json"), "{}")
            .expect("the item table fixture");
        let size = preview_window_size("big", &preview::FixturesDir::new(&dir));
        cleanup(&root);
        assert_eq!(size, egui::vec2(2560.0, 1440.0));
    }
}
