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

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::ChampionAsset;
use companion_core::i18n::Lang;
use companion_core::patch::{CacheStatus, PatchBlock, PatchFamily, PatchRelease};
use companion_core::profile::champion_summary_from_matches;
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_overview::accounts::own_account;
use companion_core::sequence::LoadSequence;
use companion_core::shell::TabId;
use companion_ipc::backend::Backend;
use companion_ipc::payloads::patch::PatchNotesPayload;
use companion_ipc::{CommandName, PatchNotesUnavailable};
use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::i18n_ctx;
use crate::state::AppState;
use model::{top_champion_hits, TopChampionHit};

/// What the tab shows: loading, a failed load, or the payload with its
/// personal hits computed from the history that was loaded beside it.
#[derive(Clone)]
enum PatchView {
    Loading,
    Error,
    Ready {
        payload: Box<PatchNotesPayload>,
        top: Vec<TopChampionHit>,
    },
}

/// The identity one load chain serves; a change anywhere restarts it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LoadKey {
    family: Option<String>,
    lang: String,
    puuid: Option<String>,
    tick: u64,
}

/// What the two tasks of one load chain have gathered so far: the notes
/// payload and the match history, whichever landed first. The second
/// finisher reads the slot and completes the personal block.
#[derive(Default)]
struct LoadProgress {
    payload: Option<PatchNotesPayload>,
    history: Option<Value>,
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
    let lang = state.lang();
    let mut seq = use_signal(LoadSequence::default);
    let mut view = use_signal(|| PatchView::Loading);
    let reload_tick = use_signal(|| 0u64);
    let load_key = use_hook(|| Rc::new(RefCell::new(None::<LoadKey>)));

    {
        let load_key = load_key.clone();
        use_effect(move || {
            // Reading lang/assets/prefs subscribes the effect: a language
            // switch, a newer manifest family or an account change all
            // restart the chain below.
            let lang = state.lang();
            let assets = state.data.static_data.read_assets();
            let family = assets
                .version
                .as_deref()
                .and_then(PatchFamily::parse_version);
            let puuid = own_account(&*state.prefs().read()).map(|own| own.puuid);
            let tick = *reload_tick.read();
            let key = LoadKey {
                family: family.map(|family| family.as_str()),
                lang: lang.code().to_owned(),
                puuid: puuid.clone(),
                tick,
            };
            if load_key.borrow().as_ref() == Some(&key) {
                return;
            }
            // The hidden tab loads nothing: the first load waits until
            // the patch tab is active (reading the signals subscribes
            // this effect, so opening the tab starts the chain; a
            // language, family or account change while hidden only
            // changes the key and loads on the next open).
            let patch_open =
                *state.active_tab.read() == TabId::Patch || *state.patch_visited.read();
            if !patch_open {
                return;
            }
            *load_key.borrow_mut() = Some(key);
            let ticket = seq.write().begin();
            view.set(PatchView::Loading);
            let (Some(family), puuid) = (family, puuid) else {
                // No manifest family yet: the loading card waits for the
                // catalogs' patch, then the effect runs again.
                return;
            };
            let backend = state.backend();
            let lang_code = lang.code().to_owned();
            let champs = assets.champs.clone();
            // The notes and the history race on this one chain: whichever
            // answer lands second fills the personal block in. The full
            // article renders as soon as the notes arrive — it never
            // waits for the history.
            let progress = Rc::new(RefCell::new(LoadProgress::default()));
            let history_champs = champs.clone();
            {
                let progress = progress.clone();
                let puuid = puuid.clone();
                let backend = backend.clone();
                spawn(async move {
                    let notes = backend
                        .invoke(
                            CommandName::GetPatchNotes,
                            json!({ "family": family.as_str(), "lang": lang_code }),
                        )
                        .await;
                    if !seq.read().is_current(ticket) {
                        return;
                    }
                    let payload = notes
                        .ok()
                        .and_then(|value| serde_json::from_value::<PatchNotesPayload>(value).ok());
                    match payload {
                        Some(payload) => {
                            let top = {
                                let mut progress = progress.borrow_mut();
                                progress.payload = Some(payload.clone());
                                match &progress.history {
                                    Some(history) => top_hits(
                                        &payload,
                                        Some(history.clone()),
                                        puuid.as_deref(),
                                        champs.as_ref(),
                                    ),
                                    None => Vec::new(),
                                }
                            };
                            view.set(PatchView::Ready {
                                payload: Box::new(payload),
                                top,
                            });
                        }
                        None => view.set(PatchView::Error),
                    }
                });
            }
            // The local history of the stored own account, all queues, in
            // its own guarded task under the same ticket; without an own
            // account there is no personal block and no request.
            if let Some(puuid) = puuid.clone() {
                let progress = progress.clone();
                let backend = backend.clone();
                let champs = history_champs.clone();
                spawn(async move {
                    let history = backend
                        .invoke(
                            CommandName::GetMatchHistory,
                            json!({ "limit": 100, "offset": 0, "queueId": null }),
                        )
                        .await;
                    if !seq.read().is_current(ticket) {
                        return;
                    }
                    let Ok(history) = history else {
                        return;
                    };
                    let payload = {
                        let mut progress = progress.borrow_mut();
                        progress.history = Some(history.clone());
                        progress.payload.clone()
                    };
                    // Only the notes task can still be missing; when it
                    // lands it finds the history in the slot and fills
                    // the block itself. Here the article is already shown.
                    if let Some(payload) = payload {
                        if !seq.read().is_current(ticket) {
                            return;
                        }
                        let top = top_hits(&payload, Some(history), Some(&puuid), champs.as_ref());
                        view.set(PatchView::Ready {
                            payload: Box::new(payload),
                            top,
                        });
                    }
                });
            }
        });
    }

