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

/// The value `autoStart_v1` holds once the registry write succeeded. It is
/// this key's own literal: `minimizeTray_v1` has its own, and sharing one
/// would let a change in one key move the other.
const AUTOSTART_ON: &str = "1";

/// What the switch shows after the user flipped it and the registry call
/// returned. A failed write leaves the previous value: the checkbox must not
/// claim a registration that did not happen.
pub fn stored_after_click(
    previous: Option<&str>,
    registry_ok: bool,
    enabled: bool,
) -> &'static str {
    if registry_ok {
        if enabled {
            AUTOSTART_ON
        } else {
            "0"
        }
    } else {
        match previous {
            Some("0") => "0",
            Some(other) if !other.is_empty() => AUTOSTART_ON,
            _ => "0",
        }
    }
}
