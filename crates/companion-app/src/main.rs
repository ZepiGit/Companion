//! Binary entry points for the Dioxus shell spike (Ticket 09).
//!
//! Platform layout:
//! - wasm32 (`dx build --platform web`): mounts the shell into `#dioxus-root`.
//! - `cfg(windows)`: the desktop exe with a frameless window, tray icon and the
//!   `--smoke` / `--remote-debugging-port` flags for the CI smoke run.
//! - Linux: no renderer; only the library is compiled (SSR test, clippy).

#[cfg(any(windows, target_arch = "wasm32"))]
use companion_app::App;

// rsx!, Element, use_hook/use_effect and LaunchBuilder live in the prelude. Only
// the desktop entry point needs them; the wasm entry uses dioxus::web directly.
#[cfg(windows)]
use dioxus::prelude::*;

#[cfg(target_arch = "wasm32")]
fn main() {
    // The mount root is the #dioxus-root div of index.html. Dioxus's default
    // root name "main" would collide with the shell's own <main id="main">.
    dioxus::web::launch::launch_cfg(App, dioxus::web::Config::new().rootname("dioxus-root"));
}

#[cfg(windows)]
fn main() {
    let mut smoke = false;
    let mut browser_args: Option<String> = None;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--smoke" => smoke = true,
            _ if arg.starts_with("--remote-debugging-port=") => browser_args = Some(arg),
            _ => {}
        }
    }

    // Mirrors ui/index.html: root attributes on <html> (theme, terminal
    // variant for variants.css, tight mark, language), a distinct mount root
    // (#dioxus-root) so the shell's own <main id="main"> stays unique. The
    // custom index must keep </head> and </body>; dioxus injects its module
    // loader before </body>.
    let index = r#"<!DOCTYPE html>
<html lang="en" data-theme="terminal" data-variant="terminal" data-tight="1">
    <head>
        <title>LoL Companion</title>
        <meta content="text/html;charset=utf-8" http-equiv="Content-Type">
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <meta charset="UTF-8">
    </head>
    <body>
        <div id="dioxus-root"></div>
    </body>
</html>"#
        .to_string();

    // Main window matches the Tauri shell: 1080×720 is the design base and the
    // minimum size; the custom titlebar owns the top edge, so no decorations.
    let window = dioxus::desktop::WindowBuilder::new()
        .with_title("LoL Companion")
        .with_decorations(false)
        .with_inner_size(dioxus::desktop::LogicalSize::new(1080.0, 720.0))
        .with_min_inner_size(dioxus::desktop::LogicalSize::new(1080.0, 720.0));

    let mut config = dioxus::desktop::Config::new()
        .with_window(window)
        // Tray app semantics: closing hides the window instead of exiting, and
        // a tray left click shows and focuses it again (renderer-handled).
        .with_close_behaviour(dioxus::desktop::WindowCloseBehaviour::WindowHides)
        .with_tray_icon_show_window_on_click(true)
        .with_custom_index(index)
        .with_root_name("dioxus-root");

    if let Some(args) = browser_args {
        // Windows-only launch arguments forwarded to WebView2 (CDP smoke).
        config = config.with_windows_browser_args(args);
    }

    let builder = dioxus::LaunchBuilder::new().with_cfg(config);
    if smoke {
        builder.launch(SmokeShell);
    } else {
        builder.launch(Shell);
    }
}

/// Normal shell: the App component plus the tray icon.
#[cfg(windows)]
// rsx! resolves PascalCase names as components; snake_case would be read as an
// HTML element, so the component functions follow the Dioxus naming convention.
#[allow(non_snake_case)]
fn Shell() -> Element {
    // init_tray_icon must run inside a component scope (it provides the tray
    // context the renderer's event wiring keys into). No custom icon yet: it
    // falls back to the dioxus default icon; left click shows the window
    // (with_tray_icon_show_window_on_click), the menu keeps a Quit entry.
    use_hook(|| {
        dioxus::desktop::trayicon::init_tray_icon(
            dioxus::desktop::trayicon::default_tray_icon(),
            None,
        )
    });

    rsx! { App {} }
}

/// Smoke shell: same UI, but the process exits 0 five seconds after the first
/// render. This is the window the CDP smoke run has before the app must be
/// gone.
#[cfg(windows)]
#[allow(non_snake_case)]
fn SmokeShell() -> Element {
    use_effect(move || {
        // use_effect runs after the first render has been applied.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(5));
            std::process::exit(0);
        });
    });

    rsx! { Shell {} }
}

#[cfg(not(any(windows, target_arch = "wasm32")))]
fn main() {}
