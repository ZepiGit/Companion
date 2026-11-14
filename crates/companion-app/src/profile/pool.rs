//! The champion pool sub-tab (`championPoolView` and `championPoolDetail` of
//! ui/profile-view.js): one row per champion of the aggregate over the local
//! history, each a button that opens a panel with the mastery, the averages,
//! the recent games on that champion and the shortcut to the builds. The rows
//! and panels are `companion_core::profile_pool`; this lays them out and wires
//! the rows.
//!
//! The pool has no load chain of its own: it reads the aggregate the overview
//! already loads (`get_profile_stats`, guarded by the render and session
//! numbers of the tab), so an answer that was overtaken never reaches it. The
//! rows are built once per render of the sub-tab; a panel is built when its row
//! is first opened, from the data and the catalog of that moment, and is then
//! only shown and hidden — like the old UI keeps and hides it.

use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_pool::{
    pool_detail, pool_rows, row_key_toggles, ChampionPerformance, Mastery, PoolEnv, PoolRowView,
};
use companion_core::shell::TabId;
use dioxus::html::Key;
use dioxus::prelude::*;

use crate::data::champion::SelectOptions;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::state::{Aggregates, Displayed};
use crate::profile::{lang_code, now_ms, use_snapshot_assets, AssetsMemo};
use crate::state::AppState;
use crate::state_card::StateCard;

/// `#profile-pool-slot`'s content: the window hint, then the pool — or the
/// loading card while the aggregates are on their way.
#[component]
pub fn PoolSubtab(displayed: Displayed, aggregates: Aggregates, lang: Lang) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    rsx! {
        p { class: "settings-hint", {t("profile.window.pool")} }
        match aggregates {
            Aggregates::Loading => rsx! {
                StateCard {
                    kind: "loading".to_owned(),
                    title_key: "profile.tabs.pool".to_owned(),
                    body_key: Some("profile.side.statsLoading".to_owned()),
                    lang,
                }
            },
            Aggregates::Loaded { stats, .. } => rsx! {
                ChampionPool {
                    rows: stats.map(|stats| stats.champion_performance).unwrap_or_default(),
                    mastery: displayed
                        .data
                        .mastery
                        .clone()
                        .unwrap_or_default()
                        .iter()
                        .map(|entry| Mastery {
                            champion_id: entry.champion_id,
                            level: entry.level,
                            points: entry.points,
                        })
                        .collect::<Vec<_>>(),
                    matches: HistoryRow::from_values(displayed.data.match_values()),
                    lang,
                }
            },
        }
    }
}

/// `.champ-pool`: the rows of the champions with games, or the empty state.
#[component]
fn ChampionPool(
    rows: Vec<ChampionPerformance>,
    mastery: Vec<Mastery>,
    matches: Vec<HistoryRow>,
    lang: Lang,
) -> Element {
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let env = PoolEnv {
        assets: &assets,
        lang: lang_code(lang),
        now_ms: now_ms() as f64,
    };
    let views = pool_rows(&rows, &env, &t);
    if views.is_empty() {
        return rsx! {
            StateCard {
                kind: "nodata".to_owned(),
                title_key: "profile.tabs.pool".to_owned(),
                body_key: Some("profile.pool.empty".to_owned()),
                lang,
            }
        };
    }
    let mastery = Rc::new(mastery);
    let matches = Rc::new(matches);
    rsx! {
        div { class: "champ-pool",
            for view in views {
                PoolEntry {
                    key: "{view.row_id}",
                    perf: rows[view.source].clone(),
                    view,
                    mastery: mastery.clone(),
                    matches: matches.clone(),
                    lang,
                }
            }
        }
    }
}

