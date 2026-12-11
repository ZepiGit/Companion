//! The splash lightbox of the collection (`openLightbox` of
//! ui/profile-view.js). It is modal and sits above the whole window, so the
//! shell mounts it next to the other overlays; what it shows is a
//! `companion_core::profile_collection::lightbox_view`.
//!
//! Escape and Tab belong to the lightbox wherever the focus is — the page
//! behind it is reachable by click and by the shortcuts of the document — so
//! one document listener takes the keys of every focus, the body included. It
//! is installed through the eval channel and so is the same in the browser and
//! in the desktop webview, like the keyboard trap of the first-start dialog.
//! The listener reads the table of `companion_core::profile_collection::
//! key_table` and holds no rule of its own: Tab is applied inside the keydown
//! (the close button is the only thing that can take the focus), Escape goes
//! to Rust and ends the event there, as the old listener's `stopPropagation`
//! does. A click anywhere on the lightbox closes it too, and the focus goes
//! back to the button that opened it.

use companion_core::profile_collection::{key_table, LightboxView};
use dioxus::prelude::*;

use crate::image::FallbackImg;
use crate::state::AppState;

/// An open lightbox: what it shows and the preview button it was opened from.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenLightbox {
    pub view: LightboxView,
    /// The `data-skin-id` of the preview button.
    pub trigger: String,
}

/// The message the document listener sends for a press that closes the
/// lightbox. Spliced into the trap script at `CLOSE_JSON`, so the script
/// and the Rust check below cannot drift apart.
const CLOSE_MESSAGE: &str = "close";

/// The selector of the close button: the Tab stop of the trap script and
/// the element the dialog focuses on open. Spliced into the script at
/// `CLOSE_SEL_JSON`.
const CLOSE_BUTTON_SELECTOR: &str = ".col-lb-close";

/// The document listener, with the key table spliced in at `KEYS_JSON`. A second
/// install (a remount) replaces the first listener instead of stacking, and the
/// release function stored on `window` removes it again; the trailing await
/// keeps the eval channel open until then. The listener runs in the capture
/// phase, before the shortcuts of the page and the other overlays, which an
/// Escape that closes the lightbox must not reach.
const TRAP_SCRIPT: &str = r#"
window.__companionLightboxTrap?.();
const keys = KEYS_JSON;
const controller = new AbortController();
let release;
const finished = new Promise((resolve) => { release = resolve; });
window.__companionLightboxTrap = () => {
  controller.abort();
  release();
  window.__companionLightboxTrap = undefined;
};
document.addEventListener("keydown", (event) => {
  const action = keys[event.key];
  if (action === "close") {
    event.stopPropagation();
    dioxus.send(CLOSE_JSON);
  } else if (action === "focus") {
    event.preventDefault();
    document.querySelector(CLOSE_SEL_JSON)?.focus();
  }
}, { signal: controller.signal, capture: true });
await finished;
"#;

/// Removes the document listener and ends the eval of [`TRAP_SCRIPT`].
const TRAP_RELEASE_SCRIPT: &str = "window.__companionLightboxTrap?.();";

/// [`TRAP_SCRIPT`] with the key table of the model and the close message
/// and selector spliced in.
fn trap_script() -> String {
    TRAP_SCRIPT
        .replace("KEYS_JSON", &key_table().to_string())
        .replace(
            "CLOSE_SEL_JSON",
            &serde_json::to_string(CLOSE_BUTTON_SELECTOR).expect("a string serializes"),
        )
        .replace(
            "CLOSE_JSON",
            &serde_json::to_string(CLOSE_MESSAGE).expect("a string serializes"),
        )
}

/// Whether a message of the document listener asks to close the lightbox.
/// Only the close branch of the listener sends, and only for Escape (the
/// key table rules on the key, in the script).
fn asks_to_close(message: &str) -> bool {
    message == CLOSE_MESSAGE
}

/// The script that focuses the close button when the dialog opens.
fn focus_close_script() -> String {
    format!(
        "document.querySelector({})?.focus();",
        serde_json::to_string(CLOSE_BUTTON_SELECTOR).expect("a string serializes")
    )
}

/// The script that gives the focus back to the preview button that opened the
/// lightbox — if that button is still on the page (`trigger?.isConnected`).
fn restore_focus_script(trigger: &str) -> String {
    format!(
        "Array.from(document.querySelectorAll('.col-preview')).find((button) => button.dataset.skinId === {})?.focus();",
        serde_json::to_string(trigger).expect("a string serializes")
    )
}

/// Closes the lightbox and returns the focus to the button that opened it.
fn close_lightbox(app: &AppState) {
    let mut open = app.profile.lightbox;
    let closed = open.peek().clone();
    if closed.is_none() {
        return;
    }
    open.set(None);
    if let Some(closed) = closed {
        let _ = dioxus::document::eval(&restore_focus_script(&closed.trigger));
    }
}

/// The lightbox of the shell: nothing while closed.
#[component]
pub(crate) fn Lightbox() -> Element {
    let state = use_context::<AppState>();
    let open = state.profile.lightbox.read().clone();
    match open {
        Some(open) => rsx! { LightboxDialog { open } },
        None => rsx! {},
    }
}

