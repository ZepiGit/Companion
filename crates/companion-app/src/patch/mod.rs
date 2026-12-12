//! The Patch tab (feature 06): above, the changes to the caller's own
//! most-played champions; below, the full official patch article as
//! typed text blocks — no HTML, no remote images, no links out of the
//! body. The article itself comes from `get_patch_notes`, the official
//! page opens through `open_patch_notes`; both are backend commands.
//!
//! Loading is its own chain with a [`LoadSequence`]: a language, patch
//! or account switch discards the previous answer at once, and a late
//! reply from an older chain never renders. The personal block reads
//! the local match history of the stored own account only, filtered to
//! rows that carry that puuid — never a foreign profile, never a sync.

pub mod model;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::patch::{CacheStatus, PatchBlock, PatchFamily, PatchRelease};
use companion_core::profile::{champion_summary_from_matches, ChampionSummary};
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_overview::accounts::own_account;
use companion_core::sequence::LoadSequence;
use companion_core::shell::TabId;
use companion_ipc::backend::Backend;
use companion_ipc::payloads::catalog::manifest_answer_of;
use companion_ipc::payloads::patch::PatchNotesPayload;
use companion_ipc::{CommandName, PatchNotesUnavailable};
use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::data::static_data::{CatalogState, Clock, SystemClock};
use crate::i18n_ctx;
use crate::state::AppState;
use model::{top_champion_hits, TopChampionHit};

#[derive(Debug, Clone, PartialEq, Eq)]
struct LoadKey {
    family: Option<PatchFamily>,
    lang: Lang,
    puuid: Option<String>,
    tick: u64,
}

enum Personal<'a> {
    Loading,
    Error(&'a str),
    Ready(Vec<TopChampionHit>),
}

/// The title line's date: the article's published day, verbatim.
fn date_day(date: &str) -> String {
    date.chars().take(10).collect()
}

/// The unavailable reason as its localized line.
fn unavailable_key(reason: PatchNotesUnavailable) -> &'static str {
    match reason {
        PatchNotesUnavailable::UnsupportedSeason => "patch.unavailable.unsupportedSeason",
        PatchNotesUnavailable::ArticleNotFound => "patch.unavailable.articleNotFound",
        PatchNotesUnavailable::FetchFailed => "patch.unavailable.fetchFailed",
        PatchNotesUnavailable::InvalidResponse => "patch.unavailable.invalidResponse",
    }
}

#[component]
pub fn PatchTab() -> Element {
    let state = use_context::<AppState>();
    patch_view(state.backend(), state)
}

