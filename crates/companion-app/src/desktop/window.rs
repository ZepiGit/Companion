//! What closing the main window does, and the window steps around it.
//!
//! The native close button and the titlebar's close button share one rule:
//! the default ends the app, the same as the Tauri shell. Only the stored
//! switch `minimizeTray_v1 = "1"` (`PrefStore::get_bool(..).unwrap_or(false)`)
//! hides the window instead, so it can come back from the tray.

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
