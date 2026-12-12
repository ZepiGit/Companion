//! The first-start dialog of ui/onboarding.js: one overlay for the language
//! and the data region. It shows once after boot while `onboarded_v1` is not
//! set; skip, done and Escape all set the key, so there is no nag screen. The
//! language applies at once, the region on the next data fetch.
//!
//! The keyboard trap keeps Tab and Escape with the dialog wherever the focus
//! is, as the document listener of ui/onboarding.js does: the main UI behind
//! the overlay and the titlebar buttons above it are reachable by click and
//! by the digit shortcuts of the page, and a key typed there must not leave
//! the dialog open and unreachable. One document listener, installed through
//! the eval channel and so the same in the browser and in the desktop webview,
//! takes the keys of every focus, the body included (see [`run_trap_bridge`]).
//! It moves the Tab focus itself, in the keydown, so that each key starts from
//! the result of the one before it; Escape is reported to Rust. Other keys,
//! digits included, travel on untouched, so the page's own shortcuts still run.

use dioxus::prelude::*;

use companion_core::champs_model::rec_region;
use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::settings_model::{
    focus_trap, onboarding_visible, trap_key, TrapKey, LANGUAGES, REGIONS,
};

use crate::settings::{focus_element, text};
use crate::state::AppState;

/// The focusable stops in DOM order (`button, select` of the old overlay).
const STOPS: [&str; 4] = [
    "onboarding-lang",
    "onboarding-region",
    "onboarding-skip",
    "onboarding-done",
];

/// Whether the dialog was closed in this session. The shell root and the
/// dialog read the same flag, so a closed dialog stops trapping keys at once,
/// even if the write of `onboarded_v1` is rolled back.
#[derive(Clone, Copy)]
pub(crate) struct OnboardingGate {
    dismissed: Signal<bool>,
}

/// Registers the gate for the whole app. Called once by the shell.
pub(crate) fn provide_gate() {
    let _ = use_context_provider(|| OnboardingGate {
        dismissed: Signal::new(false),
    });
}

impl OnboardingGate {
    fn is_open(&self, state: &AppState) -> bool {
        let prefs = state.prefs();
        let store = prefs.read();
        onboarding_visible(
            state.boot_ready(),
            store.get(PrefKeys::ONBOARDED_V1),
            *self.dismissed.read(),
        )
    }

    /// Both exits set the key.
    fn close(&self, state: &AppState) {
        let mut dismissed = self.dismissed;
        dismissed.set(true);
        state.store_set(PrefKeys::ONBOARDED_V1, "1");
    }
}

/// The Tab decisions of [`TRAP_SCRIPT`] for a ring of `stops`, one answer of
/// `settings_model::focus_trap` per focus position and direction, and the
/// only place that rule reaches the script. `tab` and `shift` hold the target
/// stop (an index into `stops`) or `null` for a Tab the browser keeps; slot 0
/// is a focus outside the ring, slot `n + 1` the stop `n`.
fn trap_table(stops: &[&str]) -> serde_json::Value {
    let count = stops.len();
    let row = |shift: bool| -> Vec<Option<usize>> {
        (0..=count)
            .map(|slot| focus_trap(shift, slot.checked_sub(1), count))
            .collect()
    };
    serde_json::json!({ "stops": stops, "tab": row(false), "shift": row(true) })
}

