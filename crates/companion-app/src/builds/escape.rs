//! Escape closes the open pro row wherever the focus is, like the document
//! keydown listener of ui/probuilds.js. Two paths meet here and both run on
//! every renderer:
//!
//! - a key typed inside the shell is an ordinary Dioxus `onkeydown` on the
//!   shell root, which [`close_open_row_on_escape`] judges;
//! - a key typed while nothing holds the focus lands on `<body>`, which Dioxus
//!   never sees (the web build delivers only events inside its root, the
//!   desktop webview only those of its tree). A document listener catches
//!   those. It is a script evaluated in the webview of the web build and of
//!   the desktop exe alike and reports back through the eval channel, so no
//!   renderer has its own code.
//!
//! Each key has one of the two paths: the listener leaves a key whose target
//! sits inside the shell root to the root's handler, so one Escape closes one
//! row, like the one `querySelector` + `_collapse()` of the old listener.
//! Like the old listener, the script reads the DOM live, acts only while a row
//! is open, treats form fields like any other target and neither prevents the
//! default nor stops the event, so every other Escape handler still runs.
//!
//! The listener lives in the document, outside anything Dioxus owns, so it
//! outlives the component that installed it. [`use_pro_row_escape_bridge`]
//! therefore removes it again when the component goes away.

use std::sync::atomic::{AtomicU64, Ordering};

use dioxus::html::Key;
use dioxus::prelude::*;

/// The message the document listener sends for an Escape that should close a
/// row.
pub const ESCAPE_MESSAGE: &str = "escape";

/// The document listener. A second install (a remount) releases the first
/// instead of stacking; the `id` tells an install from the one a teardown was
/// meant for. The trailing await keeps the eval channel open until the release
/// resolves it, which also ends the receiving loop.
pub const BRIDGE_SCRIPT: &str = r#"
window.__companionProRowEscape?.release();
const controller = new AbortController();
let finish;
const finished = new Promise((resolve) => { finish = resolve; });
const install = {
  id: __BRIDGE_ID__,
  release() {
    controller.abort();
    finish();
    if (window.__companionProRowEscape === install) delete window.__companionProRowEscape;
  },
};
window.__companionProRowEscape = install;
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  // A key typed inside the shell is the shell root's: it bubbled through the
  // root's handler already, and one key closes one row.
  if (event.target instanceof Element && event.target.closest(".companion-root")) return;
  if (!document.querySelector(".pb-row.open")) return;
  dioxus.send("escape");
}, { signal: controller.signal });
await finished;
"#;

/// Releases the listener of one install. A newer install that replaced it in
/// the meantime stays: its `id` differs.
pub const TEARDOWN_SCRIPT: &str = r#"
if (window.__companionProRowEscape?.id === __BRIDGE_ID__) {
  window.__companionProRowEscape.release();
}
"#;

/// Hands out one id per install.
static NEXT_BRIDGE_ID: AtomicU64 = AtomicU64::new(1);

/// The listener script of the install with this id.
pub fn install_script(id: u64) -> String {
    BRIDGE_SCRIPT.replace("__BRIDGE_ID__", &id.to_string())
}

/// The script that releases the listener of the install with this id.
pub fn teardown_script(id: u64) -> String {
    TEARDOWN_SCRIPT.replace("__BRIDGE_ID__", &id.to_string())
}

/// Whether a bridge message asks for the open row to close.
pub fn is_escape_message(message: &str) -> bool {
    message == ESCAPE_MESSAGE
}

/// The open-row signals of the pro lists, in the document order of their
/// lists (the Champs tab before the Builds tab). Escape closes the first open
/// row of that order, like `document.querySelector(".pb-row.open")`, whether
/// its tab shows or not.
pub type ProRows = [Signal<Option<usize>>; 2];

/// Closes the open pro row on an Escape typed inside the shell. The shell calls
/// this from the keydown handler of its root; it acts only while a row is open
/// and never stops the event.
pub fn close_open_row_on_escape(rows: ProRows, key: &Key) {
    if *key == Key::Escape {
        close_open_row(rows);
    }
}

fn close_open_row(rows: ProRows) {
    if let Some(mut open) = rows.into_iter().find(|open| open.peek().is_some()) {
        open.set(None);
    }
}

/// Acts on one message of the document listener.
fn handle_message(rows: ProRows, message: &str) {
    if is_escape_message(message) {
        close_open_row(rows);
    }
}

/// Installs the document listener and closes the open row on each press it
/// reports. Runs as long as its task lives; the loop ends when the eval
/// channel closes (a renderer without a document ends it at once).
pub async fn run_pro_row_escape_bridge(rows: ProRows, id: u64) {
    let mut eval = dioxus::document::eval(&install_script(id));
    while let Ok(message) = eval.recv::<String>().await {
        handle_message(rows, &message);
    }
}

