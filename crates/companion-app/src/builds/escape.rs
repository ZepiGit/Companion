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
//! outlives the component that installed it. [`ProRowEscape`]
//! therefore removes it again when the component goes away.

use companion_core::shell::TabId;
use dioxus::html::Key;
use dioxus::prelude::*;
use serde_json::Value;

use crate::live::draft::bridges::use_bridge;

/// The message the document listener sends for an Escape that should close a
/// row.
const ESCAPE_MESSAGE: &str = "escape";

/// The window slot of this bridge's install.
const SLOT: &str = "__companionProRowEscape";

/// The document listener, registered by the generic bridge frame of
/// `live/draft/bridges.rs` under [`SLOT`]. A second install releases the
/// first instead of stacking.
const BRIDGE_BODY: &str = r#"
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  // A key typed inside the shell is the shell root's: it bubbled through the
  // root's handler already, and one key closes one row.
  if (event.target instanceof Element && event.target.closest(".companion-root")) return;
  if (!document.querySelector(".pb-row.open")) return;
  dioxus.send("escape");
}, { signal });
"#;

/// Whether a bridge message asks for the open row to close.
fn is_escape_message(message: &str) -> bool {
    message == ESCAPE_MESSAGE
}

/// Each Builds surface owns a separate accordion. Only the visible one handles Escape.
pub(crate) fn row_tab(tab: TabId, view: super::BuildsView) -> TabId {
    match (tab, view) {
        (TabId::Builds, super::BuildsView::Recommendations) => TabId::Recs,
        (TabId::Recs, _) => TabId::Live,
        _ => tab,
    }
}

pub(crate) type ProRows = [Signal<Option<usize>>; 2];

/// Closes the open pro row on an Escape typed inside the shell. The shell calls
/// this from the keydown handler of its root; it acts only while a row is open
/// and never stops the event.
pub(crate) fn close_open_row_on_escape(rows: ProRows, key: &Key, tab: TabId) {
    if *key == Key::Escape {
        if let Some(mut open) = active_row(rows, tab).filter(|open| open.peek().is_some()) {
            open.set(None);
        }
    }
}

fn active_row([champs, builds]: ProRows, tab: TabId) -> Option<Signal<Option<usize>>> {
    match tab {
        TabId::Recs => Some(champs),
        TabId::Builds => Some(builds),
        _ => None,
    }
}

/// Acts on one message of the document listener.
fn handle_message(rows: ProRows, message: &Value, tab: TabId) {
    if message.as_str().is_some_and(is_escape_message) {
        close_open_row_on_escape(rows, &Key::Escape, tab);
    }
}

/// The Escape bridge for the lifetime of the calling component: installed on
/// mount, released when the component is dropped, so neither a remount nor a
/// later change of the router leaves a listener behind in the document.
#[component]
pub(crate) fn ProRowEscape(rows: ProRows) -> Element {
    let state = use_context::<crate::state::AppState>();
    let tab = row_tab(*state.active_tab.read(), *state.data.builds_view.read());
    if active_row(rows, tab).is_some_and(|open| open.read().is_some()) {
        return rsx! { OpenRowKeys { rows } };
    }
    rsx! {}
}

