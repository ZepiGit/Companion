//! `companion-overlay.exe`: borderless transparent overlay windows.
//!
//! Normal start connects to the main process over the user-bound named pipe,
//! pulls the storage snapshot, the master switch and a runtime replay, and
//! paints from the events that follow. `--preview <scenario>` skips the pipe
//! and plays a recorded scenario into the same shell, in a normal opaque
//! window. `--selftest` (Windows only) probes the window styles.

use std::path::PathBuf;
use std::time::Duration;

use companion_overlay::app::OverlayApp;
use companion_overlay::preview::{self, Scenario};
use companion_overlay::store::OverlayState;
use eframe::egui;

mod selftest;

/// Window title of the main overlay viewport.
pub(crate) const OVERLAY_TITLE: &str = "LoL Companion Overlay";

/// Which rendering backend eframe should use. Parsed from `--renderer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RendererChoice {
    /// Default; also what NativeOptions::default() would pick.
    #[default]
    Wgpu,
    Glow,
}

impl RendererChoice {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "wgpu" => Some(Self::Wgpu),
            "glow" => Some(Self::Glow),
            _ => None,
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
    renderer: RendererChoice,
    /// `--preview <scenario>`: play a recorded scenario instead of connecting.
    preview: Option<String>,
    /// `--fixtures <dir>`: where the scenario files live.
    fixtures: Option<PathBuf>,
    /// `--pipe`: the host started this process and it should connect to the
    /// user-bound pipe. Without this flag and without `--preview` the process
    /// exits, so a stray launch never opens an empty window.
    pipe: bool,
}

fn parse_args<I: Iterator<Item = String>>(mut args: I) -> Result<Args, String> {
    let mut parsed = Args {
        selftest: false,
        renderer: RendererChoice::default(),
        preview: None,
        fixtures: None,
        pipe: false,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--selftest" => parsed.selftest = true,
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
                    "unknown argument {other:?}: use --selftest, --renderer wgpu|glow, --pipe, --preview <scenario>, --fixtures <dir>"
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

    if args.selftest {
        // Windows builds the probe windows and prints the JSON report;
        // everywhere else this prints "selftest requires Windows" (exit 0).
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
            preview_builder(OVERLAY_TITLE)
        } else {
            overlay_builder(OVERLAY_TITLE)
        },
        renderer: args.renderer.into_eframe(),
        ..Default::default()
    };
    eframe::run_native(
        "companion-overlay",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

fn preview_app(args: &Args, scenario: &str) -> OverlayApp {
    let dir = preview::fixtures_dir(
        args.fixtures.as_deref(),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../companion-core/tests/fixtures/scenarios")
            .as_path(),
    );
    let loaded = Scenario::load(&dir, scenario).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    let mut state = OverlayState::new();
    loaded.play_into(&mut state, Duration::from_millis(0));
    OverlayApp::new(state, true)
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

/// Connects in the background and pushes every accepted event into the shared
/// state. The app reads that state each frame.
#[cfg(windows)]
fn spawn_pipe_app() -> OverlayApp {
    let state = std::sync::Arc::new(std::sync::Mutex::new(OverlayState::new()));
    let shared = std::sync::Arc::clone(&state);
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("the overlay runtime starts");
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
            let mut events = backend.session().events();
            let Some(events) = events.as_mut() else {
                return;
            };
            while let Some(item) = events.next().await {
                let Ok(event) = item else { break };
                let mut state = shared
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                state.apply(&event, Duration::from_millis(now_millis()));
            }
        });
    });
    // The app copies the shared state in each frame. Until the first event
    // arrives it paints nothing, which is what the JS does before overlayReady.
    OverlayApp::new(OverlayState::new(), false).with_shared(state)
}

#[cfg(windows)]
fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Preview window: normal, opaque, not click-through. The live overlay keeps
/// the hardening; the preview has to be readable on its own.
fn preview_builder(title: &str) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(format!("{title} (preview)"))
        .with_inner_size(egui::vec2(1280.0, 720.0))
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

fn install_fonts(ctx: &egui::Context) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).unwrap_or_default();
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).unwrap_or_default();
    if !regular.is_empty() {
        companion_overlay::theme::install_fonts(ctx, regular, bold);
    }
}
