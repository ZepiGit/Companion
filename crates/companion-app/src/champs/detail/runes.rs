//! The rune area (`renderRunesInto`): the page tabs in the section header and
//! the shown page — the full board of each tree or the compact row of the
//! chosen runes, the secondary tree and the stat shards in one column.

use companion_core::i18n::Lang;
use companion_core::rec_model::{RuneColumn, RunePageView, RuneTab};
use dioxus::prelude::*;

use super::items::ViewImg;
use super::HideButton;
use crate::i18n_ctx;
use crate::state::AppState;

#[component]
pub fn RunesSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let detail = state.data.champs.detail.clone();
    let page = detail.page.read();
    let hidden = page.applied.is_hidden("runes");
    let runes = page.view.as_ref().map(|view| view.runes.clone());
    let generation = page.render_gen;
    drop(page);
    let (tabs, shown, current, builds) = match runes {
        Some(runes) => (runes.tabs, runes.shown, runes.page, runes.builds),
        None => (None, 0, None, 0),
    };
    rsx! {
        section { class: "rec-section", id: "sec-runes", "data-elem": "runes", hidden,
            HideButton { elem: "runes", lang }
            div { class: "rec-head",
                h3 { "data-i18n": "rec.runes", {i18n_ctx::tr(lang, "rec.runes").as_ref()} }
                span { id: "rec-rune-head", class: "rune-head-slot",
                    if let Some(tabs) = tabs {
                        for generation in [generation] {
                            RuneTabs { key: "{generation}", tabs: tabs.clone(), shown }
                        }
                    }
                }
            }
            div { id: "rec-runes",
                if let Some(current) = current {
                    // Each shown page is a new board, like `show(idx)` builds it.
                    for build in [(generation, builds)] {
                        RunePage { key: "{build.0}-{build.1}", page: current.clone() }
                    }
                }
            }
        }
    }
}

#[component]
fn RuneTabs(tabs: Vec<RuneTab>, shown: usize) -> Element {
    let state = use_context::<AppState>();
    let detail = state.data.champs.detail.clone();
    rsx! {
        div { class: "rune-combos",
            for (index , tab) in tabs.into_iter().enumerate() {
                button {
                    class: if index == shown { "loadout-keychip active" } else { "loadout-keychip" },
                    "type": "button",
                    "aria-pressed": if index == shown { "true" } else { "false" },
                    onclick: {
                        let detail = detail.clone();
                        let state = state.clone();
                        move |_| {
                            // The page is built with the catalog of the click.
                            let assets = state.data.static_data.state.peek().assets();
                            let mut page = detail.page;
                            let mut page = page.write();
                            if let Some(view) = page.view.as_mut() {
                                view.runes.show(&assets, index);
                            }
                        }
                    },
                    if let Some(icon) = tab.icon.clone() {
                        ViewImg { img: icon }
                    }
                    if tab.wr.is_some() || tab.games.is_some() {
                        div { class: "k-col",
                            if let Some(wr) = tab.wr.clone() {
                                span { class: "wr", "{wr}" }
                            }
                            if let Some(games) = tab.games.clone() {
                                span { class: "games", "{games}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One built rune page.
#[component]
pub fn RunePage(page: RunePageView) -> Element {
    rsx! {
        div { class: "rune-page blitz",
            div { class: "rune-page-grid",
                for column in page.columns {
                    Column { column }
                }
            }
        }
    }
}

#[component]
fn Column(column: RuneColumn) -> Element {
    match column {
        RuneColumn::Board(board) => {
            let style = board.tint.map(|tint| format!("--tree-tint: {tint};"));
            rsx! {
                div {
                    class: if board.primary { "rune-board primary" } else { "rune-board secondary" },
                    style,
                    if !board.paths.is_empty() {
                        div { class: "rune-paths",
                            for img in board.paths.clone() {
                                ViewImg { img }
                            }
                        }
                    }
                    div { class: "rune-board-name", "{board.name}" }
                    for slot in board.slots.clone() {
                        div { class: if slot.keystone { "rune-slot keystone" } else { "rune-slot" },
                            for option in slot.options {
                                span { class: if option.selected { "rune-option is-selected" } else { "rune-option" },
                                    ViewImg { img: option.img.clone() }
                                    if option.selected {
                                        span { class: "rune-selected-mark", "aria-hidden": "true", "\u{2713}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        RuneColumn::Compact {
            primary,
            keystone,
            row,
        } => rsx! {
            div { class: if primary { "rune-tree primary" } else { "rune-tree secondary" },
                if let Some(keystone) = keystone {
                    ViewImg { img: keystone }
                }
                div { class: "rune-row",
                    for img in row {
                        ViewImg { img }
                    }
                }
            }
        },
        RuneColumn::Stack { children } => rsx! {
            div { class: "rune-secondary-stack",
                for child in children {
                    Column { column: child }
                }
            }
        },
        RuneColumn::Shards { rows } => rsx! {
            div { class: "rune-shards",
                for row in rows {
                    div { class: "rune-shard-row",
                        for option in row {
                            span { class: if option.selected { "rune-shard-option is-selected" } else { "rune-shard-option" },
                                if let Some(img) = option.img.clone() {
                                    ViewImg { img }
                                }
                                if let Some(dot) = option.dot.clone() {
                                    span { class: if option.selected { "shard-dot on" } else { "shard-dot" }, "{dot}" }
                                }
                                if option.selected {
                                    span { class: "rune-selected-mark", "aria-hidden": "true", "\u{2713}" }
                                }
                            }
                        }
                    }
                }
            }
        },
    }
}
