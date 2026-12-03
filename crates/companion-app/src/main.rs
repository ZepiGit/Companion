//! Binary entry points for the Dioxus shell.
//!
//! Platform layout:
//! - wasm32 (`dx build --platform web`): mounts the shell into `#dioxus-root`.
//! - `cfg(windows)`: the desktop exe with a frameless window, tray icon and the
//!   `--smoke` / `--remote-debugging-port` flags for the CI smoke run. The same
//!   exe is the overlay process: the `overlay` subcommand forwards to
//!   companion-overlay's CLI, so one shipped binary serves both processes.
//! - Linux: no renderer; only the library is compiled (SSR test, clippy).

// Deliberate subsystem choice: the shipped release exe is a GUI program and
// must not pop a console beside its window (nor would its overlay child).
// Debug builds keep the console so dev runs still show the boot diagnostics.
// Report modes (`overlay --selftest` and friends) re-attach the parent's
// console themselves, which keeps the CI evidence intact.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(target_arch = "wasm32")]
use companion_app::App;
#[cfg(windows)]
use companion_app::{AppWithState, SharedState};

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
    let mut args = std::env::args().skip(1);
    // The overlay process starts here, before single-instance, backend or
    // Dioxus: it must neither claim the Run key nor touch the data directory.
    // The CLI owns host-pid verification, so a foreign host is refused.
    if args.next().as_deref() == Some(companion_overlay::cli::SUBCOMMAND) {
        std::process::exit(match companion_overlay::cli::run(args) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("overlay: {error}");
                1
            }
        });
    }
    let launch = companion_app::desktop::host::parse_args(args);
    // A second start exits inside boot, after asking the first window forward.
    let (backend, webview_data) = companion_app::desktop::host::boot().expect("backend start");
    let config = companion_app::desktop::host::window_config(&launch, webview_data);
    // The shell component takes its own clone. launch does not return.
    companion_app::desktop::host::install(backend);
    let builder = dioxus::LaunchBuilder::new().with_cfg(config);
    if launch.smoke {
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
    use_hook(|| {
        let (show_id, quit_id) = companion_app::desktop::host::menu_ids();
        let menu = dioxus::desktop::trayicon::menu::Menu::new();
        let show =
            dioxus::desktop::trayicon::menu::MenuItem::with_id(show_id, "Anzeigen", true, None);
        let quit =
            dioxus::desktop::trayicon::menu::MenuItem::with_id(quit_id, "Beenden", true, None);
        let _ = menu.append_items(&[&show, &quit]);
        dioxus::desktop::trayicon::init_tray_icon(menu, None);
    });
    dioxus::desktop::window()
        .set_close_behavior(dioxus::desktop::WindowCloseBehaviour::WindowHides);
    // The hook restores the Dioxus scope (dioxus-desktop-0.7.10 hooks.rs).
    // A raw create_wry_event_handler does not, and window() panics there.
    // This component owns the store. Context only walks to children, so the
    // close hook cannot read a store that App created below it.
    let state = use_hook(companion_app::AppState::new);
    let _ = dioxus::desktop::use_wry_event_handler({
        let state = state.clone();
        move |event, _target| {
            companion_app::desktop::host::install_show_wake({
                // `request_redraw` posts `WM_PAINT`. The loop delivers that as
                // an event, and this handler — already restored into the
                // Dioxus scope — consumes the show flag on that pass. A raw
                // handler would panic in `window()`, and an Atomic alone would
                // wait for the next mouse event.
                let window = dioxus::desktop::window().window.clone();
                move || window.request_redraw()
            });
            if companion_app::desktop::host::take_show_request() {
                companion_app::desktop::chrome::show_window();
            }
            if let dioxus::desktop::tao::event::Event::WindowEvent {
                event: dioxus::desktop::tao::event::WindowEvent::CloseRequested,
                ..
            } = event
            {
                // The signal, not a value captured when this handler was
                // installed. A click on #minimize-tray has already written
                // the mirror by the time Alt+F4 arrives.
                let stored = state
                    .prefs()
                    .peek()
                    .get(companion_core::prefs::keys::MINIMIZE_TRAY_V1)
                    .map(str::to_owned);
                companion_app::desktop::chrome::apply_close(stored);
            }
        }
    });
    use_tray_handlers();
    rsx! { AppWithState { state: SharedState(state.clone()) } }
}

#[cfg(windows)]
fn use_tray_handlers() {
    use dioxus::desktop::use_tray_icon_event_handler;
    use dioxus::desktop::use_tray_menu_event_handler;
    use_tray_menu_event_handler(|event| {
        match companion_app::desktop::host::on_tray(event.id.as_ref()) {
            Some(companion_app::desktop::TrayAction::Show) => {
                companion_app::desktop::chrome::show_window()
            }
            Some(companion_app::desktop::TrayAction::Quit) => {
                companion_app::desktop::chrome::quit()
            }
            None => {}
        }
    });
    use_tray_icon_event_handler(|event| {
        if let dioxus::desktop::trayicon::TrayIconEvent::Click {
            button: dioxus::desktop::trayicon::MouseButton::Left,
            button_state: dioxus::desktop::trayicon::MouseButtonState::Up,
            ..
        } = event
        {
            companion_app::desktop::chrome::show_window();
        }
    });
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
            std::thread::sleep(companion_app::desktop::smoke_exit_after());
            std::process::exit(0);
        });
    });

    rsx! { Shell {} }
}

#[cfg(not(any(windows, target_arch = "wasm32")))]
fn main() {}