/// The document listener of the keyboard trap, with the decision table of
/// [`trap_table`] spliced in at `TRAP_JSON`. Tab is applied here, inside the
/// keydown, by looking the focus up in that table: an answer from Rust arrives
/// after the next key may already have been typed, and that key would read the
/// stale focus. The script holds no rule of its own. Only Escape goes to Rust,
/// which closes the dialog (`trap_key`). A second install (a remount) replaces
/// the first listener instead of stacking, and the release function stored on
/// `window` removes it again; the trailing await keeps the eval channel open
/// until then.
const TRAP_SCRIPT: &str = r#"
window.__companionOnboardingTrap?.();
const trap = TRAP_JSON;
const controller = new AbortController();
let release;
const finished = new Promise((resolve) => { release = resolve; });
window.__companionOnboardingTrap = () => {
  controller.abort();
  release();
  window.__companionOnboardingTrap = undefined;
};
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    dioxus.send({ key: "Escape" });
    return;
  }
  if (event.key !== "Tab") return;
  const slot = trap.stops.indexOf(document.activeElement?.id) + 1;
  const target = trap[event.shiftKey ? "shift" : "tab"][slot];
  if (target === null) return;
  event.preventDefault();
  document.getElementById(trap.stops[target])?.focus();
}, { signal: controller.signal });
await finished;
"#;

/// Removes the document listener and ends the eval of [`TRAP_SCRIPT`].
const TRAP_RELEASE_SCRIPT: &str = "window.__companionOnboardingTrap?.();";

/// The decision table of the dialog as JSON: the text spliced into the script
/// and carried on the overlay as `data-focus-trap`, so a test that drives the
/// listener reads the very table the script was built from.
fn trap_table_json() -> String {
    trap_table(&STOPS).to_string()
}

/// [`TRAP_SCRIPT`] for the stops of the dialog.
fn trap_script() -> String {
    TRAP_SCRIPT.replace("TRAP_JSON", &trap_table_json())
}

/// Whether a message of the document listener asks to close the dialog. Only
/// Escape travels, and `trap_key` rules on it; a message that does not have
/// the shape of the script's (a foreign sender, a half-written one) asks for
/// nothing.
fn asks_to_close(message: &serde_json::Value) -> bool {
    message
        .get("key")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|key| trap_key(key, false, None, STOPS.len()) == TrapKey::Close)
}

/// Installs the keyboard trap on the document and closes the dialog when it
/// reports Escape. One path for every renderer: the web build and the desktop
/// exe evaluate the same script in their webview, because the keydown target
/// is `<body>` whenever nothing holds the focus, and neither renderer delivers
/// such an event to the tree. Runs for the life of the dialog; the loop ends
/// when the eval channel closes (a renderer without a document ends it at
/// once).
async fn run_trap_bridge(on_close: EventHandler<()>) {
    let mut eval = dioxus::document::eval(&trap_script());
    while let Ok(message) = eval.recv::<serde_json::Value>().await {
        if asks_to_close(&message) {
            on_close.call(());
        }
    }
}

/// The mounted dialog: renders while it is due and writes its choices into
/// the storage mirror.
#[component]
pub fn Onboarding() -> Element {
    let state = use_context::<AppState>();
    let gate = use_context::<OnboardingGate>();
    let lang = state.lang();
    let region = {
        let prefs = state.prefs();
        let store = prefs.read();
        rec_region(store.get(PrefKeys::REC_REGION_V1))
    };
    if !gate.is_open(&state) {
        return rsx! {};
    }

    let lang_state = state.clone();
    let region_state = state.clone();
    rsx! {
        OnboardingDialog {
            lang,
            region,
            on_lang: move |code: String| lang_state.store_set(PrefKeys::UI_LANG_V1, &code),
            on_region: move |value: String| region_state.store_set(PrefKeys::REC_REGION_V1, &value),
            on_close: move |_| gate.close(&state),
        }
    }
}

