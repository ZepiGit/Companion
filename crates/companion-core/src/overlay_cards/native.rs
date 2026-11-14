//! The switch for the native overlay renderer: `overlayRenderer_v1` holds
//! `"webview"` (the Tauri overlay windows draw, the default) or `"native"`
//! (the overlay process draws). The backend reads the key at start, so a
//! change takes effect after a restart; the page only writes it.

/// The storage key; the backend's `RENDERER_KEY`.
pub const KEY: &str = "overlayRenderer_v1";

/// Whether a stored value selects the native renderer. Only the exact value
/// `native` does; anything else, a missing value included, stays on the
/// webview renderer.
pub fn is_native(stored: Option<&str>) -> bool {
    stored == Some("native")
}

/// The value to store for a switch position.
pub fn value(native: bool) -> &'static str {
    if native {
        "native"
    } else {
        "webview"
    }
}

/// The save state of the switch: one write at a time, the outcome shown
/// under it until the next write starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeSwitch {
    busy: bool,
    saved: bool,
    failed: bool,
}

impl NativeSwitch {
    /// A change starts a write; `false` while a write runs.
    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.saved = false;
        self.failed = false;
        true
    }

    pub fn finish(&mut self, ok: bool) {
        self.busy = false;
        self.saved = ok;
        self.failed = !ok;
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// The dictionary key of the status line, `None` while it is empty.
    pub fn status_key(&self) -> Option<&'static str> {
        if self.busy {
            Some("settings.overlay.cards.busy")
        } else if self.failed {
            Some("settings.overlay.cards.failed")
        } else if self.saved {
            Some("settings.overlay.nativeSaved")
        } else {
            None
        }
    }
}
