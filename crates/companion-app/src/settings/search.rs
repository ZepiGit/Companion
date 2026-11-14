//! The search bar above the settings sub-tabs: the `.settings-search` block
//! of ui/index.html. It only presents the query and the status line; what the
//! query hides is decided by `companion_core::settings_model::filter_cards`
//! in the tab.

use dioxus::prelude::*;

use companion_core::i18n::Lang;

use super::text;

#[component]
pub fn SearchBar(
    lang: Lang,
    query: String,
    show_clear: bool,
    status_text: String,
    on_input: EventHandler<String>,
    on_clear: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "settings-search",
            label {
                class: "settings-search-label",
                r#for: "settings-search",
                "data-i18n": "settings.search.label",
                {text(lang, "settings.search.label").as_ref()}
            }
            div { class: "settings-search-row",
                input {
                    id: "settings-search",
                    r#type: "text",
                    autocomplete: "off",
                    spellcheck: "false",
                    "data-i18n-ph": "settings.search.placeholder",
                    placeholder: text(lang, "settings.search.placeholder").into_owned(),
                    value: "{query}",
                    oninput: move |event| on_input.call(event.value()),
                }
                button {
                    r#type: "button",
                    id: "settings-search-clear",
                    class: "mini",
                    hidden: !show_clear,
                    "data-i18n": "settings.search.clear",
                    onclick: move |_| on_clear.call(()),
                    {text(lang, "settings.search.clear").as_ref()}
                }
            }
            span {
                id: "settings-search-status",
                class: "settings-hint",
                role: "status",
                aria_live: "polite",
                {status_text}
            }
        }
    }
}