fn patch_view(backend: Rc<impl Backend + 'static>, state: AppState) -> Element {
    let lang = state.lang();
    let mut seq = use_signal(LoadSequence::default);
    let mut article = use_signal(|| CatalogState::<Rc<PatchNotesPayload>>::Loading);
    let mut history = use_signal(|| CatalogState::<Vec<ChampionSummary>>::Loading);
    let mut reload_tick = use_signal(|| 0u64);
    let key = use_memo({
        let state = state.clone();
        move || {
            if *state.active_tab.read() != TabId::Patch {
                return None;
            }
            let catalogs = state.data.static_data.state.read();
            let family = catalogs
                .latest_patch()
                .as_deref()
                .and_then(PatchFamily::parse_version);
            if family.is_none() && catalogs.manifest_call().is_some() {
                return None;
            }
            Some(LoadKey {
                family,
                lang: state.lang(),
                puuid: own_account(&*state.prefs().read()).map(|own| own.puuid),
                tick: *reload_tick.read(),
            })
        }
    });
    let catalogs = state.data.static_data.clone();
    use_effect(move || {
        let ticket = seq.write().begin();
        article.set(CatalogState::Loading);
        history.set(CatalogState::Loading);
        let Some(key) = key.read().clone() else {
            return;
        };
        let Some(family) = key.family else {
            // A failed cold boot can leave the shared loader with no version
            // and no next check. An explicit retry must still reach the host.
            let backend = backend.clone();
            let catalogs = catalogs.clone();
            spawn(async move {
                let answer = backend
                    .invoke(CommandName::GetDataDragonVersion, json!({}))
                    .await;
                if !seq.peek().is_current(ticket) || catalogs.state.peek().manifest_call().is_some()
                {
                    return;
                }
                let news = manifest_answer_of(answer).ok().filter(|news| {
                    news.version
                        .as_deref()
                        .and_then(PatchFamily::parse_version)
                        .is_some()
                });
                if let Some(news) = news {
                    let mut data = catalogs.state;
                    data.write().manifest_told(news, SystemClock.now_ms());
                    if matches!(data.peek().meta, CatalogState::Error(_)) {
                        catalogs.open_meta();
                    }
                } else {
                    article.set(CatalogState::Error("patch.error.catalog".into()));
                }
            });
            return;
        };
        let notes_backend = backend.clone();
        spawn(async move {
            let notes = notes_backend
                .invoke(
                    CommandName::GetPatchNotes,
                    json!({ "family": family.as_str(), "lang": key.lang.code() }),
                )
                .await;
            if seq.peek().is_current(ticket) {
                article.set(
                    match notes
                        .ok()
                        .and_then(|value| serde_json::from_value(value).ok())
                    {
                        Some(payload) => CatalogState::Ready(Rc::new(payload)),
                        None => CatalogState::Error("patch.error".into()),
                    },
                );
            }
        });
        if let Some(puuid) = key.puuid {
            let backend = backend.clone();
            spawn(async move {
                let result = backend
                    .invoke(
                        CommandName::GetMatchHistory,
                        json!({ "limit": 100, "offset": 0, "queueId": null }),
                    )
                    .await;
                if seq.peek().is_current(ticket) {
                    history.set(match result {
                        Ok(Value::Array(rows)) => CatalogState::Ready(own_summaries(&rows, &puuid)),
                        _ => CatalogState::Error("patch.top.historyError".into()),
                    });
                }
            });
        } else {
            history.set(CatalogState::Ready(Vec::new()));
        }
    });

    let retry = move |_| {
        if key.peek().as_ref().is_some_and(|key| key.family.is_some())
            && matches!(
                state.data.static_data.state.peek().meta,
                CatalogState::Error(_)
            )
        {
            state.data.static_data.open_meta();
        }
        reload_tick += 1;
    };
    let t = |key: &str| i18n_ctx::tr(lang, key).into_owned();
    rsx! {
        div { class: "patch-tab",
            h2 { class: "patch-title", {t("patch.title")} }
            match &*article.read() {
                CatalogState::Loading => rsx! {
                    div { class: "state-card", role: "status", {t("patch.loading")} }
                },
                CatalogState::Error(message) => rsx! {
                    div { class: "state-card state-card--error patch-error", role: "alert",
                        p { {t(message)} }
                        button { class: "chip", onclick: retry, {t("patch.action.retry")} }
                    }
                },
                CatalogState::Ready(payload) => rsx! {
                    PatchReady {
                        payload: payload.clone(),
                        history,
                        lang,
                        on_retry: retry,
                    }
                },
            }
        }
    }
}

fn own_summaries(rows: &[Value], puuid: &str) -> Vec<ChampionSummary> {
    let matches: Vec<_> = HistoryRow::from_values(rows)
        .into_iter()
        .filter(|row| row.puuid.value().map(String::as_str) == Some(puuid))
        .map(|row| row.match_row())
        .collect();
    champion_summary_from_matches(Some(&matches))
}