#[component]
fn OpenRowKeys(rows: ProRows) -> Element {
    let state = use_context::<crate::state::AppState>();
    use_bridge(SLOT, BRIDGE_BODY, move |message| {
        let tab = row_tab(*state.active_tab.peek(), *state.data.builds_view.peek());
        handle_message(rows, message, tab);
    });
    rsx! {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builds::in_runtime;
    use crate::live::draft::bridges::{install_script, teardown_script};
    use serde_json::json;

    #[test]
    fn escape_closes_an_open_row_and_other_keys_do_not() {
        in_runtime(|| {
            let (champs, open) = (Signal::new(None), Signal::new(Some(2)));
            close_open_row_on_escape([champs, open], &Key::Enter, TabId::Builds);
            close_open_row_on_escape(
                [champs, open],
                &Key::Character("e".to_owned()),
                TabId::Builds,
            );
            assert_eq!(*open.peek(), Some(2), "only Escape closes the row");
            close_open_row_on_escape([champs, open], &Key::Escape, TabId::Builds);
            assert_eq!(*open.peek(), None);
        });
    }

    #[test]
    fn escape_only_closes_the_visible_accordion() {
        in_runtime(|| {
            let (champs, builds) = (Signal::new(Some(1)), Signal::new(Some(3)));
            let rows = [champs, builds];
            close_open_row_on_escape(rows, &Key::Escape, TabId::Live);
            assert_eq!((*champs.peek(), *builds.peek()), (Some(1), Some(3)));
            close_open_row_on_escape(rows, &Key::Escape, TabId::Builds);
            assert_eq!((*champs.peek(), *builds.peek()), (Some(1), None));
            close_open_row_on_escape(rows, &Key::Escape, TabId::Recs);
            assert_eq!((*champs.peek(), *builds.peek()), (None, None));
        });
    }

    #[test]
    fn the_message_of_the_document_listener_closes_the_open_row() {
        in_runtime(|| {
            let (open, other) = (Signal::new(Some(4)), Signal::new(None));
            let send = |message: Value| handle_message([open, other], &message, TabId::Recs);
            send(json!("Escape"));
            send(json!(""));
            send(json!({"key": "Escape"}));
            handle_message([open, other], &json!(ESCAPE_MESSAGE), TabId::Builds);
            assert_eq!(*open.peek(), Some(4), "a foreign message asks for nothing");
            send(json!(ESCAPE_MESSAGE));
            assert_eq!(*open.peek(), None);
            // Without an open row the message changes nothing.
            send(json!(ESCAPE_MESSAGE));
            assert_eq!((*open.peek(), *other.peek()), (None, None));
        });
    }

    #[test]
    fn the_script_and_the_receiver_agree_on_the_message() {
        assert!(
            BRIDGE_BODY.contains(&format!("dioxus.send(\"{ESCAPE_MESSAGE}\")")),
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
        ] {
            assert!(BRIDGE_BODY.contains(step), "missing {step}");
        }
        assert!(
            install_script(SLOT, BRIDGE_BODY, 7).contains("await finished"),
            "the install keeps the eval channel open until the release"
        );
        for foreign in ["preventDefault", "stopPropagation", "matches?.("] {
            assert!(
                !BRIDGE_BODY.contains(foreign),
                "the old listener has no {foreign}: fields and later handlers keep their Escape"
            );
        }
    }

    #[test]
    fn the_listener_leaves_keys_inside_the_shell_to_the_root_handler() {
        let skip = BRIDGE_BODY
            .find(r#"event.target.closest(".companion-root")) return;"#)
            .expect("the listener skips keys from inside the shell root");
        let send = BRIDGE_BODY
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
        let install = install_script(SLOT, BRIDGE_BODY, 7);
        let teardown = teardown_script(SLOT, 7);
        assert!(install.contains("id: 7"), "{install}");
        assert!(teardown.contains("?.id === 7"), "{teardown}");
        assert!(
            !install.contains("__BRIDGE_ID__") && !teardown.contains("__BRIDGE_ID__"),
            "every placeholder is filled"
        );
        assert_ne!(
            teardown_script(SLOT, 7),
            teardown_script(SLOT, 8),
            "a newer install is not released by the teardown of an older one"
        );
    }

    #[test]
    fn the_teardown_releases_the_listener_and_ends_the_channel() {
        // The listener is registered with the frame's signal; the release
        // aborts it and resolves the promise the script awaits.
        let install = install_script(SLOT, BRIDGE_BODY, 7);
        assert!(install.contains("{ signal }"));
        assert!(install.contains("window.__companionProRowEscape = install"));
        for step in ["controller.abort()", "finish()"] {
            assert!(install.contains(step), "missing {step}");
        }
        assert!(teardown_script(SLOT, 7).contains("window.__companionProRowEscape.release()"));
        assert!(
            install.contains("window.__companionProRowEscape?.release()"),
            "a second install releases the first"
        );
    }
}
