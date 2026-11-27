//! `companion-overlay.exe`: borderless transparent overlay windows.
//!
//! Normal start connects to the main process over the user-bound named pipe,
//! pulls the storage snapshot, the master switch and a runtime replay, and
//! paints from the events that follow. `--preview <scenario>` skips the pipe
//! and plays a recorded scenario into the same shell, in a normal opaque
//! window. `--selftest` (Windows only) probes the window styles,
//! `--selftest-speech` synthesizes one callout without playing it. `--licenses`
//! prints the license of the embedded font.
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

use companion_overlay::app::OverlayApp;
use companion_overlay::preview;
use companion_overlay::store::OverlayState;
use eframe::egui;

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
    CommandName, GetJungleRouteArgs, JungleRouteSide, SetOverlayMoveModeArgs, StorageRemoveArgs,
    StorageSetArgs,
};
#[cfg(windows)]
use companion_ipc::events::EventName;
#[cfg(windows)]
use companion_ipc::protocol::message::WindowTarget;
#[cfg(windows)]
use companion_ipc::protocol::session::{ClientSession, Ordered, WindowMessage};
#[cfg(windows)]
use companion_overlay::app::{receive_event, Shell};
#[cfg(windows)]
use companion_overlay::catalog::{CatalogSync, Followed, LoadTicket};
#[cfg(windows)]
use companion_overlay::window::LOADSCREEN_TITLE;

mod selftest;

/// Window title of the main overlay viewport.
pub(crate) const OVERLAY_TITLE: &str = "LoL Companion Overlay";

/// The pref-store identity the shell writes under. The store ignores an echo
/// of its own source, so a drag's position write must leave through `Shell`
/// instead of waiting for the `app-storage-changed` event.
#[cfg(windows)]
const OVERLAY_SOURCE_ID: &str = "overlay";

/// How often a pending `Window` command is retried while the eframe window
/// is still being created.
#[cfg(windows)]
const WINDOW_RETRY: Duration = Duration::from_millis(200);

/// Which rendering backend eframe should use. Parsed from `--renderer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RendererChoice {
    /// Default: the only eframe backend that gets per-pixel alpha from Windows
    /// (ticket 08 measured the window as transparent through this path).
    #[default]
    Glow,
    /// Documented fallback and the CI's renderer. Its HWND surface composites
    /// opaquely, so it cannot deliver the transparency promise.
    Wgpu,
}

impl RendererChoice {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "wgpu" => Some(Self::Wgpu),
            "glow" => Some(Self::Glow),
            _ => None,
        }
    }

    /// The spelling the reports use.
    fn name(self) -> &'static str {
        match self {
            Self::Glow => "glow",
            Self::Wgpu => "wgpu",
        }
    }

    fn into_eframe(self) -> eframe::Renderer {
        match self {
            Self::Wgpu => eframe::Renderer::Wgpu,
            Self::Glow => eframe::Renderer::Glow,
        }
    }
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
    /// `--pipe`: the host started this process and it should connect to the
    /// user-bound pipe. Without this flag and without `--preview` the process
    /// exits, so a stray launch never opens an empty window.
    pipe: bool,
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
        pipe: false,
        licenses: false,
    };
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
            "--pipe" => parsed.pipe = true,
            "--fixtures" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--fixtures needs a directory".to_string())?;
                parsed.fixtures = Some(PathBuf::from(value));
            }
            other => {
                return Err(format!(
                    "unknown argument {other:?}: use --selftest, --selftest-speech, --renderer wgpu|glow, --pipe, --preview <scenario>, --fixtures <dir>, --licenses"
                ))
            }
        }
    }
    Ok(parsed)
}

fn main() -> eframe::Result<()> {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };

    if args.licenses {
        println!("{}", companion_overlay::theme::FONT_LICENSE);
        return Ok(());
    }

    if args.selftest_speech {
        std::process::exit(selftest_speech());
    }

    if args.selftest {
        // Windows builds the probe windows and prints the JSON report;
        // elsewhere the run only proves which renderer starts (see
        // `selftest::run`).
        let code = selftest::run(args.renderer);
        std::process::exit(code);
    }

    let (app, opaque) = match &args.preview {
        Some(scenario) => (preview_app(&args, scenario), true),
        // `--pipe` is how the host starts this process. Without it and without
        // a scenario there is nothing to connect to, so stop instead of
        // opening a window that never hears from anyone.
        None if args.pipe => (pipe_app(), false),
        None => {
            eprintln!("nothing to show: pass --pipe or --preview <scenario>");
            std::process::exit(2);
        }
    };

    let options = eframe::NativeOptions {
        viewport: if opaque {
            preview_builder(OVERLAY_TITLE).with_inner_size(preview_window_size(
                args.preview.as_deref().unwrap_or_default(),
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
        companion_overlay::theme::install_overlay_fonts,
    );
    result
}

/// Context setup of the app creator: the shell needs the embedded font before
/// the first frame, the selftest paints with the stock faces.
type ContextSetup = fn(&egui::Context);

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
fn run_native_with_fallback<A: eframe::App + 'static>(
    app_name: &str,
    mut options: eframe::NativeOptions,
    requested: RendererChoice,
    app: A,
    setup: ContextSetup,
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
                eprintln!(
                    "overlay: the glow renderer could not initialise ({error}); starting with wgpu instead - the overlay will be opaque there"
                );
                renderer = RendererChoice::Wgpu;
            }
            Err(error) => return (Err(error), renderer),
        }
    }
}

