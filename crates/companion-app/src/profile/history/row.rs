//! One match of the list (`matchRow`, `toggleMatchDetail` of
//! ui/profile-view.js): the row with its champion, queue, result, build,
//! stats and KDA, and — once opened — the detail panel under it. The row
//! numbers are `companion_core::profile_history::row`; this lays them out.
//!
//! A row with a game id is a button: Enter and Space open it, a click too.
//! The first open builds the panel and loads the detail; the panel then stays
//! and is only shown or hidden, so there is no second fetch. The open class
//! goes on both the row and the entry: the row carries the hover area, the
//! entry carries the caret rotation.

use companion_core::i18n::Lang;
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_history::row::{row_view, RowEnv};
use companion_core::profile_history::runes::{Mini, RunesPreview};
use companion_core::profile_history::Icon;
use dioxus::prelude::*;

use super::detail::MatchDetailPanel;
use super::spawn_detail;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::{now_ms, use_snapshot_assets};
use crate::state::AppState;

/// The DOM id of the detail panel of a game: the row names it in
/// `aria-controls`, the panel carries it as its `id`.
pub(crate) fn detail_panel_id(game_id: i64) -> String {
    format!("match-detail-{game_id}")
}

/// An image of the row: the catalog URL, with the retry of every image.
#[component]
pub(crate) fn IconImg(class: String, icon: Icon) -> Element {
    rsx! { FallbackImg { class, title: icon.title, primary: icon.url } }
}

/// `.match-runes`: the keystone with its name and the minis next to it; the
/// tooltip names every rune.
#[component]
fn RunesBox(preview: RunesPreview) -> Element {
    rsx! {
        div { class: "match-runes", title: preview.title.clone(),
            IconImg { class: "match-rune-key".to_owned(), icon: preview.keystone.clone() }
            div { class: "match-rune-copy",
                if let Some(name) = preview.name.clone() {
                    span { class: "match-rune-name", "{name}" }
                }
                div { class: "match-rune-minis",
                    for (index, mini) in preview.minis.iter().cloned().enumerate() {
                        match mini {
                            Mini::Rune { icon, secondary } => rsx! {
                                IconImg {
                                    key: "{index}",
                                    class: if secondary { "match-rune-mini sec".to_owned() } else { "match-rune-mini".to_owned() },
                                    icon,
                                }
                            },
                            Mini::Separator => rsx! { span { key: "{index}", class: "match-rune-sep" } },
                            Mini::Shard(icon) => rsx! {
                                IconImg { key: "{index}", class: "match-rune-shard".to_owned(), icon }
                            },
                        }
                    }
                }
            }
        }
    }
}

/// `.match-entry`: the row and its lazily built detail panel.
#[component]
pub(crate) fn MatchEntry(row: HistoryRow, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let view = {
        let env = RowEnv {
            assets: &assets,
            lang: lang.code(),
            now_ms: now_ms() as f64,
        };
        row_view(&row, &env, &t)
    };
    let mut open = use_signal(|| false);
    let mut built = use_signal(|| false);
    let game_id = view.game_id;
    let toggle = use_callback({
        let app = app.clone();
        move |()| {
            let Some(game_id) = game_id else {
                return;
            };
            if open() {
                open.set(false);
                return;
            }
            open.set(true);
            if built() {
                // Already built: showing it again avoids a double fetch.
                return;
            }
            built.set(true);
            let mut history = app.profile.history;
            let request = history.write().open_panel(game_id);
            if let Some(request) = request {
                spawn_detail(&app, game_id, request);
            }
        }
    });

    let state = view.state.class();
    let expandable = game_id.is_some();
    let is_open = open();
    let is_built = built();
    let entry_class = if is_open {
        format!("match-entry {state} open")
    } else {
        format!("match-entry {state}")
    };
    let row_class = format!(
        "match-row {state}{}{}",
        if expandable { " expandable" } else { "" },
        if is_open { " open" } else { "" }
    );
    let panel_id = game_id.map(detail_panel_id);
    let has_build = view.runes.is_some() || !view.spells.is_empty() || !view.items.is_empty();
    let chip = t("profile.detail.chip");
    rsx! {
        div { class: "{entry_class}",
            div {
                class: "{row_class}",
                tabindex: if expandable { Some("0") } else { None },
                role: if expandable { Some("button") } else { None },
                "aria-expanded": if expandable { Some(if is_open { "true" } else { "false" }) } else { None },
                "aria-controls": if is_built { panel_id.clone() } else { None },
                title: if expandable { Some(t(if is_open { "profile.detail.collapse" } else { "profile.detail.expand" })) } else { None },
                onclick: move |_| toggle.call(()),
                onkeydown: move |event| {
                    if event.data().is_auto_repeating() {
                        return;
                    }
                    let key = event.key();
                    if key == Key::Enter || key == Key::Character(" ".to_owned()) {
                        event.prevent_default();
                        toggle.call(());
                    }
                },
                div { class: "match-champbox",
                    IconImg { class: "match-champ".to_owned(), icon: view.champion.clone() }
                    if let Some(level) = view.level.clone() {
                        span { class: "match-level", "{level}" }
                    }
                }
                div { class: "match-meta",
                    span { class: "match-queue", "{view.queue}" }
                    span { class: "match-result", "{view.result}" }
                    span { class: "match-time", "{view.time}" }
                    if let Some(lane) = view.lane.clone() {
                        span { class: "match-lane", "{lane}" }
                    }
                    if !view.badges.is_empty() {
                        div { class: "match-badges",
                            for badge in view.badges.iter() {
                                span { key: "{badge.key}", class: "match-badge", "{badge.text}" }
                            }
                        }
                    }
                }
                if has_build {
                    div { class: "match-build",
                        if let Some(preview) = view.runes.clone() {
                            RunesBox { preview }
                        }
                        if !view.spells.is_empty() {
                            div { class: "match-spells",
                                for (index, icon) in view.spells.iter().cloned().enumerate() {
                                    IconImg { key: "{index}", class: "detail-spell".to_owned(), icon }
                                }
                            }
                        }
                        if !view.items.is_empty() {
                            div { class: "match-items",
                                for (index, icon) in view.items.iter().cloned().enumerate() {
                                    IconImg { key: "{index}", class: "detail-item".to_owned(), icon }
                                }
                            }
                        }
                    }
                }
                div { class: "match-stats",
                    for (index, stat) in view.stats.iter().enumerate() {
                        span { key: "{index}", class: "{stat.class}", "{stat.text}" }
                    }
                }
                div { class: "match-kdabox",
                    div { class: "match-kda",
                        span { class: "kda-k", "{view.kda[0]}" }
                        span { class: "kda-sep", "/" }
                        span { class: "kda-d", "{view.kda[1]}" }
                        span { class: "kda-sep", "/" }
                        span { class: "kda-a", "{view.kda[2]}" }
                    }
                    div { class: "match-ratio", "{view.ratio}" }
                    if expandable {
                        // The caret sits inside the KDA track (the last grid
                        // track): as its own grid child it would open a sixth
                        // column and break the five-column grid.
                        span { class: "match-caret", "aria-hidden": "true",
                            span { class: "match-chevron", "\u{25be}" }
                            " {chip}"
                        }
                    }
                }
            }
            if is_built {
                if let Some(game_id) = game_id {
                    MatchDetailPanel { row: row.clone(), game_id, hidden: !is_open, lang }
                }
            }
        }
    }
}
