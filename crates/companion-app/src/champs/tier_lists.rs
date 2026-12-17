//! The tier lists (`#ov-tiers-host`): the queue and role rows, the search, and
//! the table with its expand toggle, over the load chain of
//! `TierListState` (one cache per selection, a sequence number per fetch).
//! The data origin line and the stale marker under the header stay as the old
//! list shows them.

use companion_core::assets_url::Assets;
use companion_core::champs_model::{
    replace_tokens, tier_meta_keys, tier_role_disabled, tier_source_note, tier_table_sorted,
    TierQueue, TierRole, TierShown, TierSort,
};
use companion_core::i18n::Lang;
use companion_core::shell::{roving_next, RovingKey, TabId};
use dioxus::html::Key;
use dioxus::prelude::*;

use super::{catalog_name, focus_selector, select_champion, ChampsCtx, GameImg};
use crate::i18n_ctx;
use crate::state::AppState;
use crate::state_card::StateCard;

fn queue_mode(queue: TierQueue) -> companion_core::shell::Mode {
    use companion_core::shell::Mode;
    match queue {
        TierQueue::Sr => Mode::Rift,
        TierQueue::Aram => Mode::Aram,
        TierQueue::Mayhem => Mode::Mayhem,
        TierQueue::Arena => Mode::Arena,
    }
}

/// One drawn row.
#[derive(Debug, Clone, PartialEq)]
pub struct RowProps {
    pub champion_id: i64,
    pub position: String,
    pub tier: String,
    pub name: String,
    pub icon: Option<String>,
    pub rank: String,
    pub games: String,
    pub win_rate: String,
    pub pick_rate: String,
    pub ban_rate: String,
    pub lane_win_rate: String,
    pub win_rate_change: String,
    pub avg_placement: String,
    pub first_place_rate: String,
    pub top4_rate: String,
    pub appearances: String,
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
    pub sort: TierSort,
    pub best_first: bool,
    pub queue: TierQueue,
    pub arena_columns: bool,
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
fn screen_of(
    state: &companion_core::champs_model::TierListState<companion_ipc::TierListPayload>,
    assets: &Assets,
    ctx: &ChampsCtx,
    query: &str,
    lang: Lang,
    sort: TierSort,
    best_first: bool,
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
    // A finished list draws its names from the catalog in use, which a later
    // meta load leaves in place while it runs and after it failed
    // (`LolData.champs`, renderTierList).
    let name_of = |id: i64| catalog_name(assets, id).map(str::to_owned);
    let mut rows = payload.to_rows();
    companion_core::champs_model::qualify_tier_rows(&mut rows);
    // Some sources specify the role once per list. Resolve it before sorting
    // so the column, its order and the detail link all use the same role.
    if payload.queue.as_deref() == Some("SR") {
        let role = payload
            .position
            .as_deref()
            .filter(|role| !role.is_empty())
            .unwrap_or(TierRole::All.as_str());
        for row in &mut rows {
            if row.position.as_deref().is_none_or(str::is_empty) {
                row.position = Some(role.to_owned());
            }
        }
    }
    let table = tier_table_sorted(
        &rows,
        query,
        &name_of,
        state.expanded(),
        sort,
        best_first,
        lang,
    );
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
            position: row.position.clone(),
            tier: row.tier.clone(),
            name: row.name.clone(),
            icon: ctx.icon_of(row.champion_id),
            rank: row.rank.clone(),
            games: row.games.clone(),
            win_rate: row.win_rate.clone(),
            pick_rate: row.pick_rate.clone(),
            ban_rate: row.ban_rate.clone(),
            lane_win_rate: row.lane_win_rate.clone(),
            win_rate_change: row.win_rate_change.clone(),
            avg_placement: row.avg_placement.clone(),
            first_place_rate: row.first_place_rate.clone(),
            top4_rate: row.top4_rate.clone(),
            appearances: row.appearances.clone(),
            title: replace_tokens(&open_title, &[("champion", row.name.as_str())]),
        })
        .collect();
    let toggle = (sort == TierSort::Original && table.collapsible()).then(|| {
        let key = if state.expanded() {
            "tiers.collapse"
        } else {
            "tiers.expand"
        };
        ToggleProps {
            label: replace_tokens(&i18n_ctx::tr(lang, key), &[("n", &table.total.to_string())]),
            expanded: state.expanded(),
        }
    });
    let queue = match payload.queue.as_deref() {
        Some("ARAM") => TierQueue::Aram,
        Some("MAYHEM") => TierQueue::Mayhem,
        Some("ARENA") => TierQueue::Arena,
        _ => TierQueue::Sr,
    };
    TierScreen::Table(TableProps {
        meta,
        note,
        rows,
        toggle,
        sort,
        best_first,
        queue,
        arena_columns: queue == TierQueue::Arena,
    })
}

