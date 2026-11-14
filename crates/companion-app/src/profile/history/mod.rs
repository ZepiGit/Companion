//! The match history of the profile tab: the filter bar, the performance
//! chart, the recap and the list of matches with their expandable details
//! (`renderHistory`, `matchesSection` of ui/main.js; `matchRow` and the match
//! detail of ui/profile-view.js).
//!
//! The own overview mounts [`HistorySection`]: it reads the local store first
//! and falls back to the client's window, and the recap, the chart and the
//! list all describe the same selection. A foreign profile has no local
//! store, so its list is the client's window of that profile
//! ([`MatchesSection`] alone). The decisions are
//! `companion_core::profile_history`; the load chains with their sequence
//! guards are [`state`]; the components paint.

pub mod backfill;
pub mod detail;
pub mod gold_curve;
pub mod perf;
pub mod row;
pub mod state;
pub mod timeline;

#[cfg(test)]
mod chain_tests;
#[cfg(test)]
mod ssr_tests;

use companion_core::i18n::Lang;
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_history::perf::perf_chart;
use companion_core::profile_history::SvgShape;
use dioxus::dioxus_core::{spawn_forever, Attribute};
use dioxus::prelude::*;

use self::backfill::{run_backfill, run_sync, HistoryBar};
use self::perf::PerfBlock;
use self::row::MatchEntry;
use self::state::{
    ensure_timeline, ensure_timeline_v5, fill_history, load_detail, on_match_history, HistoryBody,
};
use crate::i18n_ctx;
use crate::profile::recap::Recap;
use crate::profile::{host_of, lang_code, AssetsMemo};
use crate::state::AppState;
use crate::state_card::StateCard;

/// Starts one fill of the list as a task of its own: the chain outlives the
/// component that started it, and only the newest fill renders.
pub fn spawn_fill(app: &AppState, mount: u64) {
    let host = host_of(app);
    spawn_forever(async move {
        fill_history(&host, host.app.profile.backend.as_ref(), mount).await;
    });
}

/// The manual sync of the bar.
pub fn spawn_sync(app: &AppState, mount: u64) {
    let host = host_of(app);
    spawn_forever(async move {
        run_sync(&host, host.app.profile.backend.as_ref(), mount).await;
    });
}

/// The Riot backfill of the bar.
pub fn spawn_backfill(app: &AppState, mount: u64) {
    let host = host_of(app);
    spawn_forever(async move {
        run_backfill(&host, host.app.profile.backend.as_ref(), mount).await;
    });
}

/// The detail request of a row that was just opened.
pub fn spawn_detail(app: &AppState, game_id: i64) {
    let host = host_of(app);
    spawn_forever(async move {
        load_detail(&host, host.app.profile.backend.as_ref(), game_id).await;
    });
}

/// The skill timeline of a game, for a panel that just mounted.
pub fn spawn_timeline(app: &AppState, game_id: i64) {
    let host = host_of(app);
    spawn_forever(async move {
        ensure_timeline(&host, host.app.profile.backend.as_ref(), game_id).await;
    });
}

/// The Riot timeline of a game (the gold curve), for a panel that just
/// mounted.
pub fn spawn_timeline_v5(app: &AppState, game_id: i64) {
    let host = host_of(app);
    spawn_forever(async move {
        ensure_timeline_v5(&host, host.app.profile.backend.as_ref(), game_id).await;
    });
}

/// The `match-history` event: rebuilds the list of the own overview.
pub fn handle_match_history(app: &AppState) {
    let host = host_of(app);
    if let Some(mount) = on_match_history(&host) {
        spawn_fill(app, mount);
    }
}

/// One element of an inline SVG with the attribute list of the model.
#[component]
pub fn ShapeNode(shape: SvgShape) -> Element {
    let attributes: Vec<Attribute> = shape
        .attrs
        .iter()
        .map(|(name, value)| Attribute::new(name, value.clone(), None, false))
        .collect();
    match shape.tag {
        "line" => rsx! { line { ..attributes } },
        "polyline" => rsx! { polyline { ..attributes } },
        _ => rsx! { circle { ..attributes } },
    }
}

/// `#profile-history`: the filter bar and the body of the own overview. The
/// host is built once per mount (`renderHistory`); `live` is the client's
/// window it falls back to.
#[component]
pub fn HistorySection(live: Vec<HistoryRow>, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let mount = use_hook({
        let app = app.clone();
        move || {
            let mut history = app.profile.history;
            let mount = history.write().begin_host(live);
            spawn_fill(&app, mount);
            mount
        }
    });
    use_drop({
        let app = app.clone();
        move || {
            let mut history = app.profile.history;
            history.write().end_host(mount);
        }
    });
    rsx! { HistoryView { mount, lang } }
}

/// The page of the history: the filter bar and the body, as the state holds
/// them.
#[component]
pub fn HistoryView(mount: u64, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let (body, generation) = {
        let history = app.profile.history.read();
        (history.body.clone(), history.generation)
    };
    rsx! {
        div { id: "profile-history", class: "profile-history",
            HistoryBar { mount, lang }
            div { class: "history-body",
                match body {
                    HistoryBody::Pending => rsx! {},
                    HistoryBody::Empty => rsx! {
                        StateCard {
                            kind: "nodata".to_owned(),
                            title_key: "state.nodata".to_owned(),
                            body_key: Some("history.empty".to_owned()),
                            lang,
                        }
                    },
                    HistoryBody::Matches { rows, .. } => rsx! { MatchesSection { rows, generation, lang } },
                }
            }
        }
    }
}

/// `matchesSection`: the performance chart, the recap and the list of one
/// match selection. The list is a focusable region that scrolls on its own, so
/// the wheel and the keyboard stay inside it.
#[component]
pub fn MatchesSection(rows: Vec<HistoryRow>, generation: u64, lang: Lang) -> Element {
    let assets = use_context::<AssetsMemo>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let chart = perf_chart(&rows, &assets.read(), lang_code(lang), &t);
    rsx! {
        if let Some(chart) = chart {
            div { class: "profile-section",
                h3 { class: "profile-section-title", {t("profile.perf.title")} }
                div { class: "profile-chart-wrap", PerfBlock { chart, lang } }
            }
        }
        Recap { matches: rows.clone(), lang }
        div { class: "profile-section",
            h3 { class: "profile-section-title", {t("profile.matches")} }
            div {
                class: "profile-matches match-list",
                tabindex: "0",
                role: "region",
                aria_label: t("profile.matches"),
                for (index, row) in rows.into_iter().enumerate() {
                    MatchEntry { key: "{generation}-{index}", row, lang }
                }
            }
        }
    }
}
