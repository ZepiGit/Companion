//! The edited champion's builds: the chips, the tag row and the numbered
//! build order with its gold total, include checkboxes, target mode and
//! ordering by mouse (drag and drop) and keyboard (arrow buttons and
//! Alt+Up/Down on a focused row).

use companion_core::builds_model::{
    chip_views, grouped_number, row_views, tag_chips, total_label, BuildAction, ChipView, RowState,
    RowView, StepDirection,
};
use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use dioxus::core::spawn_forever;
use dioxus::html::Key;
use dioxus::prelude::*;
use serde_json::Value;

use super::{prompt, BuildsCtx};
use crate::data::builds as store_builds;
use crate::i18n_ctx;
use crate::image::FallbackImg;

/// The build chips of the champion: a click activates, the star marks the
/// favorite the live tab uses.
#[component]
pub fn BuildChips() -> Element {
    let ctx = use_context::<BuildsCtx>();
    let lang = ctx.lang();
    let chips = chip_views(&ctx.list());
    rsx! {
        div { class: "build-chips", id: "build-chips",
            for chip in chips {
                Chip { key: "{chip.index}", chip: chip.clone(), lang }
            }
        }
    }
}

#[component]
fn Chip(chip: ChipView, lang: Lang) -> Element {
    let ctx = use_context::<BuildsCtx>();
    let select_ctx = ctx.clone();
    let star_ctx = ctx.clone();
    let index = chip.index;
    let mut class = String::from("chip");
    if chip.active {
        class.push_str(" active");
    }
    if chip.fav {
        class.push_str(" fav");
    }
    let star_title = i18n_ctx::tr(
        lang,
        if chip.fav {
            "builds.favTitleOn"
        } else {
            "builds.favTitleOff"
        },
    )
    .into_owned();
    let saved_version = chip
        .patch
        .as_ref()
        .map(|patch| i18n_ctx::tr(lang, "builds.savedVersion").replace("{patch}", patch));
    rsx! {
        button {
            class: "{class}",
            onclick: move |_| {
                if let Some(champion) = select_ctx.champion_id() {
                    select_ctx.dispatch(BuildAction::Select { champion, index });
                }
            },
            // The star sits inside the chip; its click must not select the
            // chip as well.
            span {
                class: if chip.fav { "chip-fav on" } else { "chip-fav" },
                title: "{star_title}",
                onclick: move |event| {
                    event.stop_propagation();
                    event.prevent_default();
                    if let Some(champion) = star_ctx.champion_id() {
                        star_ctx.dispatch(BuildAction::ToggleFavorite { champion, index });
                    }
                },
                "\u{2605}"
            }
            span { class: "chip-name", "{chip.name}" }
            if chip.fav {
                span { class: "chip-fav-badge", {i18n_ctx::tr(lang, "builds.favBadge").as_ref()} }
            }
            span { class: "chip-count", "{chip.count}" }
            span { class: "chip-src", {i18n_ctx::tr(lang, chip.source_key).as_ref()} }
            if let Some(text) = saved_version {
                span { class: "tag", "{text}" }
            }
            for tag in chip.tags.iter() {
                span { class: "chip-tag", "{tag}" }
            }
            if chip.more_tags > 0 {
                span { class: "chip-tag", "+{chip.more_tags}" }
            }
        }
    }
}

/// The tag row of the active build.
#[component]
pub fn TagRow() -> Element {
    let ctx = use_context::<BuildsCtx>();
    let list = ctx.list();
    let chips = tag_chips(list.active_build());
    rsx! {
        div { class: "build-tags", id: "build-tags",
            for chip in chips {
                {
                    let ctx = ctx.clone();
                    let mut class = String::from("tag-chip");
                    if chip.on {
                        class.push_str(" on");
                    }
                    if chip.custom {
                        class.push_str(" custom");
                    }
                    if chip.add {
                        class.push_str(" add");
                    }
                    let tag = chip.tag.clone();
                    let add = chip.add;
                    rsx! {
                        button {
                            key: "{chip.text}",
                            class: "{class}",
                            title: "{chip.title}",
                            onclick: move |_| {
                                let ctx = ctx.clone();
                                let tag = tag.clone();
                                if !add {
                                    if let Some(champion) = ctx.champion_id() {
                                        ctx.dispatch(BuildAction::ToggleTag { champion, tag, add_only: false });
                                    }
                                    return;
                                }
                                // A custom tag is asked for by prompt and only ever added.
                                spawn(async move {
                                    let message = i18n_ctx::tr(ctx.lang(), "builds.tagPrompt").into_owned();
                                    let Some(answer) = prompt(&message, "").await else { return };
                                    let tag = answer.trim().to_owned();
                                    if tag.is_empty() {
                                        return;
                                    }
                                    if let Some(champion) = ctx.champion_id() {
                                        ctx.dispatch(BuildAction::ToggleTag { champion, tag, add_only: true });
                                    }
                                });
                            },
                            "{chip.text}"
                        }
                    }
                }
            }
        }
    }
}

