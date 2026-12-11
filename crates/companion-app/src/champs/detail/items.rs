//! The item rows of the page: the icon row (`itemIconRow`), the statistics
//! chip (`statTag`), the starting items and the completed items with the
//! published item tiers.

use companion_core::i18n::Lang;
use companion_core::rec_model::{HostView, IconPart, Img, OptionRow, Stat, TiersView};
use dioxus::prelude::*;
use serde_json::{json, Map, Value};

use super::{CardPaint, HideButton};
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::remount::Remount;
use crate::state::AppState;

/// An image of a view as a node of the web hooks' DOM builder.
pub fn img_json(img: &Img) -> Value {
    let mut attrs = Map::new();
    if let Some(cls) = &img.cls {
        attrs.insert("class".to_owned(), json!(cls));
    }
    if let Some(title) = &img.title {
        attrs.insert("title".to_owned(), json!(title));
    }
    attrs.insert("alt".to_owned(), json!(img.alt()));
    if let Some(src) = &img.src {
        attrs.insert("src".to_owned(), json!(src));
    }
    json!({ "tag": "img", "attrs": attrs, "text": null, "children": [] })
}

/// One image of a view as the shared fallback image.
#[component]
pub(crate) fn ViewImg(img: Img) -> Element {
    rsx! {
        FallbackImg {
            class: img.cls.clone().unwrap_or_default(),
            title: img.title.clone().unwrap_or_default(),
            primary: img.src.clone(),
        }
    }
}

/// `itemIconRow(ids, withArrow)`.
#[component]
pub(crate) fn IconRow(parts: Vec<IconPart>) -> Element {
    rsx! {
        div { class: "icon-row",
            for part in parts {
                match part {
                    IconPart::Arrow => rsx! { span { class: "arrow", "\u{2192}" } },
                    IconPart::Img(img) => rsx! { ViewImg { img } },
                    IconPart::Label { text, sr_only } => rsx! {
                        span { class: if sr_only { "item-acquisition sr-only" } else { "item-acquisition" }, "{text}" }
                    },
                }
            }
        }
    }
}

/// `statTag(r, opts)`: the rich chip wraps the win rate in `strong.stat-wr`.
#[component]
pub(crate) fn StatPaint(stat: Stat) -> Element {
    if stat.rich {
        if let Some(wr) = stat.wr.clone() {
            let tail = stat.tail();
            return rsx! {
                span { class: "stat",
                    strong { class: "stat-wr", "{wr}" }
                    if !tail.is_empty() { "{tail}" }
                }
            };
        }
        let text = stat.tail();
        return rsx! { span { class: "stat", "{text}" } };
    }
    let text = stat.text();
    rsx! { span { class: "stat", "{text}" } }
}

/// The win-rate/games pair of a statistics chip: each half only when the
/// view carries it.
#[component]
pub(crate) fn WrGames(wr: Option<String>, games: Option<String>) -> Element {
    rsx! {
        if let Some(wr) = wr {
            span { class: "wr", "{wr}" }
        }
        if let Some(games) = games {
            span { class: "games", "{games}" }
        }
    }
}

/// The lines of `renderItemOptions`.
#[component]
pub(crate) fn OptionRows(rows: Vec<OptionRow>) -> Element {
    rsx! {
        for row in rows {
            div { class: "item-line",
                IconRow { parts: row.icons.clone() }
                if let Some(stat) = row.stat.clone() {
                    StatPaint { stat }
                }
            }
        }
    }
}

/// The published item tiers below the completed items.
#[component]
fn Tiers(tiers: TiersView) -> Element {
    rsx! {
        h3 { "{tiers.heading}" }
        p { class: "settings-hint", "{tiers.hint}" }
        div { class: "rec-item-tiers-scroll", tabindex: "0", role: "region", "aria-label": "{tiers.aria}",
            for group in tiers.groups {
                div { class: "rec-item-tier-group",
                    div { class: "rec-item-tier-heading",
                        span { class: "tier-badge t-{group.tier}", "{group.badge}" }
                        span { class: "rec-item-tier-label sr-only", "{group.label}" }
                        span { class: "rec-item-tier-count", "{group.count}" }
                    }
                    div { class: "rec-item-tier-items",
                        for item in group.items {
                            div {
                                class: "item-line",
                                title: "{item.title}",
                                tabindex: "0",
                                role: "group",
                                "aria-label": "{item.title}",
                                IconRow { parts: item.icons.clone() }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The shell both item sections share: the section frame, its hide button,
/// the heading and the host div.
#[component]
fn ItemSection(
    elem: &'static str,
    heading_key: &'static str,
    div_id: &'static str,
    hidden: bool,
    lang: Lang,
    children: Element,
) -> Element {
    rsx! {
        section { class: "rec-section", "data-elem": elem, hidden,
            HideButton { elem, lang }
            h3 { "data-i18n": "{heading_key}", {i18n_ctx::tr(lang, heading_key).as_ref()} }
            div { id: div_id,
                {children}
            }
        }
    }
}

/// The starting items.
#[component]
pub(crate) fn StarterSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let hidden = page.applied.is_hidden("starter");
    let content = page.view.as_ref().map(|view| view.starter.clone());
    let generation = page.render_gen;
    drop(page);
    rsx! {
        ItemSection {
            elem: "starter",
            heading_key: "items.starting",
            div_id: "rec-starter",
            hidden,
            lang,
            match content {
                Some(HostView::Content(rows)) => rsx! {
                    Remount { epoch: generation,
                        OptionRows { rows }
                    }
                },
                Some(HostView::Card(card)) => rsx! { CardPaint { card, lang } },
                _ => rsx! {},
            }
        }
    }
}

/// The completed items and the published item tiers.
#[component]
pub(crate) fn CompletedSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let hidden = page.applied.is_hidden("completed");
    let content = page.view.as_ref().map(|view| view.completed.clone());
    let generation = page.render_gen;
    drop(page);
    rsx! {
        ItemSection {
            elem: "completed",
            heading_key: "items.completed",
            div_id: "rec-completed",
            hidden,
            lang,
            match content {
                Some(HostView::Content(completed)) => rsx! {
                    Remount { epoch: generation,
                        OptionRows { rows: completed.rows }
                    }
                    if let Some(tiers) = completed.tiers {
                        Remount { epoch: generation,
                            Tiers { tiers }
                        }
                    }
                },
                Some(HostView::Card(card)) => rsx! { CardPaint { card, lang } },
                _ => rsx! {},
            }
        }
    }
}