    let retry = move |_| {
        let mut tick = reload_tick;
        tick += 1;
    };
    let t = |key: &str| i18n_ctx::tr(lang, key).into_owned();

    rsx! {
        div { class: "patch-tab",
            h2 { class: "patch-title", {t("patch.title")} }
            match &*view.read() {
                PatchView::Loading => rsx! {
                    div { class: "state-card", role: "status", {t("patch.loading")} }
                },
                PatchView::Error => rsx! {
                    div { class: "state-card state-card--error patch-error",
                        p { {t("patch.error")} }
                        button {
                            class: "chip",
                            onclick: retry,
                            {t("patch.action.retry")}
                        }
                    }
                },
                PatchView::Ready { payload, top } => rsx! {
                    PatchReady {
                        payload: (**payload).clone(),
                        top: top.clone(),
                        lang: lang,
                        on_retry: retry,
                    }
                },
            }
        }
    }
}

/// The most-played champions of the own account above the full article:
/// history rows the stored puuid confirms, ranked by
/// `champion_summary_from_matches`, then exactly matched sections.
fn top_hits(
    payload: &PatchNotesPayload,
    history: Option<Value>,
    puuid: Option<&str>,
    champs: Option<&std::collections::BTreeMap<i64, ChampionAsset>>,
) -> Vec<TopChampionHit> {
    let (Some(puuid), Some(release)) = (puuid, payload.release.as_ref()) else {
        return Vec::new();
    };
    let Some(rows) = history.and_then(|value| value.as_array().cloned()) else {
        return Vec::new();
    };
    let rows: Vec<HistoryRow> = HistoryRow::from_values(&rows)
        .into_iter()
        .filter(|row| row.puuid.value().map(String::as_str) == Some(puuid))
        .collect();
    let match_rows: Vec<_> = rows.iter().map(HistoryRow::match_row).collect();
    let summaries = champion_summary_from_matches(Some(&match_rows));
    top_champion_hits(&summaries, champs, &release.champion_changes)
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
    payload: PatchNotesPayload,
    top: Vec<TopChampionHit>,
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

        section { class: "patch-top", aria_label: t("patch.top.title"),
            h3 { class: "patch-section-title", {t("patch.top.title")} }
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

/// One typed article block as text elements. The strings are RSX text,
/// never markup: the official page cannot inject anything through the
/// notes, and no remote image URL is ever loaded — an image block
/// shows its alt text.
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
        PatchBlock::Table { rows } => rsx! {
            table { class: "patch-table",
                tbody {
                    for row in rows {
                        tr {
                            for cell in row {
                                td { {cell} }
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