/// Installs the keyboard trap on the document and closes the lightbox when it
/// reports Escape. Runs for the life of the dialog; the loop ends when the eval
/// channel closes (a renderer without a document ends it at once).
async fn run_trap_bridge(app: AppState) {
    let mut eval = dioxus::document::eval(&trap_script());
    while let Ok(message) = eval.recv::<String>().await {
        if asks_to_close(&message) {
            close_lightbox(&app);
        }
    }
}

/// `.col-lightbox`: the dialog with the splash, the bar with the name, the tier
/// and the close button. The close button takes the focus when the dialog
/// opens.
#[component]
fn LightboxDialog(open: OpenLightbox) -> Element {
    let state = use_context::<AppState>();
    use_effect(|| {
        let _ = dioxus::document::eval(&focus_close_script());
    });
    // The trap lives as long as the dialog: the task ends with the component
    // and the release script takes the document listener away.
    use_future({
        let state = state.clone();
        move || run_trap_bridge(state.clone())
    });
    let document = use_hook(dioxus::document::document);
    use_drop(move || {
        let _ = document.eval(TRAP_RELEASE_SCRIPT.to_owned());
    });

    let view = open.view;
    rsx! {
        div {
            class: "col-lightbox",
            role: "dialog",
            aria_modal: "true",
            aria_label: "{view.aria_label}",
            // Any click closes the lightbox, the image and the bar included.
            onclick: {
                let state = state.clone();
                move |_| close_lightbox(&state)
            },
            div { class: "col-lb-inner",
                if let Some(splash) = view.splash.clone() {
                    FallbackImg { class: String::new(), title: view.alt.clone(), primary: splash }
                }
                div { class: "{view.bar_class}",
                    span { class: "t", "{view.title}" }
                    span { class: "col-sub",
                        span { class: "col-gem", aria_hidden: "true" }
                        span { "{view.sub}" }
                    }
                    button { class: "col-lb-close", "type": "button", "{view.close_text}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_reads_the_table_of_the_model_and_holds_no_rule_of_its_own() {
        let script = trap_script();
        assert!(!script.contains("KEYS_JSON"), "the table is spliced in");
        assert!(
            script.contains(r#"const keys = {"Escape":"close","Tab":"focus"};"#),
            "{script}"
        );
        // The listener looks the action up and acts; it names no key itself.
        let listener = &script[script.find("addEventListener").expect("a listener")..];
        for key in ["\"Escape\"", "\"Tab\"", "key ===", "event.key ==="] {
            assert!(!listener.contains(key), "a rule of its own: {key}");
        }
        for part in [
            "const action = keys[event.key];",
            r#"action === "close""#,
            r#"action === "focus""#,
        ] {
            assert!(script.contains(part), "missing {part}");
        }
    }

    #[test]
    fn tab_is_applied_inside_the_keydown_and_escape_is_the_only_round_trip() {
        let script = trap_script();
        let focus = script
            .find(r#"document.querySelector(".col-lb-close")?.focus();"#)
            .expect("Tab moves the focus itself");
        let cancel = script[..focus]
            .rfind("event.preventDefault();")
            .expect("Tab is cancelled first");
        assert!(cancel < focus);
        assert_eq!(
            script.matches("dioxus.send(").count(),
            1,
            "Tab is no round trip: {script}"
        );
        assert!(script.contains(r#"dioxus.send("close");"#));
        // Escape ends the event, like the old listener: nothing behind the
        // lightbox sees it.
        let stop = script
            .find("event.stopPropagation();")
            .expect("Escape stops the event");
        let send = script
            .find(r#"dioxus.send("close");"#)
            .expect("and reports");
        assert!(stop < send);
        let close_branch = &script[script.find(r#"action === "close""#).expect("a branch")
            ..script.find("} else if").expect("the Tab branch")];
        assert!(
            !close_branch.contains("preventDefault"),
            "Escape is stopped, not cancelled: {close_branch}"
        );
    }

    #[test]
    fn the_listener_runs_before_the_page_and_goes_away_with_the_dialog() {
        let script = trap_script();
        for part in [
            "{ signal: controller.signal, capture: true }",
            "window.__companionLightboxTrap?.();",
            "controller.abort();",
            "release();",
            "await finished;",
        ] {
            assert!(script.contains(part), "missing {part}");
        }
        assert!(TRAP_RELEASE_SCRIPT.contains("window.__companionLightboxTrap?.()"));
    }

    #[test]
    fn only_the_close_message_closes_and_the_focus_goes_back_to_the_trigger() {
        assert!(asks_to_close("close"));
        for other in ["Close", "escape", "", "focus"] {
            assert!(!asks_to_close(other), "{other:?}");
        }
        let script = restore_focus_script("103014");
        assert!(
            script.contains(r#"button.dataset.skinId === "103014""#),
            "{script}"
        );
        assert!(
            script.contains("?.focus()"),
            "a button that left the page takes no focus"
        );
        // The trigger is data, never script.
        assert!(restore_focus_script(r#"x"); alert(1); (""#).contains(r#"\"); alert(1)"#));
    }
}