/// The dialog markup of `#onboarding-overlay`. Presentational: the choices and
/// the exit go out through the handlers.
#[component]
pub fn OnboardingDialog(
    lang: Lang,
    region: String,
    on_lang: EventHandler<String>,
    on_region: EventHandler<String>,
    on_close: EventHandler<()>,
) -> Element {
    // The done button takes the focus on open, like done.focus().
    use_effect(|| focus_element("onboarding-done"));

    // The trap lives as long as the dialog: the task ends with the component
    // and the release script takes the document listener away.
    use_future(move || run_trap_bridge(on_close));
    let document = use_hook(dioxus::document::document);
    use_drop(move || {
        let _ = document.eval(TRAP_RELEASE_SCRIPT.to_owned());
    });

    rsx! {
        div {
            class: "onboarding-overlay",
            id: "onboarding-overlay",
            role: "dialog",
            aria_modal: "true",
            aria_labelledby: "onboarding-title",
            // A click on the backdrop or the card leaves the focus on the
            // overlay (not on <body>); its keys reach the shell root.
            tabindex: -1,
            "data-focus-trap": trap_table_json(),
            div { class: "onboarding-card card",
                h2 { class: "onboarding-title", id: "onboarding-title", {text(lang, "onboarding.title").as_ref()} }
                p { class: "settings-hint", {text(lang, "onboarding.intro").as_ref()} }

                div { class: "onboarding-block",
                    // The visible heading names the combobox (WCAG 4.1.2).
                    h3 { class: "onboarding-block-title", id: "onboarding-lang-title", {text(lang, "settings.language").as_ref()} }
                    select {
                        id: "onboarding-lang",
                        class: "lang-select",
                        aria_labelledby: "onboarding-lang-title",
                        onchange: move |event| on_lang.call(event.value()),
                        for (code, label) in LANGUAGES {
                            option { value: code, selected: Lang::from_code(code) == Some(lang), "{label}" }
                        }
                    }
                }

                // The data region stays selectable; the labels are the plain
                // texts of the settings picker, one source for both.
                div { class: "onboarding-block",
                    h3 { class: "onboarding-block-title", id: "onboarding-region-title", {text(lang, "settings.region").as_ref()} }
                    p { class: "settings-hint", {text(lang, "settings.regionHint").as_ref()} }
                    select {
                        id: "onboarding-region",
                        class: "lang-select",
                        aria_labelledby: "onboarding-region-title",
                        onchange: move |event| on_region.call(event.value()),
                        for (value, label) in REGIONS {
                            option { value, selected: value == region, "{label}" }
                        }
                    }
                }

                div { class: "onboarding-actions",
                    button {
                        r#type: "button",
                        id: "onboarding-skip",
                        class: "btn secondary",
                        onclick: move |_| on_close.call(()),
                        {text(lang, "onboarding.skip").as_ref()}
                    }
                    button {
                        r#type: "button",
                        id: "onboarding-done",
                        class: "btn primary",
                        onclick: move |_| on_close.call(()),
                        {text(lang, "onboarding.done").as_ref()}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The table the script was built with, read back out of its text.
    fn table_in(script: &str) -> serde_json::Value {
        let start = script
            .find("const trap = ")
            .expect("the table is spliced in")
            + 13;
        let end = start
            + script[start..]
                .find(";\n")
                .expect("the table ends its line");
        serde_json::from_str(&script[start..end]).expect("the spliced table is JSON")
    }

    #[test]
    fn the_script_carries_the_stops_of_the_dialog_in_dom_order() {
        let script = trap_script();
        assert_eq!(
            table_in(&script)["stops"],
            json!([
                "onboarding-lang",
                "onboarding-region",
                "onboarding-skip",
                "onboarding-done"
            ]),
            "{script}"
        );
        assert!(!script.contains("TRAP_JSON"));
    }

    #[test]
    fn the_spliced_table_answers_every_input_as_focus_trap_does() {
        // Every focus position (outside the ring, then each stop) in both
        // directions, read out of the text of the script itself.
        let table = table_in(&trap_script());
        let count = STOPS.len();
        for (direction, shift) in [("tab", false), ("shift", true)] {
            let row = table[direction].as_array().expect("a row per direction");
            assert_eq!(row.len(), count + 1, "{direction}");
            for (slot, answer) in row.iter().enumerate() {
                let expected = match focus_trap(shift, slot.checked_sub(1), count) {
                    Some(target) => json!(target),
                    None => json!(null),
                };
                assert_eq!(answer, &expected, "{direction} from slot {slot}");
            }
        }
    }

    #[test]
    fn the_table_follows_focus_trap_for_rings_of_every_size() {
        for count in 0..=6 {
            let names: Vec<String> = (0..count).map(|n| format!("stop-{n}")).collect();
            let stops: Vec<&str> = names.iter().map(String::as_str).collect();
            let table = trap_table(&stops);
            for (direction, shift) in [("tab", false), ("shift", true)] {
                let row = table[direction].as_array().expect("a row per direction");
                assert_eq!(row.len(), count + 1);
                for (slot, answer) in row.iter().enumerate() {
                    let expected = focus_trap(shift, slot.checked_sub(1), count);
                    assert_eq!(
                        answer.as_u64().map(|target| target as usize),
                        expected,
                        "{count} stops, {direction}, slot {slot}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_script_only_looks_the_tab_decision_up() {
        // The focus moves inside the keydown, so a second Tab starts from it,
        // and nothing in the text decides which stop that is.
        let script = trap_script();
        for part in [
            r#"event.key !== "Tab""#,
            "trap.stops.indexOf(document.activeElement?.id) + 1",
            r#"trap[event.shiftKey ? "shift" : "tab"][slot]"#,
            "if (target === null) return;",
        ] {
            assert!(script.contains(part), "missing {part}");
        }
        let listener = &script[script.find("addEventListener").expect("a listener")..];
        for rule in [".length", "=== 0", "< 0", "- 1"] {
            assert!(!listener.contains(rule), "a rule of its own: {rule}");
        }
        let gate = script
            .find("if (target === null) return;")
            .expect("the native cases return before the cancel");
        let cancel = script
            .find(
                "event.preventDefault();\n  document.getElementById(trap.stops[target])?.focus();",
            )
            .expect("Tab is cancelled and focused in the listener itself");
        assert!(gate < cancel, "the cancel comes after the native check");
    }

    #[test]
    fn the_overlay_carries_the_table_the_script_was_built_from() {
        let mut dom = VirtualDom::new_with_props(
            |_| {
                rsx! {
                    OnboardingDialog {
                        lang: Lang::En,
                        region: "GLOBAL".to_owned(),
                        on_lang: |_| {},
                        on_region: |_| {},
                        on_close: |_| {},
                    }
                }
            },
            (),
        );
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        let attribute = format!(
            r#"data-focus-trap="{}""#,
            trap_table_json().replace('"', "&#34;")
        );
        assert!(html.contains(&attribute), "{html}");
        assert!(trap_script().contains(&trap_table_json()));
    }

    #[test]
    fn the_script_reports_only_escape_to_rust() {
        let script = trap_script();
        assert!(script.contains(r#"event.key === "Escape""#));
        assert!(script.contains(r#"dioxus.send({ key: "Escape" });"#));
        assert_eq!(
            script.matches("dioxus.send(").count(),
            1,
            "Tab is no round trip: {script}"
        );
    }

    #[test]
    fn the_listener_goes_away_with_the_release_function() {
        let script = trap_script();
        // Installed once per page, abortable, and the eval ends with it.
        for part in [
            "window.__companionOnboardingTrap?.();",
            "{ signal: controller.signal }",
            "controller.abort();",
            "release();",
            "await finished;",
        ] {
            assert!(script.contains(part), "missing {part}");
        }
        assert!(TRAP_RELEASE_SCRIPT.contains("window.__companionOnboardingTrap?.()"));
    }

    #[test]
    fn escape_asks_to_close_and_nothing_else_does() {
        assert!(asks_to_close(&json!({"key": "Escape"})));
        for message in [
            json!({"key": "Tab"}),
            json!({"key": "2"}),
            json!({"key": "escape"}),
        ] {
            assert!(!asks_to_close(&message), "{message}");
        }
    }

    #[test]
    fn a_message_of_a_foreign_shape_asks_for_nothing() {
        for message in [
            json!(null),
            json!("Escape"),
            json!({}),
            json!({"key": 1}),
            json!({"key": null}),
            json!({"code": "Escape"}),
        ] {
            assert!(!asks_to_close(&message), "{message}");
        }
    }
}
