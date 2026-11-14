//! The state card: the loading/error/empty hint of `dom.js
//! stateCard`. Tab surfaces render it once they load their own data; the
//! component exists here so the hull and its texts stay identical to the old
//! UI from the start.

use companion_core::i18n::Lang;
use dioxus::prelude::*;

use crate::i18n_ctx;

/// One `state-card`: the kind sets the modifier class and the ARIA role (an
/// error announces itself as an alert), the label and optional body carry
/// `data-i18n` so a language switch updates them, and an optional action
/// renders the `.mini` button.
#[component]
pub fn StateCard(
    kind: String,
    title_key: String,
    body_key: Option<String>,
    action_label_key: Option<String>,
    on_action: Option<Callback>,
    /// A class the surface adds to the card itself (`profile-state`).
    extra_class: Option<String>,
    lang: Lang,
) -> Element {
    let role: &str = if kind == "error" { "alert" } else { "status" };
    let title_text = i18n_ctx::tr(lang, &title_key);
    rsx! {
        div {
            class: match &extra_class {
                Some(extra) => format!("state-card state-card--{kind} {extra}"),
                None => format!("state-card state-card--{kind}"),
            },
            role,
            span { class: "state-card-label", "data-i18n": "{title_key}", {title_text.as_ref()} }
            if let Some(body_key) = body_key.clone() {
                p { class: "state-card-body", "data-i18n": "{body_key}", {i18n_ctx::tr(lang, &body_key).as_ref()} }
            }
            if let Some(label_key) = action_label_key.clone() {
                if let Some(on_action) = on_action {
                    button {
                        class: "mini",
                        "type": "button",
                        "data-i18n": "{label_key}",
                        onclick: move |_| on_action.call(()),
                        {i18n_ctx::tr(lang, &label_key).as_ref()}
                    }
                }
            }
        }
    }
}
