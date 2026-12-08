//! What closing the main window does.
//!
//! The native close button and the titlebar's close button share this rule.
//! The default ends the app, the same as the Tauri shell. Only the stored
//! switch `minimizeTray_v1 = "1"` hides the window instead, so it can come
//! back from the tray.

/// The stored value that hides the window on close. Anything else, including
/// a missing key, ends the app — the default the contract names (`"0"`).
pub const MINIMIZE_TRAY_ON: &str = "1";

/// The two outcomes of a close request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAction {
    /// Hide the window and keep the process, with the tray still there.
    Hide,
    /// Run the quit sequence and leave.
    Quit,
}

/// `stored` is the raw `minimizeTray_v1` value, or `None` when it was never
/// written.
pub fn close_action(stored: Option<&str>) -> CloseAction {
    match stored {
        Some(MINIMIZE_TRAY_ON) => CloseAction::Hide,
        _ => CloseAction::Quit,
    }
}

/// Window steps that put a hidden or minimized window back in front.
///
/// Tao's Windows `set_focus` does nothing while the minimized flag is set
/// (`tao-0.34.8` `set_focus`). The Tauri shell therefore unminimizes before
/// it focuses (`src-tauri/src/main.rs` `show_main_window`). The same order
/// applies after the titlebar minimize and after a second start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowStep {
    Unminimize,
    Visible,
    Focus,
}

pub fn restore_steps() -> [ShowStep; 3] {
    [ShowStep::Unminimize, ShowStep::Visible, ShowStep::Focus]
}

/// Visible teardown precedes the bounded cache flush; exit must not skip it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuitStep {
    HideWindow,
    RemoveTray,
    EndOverlay,
    Flush,
    Exit,
}

pub fn quit_steps() -> [QuitStep; 5] {
    [
        QuitStep::HideWindow,
        QuitStep::RemoveTray,
        QuitStep::EndOverlay,
        QuitStep::Flush,
        QuitStep::Exit,
    ]
}

pub fn boot_failure_text(error: &str) -> String {
    format!("LoL Companion could not start.\nLoL Companion konnte nicht starten.\n\n{error}")
}