/// Whether `error` is glow failing to build its GL context or its painter: the
/// only glow failure a wgpu attempt can still solve. `Winit` and
/// `WinitEventLoop` happen before any renderer exists, and a failed event loop
/// cannot be rebuilt (`EventLoopError::RecreationAttempt`, winit
/// `event_loop.rs:119`), so those are returned unchanged.
fn is_glow_initialisation_error(error: &eframe::Error) -> bool {
    matches!(
        error,
        eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..) | eframe::Error::OpenGL(_)
    )
}

/// Prints what `speech::selftest` found: 0 when a callout was synthesized or
/// the engine reports no installed voice, 1 on any error. Without Windows
/// there is nothing to probe.
fn selftest_speech() -> i32 {
    if !cfg!(windows) {
        println!("selftest requires Windows");
        return 0;
    }
    let (lines, code) =
        companion_overlay::speech::selftest_output(companion_overlay::speech::selftest());
    for line in lines {
        println!("{line}");
    }
    code
}

/// Development path: the recorded scenarios are test fixtures of
/// `companion-core` and are not part of the shipped package, so the default
/// folder only exists in the source tree. A package that wants `--preview`
/// passes `--fixtures <dir>`; the packaged start path is `--pipe`.
fn preview_app(args: &Args, scenario: &str) -> OverlayApp {
    let dir = preview::fixtures_dir(
        args.fixtures.as_deref(),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../companion-core/tests/fixtures/scenarios")
            .as_path(),
    );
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
fn pipe_app() -> OverlayApp {
    spawn_pipe_app()
}

#[cfg(not(windows))]
fn pipe_app() -> OverlayApp {
    eprintln!("no named pipe on this platform; start with --preview <scenario>");
    OverlayApp::new(OverlayState::new(), false)
}

/// The chain's host calls ride the live session, one boxed future per write.
#[cfg(windows)]
struct SessionWriteHost {
    session: ClientSession<companion_ipc::pipe::PipeClient>,
}

#[cfg(windows)]
impl companion_overlay::writes::WriteHost for SessionWriteHost {
    fn invoke(
        &self,
        command: &'static str,
        args: serde_json::Value,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<serde_json::Value, String>> + Send>,
    > {
        let session = self.session.clone();
        Box::pin(async move {
            session
                .invoke(command, args)
                .await
                .map_err(|error| error.to_string())
        })
    }
}

/// The host commands of the overlay shell. The storage writes go through the
/// FIFO chain (one out at a time, in issue order — ui/storage.js:133-160),
/// the finish button is fire-and-forget like the JS `invoke`
/// (ui/overlay.js:1127) and stays a plain session call.
#[cfg(windows)]
struct PipeShell {
    writes: companion_overlay::writes::WriteChain,
    session: ClientSession<companion_ipc::pipe::PipeClient>,
    runtime: tokio::runtime::Handle,
    /// Minimap frames, published one after the other in render order.
    minimap: tokio::sync::mpsc::UnboundedSender<serde_json::Value>,
    /// The store a route answer is committed to.
    shared: Arc<std::sync::Mutex<OverlayState>>,
    /// The snapshot calls whose answers the event loop meets in the event
    /// queue, at the place the host sent them.
    open: companion_overlay::hydration::OpenCalls,
}

#[cfg(windows)]
impl Shell for PipeShell {
    fn save_panel_pos(&self, mutation: Mutation) {
        let (cmd, args) = match &mutation.write {
            WriteCommand::Set { key, value } => (
                mutation.write.command(),
                serde_json::to_value(StorageSetArgs {
                    key: key.clone(),
                    value: value.clone(),
                    source_id: OVERLAY_SOURCE_ID.to_owned(),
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
        self.writes.push(companion_overlay::writes::QueuedWrite {
            command: cmd,
            args,
            ticket: mutation.ticket,
        });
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
        companion_overlay::hydration::send(
            &self.session,
            &self.runtime,
            &self.open,
            companion_overlay::hydration::Call::Jungler(id),
        );
    }

    fn fetch_snapshot(&self, request: companion_overlay::hydration::Snapshot) {
        // A failed call leaves the relic state unknown and lets the augment
        // consumer draw once; the page asks again only on its own triggers.
        companion_overlay::hydration::send(
            &self.session,
            &self.runtime,
            &self.open,
            companion_overlay::hydration::Call::Snapshot(request),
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
    fn save_panel_pos(&self, mutation: Mutation) {
        if let Some(shell) = self.inner.get() {
            shell.save_panel_pos(mutation);
        }
    }

    fn save_pref(&self, mutation: Mutation) {
        if let Some(shell) = self.inner.get() {
            shell.save_pref(mutation);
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

    fn fetch_snapshot(&self, request: companion_overlay::hydration::Snapshot) {
        if let Some(shell) = self.inner.get() {
            shell.fetch_snapshot(request);
        }
    }
}

/// Applies a pending `Window` command once its window exists; the ticker
/// retries until then, because the connect runs before eframe creates the
/// windows (the loadscreen viewport only appears with the first frame).
#[cfg(windows)]
fn apply_pending_window(pending: &mut Option<WindowMessage>, title: &str) {
    let Some(command) = pending else {
        return;
    };
    if let Some(hwnd) = companion_overlay::window::hwnd_by_title(title) {
        companion_overlay::window::apply(hwnd, command);
        *pending = None;
    }
}

/// Connects in the background and pushes every accepted event into the shared
/// state, and every mirrored `Window` message onto the window of its target
/// (overlay or loadscreen). The app reads that state each frame.
#[cfg(windows)]
fn spawn_pipe_app() -> OverlayApp {
    let state = std::sync::Arc::new(std::sync::Mutex::new(OverlayState::new()));
    let shared = std::sync::Arc::clone(&state);
    // The app is built before the connect; the pipe side installs the real
    // shell into this slot once the session exists.
    let late_shell = Arc::new(LateShell {
        inner: OnceLock::new(),
    });
    let shell_for_pipe = Arc::clone(&late_shell);
    // The item table and the icons come from the host once the pipe is up.
    let catalog = companion_overlay::catalog::ItemCatalog::new();
    let catalog_for_pipe = catalog.clone();
    // Events can reach the store before the first frame: the page asks for a
    // champion's icon when it builds the card.
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_icon_lookup(catalog.champion_icon_lookup());
    // The callouts speak through the system's engine. One that fails an
    // utterance it took reports here, and the card shows it.
    let errors_for = Arc::clone(&state);
    let speaker = companion_overlay::speech::system(Arc::new(move |reason: String| {
        errors_for
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .speech_error(Some(&reason));
    }));
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_speaker(speaker);
    let (icons, icon_requests) = companion_overlay::icons::IconCache::new();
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
            let pipe = match companion_ipc::pipe::connect().await {
                Ok(pipe) => pipe,
                Err(error) => {
                    eprintln!("pipe connect failed: {error}");
                    return;
                }
            };
            // Handshake only. The startup commands need the store, and they
            // must run exactly once.
            let backend = match companion_overlay::backend_pipe::PipeBackend::connect(pipe).await {
                Ok(backend) => backend,
                Err(error) => {
                    eprintln!("pipe session failed: {error}");
                    return;
                }
            };
            // The storage write chain (ui/storage.js:133-160): writes leave
            // one at a time, in issue order, each settled before the next
            // goes out. The confirm reports the ticket through the pref
            // store: success settles the queue, failure rolls the value back.
            let (write_chain, write_receiver) = companion_overlay::writes::WriteChain::new();
            let write_host = Arc::new(SessionWriteHost {
                session: backend.session().clone(),
            });
            // Icons and the item table ride the same session. The table loads
            // on its own task: the first fetch can take seconds, and the event
            // loop below must not wait for it. It loads once with the host's
            // stored locale and again for every `locale` event that changes it.
            tokio::spawn(icons_for_pipe.serve(icon_requests, Arc::clone(&write_host) as _));
            let catalog_sync = CatalogSync::new(catalog_for_pipe, Arc::clone(&write_host) as _);
            spawn_catalog_load(&catalog_sync, catalog_sync.request(None));
            let shared_for_writer = Arc::clone(&shared);
            tokio::spawn(companion_overlay::writes::WriteChain::run(
                write_receiver,
                write_host,
                move |ticket, outcome| {
                    let mut state = shared_for_writer
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    match outcome {
                        Ok(_value) => state.prefs_mut().write_succeeded(ticket),
                        Err(_error) => {
                            state.prefs_mut().write_failed(ticket);
                        }
                    }
                },
            ));
            // `invoke("publish_native_overlay_minimap", { frame })` of
            // ui/overlay.js:1138, in the order the renders made the frames. A
            // refusal clears the bridge memory, so the next render sends the
            // same frame again, as the page's `.catch` does.
            let shared_for_minimap = Arc::clone(&shared);
            let minimap_tx = companion_overlay::bridge_frame::spawn_sender(
                backend.session().clone(),
                move || {
                    shared_for_minimap
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .minimap_publisher_mut()
                        .rejected();
                },
            );
            let open_calls = companion_overlay::hydration::OpenCalls::default();
            let _ = shell_for_pipe.inner.set(Arc::new(PipeShell {
                writes: write_chain,
                session: backend.session().clone(),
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
            match backend.startup_snapshots().await {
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
            let (mut events, mut windows) = match (backend.session().events(), backend.windows()) {
                (Some(events), Some(windows)) => (events, windows),
                _ => return,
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
                companion_overlay::app::connect_consumers(&mut state, shell);
            }
            // The latest `Window` message per window, retried until that
            // window exists.
            let mut pending_window: Option<WindowMessage> = None;
            let mut pending_loadscreen: Option<WindowMessage> = None;
            let mut retry = tokio::time::interval(WINDOW_RETRY);
            // Everything an event decides is decided here, in the order the
            // events arrive and under the store's lock: the hotkeys against
            // the table of this moment (main.js:5889), their writes into the
            // chain, and the load tickets.
            let handle_event = |event: companion_ipc::events::AppEvent| {
                let ticket = {
                    let mut state = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    receive_event(
                        &mut state,
                        &event,
                        catalog_sync.catalog().get().as_deref(),
                        shell,
                    );
                    match event.name {
                        // ui/overlay.js:74 — the client's language decides
                        // which item table is loaded.
                        EventName::Locale => state
                            .locale()
                            .and_then(|locale| locale.value.locale.clone())
                            .and_then(|locale| catalog_sync.request(Some(locale))),
                        // ui/overlay.js:753-761 — a tick of a game asks again
                        // for a table that is missing.
                        EventName::Live => catalog_sync
                            .on_live(state.live().is_some_and(|live| in_game(&live.value.raw))),
                        _ => None,
                    }
                };
                spawn_catalog_load(&catalog_sync, ticket);
            };
            loop {
                tokio::select! {
                    // Events and the answers of the snapshot calls come from
                    // one queue, in the order the host sent them, as the page
                    // meets them.
                    item = events.next_ordered() => match item {
                        Some(Ok(Ordered::Event(event))) => handle_event(event),
                        Some(Ok(Ordered::Response { id, outcome })) => {
                            if let Some((call, answer)) = open_calls.answered(id, outcome) {
                                let mut state = shared
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                companion_overlay::app::commit_call(&mut state, call, answer, shell);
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
                                shared
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                                    .set_window_visible(window.visible);
                                pending_window = Some(window);
                                apply_pending_window(&mut pending_window, OVERLAY_TITLE);
                            }
                            // Always click-through, whatever the host mirrors.
                            WindowTarget::Loadscreen => {
                                pending_loadscreen =
                                    Some(companion_overlay::window::loadscreen_message(&window));
                                apply_pending_window(&mut pending_loadscreen, LOADSCREEN_TITLE);
                            }
                        },
                        _ => break,
                    },
                    _ = retry.tick() => {
                        apply_pending_window(&mut pending_window, OVERLAY_TITLE);
                        apply_pending_window(&mut pending_loadscreen, LOADSCREEN_TITLE);
                    }
                }
            }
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
        match sync.load(&ticket).await {
            Ok(Followed::Installed {
                meta_error: Some(error),
            }) => eprintln!("get_static_meta failed: {error}"),
            Ok(_) => {}
            Err(error) => eprintln!("get_item_db failed: {error}"),
        }
    });
}

/// Preview window: normal, opaque, not click-through. The live overlay keeps
/// the hardening; the preview has to be readable on its own.
/// The largest recorded `hud.gameClientRectPx` of `scenario`, else 1920×1080.
/// The window stays resizable; a smaller screen maximises it.
fn preview_window_size(scenario: &str) -> egui::Vec2 {
    let dir = preview::fixtures_dir(
        None,
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../companion-core/tests/fixtures/scenarios")
            .as_path(),
    );
    let fallback = egui::vec2(1920.0, 1080.0);
    let Ok(runtime) = preview::PreviewRuntime::load(&dir) else {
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

fn preview_builder(title: &str) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(format!("{title} (preview)"))
        .with_decorations(true)
        .with_resizable(true)
        .with_transparent(false)
}

/// Borderless, transparent, topmost, no taskbar entry, click-through: the
/// minimal rebuild of the hardening `src-tauri` applies to its `overlay`
/// window (win_overlay.rs; ticket 27 moves the real hardening here).
fn overlay_builder(title: &str) -> egui::ViewportBuilder {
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
        .with_mouse_passthrough(true)
}
