//! The power card (`renderLivePowerSpikes`, `renderLiveBuildVariants`): the
//! first core and the late items with the core's statistics, the build
//! variants of the alternative modes, and the host of the augment display.

use companion_core::i18n::Lang;
use companion_core::live_board::PanelView;
use dioxus::prelude::*;

use crate::champs::detail::items::{IconRow, StatPaint, ViewImg};
use crate::i18n_ctx;
use crate::remount::Remount;

#[component]
pub fn PowerCard(panel: PanelView, lang: Lang) -> Element {
    rsx! {
        h2 {
            span { "data-i18n": "live.powerSpikes", {i18n_ctx::tr(lang, "live.powerSpikes").as_ref()} }
            " "
            span { id: "live-power-meta", class: "tag", "{panel.power_meta}" }
        }
        div { id: "live-power-spikes", class: "live-power-spikes",
            Remount { epoch: panel.renders,
                for row in panel.power.clone() {
                    div { class: "live-power-row",
                        ViewImg { img: row.img.clone() }
                        span { "{row.name}" }
                        span { "{row.value}" }
                    }
                }
            }
        }
        div { id: "live-variants", hidden: panel.variants_hidden,
            div { id: "live-variants-list", class: "build-variant-list",
                Remount { epoch: panel.variants_renders,
                    for card in panel.variants.clone() {
                        div { class: if card.primary { "build-variant primary" } else { "build-variant" },
                            div { class: "build-variant-head",
                                span { class: "build-variant-name", "{card.name}" }
                                if let Some(stat) = card.stat.clone() {
                                    StatPaint { stat }
                                }
                            }
                            IconRow { parts: card.icons.clone() }
                        }
                    }
                }
            }
        }
        // The golden board paints this node. `AugmentHost` fills it and does
        // not emit a second element with the same id.
        div { id: "live-augments", hidden: true,
            div { id: "live-augments-list", class: "live-augment-list" }
        }
    }
}
