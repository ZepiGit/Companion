//! Titlebar and tray actions on the desktop window.
//!
//! The buttons keep the ids of `ui/index.html`. What they do is the window
//! rule: minimize, toggle maximize, and close through [`super::close_action`].
//! Show and close run on the Dioxus runtime. A raw wry handler has no context,
//! and `window()` panics there.

use super::host::installed;
use super::{
    close_action, quit_steps, restore_steps, CloseAction, QuitStep, ShowStep, MINIMIZE_TRAY_ON,
};

/// `id` is one of the three titlebar buttons. `tray_on` is the live
/// `minimizeTray_v1` from the render that built the click, not a value
/// captured when the handler was first installed.
pub fn on_control(id: &str, tray_on: bool) {
    match id {
        "window-minimize" => minimize(),
        "window-maximize" => dioxus::desktop::window().toggle_maximized(),
        "window-close" => apply_close(tray_on.then_some(MINIMIZE_TRAY_ON.to_owned())),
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
    let desktop = dioxus::desktop::window();
    let tray = dioxus::prelude::consume_context::<dioxus::desktop::trayicon::DioxusTray>();
    let backend = installed();
    dioxus::prelude::spawn(async move {
        for step in quit_steps() {
            match step {
                QuitStep::HideWindow => desktop.window.set_visible(false),
                QuitStep::RemoveTray => {
                    // process::exit skips Drop, so Explorer must receive NIM_DELETE now.
                    if let Err(error) = tray.set_visible(false) {
                        tracing::error!(%error, "could not remove tray icon before exit");
                    }
                }
                QuitStep::EndOverlay => super::host::end_overlay(),
                QuitStep::Flush => {
                    let handle = backend.handle().clone();
                    let flush = backend.handle().runtime().spawn(async move {
                        companion_backend::startup::hide_overlays_for_exit(&handle);
                        companion_backend::startup::flush_caches(&handle.backend()).await
                    });
                    if let Err(error) = flush.await {
                        tracing::error!(%error, "cache flush task failed before exit");
                    }
                }
                QuitStep::Exit => std::process::exit(0),
            }
        }
    });
}

fn minimize() {
    dioxus::desktop::window().window.set_minimized(true);
}
