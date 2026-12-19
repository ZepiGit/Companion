//! The Windows autostart registration.
//!
//! `autoStart_v1` is the only switch that writes outside the data directory,
//! and only into the current user's Run key, and only because the user flipped
//! the switch. The value is the executable path as one string, which is what
//! the Run key stores.

use std::ffi::OsString;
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

/// The registry value for `executable`: the only caller writes it under the
/// switch-on change; switch-off removes the name instead. The path is quoted
/// when it contains a space, which `cmd` and the Run key both need so the
/// path stays one argument.
///
/// The value stays an `OsString` end to end: Windows runs this exact string
/// at logon, and a path that is not valid Unicode (NTFS allows an unpaired
/// surrogate in a name) would come out of a lossy `str` conversion with
/// U+FFFD in its place, naming another file than the running executable. The
/// caller encodes it with `encode_wide`, which keeps every UTF-16 unit.
pub fn registry_value(executable: &Path) -> OsString {
    let path = executable.as_os_str();
    // The encoded bytes are a superset of UTF-8 on every platform (WTF-8 on
    // Windows), so an ASCII space is found exactly and never inside another
    // character's encoding.
    if path.as_encoded_bytes().contains(&b' ') {
        let mut quoted = OsString::with_capacity(path.len() + 2);
        quoted.push("\"");
        quoted.push(path);
        quoted.push("\"");
        quoted
    } else {
        path.to_owned()
    }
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
