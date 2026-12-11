//! The most-played card of the sidebar and the recap section of the match
//! column (`mostPlayedCard`, `profileRecap`). The numbers are
//! `companion_core::profile_overview::sidebar`; the components paint them and
//! wire the queue tabs and the champion tiles.

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_overview::replace_tokens;
use companion_core::profile_overview::sidebar::{
    match_rows, most_played_rows, recap_model_of_rows, MOST_PLAYED_QUEUES,
};
use companion_core::shell::{roving_next, RovingKey, TabId};
use dioxus::prelude::*;
use serde_json::Value;

use crate::data::champion::SelectOptions;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::{use_snapshot_assets, wr_class_with};
use crate::state::AppState;
use crate::state_card::StateCard;

/// The name of a champion from the loaded catalog.
pub(crate) fn champion_name(assets: &Assets, champion_id: i64) -> Option<String> {
    assets
        .champ_by_id(champion_id)
        .map(|champ| champ.name.clone())
}

/// A win rate as the recap prints it: the percent, or the dash for an
/// unknown record.
fn percent_text(wr: Option<i64>) -> String {
    wr.map_or_else(|| "\u{2013}".to_owned(), |wr| format!("{wr}%"))
}

/// `.most-played-card`: the top champions of the solo and the flex queue over
/// the match window. The tabs are a roving tablist; the card keeps its tab
/// while the profile re-renders.
#[component]
pub(crate) fn MostPlayedCard(matches: Vec<Value>, window_label: String, lang: Lang) -> Element {
    let assets = use_snapshot_assets();
    let mut active = use_signal(|| MOST_PLAYED_QUEUES[0].0);
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let rows = match_rows(&matches);
    let list = most_played_rows(&rows, *active.read());
    let queue_count = MOST_PLAYED_QUEUES.len();
    rsx! {
        section { class: "card side-card profile-side-card most-played-card",
            div { class: "profile-side-head",
                h3 { class: "side-card-title", "data-i18n": "profile.most.title", {t("profile.most.title")} }
                span { class: "profile-side-meta", "{window_label}" }
            }
            div { class: "profile-segment", role: "tablist", aria_label: t("profile.most.tabsAria"),
                for (index, (queue_id, key)) in MOST_PLAYED_QUEUES.into_iter().enumerate() {
                    button {
                        key: "{queue_id}",
                        class: if queue_id == *active.read() { "profile-segment-btn active" } else { "profile-segment-btn" },
                        "type": "button",
                        "data-i18n": "{key}",
                        role: "tab",
                        aria_selected: if queue_id == *active.read() { "true" } else { "false" },
                        tabindex: if queue_id == *active.read() { "0" } else { "-1" },
                        onclick: move |_| active.set(queue_id),
                        onkeydown: move |event| {
                            let key = match event.key() {
                                dioxus::html::Key::ArrowRight => RovingKey::ArrowRight,
                                dioxus::html::Key::ArrowLeft => RovingKey::ArrowLeft,
                                _ => return,
                            };
                            event.prevent_default();
                            let Some(next) = roving_next(key, index, queue_count) else {
                                return;
                            };
                            active.set(MOST_PLAYED_QUEUES[next].0);
                            spawn(async move {
                                let _ = dioxus::document::eval(&format!(
                                    "document.querySelectorAll('.most-played-card .profile-segment-btn')[{next}]?.focus();"
                                ))
                                .await;
                            });
                        },
                        {t(key)}
                    }
                }
            }
            div {
                if list.is_empty() {
                    StateCard {
                        kind: "nodata".to_owned(),
                        title_key: "profile.most.title".to_owned(),
                        body_key: Some("profile.most.empty".to_owned()),
                        lang,
                    }
                } else {
                    div { class: "most-played-list", role: "list",
                        for row in list {
                            {
                                let name = champion_name(&assets, row.champion_id);
                                let icon = assets.champ_icon_url(row.champion_id);
                                let wr_class = wr_class_with("most-played-wr", row.wr_class());
                                rsx! {
                                    div { key: "{row.champion_id}", class: "most-played-row", role: "listitem",
                                        FallbackImg {
                                            class: "most-played-icon".to_owned(),
                                            title: name.clone().unwrap_or_default(),
                                            primary: icon,
                                        }
                                        span { class: "most-played-copy",
                                            span { class: "most-played-name", {name.clone().unwrap_or_else(|| t("champ.unknown"))} }
                                            span { class: "most-played-kda", {row.kda_text(&t)} }
                                        }
                                        span { class: "{wr_class}", {row.wr_text()} }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `.profile-section` with the recap of a match selection: record, win rate,
/// average KDA and CS/min, the three most played champions and one line of
/// summary. Observed values only; no trend claims.
#[component]
pub(crate) fn Recap(matches: Vec<HistoryRow>, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let recap = recap_model_of_rows(&matches);
    let sample = |n: i64| {
        replace_tokens(
            &t("profile.stats.sample"),
            &[("n", n.to_string()), ("total", recap.total.to_string())],
        )
    };
    let title = replace_tokens(&t("profile.recap"), &[("n", recap.total.to_string())]);
    let top_name = recap
        .top
        .first()
        .and_then(|champ| champ.champion_id)
        .and_then(|id| champion_name(&assets, id));
    let summary = recap.summary(top_name.as_deref(), &t);
    let wr_line = format!("{} {}", percent_text(recap.wr), t("profile.winrate"));
    rsx! {
        div { class: "profile-section",
            h3 { class: "profile-section-title", "{title}" }
            p { class: "recap-summary", "{summary}" }
            div { class: "profile-recap",
                div { class: "recap-wl",
                    div { class: "recap-wr", "{wr_line}" }
                    div { class: "profile-side-meta", {sample(recap.results)} }
                    div { class: "recap-record",
                        span { class: "rank-w", {format!("{}{}", recap.wins, t("profile.wins"))} }
                        span { class: "rank-l", {format!("{}{}", recap.losses, t("profile.losses"))} }
                    }
                }
                div { class: "recap-kda",
                    div { class: "recap-kda-ratio", {recap.ratio.clone().unwrap_or_else(|| "\u{2013}".to_owned())} }
                    div { class: "recap-kda-label", {t("profile.avgKda")} }
                    div { class: "profile-side-meta", {sample(recap.kda_games)} }
                }
                if let Some(cs) = recap.cs_per_min.clone() {
                    div { class: "recap-cs",
                        div { class: "recap-cs-value", "{cs}" }
                        div { class: "recap-cs-label", {t("profile.avgCsMin")} }
                    }
                }
                div { class: "recap-champs",
                    for (index, champ) in recap.top.iter().enumerate() {
                        {
                            let id = champ.champion_id;
                            let name = id.and_then(|id| champion_name(&assets, id));
                            let icon = id.and_then(|id| assets.champ_icon_url(id));
                            let games = replace_tokens(&t("profile.games"), &[("n", champ.games.to_string())]);
                            let wr = percent_text(champ.wr);
                            let icon_title = name.clone().unwrap_or_default();
                            let state = state.clone();
                            rsx! {
                                button {
                                    key: "{index}",
                                    class: "recap-champ",
                                    "type": "button",
                                    title: {t("profile.openTrends")},
                                    onclick: move |_| {
                                        // The tile opens the champion and its Trends view; a
                                        // champion missing from the catalog has no name to select.
                                        let (Some(id), Some(name)) = (id, name.clone()) else { return };
                                        state.data.champion.select(&state, id, &name, SelectOptions::default());
                                        state.switch_tab(TabId::Recs);
                                        spawn(async move {
                                            let _ = dioxus::document::eval(
                                                "document.getElementById('champion-view-trends')?.click();",
                                            )
                                            .await;
                                        });
                                    },
                                    FallbackImg {
                                        class: "recap-champ-icon".to_owned(),
                                        title: icon_title,
                                        primary: icon,
                                    }
                                    div { class: "recap-champ-info",
                                        span { class: "recap-champ-games", "{games}" }
                                        span { class: "recap-champ-wr", "{wr}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