/// Records a clicked item as the manual gold target and switches the target
/// mode (`setManualTarget`).
fn set_manual_target(ctx: &BuildsCtx, id: i64) {
    ctx.state.with_store(|store| {
        store_builds::set_flex_target(store, Some(id));
        store.set_item(PrefKeys::TARGET_MODE_V1, "manual");
    });
}

/// The numbered build order, the gold total and the target mode.
#[component]
pub fn BuildOrder() -> Element {
    let ctx = use_context::<BuildsCtx>();
    let lang = ctx.lang();
    let db = ctx.db.read().clone();
    let item_ctx = ctx.item_context();
    let list = ctx.list();
    let entry = list.active_build().cloned();
    let owned = ctx.state.owned_items();
    let skips: Vec<i64> = store_builds::current_skips(&ctx.state)
        .iter()
        .filter_map(Value::as_i64)
        .collect();
    let mode_manual = {
        let prefs = ctx.state.prefs();
        let prefs = prefs.read();
        prefs.get(PrefKeys::TARGET_MODE_V1) == Some("manual")
    };
    let manual_target = mode_manual
        .then(|| store_builds::current_flex_target(&ctx.state))
        .flatten()
        .and_then(|value| value.as_i64());

    let rows = match (&db, &entry) {
        (Some(db), Some(entry)) => {
            row_views(&db.0, &item_ctx, entry, &owned, &skips, manual_target)
        }
        _ => Vec::new(),
    };
    // The footer is only recomputed once the table is there; before that it
    // keeps its dash like the old page.
    let total = match &db {
        Some(db) => total_label(&db.0, &item_ctx, entry.as_ref(), lang),
        None => "\u{2013}".to_owned(),
    };

    let dragging = use_signal(|| None::<usize>);
    let drop_target = use_signal(|| None::<usize>);
    let build_mode = ctx.clone();
    let manual_mode = ctx.clone();
    rsx! {
        ol { id: "build-list",
            for row in rows {
                {
                    let icon = {
                        let assets = ctx.assets.read();
                        assets.0.icon_url(row.id).or_else(|| assets.0.item_icon_url(row.id))
                    };
                    rsx! {
                        BuildRow { key: "{row.position}", row: row.clone(), icon, lang, dragging, drop_target }
                    }
                }
            }
        }
        div { class: "build-total-row",
            span { "data-i18n": "builds.total", {i18n_ctx::tr(lang, "builds.total").as_ref()} }
            strong { id: "build-gold-total", "{total}" }
        }
        div { class: "mode-row",
            label {
                input {
                    "type": "radio",
                    name: "tmode",
                    value: "build",
                    checked: !mode_manual,
                    onchange: move |_| {
                        build_mode.state.with_store(|store| {
                            store.set_item(PrefKeys::TARGET_MODE_V1, "build");
                            store_builds::set_flex_target(store, None);
                        });
                    },
                }
                " "
                span { "data-i18n": "builds.modeBuild", {i18n_ctx::tr(lang, "builds.modeBuild").as_ref()} }
            }
            label {
                input {
                    "type": "radio",
                    name: "tmode",
                    value: "manual",
                    checked: mode_manual,
                    onchange: move |_| {
                        manual_mode.state.with_store(|store| {
                            store.set_item(PrefKeys::TARGET_MODE_V1, "manual");
                        });
                    },
                }
                " "
                span { "data-i18n": "builds.modeManual", {i18n_ctx::tr(lang, "builds.modeManual").as_ref()} }
            }
        }
    }
}

