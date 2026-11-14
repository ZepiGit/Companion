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
pub fn ViewImg(img: Img) -> Element {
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
pub fn IconRow(parts: Vec<IconPart>) -> Element {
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
pub fn StatPaint(stat: Stat) -> Element {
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

/// The lines of `renderItemOptions`.
#[component]
pub fn OptionRows(rows: Vec<OptionRow>) -> Element {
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

/// The starting items.
#[component]
pub fn StarterSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let hidden = page.applied.is_hidden("starter");
    let content = page.view.as_ref().map(|view| view.starter.clone());
    let data_state = page.sticky.data_state[1].clone();
    let generation = page.render_gen;
    drop(page);
    rsx! {
        section { class: "rec-section", "data-elem": "starter", hidden,
            HideButton { elem: "starter", lang }
            h3 { "data-i18n": "items.starting", {i18n_ctx::tr(lang, "items.starting").as_ref()} }
            div { id: "rec-starter", "data-data-state": data_state,
                match content {
                    Some(HostView::Content(rows)) => rsx! {
                        for generation in [generation] {
                            OptionRows { key: "{generation}", rows: rows.clone() }
                        }
                    },
                    Some(HostView::Card(card)) => rsx! { CardPaint { card, lang } },
                    _ => rsx! {},
                }
            }
        }
    }
}

/// The completed items and the published item tiers.
#[component]
pub fn CompletedSection(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let hidden = page.applied.is_hidden("completed");
    let content = page.view.as_ref().map(|view| view.completed.clone());
    let data_state = page.sticky.data_state[2].clone();
    let generation = page.render_gen;
    drop(page);
    rsx! {
        section { class: "rec-section", "data-elem": "completed", hidden,
            HideButton { elem: "completed", lang }
            h3 { "data-i18n": "items.completed", {i18n_ctx::tr(lang, "items.completed").as_ref()} }
            div { id: "rec-completed", "data-data-state": data_state,
                match content {
                    Some(HostView::Content(completed)) => rsx! {
                        for generation in [generation] {
                            OptionRows { key: "{generation}", rows: completed.rows.clone() }
                        }
                        if let Some(tiers) = completed.tiers.clone() {
                            for generation in [generation] {
                                Tiers { key: "{generation}", tiers: tiers.clone() }
                            }
                        }
                    },
                    Some(HostView::Card(card)) => rsx! { CardPaint { card, lang } },
                    _ => rsx! {},
                }
            }
        }
    }
}