/// Opens the official index or article through the backend command —
/// never a URL from the page. A failed open raises the localized error
/// card instead of vanishing silently.
fn open_patch_link(
    state: AppState,
    family: String,
    lang_code: String,
    target: &str,
    mut open_error: Signal<bool>,
) {
    let target = target.to_owned();
    open_error.set(false);
    spawn(async move {
        let result = state
            .backend()
            .invoke(
                CommandName::OpenPatchNotes,
                json!({ "family": family, "lang": lang_code, "target": target }),
            )
            .await;
        if result.is_err() {
            open_error.set(true);
        }
    });
}

#[component]
fn PatchReady(
    payload: Rc<PatchNotesPayload>,
    history: Signal<CatalogState<Vec<ChampionSummary>>>,
    lang: Lang,
    on_retry: EventHandler<MouseEvent>,
) -> Element {
    let state = use_context::<AppState>();
    let open_error = use_signal(|| false);
    let t = |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let release: Option<&PatchRelease> = payload.release.as_ref();
    let (article_state, article_family) = (state.clone(), payload.family.clone());
    let (index_state, index_family) = (state.clone(), payload.family.clone());
    // The article opens under the release's own validated locale — after
    // a language fallback that is `en-us`, not the UI language, whose
    // cache entry the fallback article never had.
    let article_locale = release.map(|release| release.locale.clone());
    let index_locale = lang.code().to_owned();

    rsx! {
        if *open_error.read() {
            div { class: "state-card state-card--error patch-open-error", role: "alert",
                {t("patch.error.open")}
            }
        }
        if payload.status == CacheStatus::Stale {
            div { class: "state-card state-card--needs-context patch-stale-notice", role: "status",
                {t("patch.stale.notice")}
            }
        }
        if payload.language_fallback {
            div { class: "state-card state-card--needs-context patch-language-fallback", role: "status",
                {t("patch.language.fallback")}
            }
        }

        if release.is_some() {
            PatchPersonal { payload: payload.clone(), history, lang, on_retry }
        }

        section { class: "patch-notes", aria_label: t("patch.notes.title"),
            h3 { class: "patch-section-title", {t("patch.notes.title")} }
            match release {
                Some(release) => rsx! {
                    div { class: "patch-article-head",
                        p { class: "patch-article-title",
                            "{release.title} "
                            span { class: "patch-muted",
                                "({release.display}"
                                if let Some(date) = release.date.as_deref() {
                                    " · {date_day(date)}"
                                }
                                ")"
                            }
                        }
                        button {
                            class: "chip",
                            onclick: move |_| {
                                open_patch_link(
                                    article_state.clone(),
                                    article_family.clone(),
                                    article_locale.clone().unwrap_or_else(|| lang.code().to_owned()),
                                    "article",
                                    open_error,
                                )
                            },
                            {t("patch.action.openArticle")}
                        }
                    }
                    for block in &release.blocks {
                        BlockView { block: block.clone() }
                    }
                },
                None => rsx! {
                    div { class: "state-card state-card--unavailable patch-unavailable",
                        p { class: "state-card-label", {t("patch.unavailable.title")} }
                        if let Some(reason) = payload.unavailable {
                            p { {t(unavailable_key(reason))} }
                        }
                    }
                },
            }
            div { class: "patch-actions",
                button {
                    class: "chip",
                    onclick: move |_| {
                        open_patch_link(
                            index_state.clone(),
                            index_family.clone(),
                            index_locale.clone(),
                            "index",
                            open_error,
                        )
                    },
                    {t("patch.action.openIndex")}
                }
                button {
                    class: "chip",
                    onclick: move |event| on_retry.call(event),
                    {t("patch.action.retry")}
                }
            }
        }
    }
}

