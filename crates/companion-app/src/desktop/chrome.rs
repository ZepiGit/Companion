//! Titlebar and tray actions on the desktop window.
//!
//! The buttons keep the ids of `ui/index.html`. What they do is the window
//! rule: minimize, toggle maximize, and close through [`super::close_action`].

use super::host::{installed, on_close};
use companion_core::prefs::keys::MINIMIZE_TRAY_V1;

/// `id` is one of the three titlebar buttons.
pub fn on_control(id: &str) {
    match id {
        "window-minimize" => minimize(),
        "window-maximize" => dioxus::desktop::window().toggle_maximized(),
        "window-close" => apply_close(),
        _ => {}
    }
}

pub fn show_window() {
    let desktop = dioxus::desktop::window();
    desktop.window.set_visible(true);
    desktop.window.set_focus();
}

pub fn apply_close() {
    let stored = stored_pref(MINIMIZE_TRAY_V1);
    match on_close(stored.as_deref()) {
        super::CloseAction::Hide => dioxus::desktop::window().window.set_visible(false),
        super::CloseAction::Quit => quit(),
    }
}

pub fn quit() {
    let backend = installed();
    backend.handle().runtime().spawn(async move {
        backend.shutdown().await;
        std::process::exit(0);
    });
}

fn minimize() {
    dioxus::desktop::window().window.set_minimized(true);
}

fn stored_pref(key: &str) -> Option<String> {
    use rusqlite::OptionalExtension;
    installed()
        .handle()
        .backend()
        .storage
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT value FROM app_state WHERE key = ?1",
                    [key],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(|error| error.to_string())
        })
        .ok()
        .flatten()
}
