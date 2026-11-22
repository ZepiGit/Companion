//! Titlebar and tray actions on the desktop window.
//!
//! The buttons keep the ids of `ui/index.html`. What they do is the window
//! rule: minimize, toggle maximize, and close through [`super::close_action`].
//! Show and close run on the Dioxus runtime. A raw wry handler has no context,
//! and `window()` panics there.

use super::host::installed;
use super::{close_action, restore_steps, CloseAction, ShowStep};

/// `id` is one of the three titlebar buttons. `tray_on` is the live
/// `minimizeTray_v1` from the render that built the click, not a value
/// captured when the handler was first installed.
pub fn on_control(id: &str, tray_on: bool) {
    match id {
        "window-minimize" => minimize(),
        "window-maximize" => dioxus::desktop::window().toggle_maximized(),
        "window-close" => apply_close(tray_on.then_some("1".to_owned())),
        _ => {}
    }
}

/// Unminimize, then show, then focus. Tao ignores `set_focus` while the
/// minimized flag is still set.
pub fn show_window() {
    let desktop = dioxus::desktop::window();
    for step in restore_steps() {
        match step {
            ShowStep::Unminimize => desktop.window.set_minimized(false),
            ShowStep::Visible => desktop.window.set_visible(true),
            ShowStep::Focus => desktop.window.set_focus(),
        }
    }
}

pub fn apply_close(stored: Option<String>) {
    match close_action(stored.as_deref()) {
        CloseAction::Hide => dioxus::desktop::window().window.set_visible(false),
        CloseAction::Quit => quit(),
    }
}

pub fn quit() {
    // The job that owns the overlay child closes with this process. Dropping
    // it on the runtime thread, before exit, is what ends a child that never
    // finished the handshake.
    super::host::end_overlay();
    let backend = installed();
    backend.handle().runtime().spawn(async move {
        backend.shutdown().await;
        std::process::exit(0);
    });
}

fn minimize() {
    dioxus::desktop::window().window.set_minimized(true);
}