// Subscribe separately: late names and history only update the personal
// cards, without fetching or rendering the full article a second time.
#[component]
fn PatchPersonal(
    payload: Rc<PatchNotesPayload>,
    history: Signal<CatalogState<Vec<ChampionSummary>>>,
    lang: Lang,
    on_retry: EventHandler<MouseEvent>,
) -> Element {
    let state = use_context::<AppState>();
    let t = |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let Some(release) = payload.release.as_ref() else {
        return rsx! {};
    };
    let history = history.read();
    let top = match &*history {
        CatalogState::Loading => Personal::Loading,
        CatalogState::Error(message) => Personal::Error(message),
        CatalogState::Ready(rows) if rows.is_empty() => Personal::Ready(Vec::new()),
        CatalogState::Ready(rows) => match &state.data.static_data.state.read().meta {
            CatalogState::Loading => Personal::Loading,
            CatalogState::Ready(meta) if !meta.champions.is_empty() => Personal::Ready(
                top_champion_hits(rows, Some(&meta.champions), &release.champion_changes),
            ),
            _ => Personal::Error("patch.top.catalogError"),
        },
    };
    rsx! {
        section { class: "patch-top", aria_label: t("patch.top.title"),
            h3 { class: "patch-section-title", {t("patch.top.title")} }
            match top {
                Personal::Loading => rsx! { p { class: "patch-muted", role: "status", {t("patch.top.loading")} } },
                Personal::Error(message) => rsx! {
                    div { class: "state-card state-card--error", role: "alert",
                        p { {t(message)} }
                        button { class: "chip", onclick: move |event| on_retry.call(event), {t("patch.action.retry")} }
                    }
                },
                Personal::Ready(top) => rsx! {
                    if top.is_empty() {
                        p { class: "patch-muted", {t("patch.top.empty")} }
                    }
                    for hit in &top {
                        article { class: "patch-top-card", key: "{hit.champion_id}",
                            h4 { class: "patch-champ-name",
                                "{hit.name} "
                                span { class: "patch-muted",
                                    "({hit.games} "
                                    {t("patch.top.games")}
                                    ")"
                                }
                            }
                            if hit.changes.is_empty() {
                                p { class: "patch-muted", {t("patch.top.noChanges")} }
                            }
                            for change in &hit.changes {
                                div { class: "patch-change",
                                    h5 { class: "patch-change-title", "{change.title}" }
                                    for block in &change.blocks {
                                        BlockView { block: block.clone() }
                                    }
                                }
                            }
                        }
                    }
                },
            }
        }
    }
}

/// The official article is rendered as text, never markup or remote images.
#[component]
fn BlockView(block: PatchBlock) -> Element {
    match block {
        PatchBlock::Heading { level, text, .. } => match level {
            1 => rsx! { h1 { class: "patch-h", {text} } },
            2 => rsx! { h2 { class: "patch-h", {text} } },
            4 => rsx! { h4 { class: "patch-h", {text} } },
            5 => rsx! { h5 { class: "patch-h", {text} } },
            6 => rsx! { h6 { class: "patch-h", {text} } },
            _ => rsx! { h3 { class: "patch-h", {text} } },
        },
        PatchBlock::Paragraph { text } => rsx! {
            p { class: "patch-p", {text} }
        },
        PatchBlock::Quote { text } => rsx! {
            blockquote { class: "patch-quote", {text} }
        },
        PatchBlock::List { ordered, items } => {
            if ordered {
                rsx! {
                    ol { class: "patch-list",
                        for item in items {
                            li { {item} }
                        }
                    }
                }
            } else {
                rsx! {
                    ul { class: "patch-list",
                        for item in items {
                            li { {item} }
                        }
                    }
                }
            }
        }
        PatchBlock::Table { rows, headers } => rsx! {
            table { class: "patch-table",
                tbody {
                    for (r, row) in rows.iter().enumerate() {
                        tr {
                            for (c, cell) in row.iter().enumerate() {
                                if headers.get(r).and_then(|row| row.get(c)) == Some(&true) {
                                    th { "{cell}" }
                                } else {
                                    td { "{cell}" }
                                }
                            }
                        }
                    }
                }
            }
        },
        PatchBlock::Image { alt } => rsx! {
            p { class: "patch-image-alt", {alt} }
        },
    }
}
