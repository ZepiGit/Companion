//! The next-buy card (`updateGoldTarget`): the target with its price, the
//! gold still missing and the progress bar (`transform: scaleX()`), the
//! component rows, the targets after it, and the runtime hosts of the
//! running game. The component and follow-up hosts remount only when their
//! rows change; the target's icon keeps a loaded image and gives a failed one
//! a fresh attempt (`setImgSrc`).

use std::cell::Cell;
use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::live_board::{Hosts, NextBuyView};
use dioxus::prelude::*;

use super::CardAction;
use crate::champs::detail::items::ViewImg;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::remount::Remount;

#[component]
pub(crate) fn NextBuyCard(
    view: NextBuyView,
    hosts: Hosts,
    lang: Lang,
    on_action: EventHandler<CardAction>,
) -> Element {
    rsx! {
        div { class: "live-card-title-row",
            h3 {
                span { "data-i18n": "live.nextBuy", {i18n_ctx::tr(lang, "live.nextBuy").as_ref()} }
                " "
                span { id: "live-build-tag", class: "tag", "{view.tag}" }
            }
            button {
                id: "next-skip",
                class: "mini",
                "data-i18n": "live.haveIt",
                title: i18n_ctx::tr(lang, "live.buy.skip").into_owned(),
                hidden: view.row_hidden,
                onclick: move |_| on_action.call(CardAction::Skip),
                {i18n_ctx::tr(lang, "live.haveIt").as_ref()}
            }
        }
        span { id: "live-champ", hidden: true, "{hosts.champ}" }
        span { id: "live-time", hidden: true, "{hosts.time}" }
        span { id: "live-gold", hidden: true, "{hosts.gold}" }
        if view.inventory_unknown {
            p { id: "next-inventory", {i18n_ctx::tr(lang, "live.buy.inventoryUnknown").as_ref()} }
        }
        div { class: "live-buy-target", id: "next-row", hidden: view.row_hidden,
            TargetIcon { src: view.icon.clone(), alt: view.icon_alt.clone(), sets: view.icon_sets }
            div { class: "live-buy-main",
                div { class: "live-buy-name-row",
                    strong { id: "next-name", "{view.name}" }
                    strong { id: "next-total", "{view.total}" }
                }
                div {
                    class: "live-gold-track",
                    hidden: view.track.is_none(),
                    "aria-hidden": if view.track.is_none() { Some("true") } else { None },
                    role: view.track.as_ref().map(|_| "progressbar"),
                    "aria-label": view.track.as_ref().map(|track| track.label.clone()),
                    "aria-valuemin": view.track.as_ref().map(|_| "0"),
                    "aria-valuemax": view.track.as_ref().map(|_| "100"),
                    "aria-valuenow": view.track.as_ref().map(|track| track.now.clone()),
                    span { id: "next-progress", style: view.progress.clone() }
                }
                span { id: "next-gold", class: "live-buy-missing", "data-unknown": view.track.is_none(), "{view.gold}" }
            }
        }
        if !view.alternatives.is_empty() {
            div { class: "live-alternatives", id: "next-alternatives",
                h3 { {i18n_ctx::tr(lang, "live.buy.alternatives").as_ref()} }
                for alt in &view.alternatives {
                    div { key: "{alt.item_id}", class: "live-component", role: "group", "aria-describedby": "{alt.reason_id}",
                        ViewImg { img: alt.img.clone() }
                        div { class: "component-copy",
                            div { class: "component-head",
                                span { class: "component-name", "{alt.name}" }
                                span { class: "component-missing", "{alt.detail}" }
                            }
                            span { id: "{alt.reason_id}", class: "component-reason", "{alt.reason}" }
                            details {
                                summary { {i18n_ctx::tr(lang, "live.buy.sources").as_ref()} }
                                p { "{alt.source}" }
                            }
                        }
                    }
                }
            }
        }
        div { class: "live-components", id: "next-components-wrap", hidden: view.components_hidden,
            div { class: "live-components-head",
                span { "data-i18n": "live.components", {i18n_ctx::tr(lang, "live.components").as_ref()} }
                span { id: "next-held", "{view.held}" }
            }
            div { id: "next-components", class: "live-component-row",
                Remount { epoch: view.components_epoch,
                    for row in view.components.clone() {
                        div { class: if row.affordable { "live-component affordable" } else { "live-component" },
                            ViewImg { img: row.img.clone() }
                            div { class: "component-copy",
                                div { class: "component-head",
                                    span { class: "component-name", "{row.name}" }
                                    span { class: "component-missing", "{row.text}" }
                                }
                                div {
                                    class: "component-gold-track",
                                    role: "progressbar",
                                    "aria-label": "{row.label}",
                                    "aria-valuemin": "0",
                                    "aria-valuemax": "100",
                                    "aria-valuenow": "{row.now}",
                                    span { style: "{row.width}" }
                                }
                            }
                        }
                    }
                }
            }
        }
        div { class: "live-then", id: "next-then-wrap", hidden: view.then_hidden,
            span { "data-i18n": "live.then", {i18n_ctx::tr(lang, "live.then").as_ref()} }
            div { id: "next-then", class: "live-then-items",
                Remount { epoch: view.then_epoch,
                    // The name stands next to its icon; a bare icon says nothing.
                    for img in view.then.clone() {
                        span { class: "live-then-item",
                            ViewImg { img: img.clone() }
                            if let Some(name) = img.title.as_deref() {
                                span { class: "live-then-name", "{name}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// What the target icon remembers between passes: whether its image failed
/// since the last set, the set count it saw and the element's epoch.
#[derive(Clone, Copy)]
struct IconState {
    failed: bool,
    sets: u64,
    epoch: u64,
}

/// `#next-icon`: every pass sets its source again. A loaded image stays; one
/// that failed starts over.
#[component]
fn TargetIcon(src: Option<String>, alt: String, sets: u64) -> Element {
    let seen = use_hook(|| {
        Rc::new(Cell::new(IconState {
            failed: false,
            sets: 0,
            epoch: 0,
        }))
    });
    let epoch = {
        let state = seen.get();
        if sets != state.sets {
            let epoch = if state.failed {
                state.epoch + 1
            } else {
                state.epoch
            };
            seen.set(IconState {
                failed: false,
                sets,
                epoch,
            });
            epoch
        } else {
            state.epoch
        }
    };
    let failed = {
        let seen = seen.clone();
        move |_| {
            let state = seen.get();
            seen.set(IconState {
                failed: true,
                ..state
            });
        }
    };
    let loaded = {
        let seen = seen.clone();
        move |_| {
            let state = seen.get();
            seen.set(IconState {
                failed: false,
                ..state
            });
        }
    };
    if sets == 0 {
        // The markup's image, before any target named a source.
        return rsx! {
            img { id: "next-icon", class: "live-buy-icon", alt: "" }
        };
    }
    rsx! {
        Remount { epoch,
            FallbackImg {
                id: Some("next-icon".to_owned()),
                class: "live-buy-icon".to_owned(),
                title: String::new(),
                alt: Some(alt.clone()),
                primary: src.clone(),
                on_error: Some(EventHandler::new(failed)),
                on_load: Some(EventHandler::new(loaded)),
            }
        }
    }
}
