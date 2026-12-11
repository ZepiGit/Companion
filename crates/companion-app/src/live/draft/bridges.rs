//! The two document listeners of the draft board, as scripts in the webview
//! (the web build and the desktop exe alike) that report back through the
//! eval channel:
//!
//! - the keyboard of the pick advisor: Enter and Space on a focused row
//!   activate it, with the default prevented in the page (no scroll on Space),
//!   like the row's keydown listener of ui/main.js;
//! - `document.hidden`: the timer only ticks while the document shows, and
//!   the `visibilitychange` back to visible catches the clock up at once
//!   (ui/tab-router.js).
//!
//! Both live in the document, outside anything Dioxus owns, so the component
//! that installs them removes them again when it goes away. A second install
//! (a remount) releases the first instead of stacking; the id tells an
//! install from the one a teardown was meant for.

use std::sync::atomic::{AtomicU64, Ordering};

use dioxus::prelude::*;
use serde_json::Value;

use crate::state::AppState;

/// The frame both scripts share: `__SLOT__` names the window slot of the
/// install, `__BODY__` registers its listeners with `signal`.
const FRAME: &str = r#"
window.__SLOT__?.release();
const controller = new AbortController();
const signal = controller.signal;
let finish;
const finished = new Promise((resolve) => { finish = resolve; });
const install = {
  id: __BRIDGE_ID__,
  release() {
    controller.abort();
    finish();
    if (window.__SLOT__ === install) delete window.__SLOT__;
  },
};
window.__SLOT__ = install;
__BODY__
await finished;
"#;

const TEARDOWN: &str = r#"
if (window.__SLOT__?.id === __BRIDGE_ID__) {
  window.__SLOT__.release();
}
"#;

/// The advisor rows' keys. A row is the activation target; its index among
/// the rows of the list goes to Rust.
const ADVISOR_KEYS: &str = r##"
document.addEventListener("keydown", (event) => {
  if (event.key !== "Enter" && event.key !== " ") return;
  const row = event.target instanceof Element ? event.target.closest("#pick-advisor-list .pick-advisor-row") : null;
  if (!row) return;
  event.preventDefault();
  const index = [...document.querySelectorAll("#pick-advisor-list .pick-advisor-row")].indexOf(row);
  if (index >= 0) dioxus.send(index);
}, { signal });
"##;

/// `document.hidden` now and at every change.
const VISIBILITY: &str = r#"
const report = () => dioxus.send(document.hidden);
document.addEventListener("visibilitychange", report, { signal });
report();
"#;

const ADVISOR_SLOT: &str = "__companionPickAdvisorKeys";
const VISIBILITY_SLOT: &str = "__companionDocumentVisibility";

static NEXT_BRIDGE_ID: AtomicU64 = AtomicU64::new(1);

/// The install script of one bridge.
pub(crate) fn install_script(slot: &str, body: &str, id: u64) -> String {
    FRAME
        .replace("__BODY__", body)
        .replace("__SLOT__", slot)
        .replace("__BRIDGE_ID__", &id.to_string())
}

/// The script that releases the install with this id.
pub(crate) fn teardown_script(slot: &str, id: u64) -> String {
    TEARDOWN
        .replace("__SLOT__", slot)
        .replace("__BRIDGE_ID__", &id.to_string())
}

/// The advisor row a key message names.
fn advisor_row(message: &Value) -> Option<usize> {
    message.as_u64().map(|row| row as usize)
}

/// The `document.hidden` a visibility message carries.
fn document_hidden(message: &Value) -> Option<bool> {
    message.as_bool()
}

/// One bridge for the lifetime of the calling component: installed on mount,
/// released on drop. `handle` gets every message.
pub(crate) fn use_bridge(
    slot: &'static str,
    body: &'static str,
    handle: impl Fn(&Value) + 'static,
) {
    let id = use_hook(|| NEXT_BRIDGE_ID.fetch_add(1, Ordering::Relaxed));
    use_hook(move || {
        spawn(async move {
            let mut eval = dioxus::document::eval(&install_script(slot, body, id));
            while let Ok(message) = eval.recv::<Value>().await {
                handle(&message);
            }
        });
    });
    let document = use_hook(dioxus::document::document);
    use_drop(move || {
        let _ = document.eval(teardown_script(slot, id));
    });
}

/// Enter and Space on an advisor row select its champion.
pub(crate) fn use_advisor_keys(state: &AppState) {
    let state = state.clone();
    use_bridge(ADVISOR_SLOT, ADVISOR_KEYS, move |message| {
        if let Some(row) = advisor_row(message) {
            state.live.pick_suggestion(&state, row);
        }
    });
}

/// The document's visibility drives the clock.
pub(crate) fn use_document_visibility(state: &AppState) {
    let state = state.clone();
    use_bridge(VISIBILITY_SLOT, VISIBILITY, move |message| {
        if let Some(hidden) = document_hidden(message) {
            state.live.set_document_hidden(&state, hidden);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_scripts_prevent_the_default_of_both_keys_and_release_their_listeners() {
        let script = install_script(ADVISOR_SLOT, ADVISOR_KEYS, 7);
        assert!(script.contains("event.preventDefault();"));
        assert!(script.contains(r#"event.key !== "Enter" && event.key !== " ""#));
        assert!(script.contains("id: 7"));
        assert!(script.contains("window.__companionPickAdvisorKeys?.release();"));
        assert!(!script.contains("__SLOT__") && !script.contains("__BODY__"));
        let teardown = teardown_script(VISIBILITY_SLOT, 3);
        assert!(teardown.contains("window.__companionDocumentVisibility?.id === 3"));
    }

    #[test]
    fn only_the_messages_of_their_bridge_count() {
        assert_eq!(advisor_row(&json!(2)), Some(2));
        assert_eq!(advisor_row(&json!("2")), None);
        assert_eq!(advisor_row(&json!(true)), None);
        assert_eq!(document_hidden(&json!(true)), Some(true));
        assert_eq!(document_hidden(&json!(0)), None);
    }
}