/// One row of the build order.
#[component]
fn BuildRow(
    row: RowView,
    icon: Option<String>,
    lang: Lang,
    dragging: Signal<Option<usize>>,
    drop_target: Signal<Option<usize>>,
) -> Element {
    let ctx = use_context::<BuildsCtx>();
    let mut dragging = dragging;
    let mut drop_target = drop_target;
    let position = row.position;
    let id = row.id;
    let unavailable = i18n_ctx::tr(lang, "builds.itemUnavailable").into_owned();

    let mut class = String::new();
    let mut add = |name: &str| {
        if !class.is_empty() {
            class.push(' ');
        }
        class.push_str(name);
    };
    if !row.available {
        add("item-unavailable");
    }
    if row.target {
        add("target");
    }
    match row.state {
        RowState::Off => add("off"),
        RowState::Owned => add("owned"),
        RowState::Next => add("next"),
        RowState::Open => {}
    }
    if *dragging.read() == Some(position) {
        add("dragging");
    }
    if *drop_target.read() == Some(position) {
        add("drop-target");
    }

    let pick_title = |key: &str| {
        if row.available {
            i18n_ctx::tr(lang, key).into_owned()
        } else {
            unavailable.clone()
        }
    };
    let checkbox_title = pick_title("builds.includeItem");
    let name_title = pick_title("builds.setTarget");

    let drop_ctx = ctx.clone();
    let key_ctx = ctx.clone();
    let up_ctx = ctx.clone();
    let down_ctx = ctx.clone();
    let remove_ctx = ctx.clone();
    let toggle_ctx = ctx.clone();
    let target_ctx = ctx.clone();
    let available = row.available;

    rsx! {
        li {
            // No state, no class attribute, like the old row.
            class: if class.is_empty() { None } else { Some(class.clone()) },
            draggable: "true",
            "data-index": "{position}",
            title: if row.available { None } else { Some(unavailable.clone()) },
            ondragstart: move |_| dragging.set(Some(position)),
            ondragend: move |_| dragging.set(None),
            ondragover: move |event| {
                event.prevent_default();
                drop_target.set(Some(position));
            },
            ondragleave: move |_| drop_target.set(None),
            ondrop: move |event| {
                event.prevent_default();
                drop_target.set(None);
                let from = dragging.peek().as_ref().copied();
                dragging.set(None);
                if let (Some(from), Some(champion)) = (from, drop_ctx.champion_id()) {
                    if from != position {
                        drop_ctx.dispatch(BuildAction::Move { champion, from, to: position });
                    }
                }
            },
            // Alt+Up and Alt+Down on a focused row move it, so the order is
            // reachable without the pointer (the arrow buttons only show on
            // hover). The focus follows the item to its new position.
            onkeydown: move |event| {
                let direction = match event.key() {
                    Key::ArrowUp if event.modifiers().alt() => StepDirection::Up,
                    Key::ArrowDown if event.modifiers().alt() => StepDirection::Down,
                    _ => return,
                };
                event.prevent_default();
                let Some(champion) = key_ctx.champion_id() else { return };
                let target = match direction {
                    StepDirection::Up => position.saturating_sub(1),
                    StepDirection::Down => position + 1,
                };
                key_ctx.dispatch(BuildAction::Step { champion, position, direction });
                spawn_forever(async move {
                    let _ = dioxus::document::eval(&format!(
                        "requestAnimationFrame(() => document.querySelector('#build-list li[data-index=\"{target}\"] input[type=checkbox]')?.focus());"
                    ))
                    .await;
                });
            },
            span { class: "build-drag-handle", title: i18n_ctx::tr(lang, "builds.modeBuild").into_owned(), "\u{22ee}\u{22ee}" }
            span { class: "build-idx", "{position + 1}" }
            input {
                "type": "checkbox",
                checked: row.state != RowState::Off,
                disabled: !row.available,
                title: "{checkbox_title}",
                onchange: move |_| {
                    if let Some(champion) = toggle_ctx.champion_id() {
                        toggle_ctx.dispatch(BuildAction::ToggleItem { champion, position });
                    }
                },
            }
            if let Some(icon) = icon.clone() {
                FallbackImg { class: "li-icon".to_owned(), title: String::new(), primary: Some(icon) }
            }
            span {
                class: "item-name",
                title: "{name_title}",
                onclick: move |_| {
                    if available {
                        set_manual_target(&target_ctx, id);
                    }
                },
                "{row.name}"
            }
            if !row.available {
                span { class: "item-acquisition", "{unavailable}" }
            }
            if let Some(gold) = row.gold {
                span { class: "build-gold", "{grouped_number(gold, lang)} g" }
            }
            if row.target {
                span { class: "badge", {i18n_ctx::tr(lang, "builds.target").as_ref()} }
            }
            button {
                class: "move",
                title: "Nach oben",
                onclick: move |_| {
                    if let Some(champion) = up_ctx.champion_id() {
                        up_ctx.dispatch(BuildAction::Step { champion, position, direction: StepDirection::Up });
                    }
                },
                "\u{2191}"
            }
            button {
                class: "move",
                title: "Nach unten",
                onclick: move |_| {
                    if let Some(champion) = down_ctx.champion_id() {
                        down_ctx.dispatch(BuildAction::Step { champion, position, direction: StepDirection::Down });
                    }
                },
                "\u{2193}"
            }
            button {
                class: "remove",
                title: "Aus dem Build entfernen",
                onclick: move |_| {
                    if let Some(champion) = remove_ctx.champion_id() {
                        remove_ctx.dispatch(BuildAction::Remove { champion, position });
                    }
                },
                "\u{00d7}"
            }
        }
    }
}
