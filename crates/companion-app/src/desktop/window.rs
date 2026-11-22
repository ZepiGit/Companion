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
