//! The Windows autostart registration.
//!
//! `autoStart_v1` is the only switch that writes outside the data directory,
//! and only into the current user's Run key, and only because the user flipped
//! the switch. The value is the executable path as one string, which is what
//! the Run key stores.

use std::path::Path;

/// The value name under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub const RUN_KEY_NAME: &str = "LoL Companion";

/// What one user click on the switch changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutostartChange {
    /// Write `value` under [`RUN_KEY_NAME`].
    Set,
    /// Remove [`RUN_KEY_NAME`]. A missing name is already the wanted state.
    Remove,
}

/// The registry value for `executable`, or `None` when the switch is off.
/// The path is quoted when it contains a space, which `cmd` and the Run key
/// both need so the path stays one argument.
pub fn registry_value(enabled: bool, executable: &Path) -> Option<String> {
    if !enabled {
        return None;
    }
    let path = executable.display().to_string();
    let quoted = if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path
    };
    Some(quoted)
}

/// `stored` is the raw `autoStart_v1` value.
pub fn change_for(stored: Option<&str>) -> AutostartChange {
    if stored == Some(super::window::MINIMIZE_TRAY_ON) {
        AutostartChange::Set
    } else {
        AutostartChange::Remove
    }
}
