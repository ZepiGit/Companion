//! Escape closes the augment drawer, like the document keydown handler of
//! ui/tab-router.js (`closeDeepDive`, fields excepted). Two paths meet here
//! and both run on every renderer:
//!
//! - a press that lands inside the drawer is an ordinary Dioxus `onkeydown`
//!   on the drawer (see `DeepDiveDrawer`), which `closes_drawer` judges;
//! - any other press is caught by a document listener, because the keydown
//!   target is `<body>` whenever nothing inside the shell holds the focus and
//!   Dioxus only sees events inside its own root. The listener is a script
//!   evaluated in the webview of the web build and of the desktop exe alike,
//!   and it reports back through the eval channel — no per-renderer code.
//!
//! The script leaves the presses inside the drawer to the Dioxus handler, so
//! one press closes the drawer once.
//!
//! The listener lives in the document, outside anything Dioxus owns, so it
//! outlives the component that installed it. [`use_escape_bridge`] therefore
//! removes it again when the component goes away.

use dioxus::html::Key;
use serde_json::Value;

use super::ChampsState;
use crate::live::draft::bridges::use_bridge;

/// The message the document listener sends for a press that should close the
/// drawer.
const ESCAPE_MESSAGE: &str = "escape";

/// The window slot of this bridge's install.
const SLOT: &str = "__companionEscape";

/// The document listener, registered by the generic bridge frame of
/// `live/draft/bridges.rs` under [`SLOT`]. It reads the drawer from the DOM,
/// as the old handler did, so only a press that has a drawer to close reaches
/// Rust. A second install (a remount) releases the first instead of stacking.
const BRIDGE_BODY: &str = r#"
document.addEventListener("keydown", (event) => {
  const drawer = document.getElementById("deep-dive-drawer");
  if (!drawer || drawer.hidden) return;
  if (event.key === "Tab" && drawer.contains(event.target)) {
    const focusable = [...drawer.querySelectorAll('button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])')]
      .filter((element) => !element.disabled && !element.hidden);
    if (!focusable.length) return;
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
    return;
  }
  if (event.key !== "Escape") return;
  if (event.target?.matches?.("input, textarea, select")) return;
  if (drawer.contains(event.target)) return;
  event.preventDefault();
  dioxus.send("escape");
}, { signal });
"#;

/// Whether a key pressed inside the drawer closes it.
pub(crate) fn closes_drawer(key: &Key) -> bool {
    *key == Key::Escape
}

/// Whether a bridge message asks for the drawer to close.
fn is_escape_message(message: &Value) -> bool {
    message.as_str() == Some(ESCAPE_MESSAGE)
}

/// The escape bridge for the lifetime of the calling component: installed on
/// mount, released when the component is dropped, so neither a remount nor a
/// later change of the router leaves a listener behind in the document.
pub fn use_escape_bridge(champs: ChampsState) {
    use_bridge(SLOT, BRIDGE_BODY, move |message| {
        if is_escape_message(message) {
            champs.close_drawer();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::draft::bridges::{install_script, teardown_script};
    use serde_json::json;

    #[test]
    fn only_escape_closes_the_drawer() {
        assert!(closes_drawer(&Key::Escape));
        for other in [
            Key::Enter,
            Key::Tab,
            Key::ArrowDown,
            Key::Character("x".to_owned()),
        ] {
            assert!(!closes_drawer(&other), "{other:?}");
        }
    }

    #[test]
    fn the_script_and_the_receiver_agree_on_the_message() {
        assert!(
            BRIDGE_BODY.contains(&format!("dioxus.send(\"{ESCAPE_MESSAGE}\")")),
            "the script sends the message the receiver listens for"
        );
        assert!(is_escape_message(&json!("escape")));
        assert!(BRIDGE_BODY.contains("event.key === \"Tab\""));
        assert!(!is_escape_message(&json!("Escape")));
        assert!(!is_escape_message(&json!("")));
        assert!(!is_escape_message(&json!(1)));
    }

    #[test]
    fn the_install_registers_its_listener_under_the_slot_the_teardown_releases() {
        let install = install_script(SLOT, BRIDGE_BODY, 7);
        assert!(install.contains("{ signal }"));
        assert!(install.contains("window.__companionEscape = install"));
        assert!(teardown_script(SLOT, 7).contains("window.__companionEscape.release()"));
    }

    #[test]
    fn the_script_keeps_the_old_handler_exceptions() {
        // Fields, a hidden drawer and the drawer's own presses never report.
        for guard in [
            r#"event.key !== "Escape""#,
            r#"matches?.("input, textarea, select")"#,
            "drawer.hidden",
            "drawer.contains(event.target)",
        ] {
            assert!(BRIDGE_BODY.contains(guard), "missing {guard}");
        }
    }
}
