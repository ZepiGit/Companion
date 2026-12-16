use companion_core::i18n::Lang;
use companion_core::live_board::PanelView;
use dioxus::prelude::*;

use crate::champs::detail::items::OptionRows;
use crate::i18n_ctx;

/// Renders the item progression supplied by the recommendation that matches
/// the current live context. Only the selected core row is shown here; the
/// selectable rows below it are the source of truth for the choice.
#[component]
pub(crate) fn Items(panel: PanelView, lang: Lang, selected: usize, valid: bool) -> Element {
    rsx! {
        section { class: "alt-items", id: "live-items-build",
            h3 { "data-i18n": "live.activeBuild", {i18n_ctx::tr(lang, "live.activeBuild").as_ref()} }
            if valid {
                for group in &panel.items {
                    if !group.is_core || panel.variants_hidden {
                        section { class: "alt-item-group",
                            h4 { "{group.label}" }
                            OptionRows { rows: group.rows.clone() }
                        }
                    } else if let Some(row) = group.rows.get(selected) {
                        section { class: "alt-item-group alt-selected-core", id: "live-alt-selected-core",
                            h4 { "{group.label}" }
                            OptionRows { rows: vec![row.clone()] }
                        }
                    }
                }
            }
            if !valid || panel.items.is_empty() {
                p { class: "settings-hint", "data-i18n": "live.buildUnverified", {i18n_ctx::tr(lang, "live.buildUnverified").as_ref()} }
            }
        }
    }
}
