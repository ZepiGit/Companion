use companion_core::i18n::Lang;
use companion_core::live_board::LiveAugment;
use dioxus::prelude::*;

use crate::i18n_ctx;
/// Champion-specific tiers already accepted by the board's source and context
/// guards. It is deliberately separate from the observed offer card.
#[component]
pub(crate) fn ChampionAugments(rows: Vec<LiveAugment>, champion: String, lang: Lang) -> Element {
    let heading =
        i18n_ctx::tr(lang, "mayhem.live.champTiersTitle").replace("{champion}", &champion);
    rsx! {
        section { class: "alt-augments alt-champion-augments", id: "live-alt-champion-augments",
            h3 { "{heading}" }
            div { id: "live-alt-champion-augments-list", class: "mayhem-list",
                for row in rows {
                    div { class: "maug-row",
                        span { class: "tier-badge", "{row.tier}" }
                        span { class: "maug-name", "{row.name}" }
                    }
                }
            }
        }
    }
}