/// `.champ-pool-entry`: the row and its panel, built on the first open.
#[component]
fn PoolEntry(
    view: PoolRowView,
    perf: ChampionPerformance,
    mastery: Rc<Vec<Mastery>>,
    matches: Rc<Vec<HistoryRow>>,
    lang: Lang,
) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let mut open = use_signal(|| false);
    // Whether the panel was ever opened: it is built on the first open and
    // then only shown and hidden.
    let mut built = use_signal(|| false);
    let toggle = use_callback(move |()| {
        let is_open = open();
        if !is_open {
            built.set(true);
        }
        open.set(!is_open);
    });
    let is_open = open();
    rsx! {
        div { class: "champ-pool-entry",
            div {
                id: "{view.row_id}",
                class: "side-row champ-pool-row",
                tabindex: "0",
                role: "button",
                aria_expanded: if is_open { "true" } else { "false" },
                aria_controls: "{view.detail_id}",
                title: t("profile.pool.expand"),
                onclick: move |_| toggle.call(()),
                onkeydown: move |event| {
                    let key = match event.key() {
                        Key::Enter => "Enter".to_owned(),
                        Key::Character(text) => text,
                        _ => return,
                    };
                    if row_key_toggles(&key, event.data().is_auto_repeating()) {
                        event.prevent_default();
                        toggle.call(());
                    }
                },
                FallbackImg { class: "side-champ-icon".to_owned(), title: view.icon.title.clone(), primary: view.icon.url.clone() }
                span { class: "side-label champ-perf-mid",
                    span { class: "champ-perf-name", "{view.name}" }
                    span { class: "champ-perf-kda", "{view.summary}" }
                }
                span { class: "side-value",
                    if let Some(wr) = view.wr {
                        span { class: "side-wr{view.wr_class}", "{wr}%" }
                    }
                    span { class: "side-record", "{view.record}" }
                    // Decorative caret. The expanded state is carried by aria-expanded.
                    span { class: "champ-pool-caret", aria_hidden: "true", "\u{25be}" }
                }
            }
            if built() {
                // Keyed by the language: a language switch renders the profile
                // again in the old UI, and a panel is built with the current
                // `I18N.t`, so the panel is built anew — open or closed.
                for code in [lang_code(lang)] {
                    PoolPanel {
                        key: "{code}",
                        perf: perf.clone(),
                        mastery: mastery.clone(),
                        matches: matches.clone(),
                        lang,
                        hidden: !is_open,
                    }
                }
            }
        }
    }
}

/// `.champ-pool-detail`: the panel of one champion. Its text is built once
/// when the component mounts, from the data and the catalog of that moment; a
/// catalog that arrives later does not rebuild it.
#[component]
fn PoolPanel(
    perf: ChampionPerformance,
    mastery: Rc<Vec<Mastery>>,
    matches: Rc<Vec<HistoryRow>>,
    lang: Lang,
    hidden: bool,
) -> Element {
    let state = use_context::<AppState>();
    let live = use_context::<AssetsMemo>();
    let detail = use_hook(|| {
        let assets = live.peek().clone();
        let env = PoolEnv {
            assets: &assets,
            lang: lang_code(lang),
            now_ms: now_ms() as f64,
        };
        let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
        Rc::new(pool_detail(&perf, &mastery, &matches, &env, &t))
    });
    let target = detail.builds_target.clone();
    rsx! {
        div { id: "{detail.detail_id}", class: "champ-pool-detail", hidden,
            if detail.mastery.is_some() || detail.wr.is_some() {
                div { class: "cp-head",
                    if let Some(badge) = detail.mastery.clone() {
                        span { class: "cp-mastery", title: "{badge.title}", "{badge.text}" }
                    }
                    if let Some(wr) = detail.wr.clone() {
                        div { class: "cp-wr",
                            span { class: "cp-wr-value{wr.class}", "{wr.percent}%" }
                            div { class: "cp-wr-bar",
                                div { class: "cp-wr-fill{wr.class}", style: "width: {wr.percent}%" }
                            }
                            span { class: "cp-wr-record", "{wr.record}" }
                        }
                    }
                }
            }
            div { class: "cp-stats",
                span { class: "cp-stat-label", "{detail.stats_label}" }
                for (index, stat) in detail.stats.iter().enumerate() {
                    span { key: "{index}", class: "cp-stat",
                        b { "{stat.value}" }
                        small { "{stat.label}" }
                    }
                }
            }
            div { class: "cp-matches",
                span { class: "cp-stat-label", "{detail.matches_label}" }
                if detail.matches.is_empty() {
                    span { class: "cp-match-empty", "{detail.no_matches}" }
                }
                for (index, game) in detail.matches.iter().enumerate() {
                    span { key: "{index}", class: "cp-match {game.state}", title: "{game.title}",
                        b { class: "cp-match-result", "{game.result}" }
                        span { class: "cp-match-queue", "{game.queue}" }
                        span { class: "cp-match-kda", "{game.kda}" }
                        span { class: "cp-match-when", "{game.when}" }
                    }
                }
            }
            button {
                class: "cp-builds-btn",
                "type": "button",
                aria_label: "{detail.builds_aria}",
                onclick: move |event| {
                    // Do not toggle the row again.
                    event.stop_propagation();
                    state.data.champion.select(
                        &state,
                        target.champion_id,
                        &target.name,
                        SelectOptions::default(),
                    );
                    state.switch_tab(TabId::Recs);
                },
                "{detail.builds_label}"
            }
        }
    }
}