#[component]
pub(crate) fn TierLists() -> Element {
    let state = use_context::<AppState>();
    let ctx = use_context::<ChampsCtx>();
    let champs = state.data.champs.clone();
    let lang = state.lang();

    let queue = *champs.tier_queue.read();
    let role = *champs.tier_role.read();
    let search = champs.tier_search.read().clone();
    let mut ordering = use_signal(|| (queue, role, TierSort::Original, true));
    let (active_queue, active_role, column, direction) = ordering();
    let (sort, best_first) = if (queue, role) == (active_queue, active_role) {
        (column, direction)
    } else {
        (TierSort::Original, true)
    };
    let screen = {
        let tier = champs.tier.read();
        let assets = ctx.assets.read();
        screen_of(&tier, &assets.0, &ctx, &search, lang, sort, best_first)
    };

    let queue_options: Vec<SegOption> = TierQueue::ALL
        .iter()
        .map(|queue| SegOption {
            value: queue.as_str(),
            label_key: if *queue == TierQueue::Sr {
                "queue.solo"
            } else {
                queue.label_key()
            },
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

    let queue_state = state.clone();
    let role_champs = champs.clone();
    let role_state = state.clone();
    let retry_champs = champs.clone();
    let retry_state = state.clone();
    let toggle_champs = champs.clone();
    let search_champs = champs.clone();
    let on_sort = move |next: TierSort| {
        ordering.set(if sort != next {
            (queue, role, next, true)
        } else if best_first {
            (queue, role, next, false)
        } else {
            (queue, role, TierSort::Original, true)
        });
    };
    let open_state = state.clone();
    let open_ctx = ctx;
    let mut open_pos = champs.rec_pos;
    rsx! {
        div { id: "ov-tiers-host", hidden: false,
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
                        // The overview effect selects and loads the queue for every mode change.
                        queue_state.set_mode(queue_mode(next));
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
                on_sort,
                // `loadTierList(true)`: the list again and the meta with it. A
                // failed meta load starts over only once its lock is over.
                on_retry: move |_| retry_champs.load_tier_list(&retry_state, true),
                on_toggle: move |_| {
                    let mut tier = toggle_champs.tier;
                    tier.write().toggle_expanded();
                    focus_selector("#tier-list-container .tier-list-toggle");
                },
                on_open: move |(id, queue, position): (i64, TierQueue, String)| {
                    // Keep the detail recommendation context aligned with the
                    // table whose row was clicked, including non-Rift queues.
                    open_state.set_mode(queue_mode(queue));
                    open_pos.set(position);
                    if let Some(champion) = open_ctx.champ_ref(id) {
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
    on_sort: EventHandler<TierSort>,
    on_retry: EventHandler<()>,
    on_toggle: EventHandler<()>,
    on_open: EventHandler<(i64, TierQueue, String)>,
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
                    TierTableView { table, lang, on_sort, on_toggle, on_open }
                },
            }
        }
    }
}

#[component]
fn TierTableView(
    table: TableProps,
    lang: Lang,
    on_sort: EventHandler<TierSort>,
    on_toggle: EventHandler<()>,
    on_open: EventHandler<(i64, TierQueue, String)>,
) -> Element {
    let TableProps {
        meta,
        note,
        rows,
        toggle,
        sort,
        best_first,
        queue,
        arena_columns,
    } = table;
    let ranked = queue == TierQueue::Sr;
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
                    TierHeader { label_key: "tiers.col.rank", column: TierSort::Rank, sort, best_first, lang, on_sort }
                    if ranked {
                        TierHeader { label_key: "tiers.col.position", column: TierSort::Position, sort, best_first, lang, on_sort }
                    }
                    TierHeader { label_key: "tiers.col.champion", column: TierSort::Original, sort, best_first, lang, on_sort }
                    TierHeader { label_key: "tiers.col.tier", column: TierSort::Tier, sort, best_first, lang, on_sort }
                    if !arena_columns {
                        TierHeader { label_key: "tiers.col.wr", column: TierSort::WinRate, sort, best_first, lang, on_sort }
                    }
                    if ranked {
                        TierHeader { label_key: "tiers.col.delta", column: TierSort::WinRateChange, sort, best_first, lang, on_sort }
                        TierHeader { label_key: "tiers.col.ban", column: TierSort::BanRate, sort, best_first, lang, on_sort }
                    }
                    if arena_columns {
                        TierHeader { label_key: "tiers.col.avgPlacement", column: TierSort::AvgPlacement, sort, best_first, lang, on_sort }
                        TierHeader { label_key: "tiers.col.firstPlace", column: TierSort::FirstPlaceRate, sort, best_first, lang, on_sort }
                        TierHeader { label_key: "tiers.col.top4", column: TierSort::Top4Rate, sort, best_first, lang, on_sort }
                    }
                    TierHeader { label_key: "tiers.col.pick", column: TierSort::PickRate, sort, best_first, lang, on_sort }
                    if ranked {
                        TierHeader { label_key: "tiers.col.laneWin", column: TierSort::LaneWinRate, sort, best_first, lang, on_sort }
                    }
                    if arena_columns {
                        TierHeader { label_key: "tiers.col.appearances", column: TierSort::Appearances, sort, best_first, lang, on_sort }
                    } else {
                        TierHeader { label_key: "tiers.col.games", column: TierSort::Games, sort, best_first, lang, on_sort }
                    }
                }
            }
            tbody {
                for row in rows {
                    {
                        let id = row.champion_id;
                        let click_pos = companion_core::champs_model::tier_open_position(Some(queue.as_str()), Some(&row.position));
                        rsx! {
                            tr {
                                key: "{row.champion_id}-{row.position}",
                                class: "tier-table-row",
                                "data-champion-id": "{row.champion_id}",
                                tabindex: "-1",
                                td { class: "tier-table-num", "data-column": "rank", "{row.rank}" }
                                if ranked {
                                    td { class: "tier-table-num", "data-column": "position", "{row.position}" }
                                }
                                td { "data-column": "champion",
                                    button { class: "tier-open", type: "button", aria_label: "{row.title}", title: "{row.title}", onclick: move |_| on_open.call((id, queue, click_pos.clone())),
                                        GameImg { url: row.icon.clone(), class: "tier-table-icon".to_owned(), title: Some(row.name.clone()) }
                                        span { class: "tier-table-name", "{row.name}" }
                                    }
                                }
                                td { class: "tier-label tier-{row.tier}", "data-column": "tier", "{row.tier}" }
                                if !arena_columns {
                                    td { class: "tier-table-num", "data-column": "winRate", "{row.win_rate}" }
                                }
                                if ranked {
                                    td { class: "tier-table-num", "data-column": "winRateChange", "{row.win_rate_change}" }
                                    td { class: "tier-table-num", "data-column": "banRate", "{row.ban_rate}" }
                                }
                                if arena_columns {
                                    td { class: "tier-table-num", "data-column": "avgPlacement", "{row.avg_placement}" }
                                    td { class: "tier-table-num", "data-column": "firstPlaceRate", "{row.first_place_rate}" }
                                    td { class: "tier-table-num", "data-column": "top4Rate", "{row.top4_rate}" }
                                }
                                td { class: "tier-table-num", "data-column": "pickRate", "{row.pick_rate}" }
                                if ranked {
                                    td { class: "tier-table-num", "data-column": "laneWinRate", "{row.lane_win_rate}" }
                                }
                                if arena_columns {
                                    td { class: "tier-table-num", "data-column": "appearances", "{row.appearances}" }
                                } else {
                                    td { class: "tier-table-num", "data-column": "games", "{row.games}" }
                                }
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

#[component]
fn TierHeader(
    label_key: &'static str,
    column: TierSort,
    sort: TierSort,
    best_first: bool,
    lang: Lang,
    on_sort: EventHandler<TierSort>,
) -> Element {
    let field = match column {
        TierSort::Original => "champion",
        TierSort::Rank => "rank",
        TierSort::Position => "position",
        TierSort::Tier => "tier",
        TierSort::WinRate => "winRate",
        TierSort::WinRateChange => "winRateChange",
        TierSort::BanRate => "banRate",
        TierSort::PickRate => "pickRate",
        TierSort::LaneWinRate => "laneWinRate",
        TierSort::Games => "games",
        TierSort::AvgPlacement => "avgPlacement",
        TierSort::FirstPlaceRate => "firstPlaceRate",
        TierSort::Top4Rate => "top4Rate",
        TierSort::Appearances => "appearances",
    };
    let active = column != TierSort::Original && sort == column;
    let ascending_first = matches!(
        column,
        TierSort::Rank | TierSort::Position | TierSort::Tier | TierSort::AvgPlacement
    );
    let aria_sort = active.then_some(if best_first == ascending_first {
        "ascending"
    } else {
        "descending"
    });
    rsx! {
        th { class: if matches!(column, TierSort::Rank | TierSort::Tier | TierSort::Position) { "" } else { "tier-table-num" }, "data-column": "{field}", aria_sort: aria_sort,
            if column == TierSort::Original {
                {i18n_ctx::tr(lang, label_key).as_ref()}
            } else {
                button { class: "tier-sort", type: "button", aria_label: "{i18n_ctx::tr(lang, label_key)}", onclick: move |_| on_sort.call(column),
                    {i18n_ctx::tr(lang, label_key).as_ref()}
                }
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
            hidden: disabled,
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
                let roving = if key == Key::ArrowRight || key == Key::ArrowDown {
                    RovingKey::ArrowRight
                } else if key == Key::ArrowLeft || key == Key::ArrowUp {
                    RovingKey::ArrowLeft
                } else if key == Key::Home {
                    RovingKey::Home
                } else if key == Key::End {
                    RovingKey::End
                } else {
                    return;
                };
                let Some(next) = roving_next(roving, at, count) else {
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
            svg { view_box: "0 0 24 24", width: "22", height: "22", "aria-hidden": "true",
                path { d: "M4 18 L10 10 L14 14 L20 5", stroke: "currentColor", stroke_width: "2", fill: "none", stroke_linecap: "round", stroke_linejoin: "round" }
                path { d: "M2 21 L22 21", stroke: "currentColor", stroke_width: "1.4", stroke_linecap: "round" }
            }
        },
        TierQueue::Aram => rsx! {
            svg { view_box: "0 0 24 24", width: "22", height: "22", "aria-hidden": "true",
                circle { cx: "7", cy: "9", r: "2.1", fill: "currentColor" }
                circle { cx: "12", cy: "9", r: "2.1", fill: "currentColor" }
                circle { cx: "17", cy: "9", r: "2.1", fill: "currentColor" }
                path { d: "M4 16 Q12 20 20 16", stroke: "currentColor", stroke_width: "2", fill: "none", stroke_linecap: "round" }
            }
        },
        TierQueue::Mayhem => rsx! {
            svg { view_box: "0 0 24 24", width: "22", height: "22", "aria-hidden": "true",
                path { d: "M5 18 L9 6 L13 14 L18 5 L20 18", stroke: "currentColor", stroke_width: "2", fill: "none", stroke_linecap: "round", stroke_linejoin: "round" }
            }
        },
        TierQueue::Arena => rsx! {
            svg { view_box: "0 0 24 24", width: "22", height: "22", "aria-hidden": "true",
                circle { cx: "12", cy: "12", r: "7.5", stroke: "currentColor", stroke_width: "2", fill: "none" }
                circle { cx: "12", cy: "12", r: "2.4", fill: "currentColor" }
            }
        },
    }
}
