//! Build progress after Next Buy (`renderLivePowerSpikes`, `renderLiveBuildVariants`): the
//! first core and the late items with the core's statistics, the build
//! variants of the alternative modes, and the host of the augment display.

use companion_core::i18n::Lang;
use companion_core::live_board::PanelView;
use dioxus::prelude::*;
use std::rc::Rc;

use crate::champs::detail::items::{IconRow, StatPaint, ViewImg};
use crate::i18n_ctx;
use crate::remount::Remount;

#[component]
pub(crate) fn PowerCard(panel: Rc<PanelView>, remaining: Option<usize>, lang: Lang) -> Element {
    rsx! {
        if !panel.power.is_empty() {
            // The distance to the next spike is the section's secondary headline.
            div { class: "live-power-head",
                h3 {
                    span { "data-i18n": "live.powerSpikes", {i18n_ctx::tr(lang, "live.powerSpikes").as_ref()} }
                    " "
                    span { id: "live-power-meta", class: "tag", "{panel.power_meta}" }
                }
                if let Some(count) = remaining.filter(|count| *count > 0) {
                    p { id: "live-spike-remaining",
                        {i18n_ctx::tr(lang, if count == 1 { "live.buy.oneAway" } else { "live.buy.itemsAway" }).replace("{n}", &count.to_string())}
                    }
                }
            }
            div { id: "live-power-spikes", class: "live-power-spikes",
                Remount { epoch: panel.renders,
                    for row in &panel.power {
                        div { class: "live-power-row",
                            ViewImg { img: row.img.clone() }
                            span { "{row.name}" }
                            span { "{row.value}" }
                        }
                    }
                }
            }
        }
        div { id: "live-variants", hidden: panel.alt_owned || panel.variants_hidden,
            h3 {
                span { "data-i18n": "rec.variants", {i18n_ctx::tr(lang, "rec.variants").as_ref()} }
                " "
                span { class: "tag", "{panel.variants.len()}" }
            }
            div { id: "live-variants-list", class: "build-variant-list",
                Remount { epoch: panel.variants_renders,
                    for card in &panel.variants {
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
        // The accepted offer is the Mayhem card. This node is the old
        // champion-tier list (`renderLiveAugmentList`), not a second one.
        div { id: "live-augments", hidden: panel.alt_owned || panel.augments_hidden,
            div { id: "live-augments-list", class: "live-augment-list",
                if let Some(kind) = panel.augment_state {
                    crate::state_card::StateCard {
                        kind: kind.to_owned(),
                        title_key: (if kind == "error" { "state.error" } else { "rec.sources" }).to_owned(),
                        body_key: Some("rec.sectionUnavailable".to_owned()),
                        action_label_key: None,
                        on_action: None,
                        extra_class: None,
                        lang,
                    }
                } else {
                    if let Some(row) = panel.augments.first() {
                        p { class: "settings-hint",
                            "Blitz · "
                            span { "data-i18n": "{row.scope_key}", {i18n_ctx::tr(lang, row.scope_key).as_ref()} }
                        }
                    }
                    for row in &panel.augments {
                        div { class: "live-augment",
                            span {
                                "{row.name}"
                                span { class: "live-augment-tier", "{row.tier}" }
                            }
                        }
                    }
                }
            }
        }
    }
}
