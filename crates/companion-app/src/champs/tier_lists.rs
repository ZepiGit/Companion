//! The tier lists (`#ov-tiers-host`): the queue and role rows, the search, and
//! the table with its expand toggle, over the load chain of
//! `TierListState` (one cache per selection, a sequence number per fetch).
//! The data origin line and the stale marker under the header stay as the old
//! list shows them.

use std::collections::BTreeMap;

use companion_core::champs_model::{
    replace_tokens, tier_meta_keys, tier_open_position, tier_role_disabled, tier_source_note,
    tier_table, TierQueue, TierRole, TierShown,
};
use companion_core::i18n::Lang;
use companion_core::shell::{Mode, TabId};
use dioxus::html::Key;
use dioxus::prelude::*;

use super::{focus_selector, select_champion, ChampsCtx, GameImg};
use crate::data::static_data::CatalogState;
use crate::i18n_ctx;
use crate::state::AppState;
use crate::state_card::StateCard;

/// One drawn row.
#[derive(Debug, Clone, PartialEq)]
pub struct RowProps {
    pub champion_id: i64,
    pub tier: String,
    pub name: String,
    pub icon: Option<String>,
    pub win_rate: String,
    pub pick_rate: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToggleProps {
    pub label: String,
    pub expanded: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableProps {
    pub meta: String,
    pub note: Option<String>,
    pub rows: Vec<RowProps>,
    pub toggle: Option<ToggleProps>,
    /// The position a click on a row selects (`tier_open_position`).
    pub open_position: String,
}

/// What the list container shows.
#[derive(Debug, Clone, PartialEq)]
pub enum TierScreen {
    /// Nothing was requested yet.
    Idle,
    Loading,
    Failed,
    /// A list without a single entry for the search.
    Empty,
    Table(TableProps),
}

/// The screen of the tier list for a load state: the three state cards, the
/// empty search result, or the table with its source line.
pub fn screen_of(
    state: &companion_core::champs_model::TierListState<companion_ipc::TierListPayload>,
    meta_state: Option<&CatalogState<companion_core::assets_url::StaticMeta>>,
    ctx: &ChampsCtx,
    query: &str,
    lang: Lang,
) -> TierScreen {
    // Whether the attempt loads, failed or succeeded is the state's business:
    // it holds the meta half of the attempt itself, so a meta result of another
    // load never changes what it shows.
    let payload = match state.shown() {
        TierShown::Idle => return TierScreen::Idle,
        TierShown::Loading => return TierScreen::Loading,
        TierShown::Failed(_) => return TierScreen::Failed,
        TierShown::Ready(payload) => payload,
    };
    // A finished list still draws its names from the catalog the shell holds,
    // and the shell drops that catalog while a later meta load runs or after
    // it failed. Without names there are no rows: the list waits for the load,
    // and the error card, whose retry restarts it, stands in for a failed one.
    match meta_state {
        Some(CatalogState::Loading) => return TierScreen::Loading,
        Some(CatalogState::Error(_)) => return TierScreen::Failed,
        _ => {}
    }
    let names: BTreeMap<i64, String> = ctx
        .champs
        .read()
        .iter()
        .map(|champ| (champ.id, champ.name.clone()))
        .collect();
    let name_of = |id: i64| names.get(&id).cloned();
    let table = tier_table(&payload.to_rows(), query, &name_of, state.expanded());
    if table.total == 0 {
        return TierScreen::Empty;
    }
    let keys = tier_meta_keys(payload.queue.as_deref(), payload.position.as_deref());
    let mode = i18n_ctx::tr(lang, &keys.mode_key).into_owned();
    let role =
        i18n_ctx::tr(lang, keys.role_key.as_deref().unwrap_or("tiers.allModes")).into_owned();
    let meta = replace_tokens(
        &i18n_ctx::tr(lang, "tiers.source"),
        &[("mode", &mode), ("role", &role)],
    );
    let note = tier_source_note(
        payload.patch.as_deref(),
        payload.region.as_deref(),
        payload.tier.as_deref(),
        payload.stale.copied() == Some(true),
        &i18n_ctx::tr(lang, "rec.metaStale"),
    );
    let open_title = i18n_ctx::tr(lang, "tiers.openChampion").into_owned();
    let rows = table
        .rows
        .iter()
        .map(|row| RowProps {
            champion_id: row.champion_id,
            tier: row.tier.clone(),
            name: row.name.clone(),
            icon: ctx.icon_of(row.champion_id),
            win_rate: row.win_rate.clone(),
            pick_rate: row.pick_rate.clone(),
            title: replace_tokens(&open_title, &[("champion", row.name.as_str())]),
        })
        .collect();
    let toggle = table.collapsible().then(|| {
        let key = if state.expanded() {
            "tiers.collapse"
        } else {
            "tiers.expand"
        };
        ToggleProps {
            label: i18n_ctx::tr(lang, key).replacen("{n}", &table.total.to_string(), 1),
            expanded: state.expanded(),
        }
    });
    TierScreen::Table(TableProps {
        meta,
        note,
        rows,
        toggle,
        open_position: tier_open_position(payload.queue.as_deref(), payload.position.as_deref()),
    })
}

#[component]
pub fn TierLists() -> Element {
    let state = use_context::<AppState>();
    let ctx = use_context::<ChampsCtx>();
    let champs = state.data.champs.clone();
    let lang = state.lang();
    let mode = state.mode();

    let queue = *champs.tier_queue.read();
    let role = *champs.tier_role.read();
    let search = champs.tier_search.read().clone();
    let screen = {
        let tier = champs.tier.read();
        let static_state = state.data.static_data.state.read();
        screen_of(&tier, Some(&static_state.meta), &ctx, &search, lang)
    };

    let queue_options: Vec<SegOption> = TierQueue::ALL
        .iter()
        .map(|queue| SegOption {
            value: queue.as_str(),
            label_key: queue.label_key(),
            icon: Some(*queue),
        })
        .collect();
    let role_options: Vec<SegOption> = TierRole::ALL
        .iter()
        .map(|role| SegOption {
            value: role.as_str(),
            label_key: role.label_key(),
            icon: None,
        })
        .collect();
    let role_disabled = tier_role_disabled(queue);
    let role_title = i18n_ctx::tr(
        lang,
        if role_disabled {
            "tiers.roleUnavailable"
        } else {
            "tiers.roleLabel"
        },
    )
    .into_owned();

    let queue_champs = champs.clone();
    let queue_state = state.clone();
    let role_champs = champs.clone();
    let role_state = state.clone();
    let retry_champs = champs.clone();
    let retry_state = state.clone();
    let toggle_champs = champs.clone();
    let search_champs = champs.clone();
    let open_state = state.clone();
    let open_ctx = ctx;
    let mut open_pos = champs.rec_pos;
    rsx! {
        div { id: "ov-tiers-host", hidden: mode == Mode::Mayhem,
            div { class: "rec-head",
                h2 { "data-i18n": "tiers.title", {i18n_ctx::tr(lang, "tiers.title").as_ref()} }
            }
            div {
                class: "tier-toolbar",
                style: "display: flex; gap: 8px; margin-bottom: 16px; flex-wrap: wrap; align-items: center;",
                SegRow {
                    id: "tier-queue-row".to_owned(),
                    aria_label_key: "tiers.queueLabel".to_owned(),
                    options: queue_options,
                    value: queue.as_str().to_owned(),
                    disabled: false,
                    title: None,
                    lang,
                    on_select: move |value: String| {
                        let Some(next) = TierQueue::from_wire(&value) else { return };
                        let mut tier_queue = queue_champs.tier_queue;
                        tier_queue.set(next);
                        queue_champs.load_tier_list(&queue_state, false);
                    },
                }
                SegRow {
                    id: "tier-role-row".to_owned(),
                    aria_label_key: "tiers.roleLabel".to_owned(),
                    options: role_options,
                    value: role.as_str().to_owned(),
                    disabled: role_disabled,
                    title: Some(role_title),
                    lang,
                    on_select: move |value: String| {
                        let Some(next) = TierRole::from_wire(&value) else { return };
                        let mut tier_role = role_champs.tier_role;
                        tier_role.set(next);
                        if !tier_role_disabled(*role_champs.tier_queue.peek()) {
                            role_champs.load_tier_list(&role_state, false);
                        }
                    },
                }
                div { class: "search-box search-box-grow",
                    input {
                        class: "view-search-input",
                        "type": "text",
                        id: "tier-search",
                        placeholder: "{i18n_ctx::tr(lang, \"tiers.search\")}",
                        aria_label: "{i18n_ctx::tr(lang, \"tiers.search\")}",
                        "data-i18n-ph": "tiers.search",
                        "data-i18n-aria": "tiers.search",
                        value: "{search}",
                        oninput: move |event| {
                            let mut tier_search = search_champs.tier_search;
                            tier_search.set(event.value());
                            // A search edit collapses the list and paints the
                            // container again from the data it holds.
                            let mut tier = search_champs.tier;
                            tier.write().search_edited();
                        },
                    }
                }
            }
            TierListBody {
                screen,
                lang,
                on_retry: move |_| retry_champs.retry_tier_list(&retry_state),
                on_toggle: move |_| {
                    let mut tier = toggle_champs.tier;
                    tier.write().toggle_expanded();
                    focus_selector("#tier-list-container .tier-list-toggle");
                },
                on_open: move |(id, position): (i64, String)| {
                    // `setRecPos(pos, false)`, `selectChampion`, `switchTab`.
                    open_pos.set(position);
                    let champion = open_ctx.champs.peek().iter().find(|champ| champ.id == id).cloned();
                    if let Some(champion) = champion {
                        select_champion(&open_state, &champion);
                    }
                    open_state.switch_tab(TabId::Recs);
                },
            }
        }
    }
}

/// The list container: the state cards or the table. The container is a live
/// region; a state card carries its own role, so the container drops its own
/// while a card shows.
#[component]
pub fn TierListBody(
    screen: TierScreen,
    lang: Lang,
    on_retry: EventHandler<()>,
    on_toggle: EventHandler<()>,
    on_open: EventHandler<(i64, String)>,
) -> Element {
    let (role, label) = match &screen {
        TierScreen::Idle => (Some("status"), None),
        TierScreen::Table(_) => (
            Some("region"),
            Some(i18n_ctx::tr(lang, "tiers.title").into_owned()),
        ),
        _ => (None, None),
    };
    rsx! {
        div {
            id: "tier-list-container",
            role,
            aria_label: label,
            "aria-live": "polite",
            "aria-atomic": "true",
            match screen {
                TierScreen::Idle => rsx! {},
                TierScreen::Loading => rsx! {
                    StateCard { kind: "loading".to_owned(), title_key: "state.loading".to_owned(), body_key: Some("tiers.loading".to_owned()), lang }
                },
                TierScreen::Failed => rsx! {
                    StateCard {
                        kind: "error".to_owned(),
                        title_key: "state.error".to_owned(),
                        body_key: Some("tiers.failed".to_owned()),
                        action_label_key: Some("state.retry".to_owned()),
                        on_action: Some(Callback::new(move |_| on_retry.call(()))),
                        lang,
                    }
                },
                TierScreen::Empty => rsx! {
                    StateCard { kind: "nodata".to_owned(), title_key: "state.nodata".to_owned(), body_key: Some("tiers.empty".to_owned()), lang }
                },
                TierScreen::Table(table) => rsx! {
                    TierTableView { table, lang, on_toggle, on_open }
                },
            }
        }
    }
}

#[component]
fn TierTableView(
    table: TableProps,
    lang: Lang,
    on_toggle: EventHandler<()>,
    on_open: EventHandler<(i64, String)>,
) -> Element {
    let TableProps {
        meta,
        note,
        rows,
        toggle,
        open_position,
    } = table;
    rsx! {
        div { class: "tier-list-meta",
            "{meta}"
            if let Some(note) = note {
                div { class: "data-source-note", "{note}" }
            }
        }
        table { class: "tier-table",
            thead {
                tr {
                    th { class: "tier-table-col-tier", {i18n_ctx::tr(lang, "tiers.col.tier").as_ref()} }
                    th { {i18n_ctx::tr(lang, "tiers.col.champion").as_ref()} }
                    th { class: "tier-table-num", {i18n_ctx::tr(lang, "tiers.col.wr").as_ref()} }
                    th { class: "tier-table-num", {i18n_ctx::tr(lang, "tiers.col.pick").as_ref()} }
                }
            }
            tbody {
                for row in rows {
                    {
                        let id = row.champion_id;
                        let (click_pos, key_pos) = (open_position.clone(), open_position.clone());
                        rsx! {
                            tr {
                                key: "{row.champion_id}",
                                class: "tier-table-row",
                                tabindex: 0,
                                role: "button",
                                title: "{row.title}",
                                onclick: move |_| on_open.call((id, click_pos.clone())),
                                onkeydown: move |event| {
                                    let key = event.key();
                                    if key == Key::Enter || key == Key::Character(" ".to_owned()) {
                                        event.prevent_default();
                                        on_open.call((id, key_pos.clone()));
                                    }
                                },
                                td { class: "tier-label tier-{row.tier}", "{row.tier}" }
                                td { class: "tier-table-champ",
                                    GameImg { url: row.icon.clone(), class: "tier-table-icon".to_owned(), title: Some(row.name.clone()) }
                                    span { class: "tier-table-name", "{row.name}" }
                                }
                                td { class: "tier-table-num", "{row.win_rate}" }
                                td { class: "tier-table-num", "{row.pick_rate}" }
                            }
                        }
                    }
                }
            }
        }
        if let Some(toggle) = toggle {
            button {
                class: "mini tier-list-toggle",
                "type": "button",
                aria_expanded: if toggle.expanded { "true" } else { "false" },
                aria_controls: "tier-list-container",
                onclick: move |_| on_toggle.call(()),
                "{toggle.label}"
            }
        }
    }
}

/// One option of a segmented row.
#[derive(Debug, Clone, PartialEq)]
pub struct SegOption {
    pub value: &'static str,
    pub label_key: &'static str,
    /// The queue icon of the mode row; the role row has none.
    pub icon: Option<TierQueue>,
}

/// A WAI-ARIA radio group of icon buttons: one tab stop (the selected one),
/// arrow keys, Home and End move the selection and the focus together.
#[component]
pub fn SegRow(
    id: String,
    aria_label_key: String,
    options: Vec<SegOption>,
    value: String,
    disabled: bool,
    title: Option<String>,
    lang: Lang,
    on_select: EventHandler<String>,
) -> Element {
    let roving = options
        .iter()
        .position(|option| option.value == value)
        .unwrap_or(0);
    let values: Vec<&'static str> = options.iter().map(|option| option.value).collect();
    let current = value.clone();
    let focus_id = id.clone();
    rsx! {
        div {
            id: "{id}",
            role: "radiogroup",
            aria_label: "{i18n_ctx::tr(lang, &aria_label_key)}",
            "data-i18n-aria": "{aria_label_key}",
            class: "seg-icon-row",
            aria_disabled: if disabled { "true" } else { "false" },
            title,
            onkeydown: move |event| {
                if disabled || values.is_empty() {
                    return;
                }
                let at = values.iter().position(|candidate| *candidate == current).unwrap_or(0);
                let count = values.len();
                let key = event.key();
                let next = if key == Key::ArrowRight || key == Key::ArrowDown {
                    (at + 1) % count
                } else if key == Key::ArrowLeft || key == Key::ArrowUp {
                    (at + count - 1) % count
                } else if key == Key::Home {
                    0
                } else if key == Key::End {
                    count - 1
                } else {
                    return;
                };
                event.prevent_default();
                let target = values[next];
                if target != current {
                    on_select.call(target.to_owned());
                }
                focus_selector(&format!("#{focus_id} [data-value=\"{target}\"]"));
            },
            for (index , option) in options.iter().enumerate() {
                button {
                    key: "{option.value}",
                    class: "seg-icon-btn",
                    "type": "button",
                    "data-value": "{option.value}",
                    role: "radio",
                    aria_checked: if option.value == value { "true" } else { "false" },
                    tabindex: if index == roving { 0 } else { -1 },
                    title: "{i18n_ctx::tr(lang, option.label_key)}",
                    disabled,
                    onclick: {
                        let target = option.value;
                        let current = value.clone();
                        let focus_id = id.clone();
                        move |_| {
                            if disabled {
                                return;
                            }
                            if target != current {
                                on_select.call(target.to_owned());
                            }
                            focus_selector(&format!("#{focus_id} [data-value=\"{target}\"]"));
                        }
                    },
                    if let Some(queue) = option.icon {
                        span { class: "seg-icon", "aria-hidden": "true", QueueIcon { queue } }
                    }
                    span { class: "seg-label", {i18n_ctx::tr(lang, option.label_key).as_ref()} }
                }
            }
        }
    }
}

/// The queue icons of the mode row (decorative, drawn in `currentColor`).
#[component]
fn QueueIcon(queue: TierQueue) -> Element {
    match queue {
        TierQueue::Sr => rsx! {
            svg { view_box: "0 0 24 24", width: "22", height: "22", class: "seg-icon-svg", "aria-hidden": "true",
                path { d: "M4 18 L10 10 L14 14 L20 5", stroke: "currentColor", stroke_width: "2", fill: "none", stroke_linecap: "round", stroke_linejoin: "round" }
                path { d: "M2 21 L22 21", stroke: "currentColor", stroke_width: "1.4", stroke_linecap: "round" }
            }
        },
        TierQueue::Aram => rsx! {
            svg { view_box: "0 0 24 24", width: "22", height: "22", class: "seg-icon-svg", "aria-hidden": "true",
                circle { cx: "7", cy: "9", r: "2.1", fill: "currentColor" }
                circle { cx: "12", cy: "9", r: "2.1", fill: "currentColor" }
                circle { cx: "17", cy: "9", r: "2.1", fill: "currentColor" }
                path { d: "M4 16 Q12 20 20 16", stroke: "currentColor", stroke_width: "2", fill: "none", stroke_linecap: "round" }
            }
        },
        TierQueue::Arena => rsx! {
            svg { view_box: "0 0 24 24", width: "22", height: "22", class: "seg-icon-svg", "aria-hidden": "true",
                circle { cx: "12", cy: "12", r: "7.5", stroke: "currentColor", stroke_width: "2", fill: "none" }
                circle { cx: "12", cy: "12", r: "2.4", fill: "currentColor" }
            }
        },
    }
}
