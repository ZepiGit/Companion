//! `companion-overlay.exe`: borderless transparent overlay windows.
//!
//! Normal start: one always-on-top, click-through overlay window rendering
//! the demo panel. `--selftest` (Windows only) builds its own windows and
//! checks transparency, ex-styles, click-through toggling and a second
//! viewport (see `selftest.rs`).

use std::time::Duration;

mod selftest;

use companion_overlay::demo_panel;
use eframe::egui;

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
}

fn parse_args<I: Iterator<Item = String>>(mut args: I) -> Result<Args, String> {
    let mut parsed = Args {
        selftest: false,
        renderer: RendererChoice::default(),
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
            other => {
                return Err(format!(
                    "unknown argument {other:?}: use --selftest and --renderer wgpu|glow"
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

    let options = eframe::NativeOptions {
        viewport: overlay_builder(OVERLAY_TITLE),
        renderer: args.renderer.into_eframe(),
        ..Default::default()
    };
    eframe::run_native(
        "companion-overlay",
        options,
        Box::new(|_cc| Ok(Box::new(OverlayApp))),
    )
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

struct OverlayApp;

impl eframe::App for OverlayApp {
    // eframe 0.37 hands us the root Ui directly, without margin or background,
    // so the demo panel can paint onto the transparent window as-is.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        demo_panel(ui, 415);
        // Until the IPC to the main process lands (tickets 20+), a slow tick
        // keeps the window rendering.
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Fully transparent background: the game shows through everywhere the
        // panel does not paint. Required for ViewportBuilder::with_transparent
        // to have any visible effect.
        [0.0; 4]
    }
}