/// The Escape bridge for the lifetime of the calling component: installed on
/// mount, released when the component is dropped, so neither a remount nor a
/// later change of the router leaves a listener behind in the document.
pub fn use_pro_row_escape_bridge(rows: ProRows) {
    let id = use_hook(|| NEXT_BRIDGE_ID.fetch_add(1, Ordering::Relaxed));
    use_hook(move || {
        spawn(async move { run_pro_row_escape_bridge(rows, id).await });
    });
    // The handle is taken while the component is alive: the drop callback runs
    // after its scope is gone.
    let document = use_hook(dioxus::document::document);
    use_drop(move || {
        // The script runs when the eval is created; nothing waits for it.
        let _ = document.eval(teardown_script(id));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signals need a runtime; a rebuilt virtual DOM provides one. Dioxus
    /// swallows a panic inside a component, so the outcome is carried out and
    /// re-raised: a failing assertion must fail the test.
    fn in_runtime(check: impl Fn() + Clone + 'static) {
        let outcome = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = outcome.clone();
        let mut dom = VirtualDom::new_with_props(
            move |_| {
                *slot.borrow_mut() = Some(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                    &check,
                )));
                rsx! {}
            },
            (),
        );
        dom.rebuild_in_place();
        let outcome = outcome.borrow_mut().take();
        match outcome {
            Some(Ok(())) => {}
            Some(Err(panic)) => std::panic::resume_unwind(panic),
            None => panic!("the check never ran"),
        }
    }

    #[test]
    fn escape_closes_an_open_row_and_other_keys_do_not() {
        in_runtime(|| {
            let (champs, open) = (Signal::new(None), Signal::new(Some(2)));
            close_open_row_on_escape([champs, open], &Key::Enter);
            close_open_row_on_escape([champs, open], &Key::Character("e".to_owned()));
            assert_eq!(*open.peek(), Some(2), "only Escape closes the row");
            close_open_row_on_escape([champs, open], &Key::Escape);
            assert_eq!(*open.peek(), None);
        });
    }

    #[test]
    fn escape_closes_the_first_open_row_in_document_order() {
        in_runtime(|| {
            let (champs, builds) = (Signal::new(Some(1)), Signal::new(Some(3)));
            close_open_row_on_escape([champs, builds], &Key::Escape);
            assert_eq!(
                (*champs.peek(), *builds.peek()),
                (None, Some(3)),
                "the Champs list comes first in the document"
            );
            close_open_row_on_escape([champs, builds], &Key::Escape);
            assert_eq!((*champs.peek(), *builds.peek()), (None, None));
        });
    }

    #[test]
    fn the_message_of_the_document_listener_closes_the_open_row() {
        in_runtime(|| {
            let (open, other) = (Signal::new(Some(4)), Signal::new(None));
            handle_message([open, other], "Escape");
            handle_message([open, other], "");
            handle_message([open, other], "{\"key\":\"Escape\"}");
            assert_eq!(*open.peek(), Some(4), "a foreign message asks for nothing");
            handle_message([open, other], ESCAPE_MESSAGE);
            assert_eq!(*open.peek(), None);
            // Without an open row the message changes nothing.
            handle_message([open, other], ESCAPE_MESSAGE);
            assert_eq!((*open.peek(), *other.peek()), (None, None));
        });
    }

    #[test]
    fn the_script_and_the_receiver_agree_on_the_message() {
        assert!(
            BRIDGE_SCRIPT.contains(&format!("dioxus.send(\"{ESCAPE_MESSAGE}\")")),
            "the script sends the message the receiver listens for"
        );
        assert!(is_escape_message("escape"));
        assert!(!is_escape_message("Escape"));
        assert!(!is_escape_message(""));
    }

    #[test]
    fn the_script_keeps_the_behavior_of_the_old_listener() {
        // The old listener sits on the document, reacts to Escape only, reads
        // the open row from the DOM and leaves the event alone.
        for step in [
            r#"document.addEventListener("keydown""#,
            r#"event.key !== "Escape""#,
            r#"document.querySelector(".pb-row.open")"#,
            "await finished",
        ] {
            assert!(BRIDGE_SCRIPT.contains(step), "missing {step}");
        }
        for foreign in ["preventDefault", "stopPropagation", "matches?.("] {
            assert!(
                !BRIDGE_SCRIPT.contains(foreign),
                "the old listener has no {foreign}: fields and later handlers keep their Escape"
            );
        }
    }

    #[test]
    fn the_listener_leaves_keys_inside_the_shell_to_the_root_handler() {
        let skip = BRIDGE_SCRIPT
            .find(r#"event.target.closest(".companion-root")) return;"#)
            .expect("the listener skips keys from inside the shell root");
        let send = BRIDGE_SCRIPT
            .find("dioxus.send")
            .expect("the listener reports");
        assert!(skip < send, "the skip comes before the report");
        assert!(
            crate::app::SHELL_ROOT_CLASS == "companion-root",
            "the script names the class the shell root carries"
        );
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
            "a newer install is not released by the teardown of an older one"
        );
    }

    #[test]
    fn the_teardown_releases_the_listener_and_ends_the_channel() {
        // The listener is registered with the controller's signal; the release
        // aborts it and resolves the promise the script awaits.
        assert!(BRIDGE_SCRIPT.contains("{ signal: controller.signal }"));
        assert!(BRIDGE_SCRIPT.contains("window.__companionProRowEscape = install"));
        for step in ["controller.abort()", "finish()"] {
            assert!(BRIDGE_SCRIPT.contains(step), "missing {step}");
        }
        assert!(TEARDOWN_SCRIPT.contains("window.__companionProRowEscape.release()"));
        assert!(
            BRIDGE_SCRIPT.contains("window.__companionProRowEscape?.release()"),
            "a second install releases the first"
        );
    }
}
