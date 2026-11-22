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

use std::sync::atomic::{AtomicU64, Ordering};

use dioxus::html::Key;
use dioxus::prelude::*;

use super::ChampsState;

/// The message the document listener sends for a press that should close the
/// drawer.
pub const ESCAPE_MESSAGE: &str = "escape";

/// The document listener. It reads the drawer from the DOM, as the old handler
/// did, so only a press that has a drawer to close reaches Rust. A second
/// install (a remount) replaces the first listener instead of stacking; the
/// `id` tells an install from the one a teardown was meant for. The trailing
/// await keeps the eval channel open for the page's lifetime.
pub const BRIDGE_SCRIPT: &str = r#"
window.__companionEscape?.controller.abort();
const controller = new AbortController();
window.__companionEscape = { id: __BRIDGE_ID__, controller };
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
}, { signal: controller.signal });
await new Promise(() => {});
"#;

/// Removes the listener of one install. A newer install that replaced it in
/// the meantime stays: its `id` differs.
pub const TEARDOWN_SCRIPT: &str = r#"
if (window.__companionEscape?.id === __BRIDGE_ID__) {
  window.__companionEscape.controller.abort();
  delete window.__companionEscape;
}
"#;

/// Hands out one id per install.
static NEXT_BRIDGE_ID: AtomicU64 = AtomicU64::new(1);

/// The listener script of the install with this id.
pub fn install_script(id: u64) -> String {
    BRIDGE_SCRIPT.replace("__BRIDGE_ID__", &id.to_string())
}

/// The script that removes the listener of the install with this id.
pub fn teardown_script(id: u64) -> String {
    TEARDOWN_SCRIPT.replace("__BRIDGE_ID__", &id.to_string())
}

/// Whether a key pressed inside the drawer closes it.
pub fn closes_drawer(key: &Key) -> bool {
    *key == Key::Escape
}

/// Whether a bridge message asks for the drawer to close.
pub fn is_escape_message(message: &str) -> bool {
    message == ESCAPE_MESSAGE
}

/// Installs the document listener and closes the drawer on each press it
/// reports. Runs as long as its task lives; the loop ends when the eval
/// channel closes (a renderer without a document ends it at once).
pub async fn run_bridge(champs: ChampsState, id: u64) {
    let mut eval = dioxus::document::eval(&install_script(id));
    while let Ok(message) = eval.recv::<String>().await {
        if is_escape_message(&message) {
            champs.close_drawer();
        }
    }
}

/// The escape bridge for the lifetime of the calling component: installed on
/// mount, removed again when the component is dropped, so neither a remount
/// nor a later change of the router leaves a listener behind in the document.
pub fn use_escape_bridge(champs: ChampsState) {
    let id = use_hook(|| NEXT_BRIDGE_ID.fetch_add(1, Ordering::Relaxed));
    use_hook(move || {
        spawn(async move { run_bridge(champs, id).await });
    });
    use_drop(move || {
        // The script runs when the eval is created; nothing waits for it.
        let _ = dioxus::document::eval(&teardown_script(id));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
            BRIDGE_SCRIPT.contains(&format!("dioxus.send(\"{ESCAPE_MESSAGE}\")")),
            "the script sends the message the receiver listens for"
        );
        assert!(is_escape_message("escape"));
        assert!(BRIDGE_SCRIPT.contains("event.key === \"Tab\""));
        assert!(!is_escape_message("Escape"));
        assert!(!is_escape_message(""));
    }

    #[test]
    fn the_teardown_names_the_install_it_belongs_to() {
        let install = install_script(7);
        let teardown = teardown_script(7);
        assert!(install.contains("id: 7"), "{install}");
        assert!(teardown.contains("?.id === 7"), "{teardown}");
        assert!(
            !install.contains("__BRIDGE_ID__") && !teardown.contains("__BRIDGE_ID__"),
            "every placeholder is filled"
        );
        assert_ne!(
            teardown_script(7),
            teardown_script(8),
            "a newer install is not removed by the teardown of an older one"
        );
    }

    #[test]
    fn the_teardown_removes_the_listener_the_install_registered() {
        // The listener is registered with the controller's signal, and the
        // install stores that controller under the global the teardown reads.
        assert!(BRIDGE_SCRIPT.contains("{ signal: controller.signal }"));
        assert!(
            BRIDGE_SCRIPT.contains("window.__companionEscape = { id: __BRIDGE_ID__, controller }")
        );
        for step in [
            "window.__companionEscape?.id ===",
            "window.__companionEscape.controller.abort()",
            "delete window.__companionEscape",
        ] {
            assert!(TEARDOWN_SCRIPT.contains(step), "missing {step}");
        }
    }

    #[test]
    fn the_script_keeps_the_old_handler_exceptions() {
        // Fields, a hidden drawer and the drawer's own presses never report.
        for guard in [
            r#"event.key !== "Escape""#,
            r#"matches?.("input, textarea, select")"#,
            "drawer.hidden",
            "drawer.contains(event.target)",
            "await new Promise(() => {})",
        ] {
            assert!(BRIDGE_SCRIPT.contains(guard), "missing {guard}");
        }
    }
}
