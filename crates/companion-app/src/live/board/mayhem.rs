//! The Mayhem card (`renderLiveMayhem`, `renderPickedAugments`): the offer of
//! the running game with the Blitz tiers, or the picked augments after it.

use companion_core::i18n::Lang;
use companion_core::live_board::mayhem::OfferView;
use companion_core::live_board::{
    AdviceLine, MayhemRow, MayhemView, OfferKey, OfferSlot, TierScope,
};
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::remount::Remount;

#[component]
pub(crate) fn MayhemCard(
    hidden: bool,
    view: MayhemView,
    lang: Lang,
    on_action: EventHandler<super::CardAction>,
) -> Element {
    let enhanced = view.offer.as_ref().filter(|offer| offer.enhanced);
    // The enhanced grid takes the place of the first offer row, so the phase
    // hint stays above the choices and the one source disclosure below them.
    let grid_at = view
        .rows
        .iter()
        .position(|row| matches!(row, MayhemRow::Offer { .. }));
    rsx! {
        section { class: "card", id: "live-mayhem", hidden,
            h2 {
                span { "data-i18n": "live.mayhemTitle", {i18n_ctx::tr(lang, "live.mayhemTitle").as_ref()} }
                " "
                span { id: "live-mayhem-mode", class: "tag", "{view.mode}" }
            }
            if view.held {
                p { class: "mayhem-held", "data-i18n": "live.augments.held", {i18n_ctx::tr(lang, "live.augments.held").as_ref()} }
            }
            div { id: "live-mayhem-list", class: "mayhem-list",
                Remount { epoch: view.rows_epoch,
                    for (index , row) in view.rows.iter().enumerate() {
                        match row {
                            MayhemRow::Hint(text) => rsx! { p { class: "settings-hint", "{text}" } },
                            MayhemRow::Head(text) => rsx! { div { class: "mayhem-champ-tiers-head", "{text}" } },
                            MayhemRow::Offer { tier, name, scope } => match enhanced {
                                Some(offer) if Some(index) == grid_at => rsx! {
                                    OfferGrid { offer: offer.clone(), marks: view.marks.iter().filter(|pick| pick.key == offer.key).map(|pick| pick.id).collect::<Vec<_>>(), lang, on_action }
                                },
                                Some(_) => rsx! {},
                                // Legacy snapshots without recognition keep their list shape.
                                None => rsx! {
                                    div { class: "maug-row",
                                        span { class: if tier == "\u{2013}" { "tier-badge tier-none".to_owned() } else { format!("tier-badge t-{tier}") }, "{tier}" }
                                        span { class: "maug-name", "{name}" }
                                        if let Some(scope) = scope { span { class: "settings-hint", "{scope}" } }
                                    }
                                },
                            },
                            MayhemRow::Picked(name) => rsx! { div { class: "maug-row", "{name}" } },
                            // The data basis is stated once for the whole offer.
                            MayhemRow::Sources { summary, base, rating } => rsx! {
                                details { class: "data-provenance",
                                    summary { "{summary}" }
                                    p { class: "settings-hint", "{base}" }
                                    if let Some(rating) = rating { p { "{rating}" } }
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn OfferGrid(
    offer: OfferView,
    marks: Vec<i64>,
    lang: Lang,
    on_action: EventHandler<super::CardAction>,
) -> Element {
    rsx! {
        div { class: "mayhem-offer-grid", role: "group", "aria-label": i18n_ctx::tr(lang, "live.augments.choices").into_owned(),
            for slot in offer.slots.iter() {
                OfferSlotView {
                    slot: slot.clone(),
                    revision: offer.offer_revision,
                    offer_key: offer.key.clone(),
                    marked: slot.id.is_some_and(|id| marks.contains(&id)),
                    lang,
                    on_action,
                }
            }
        }
    }
}

#[component]
fn OfferSlotView(
    slot: OfferSlot,
    revision: u64,
    offer_key: OfferKey,
    marked: bool,
    lang: Lang,
    on_action: EventHandler<super::CardAction>,
) -> Element {
    let slot_index = slot.slot;
    let tr = |key: &str| i18n_ctx::tr(lang, key).into_owned();
    // The scope belongs to the badge it qualifies; the mode comparison is a
    // separate quiet fact further down, never glued to the main scope.
    let scope = slot.scope.map(|scope| {
        tr(match scope {
            TierScope::Champion => "overlay.augments.championTierShort",
            TierScope::Mode => "overlay.augments.modeTierShort",
        })
    });
    // Only an unconfirmed identity is worth a confidence hint.
    let confidence = slot
        .identity_confidence
        .filter(|value| *value > 0.0 && *value < 0.99)
        .map(|value| format!("{} {:.0}%", tr("live.augments.confidence"), value * 100.0));
    let lines = &slot.details.lines;
    let why = lines.iter().find_map(|line| match line {
        AdviceLine::Why(text) => Some(text),
        _ => None,
    });
    let risk = lines.iter().find_map(|line| match line {
        AdviceLine::Risk(text) => Some(text),
        _ => None,
    });
    // Everything besides the one reason and the one risk is supporting detail.
    let more: Vec<(String, &str)> = lines
        .iter()
        .filter_map(|line| match line {
            AdviceLine::Relation(text) => Some((tr("live.augments.synergy"), text.as_str())),
            // Core words the ability reference itself ("Affects your Q").
            AdviceLine::Ability(text) => Some((String::new(), text.as_str())),
            AdviceLine::Pick(text) => Some((String::new(), text.as_str())),
            AdviceLine::Why(_) | AdviceLine::Risk(_) => None,
        })
        .collect();
    rsx! {
        article { class: "mayhem-offer-slot", "data-slot": slot.slot, "data-rated": slot.tier.is_some(), "data-marked": marked,
            div { class: "mayhem-slot-head",
                if let Some(tier) = slot.tier {
                    span { class: "tier-badge mayhem-tier t-{tier}", "{tier}" }
                    if let Some(scope) = scope.as_deref() {
                        span { class: "mayhem-tier-scope", "{scope}" }
                    }
                } else {
                    p { class: "mayhem-unrated",
                        {tr(if slot.identified { "overlay.augments.badgeUnrated" } else { "live.augments.neutral" })}
                    }
                }
            }
            h3 { class: "maug-name", "{slot.name}" }
            if let Some(confidence) = confidence {
                p { class: "mayhem-identity", "{confidence}" }
            }
            if let Some(effect) = slot.details.effect.as_deref() {
                p { class: "mayhem-offer-detail", "{effect}" }
            }
            if let Some(text) = why {
                p { class: "mayhem-advice mayhem-advice-why",
                    span { class: "mayhem-advice-label", {tr("live.augments.why")} }
                    " {text}"
                }
            }
            if let Some(text) = risk {
                p { class: "mayhem-advice mayhem-advice-risk",
                    span { class: "mayhem-advice-label", "! " {tr("live.augments.risk")} }
                    " {text}"
                }
            }
            if !more.is_empty() || slot.mode_tier.is_some() {
                ul { class: "mayhem-advice-more",
                    for (label , text) in more {
                        li {
                            if !label.is_empty() {
                                span { class: "mayhem-advice-label", "{label}" }
                                " "
                            }
                            "{text}"
                        }
                    }
                    if let Some(mode_tier) = slot.mode_tier {
                        li { class: "mayhem-mode-tier",
                            span { class: "mayhem-advice-label", {tr("overlay.augments.modeTierShort")} }
                            " "
                            span { class: "tier-badge t-{mode_tier}", "{mode_tier}" }
                        }
                    }
                }
            }
            if slot.id.is_some() {
                if marked {
                    button {
                        class: "mini mayhem-unmark",
                        r#type: "button",
                        onclick: move |_| on_action.call(super::CardAction::UnmarkPick {
                            key: offer_key.clone(),
                        }),
                        {tr("live.augments.unmark")}
                    }
                } else {
                    button {
                        class: "mini mayhem-mark",
                        r#type: "button",
                        onclick: move |_| on_action.call(super::CardAction::MarkPick {
                            key: offer_key.clone(),
                            slot: slot_index,
                            offer_revision: revision,
                        }),
                        {tr("live.augments.mark")}
                    }
                }
            }
        }
    }
}
