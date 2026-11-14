//! The rank cards of the overview and the season stripe of the hero
//! (`rankCard`, `seasonRankStripe`). The decisions — tier text, record,
//! win rate, which past seasons count — are `companion_core::profile_overview::
//! ranks`; the components paint them.

use companion_core::i18n::Lang;
use companion_core::profile::LpPoint;
use companion_core::profile_overview::ranks::{rank_card, season_stripe, RankedEntry, SeasonRank};
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::profile::image::FallbackImg;
use crate::profile::lp_chart::LpSpark;

/// One `.rank-card`: emblem, queue, tier, LP and record, the LP history below.
/// A missing entry renders "Unranked" without a history.
#[component]
pub fn RankCard(
    label_key: &'static str,
    entry: Option<RankedEntry>,
    history: Option<Vec<LpPoint>>,
    lang: Lang,
) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let card = rank_card(entry.as_ref(), history.as_deref());
    let queue_label = t(label_key);
    let tier_text = card.tier_text(&t);
    let tier_class = card.tier.as_ref().map(|tier| tier.class_attr());
    let (wins, losses, winrate) = (
        card.wins_text(&t),
        card.losses_text(&t),
        card.winrate_text(&t),
    );
    rsx! {
        div { class: "{card.card_class()}",
            div { class: "rank-card-main",
                if let Some(emblem) = card.emblem.clone() {
                    FallbackImg {
                        class: "rank-card-icon".to_owned(),
                        title: emblem.title,
                        primary: Some(emblem.src),
                    }
                }
                div { class: "rank-card-copy",
                    div { class: "rank-queue", "{queue_label}" }
                    if card.unranked {
                        div { class: "rank-tier muted", {t("profile.unranked")} }
                    } else {
                        div { class: tier_class.unwrap_or_default(), "{tier_text}" }
                        div { class: "rank-lp", {card.lp_text()} }
                        div { class: "rank-record",
                            span { class: "rank-w", "{wins}" }
                            span { class: "rank-l", "{losses}" }
                            if let Some(winrate) = winrate {
                                span { class: "rank-wr", "{winrate}" }
                            }
                        }
                    }
                }
            }
            if let Some(spark) = card.spark.clone() {
                LpSpark { spark, queue_label: queue_label.clone(), lang }
            }
        }
    }
}

/// `.season-stripe`: the best rank of every finished year, newest first;
/// nothing at all without a finished season. The current year comes from the
/// caller (the clock is not read here).
#[component]
pub fn SeasonStripe(rows: Vec<SeasonRank>, current_year: i32, lang: Lang) -> Element {
    let badges = season_stripe(&rows, current_year);
    if badges.is_empty() {
        return rsx! {};
    }
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    rsx! {
        div { class: "season-stripe", aria_label: t("profile.season.title"),
            div { class: "season-stripe-items",
                for badge in badges {
                    {
                        let label = badge.label(&t);
                        rsx! {
                            span {
                                key: "{badge.year}",
                                class: "season-badge",
                                role: "img",
                                aria_label: "{label}",
                                title: "{label}",
                                span { class: "season-year", "{badge.year}" }
                                if let Some(src) = badge.emblem.clone() {
                                    FallbackImg { class: String::new(), title: String::new(), primary: Some(src) }
                                }
                                span { class: "season-tier", "{badge.rank}" }
                            }
                        }
                    }
                }
            }
        }
    }
}
