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

pub(crate) mod backfill;
pub(crate) mod detail;
pub(crate) mod gold_curve;
pub(crate) mod perf;
pub(crate) mod review;
pub(crate) mod row;
pub(crate) mod state;
pub(crate) mod timeline;

#[cfg(test)]
mod chain_tests;
#[cfg(test)]
mod ssr_tests;

use std::future::Future;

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
use crate::profile::state::ProfileHost;
use crate::profile::{host_of, use_snapshot_assets, LiveHost};
use crate::remount::Remount;
use crate::state::AppState;
use crate::state_card::StateCard;

/// Runs one chain as a task of its own over a fresh host: the chain outlives
/// the component that started it, and only the newest fill renders.
fn spawn_with<Fut>(app: &AppState, chain: impl FnOnce(LiveHost) -> Fut + 'static)
where
    Fut: Future<Output = ()> + 'static,
{
    let host = host_of(app);
    spawn_forever(async move {
        if host.profile_visible() {
            chain(host).await;
        }
    });
}

/// Starts one fill of the list as a task of its own.
pub(crate) fn spawn_fill(app: &AppState, build: u64) {
    spawn_with(app, move |host| async move {
        fill_history(&host, host.app.profile.backend.as_ref(), build).await;
    });
}

/// The manual sync of the bar, for the build on the page when it was clicked.
pub(crate) fn spawn_sync(app: &AppState) {
    spawn_with(app, |host| async move {
        let build = host.with_history(|history| history.current_build());
        run_sync(&host, host.app.profile.backend.as_ref(), build).await;
    });
}

/// The Riot backfill of the bar, for the build on the page when it was
/// clicked.
pub(crate) fn spawn_backfill(app: &AppState) {
    spawn_with(app, |host| async move {
        let build = host.with_history(|history| history.current_build());
        run_backfill(&host, host.app.profile.backend.as_ref(), build).await;
    });
}

/// The detail request of a row that was just opened.
pub(crate) fn spawn_detail(app: &AppState, game_id: i64, request: u64) {
    spawn_with(app, move |host| async move {
        load_detail(&host, host.app.profile.backend.as_ref(), game_id, request).await;
    });
}

/// The skill timeline of a game, for a panel that just mounted.
pub(crate) fn spawn_timeline(app: &AppState, game_id: i64) {
    spawn_with(app, move |host| async move {
        ensure_timeline(&host, host.app.profile.backend.as_ref(), game_id).await;
    });
}

/// The Riot timeline of a game (the gold curve), for a panel that just
/// mounted.
pub(crate) fn spawn_timeline_v5(app: &AppState, game_id: i64) {
    spawn_with(app, move |host| async move {
        ensure_timeline_v5(&host, host.app.profile.backend.as_ref(), game_id).await;
    });
}

/// The `match-history` event: rebuilds the bar and the list of the own
/// overview.
pub(crate) fn handle_match_history(app: &AppState) {
    if *app.active_tab.peek() != companion_core::shell::TabId::Profile {
        return;
    }
    let host = host_of(app);
    if let Some(build) = on_match_history(&host) {
        spawn_fill(app, build);
    }
}

/// One element of an inline SVG with the attribute list of the model.
#[component]
pub(crate) fn ShapeNode(shape: SvgShape) -> Element {
    let attributes: Vec<Attribute> = shape
        .attrs
        .iter()
        .map(|(name, value)| Attribute::new(name, value.clone(), None, false))
        .collect();
    match shape.tag {
        "line" => rsx! { line { ..attributes } },
        "path" => rsx! { path { ..attributes } },
        "polyline" => rsx! { polyline { ..attributes } },
        _ => rsx! { circle { ..attributes } },
    }
}

/// `#profile-history`: the filter bar and the body of the own overview. The
/// host is built once per mount (`renderHistory`); `live` is the client's
/// window it falls back to.
#[component]
pub(crate) fn HistorySection(live: Vec<HistoryRow>, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    // The host number belongs to this component; the builds of its bar and
    // body come and go with every `match-history` event.
    let host_number = use_hook({
        let app = app.clone();
        move || {
            let mut history = app.profile.history;
            let (host_number, build) = {
                let mut state = history.write();
                let host_number = state.begin_host(live);
                (host_number, state.current_build())
            };
            spawn_fill(&app, build);
            host_number
        }
    });
    use_drop({
        let app = app.clone();
        move || {
            let mut history = app.profile.history;
            history.write().end_host(host_number);
        }
    });
    rsx! { HistoryView { lang } }
}

/// The page of the history: the filter bar and the body, as the state holds
/// them.
#[component]
pub(crate) fn HistoryView(lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let (body, generation, build) = {
        let history = app.profile.history.read();
        (
            history.body.clone(),
            history.generation,
            history.current_build(),
        )
    };
    rsx! {
        div { id: "profile-history", class: "profile-history",
            HistoryBar { build_id: build, lang }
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
                    // A new list is a new selection (`matchesSection` builds the chart,
                    // the recap and the rows anew): everything below it starts fresh
                    // and takes a new catalog snapshot.
                    HistoryBody::Matches { rows, .. } => rsx! {
                        Remount { epoch: generation,
                            MatchesSection { rows, lang }
                        }
                    },
                }
            }
        }
    }
}

/// `matchesSection`: the performance chart, the recap and the list of one
/// match selection. The list is a focusable region that scrolls on its own, so
/// the wheel and the keyboard stay inside it.
#[component]
pub(crate) fn MatchesSection(rows: Vec<HistoryRow>, lang: Lang) -> Element {
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let chart = perf_chart(&rows, &assets, lang.code(), &t);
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
                    MatchEntry { key: "{index}", row, lang }
                }
            }
        }
    }
}
