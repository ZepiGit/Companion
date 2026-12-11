//! The pro builds card of the builds tab: the latest pro matches of the
//! edited champion (`fetch_probuilds`), six rows at first and a toggle for
//! the rest, an accordion detail per match, `Import top build` and the
//! `Favorit` button that saves a match as a build (`loadBuildsProbuilds` of
//! ui/main.js and `renderProBuilds` of ui/probuilds.js).
//!
//! The load chain is `companion_core::builds_model::ProLoad`: one request per
//! champion, a memo against re-fetching on every render, and a sequence
//! number so a stale answer, success or failure, never renders.

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::{Assets, ChampionAsset};
use companion_core::builds_model::{
    grouped_number, pro_import_ids, provider_diagnostic_text, BuildAction, BuildList, ProView,
    Shown,
};
use companion_core::i18n::Lang;
use companion_core::relative_time::time_ago_in;
use companion_ipc::backend::Backend;
use companion_ipc::payloads::{ProBuildsResponse, ProMatch, KEYSTONE_SLOT};
use companion_ipc::CommandName;
use dioxus::html::Key;
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::{icon_fallback, item_version, show_toast, BuildsCtx, Shared};
use crate::data::static_data::CatalogState;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::state_card::StateCard;

/// Rows shown before the toggle expands the list (the window of
/// `renderProBuilds`, shared with the champion page).
const INITIAL_ROWS: usize = companion_core::rec_model::PRO_INITIAL_ROWS;

/// The stat shard labels of the old UI (`LolData.SHARDS`).
const SHARD_LABELS: [(i64, &str); 9] = [
    (5001, "HP-Skal."),
    (5002, "R\u{fc}stung"),
    (5003, "MR"),
    (5005, "AS"),
    (5007, "F\u{e4}higkeits-Tempo"),
    (5008, "Adaptive Kraft"),
    (5010, "Tempo"),
    (5011, "HP"),
    (5013, "Z\u{e4}higkeit"),
];

/// The label of one shard slot: the table entry, else `Shard <id>`. An empty
/// slot has no id, and the old UI interpolates it as `null`.
fn shard_label(slot: Option<i64>) -> String {
    let known = slot.and_then(|id| {
        SHARD_LABELS
            .iter()
            .find(|(shard, _)| *shard == id)
            .map(|(_, label)| (*label).to_owned())
    });
    known.unwrap_or_else(|| match slot {
        Some(id) => format!("Shard {id}"),
        None => "Shard null".to_owned(),
    })
}

/// The title and alt text of an item image: the catalog name, else
/// `Item <id>`. An empty name falls back as well, like the old UI's `||`
/// (`LolData.items?.[id]?.name || `Item ${id}``).
fn item_title(assets: &Assets, id: i64) -> String {
    assets
        .items
        .as_ref()
        .and_then(|items| items.get(&id))
        .map(|item| item.name.as_str())
        .filter(|name| !name.is_empty())
        .map_or_else(|| format!("Item {id}"), str::to_owned)
}

/// The part of a match the saved build keeps for the live tab: runes, spells,
/// skill order and the raw final build.
pub fn pro_summary(m: &ProMatch) -> Value {
    json!({
        "name": m.name.as_deref().filter(|name| !name.is_empty()).unwrap_or("Match"),
        "runes": m.runes,
        // `m.spells || []`: a `null` list is saved as an empty one, the
        // `null` slots of the rune lists are saved as sent.
        "spells": m.spells.clone().unwrap_or_default(),
        "skillOrder": m.skill_order,
        "finalBuild": m.final_build,
    })
}

/// The name a saved pro match carries as a build: `Pro: <name>`, with a
/// nameless match called `Match`.
pub(crate) fn pro_favorite_name(m: &ProMatch) -> String {
    format!(
        "Pro: {}",
        m.name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or("Match")
    )
}

/// Whether saving `name` again deselects it: it is the build at `name` and
/// that build is the favorite.
pub(crate) fn pro_favorite_removing(list: &BuildList, name: &str) -> bool {
    let existing = list
        .builds
        .iter()
        .position(|build| build.name.as_str() == name);
    existing.is_some() && existing == list.builds.iter().position(|build| build.fav)
}

/// A new list of rows (`renderProBuilds`): every row closed, the toggle
/// collapsed, the rows mounted anew, so no detail exists until a row opens.
fn rebuild_pro_list(ctx: &BuildsCtx) {
    let mut expanded = ctx.pro_expanded;
    let mut open = ctx.pro_open;
    let mut generation = ctx.pro_gen;
    expanded.set(false);
    open.set(None);
    generation += 1;
}

/// `loadBuildsProbuilds`, run where the old UI runs it: on every manager
/// redraw (`renderManager()`: a champion pick, a build-level action, a language
/// change, a completed item load) and on a mode change. A champion the memo
/// holds renders from it, which is a list rebuild without a fetch; leaving
/// Rift hides the card and empties the list. A champion the memo does not hold
/// asks for its pro matches; the request waits for the champion's slug when
/// the names are not loaded yet. The arrival of the names (a meta load) is no
/// redraw: it only lets a waiting request go out.
pub(crate) fn use_pro_loader(ctx: &BuildsCtx) {
    let ctx = ctx.clone();
    // The slug of the shown champion, as the trigger of a waiting request.
    let slug = {
        let ctx = ctx.clone();
        use_memo(move || {
            let champion = ctx.scope.read().as_ref().map(|pick| pick.id)?;
            slug_of(&ctx, champion)
        })
    };
    // The language as a value: the store carries every other key as well.
    let lang = {
        let state = ctx.state.clone();
        use_memo(move || state.lang())
    };
    // The completed item loads.
    let items_loaded = {
        let catalogs = ctx.state.data.static_data.state;
        use_memo(move || catalogs.read().items_loaded)
    };
    // The request of the last redraw that has not gone out yet.
    let waiting = use_signal(|| None::<(u64, i64)>);

    // A manager redraw.
    {
        let ctx = ctx.clone();
        use_effect(move || {
            let champion = ctx.scope.read().as_ref().map(|pick| pick.id);
            let rift = *ctx.rift.read();
            let _ = *ctx.state.data.builds_redraws.read();
            let _ = *lang.read();
            let _ = *items_loaded.read();
            let mut pro = ctx.pro;
            let seq = pro.write().sync(champion, rift);
            // Whatever this run draws — the memoized answer, the loading card
            // or the hidden card — the rows of before are gone.
            rebuild_pro_list(&ctx);
            let mut pending = waiting;
            pending.set(seq.zip(champion));
            start_waiting(&ctx, waiting);
        });
    }
    // The names arrived: a waiting request may go out, nothing is redrawn.
    use_effect(move || {
        let _ = slug.read();
        start_waiting(&ctx, waiting);
    });
}

/// The Data Dragon slug of `champion` in one champions catalog.
pub(crate) fn slug_in(
    champions: &std::collections::BTreeMap<i64, ChampionAsset>,
    champion: i64,
) -> Option<String> {
    champions.get(&champion).map(|champ| champ.slug.clone())
}

/// The Data Dragon slug of `champion` in the loaded names.
fn slug_of(ctx: &BuildsCtx, champion: i64) -> Option<String> {
    let loaded = ctx.state.data.static_data.state.read();
    match &loaded.meta {
        CatalogState::Ready(meta) => slug_in(&meta.champions, champion),
        _ => None,
    }
}

/// Sends the waiting request once the names know its champion.
fn start_waiting(ctx: &BuildsCtx, mut waiting: Signal<Option<(u64, i64)>>) {
    let Some((seq, champion)) = *waiting.peek() else {
        return;
    };
    let slug = {
        let loaded = ctx.state.data.static_data.state.peek();
        match &loaded.meta {
            CatalogState::Ready(meta) => slug_in(&meta.champions, champion),
            _ => None,
        }
    };
    let Some(slug) = slug else {
        return;
    };
    waiting.set(None);
    let ctx = ctx.clone();
    spawn(async move {
        let result = ctx
            .state
            .backend()
            .invoke(
                CommandName::FetchProbuilds,
                json!({ "slug": slug, "championId": champion }),
            )
            .await
            .and_then(|value| {
                serde_json::from_value::<ProBuildsResponse>(value)
                    .map_err(|error| error.to_string())
            });
        let shown = Shown {
            champion: ctx.scope.peek().as_ref().map(|pick| pick.id),
            rift: *ctx.rift.peek(),
        };
        let mut pro = ctx.pro;
        if pro.write().arrive(seq, champion, shown, result) {
            // A new answer is a new list.
            rebuild_pro_list(&ctx);
        }
    });
}

/// The card around the list.
#[component]
pub fn ProBuildsCard() -> Element {
    let ctx = use_context::<BuildsCtx>();
    let lang = ctx.lang();
    let view = ctx.pro.read().view().clone();
    let expanded = *ctx.pro_expanded.read();
    let open = *ctx.pro_open.read();
    // The ages count from the time of this render, not from the arrival of the
    // answer: the old UI renders a memoised answer again on every render of
    // the manager and reads `Date.now()` each time. Nothing re-renders on a
    // timer there, and nothing does here.
    let now = (ctx.clock)();
    let loaded = match &view {
        ProView::Ready(response) => Some(response.clone()),
        _ => None,
    };
    let top = loaded
        .as_ref()
        .and_then(|response| response.matches.first().cloned());
    let row_count = loaded.as_ref().map_or(0, |response| response.matches.len());
    let assets = ctx.assets.read().clone();
    let card_hidden = matches!(view, ProView::Hidden);

    let import_ctx = ctx.clone();
    let toggle_ctx = ctx.clone();
    let open_ctx = ctx.clone();
    let favorite_ctx = ctx.clone();
    let detail_ctx = ctx.clone();
    let generation = *ctx.pro_gen.read();
    let matches_for_favorite = loaded
        .as_ref()
        .map(|response| response.matches.clone())
        .unwrap_or_default();

    rsx! {
        section { class: "card", id: "builds-probuilds-card", hidden: card_hidden,
            h2 { span { "data-i18n": "builds.probuildsTitle", {i18n_ctx::tr(lang, "builds.probuildsTitle").as_ref()} } }
            p { class: "settings-hint", "data-i18n": "builds.probuildsHint", {i18n_ctx::tr(lang, "builds.probuildsHint").as_ref()} }
            div { class: "btn-row", id: "builds-pro-actions", hidden: top.is_none(),
                button {
                    "type": "button",
                    class: "mini",
                    id: "builds-pro-import",
                    "data-i18n": "builds.proImport",
                    onclick: move |_| {
                        let Some(top) = top.clone() else { return };
                        import_top_build(&import_ctx, &top);
                    },
                    {i18n_ctx::tr(lang, "builds.proImport").as_ref()}
                }
            }
            div {
                id: "builds-probuilds",
                class: if expanded { Some("is-expanded") } else { None },
                match view {
                    ProView::Loading => rsx! {
                        StateCard {
                            kind: "loading".to_owned(),
                            title_key: "state.loading".to_owned(),
                            body_key: Some("rec.probuildsLoading".to_owned()),
                            lang,
                        }
                    },
                    ProView::Failed(error) => rsx! {
                        div { class: "state-card state-card--error", role: "alert",
                            span { class: "state-card-label", "data-i18n": "state.error", {i18n_ctx::tr(lang, "state.error").as_ref()} }
                            div { class: "state-card-body",
                                {format!(
                                    "{}: {}",
                                    i18n_ctx::tr(lang, "builds.origin.pro"),
                                    provider_diagnostic_text(&error, &i18n_ctx::tr(lang, "builds.origin.meta")),
                                )}
                            }
                        }
                    },
                    ProView::Ready(response) => rsx! {
                        ProList {
                            matches: response.matches.clone(),
                            now_ms: now,
                            lang,
                            assets,
                            detail_assets: move |_| detail_ctx.assets.peek().clone(),
                            generation,
                            expanded,
                            open,
                            on_toggle: move |index: usize| {
                                let mut open = open_ctx.pro_open;
                                let next = if *open.peek() == Some(index) { None } else { Some(index) };
                                open.set(next);
                            },
                            on_favorite: move |index: usize| {
                                if let Some(m) = matches_for_favorite.get(index) {
                                    save_as_favorite(&favorite_ctx, m);
                                }
                            },
                        }
                    },
                    ProView::Hidden => rsx! {},
                }
            }
            // The list toggle: six rows at first, then all (at most 15).
            button {
                "type": "button",
                id: "builds-probuilds-toggle",
                class: "mini pb-list-toggle",
                hidden: row_count <= INITIAL_ROWS,
                "aria-controls": "builds-probuilds",
                "aria-expanded": if expanded { "true" } else { "false" },
                onclick: move |_| {
                    let mut expanded = toggle_ctx.pro_expanded;
                    let next = !*expanded.peek();
                    expanded.set(next);
                    if !next {
                        scroll_list_top("builds-probuilds");
                    }
                },
                span { "data-i18n": "rec.probuildsExpand", hidden: expanded, {i18n_ctx::tr(lang, "rec.probuildsExpand").as_ref()} }
                span { "data-i18n": "rec.probuildsCollapse", hidden: !expanded, {i18n_ctx::tr(lang, "rec.probuildsCollapse").as_ref()} }
            }
        }
    }
}

/// Scrolls the pro list back to its top when it collapses.
pub(crate) fn scroll_list_top(list_id: &'static str) {
    spawn(async move {
        let _ = dioxus::document::eval(&format!(
            "const list = document.getElementById('{list_id}'); if (list) list.scrollTop = 0;"
        ))
        .await;
    });
}

/// `importProBuildToActive`: the top match replaces the active build's items.
fn import_top_build(ctx: &BuildsCtx, top: &ProMatch) {
    let Some(champion) = ctx.champion_id() else {
        return;
    };
    let ids = {
        let db = ctx.db.read();
        db.as_ref()
            .map(|db| pro_import_ids(&db.0, &top.final_build))
            .unwrap_or_default()
    };
    if ids.is_empty() {
        return;
    }
    ctx.dispatch(BuildAction::ImportPro {
        champion,
        name: top.name.clone(),
        ids,
    });
    show_toast("builds.savedToast");
}

/// `saveProAsFavorite`: the match becomes a `Pro: <name>` build and the
/// favorite; pressing it on the favorite again clears the favorite.
fn save_as_favorite(ctx: &BuildsCtx, m: &ProMatch) {
    let Some(champion) = ctx.champion_id() else {
        return;
    };
    let (ids, version) = {
        let db = ctx.db.read();
        let Some(db) = db.as_ref() else {
            return;
        };
        (
            pro_import_ids(&db.0, &m.final_build),
            item_version(Some(&db.0)),
        )
    };
    if ids.is_empty() {
        return;
    }
    let name = pro_favorite_name(m);
    let list = ctx.list();
    let removing = pro_favorite_removing(&list, &name);
    ctx.dispatch(BuildAction::SaveProFavorite {
        champion,
        name: m.name.clone(),
        ids,
        pro: pro_summary(m),
        patch: None,
        asset_version: version,
    });
    show_toast(if removing {
        "builds.favRemovedToast"
    } else {
        "builds.favToast"
    });
}

/// The rows of the loaded matches. The row headers use `assets`, the catalog
/// the list is built with; a row's detail is built on its first opening with
/// the catalog `detail_assets` hands out then (`buildProDetail` reads
/// `LolData` at that moment). A new `generation` is a new list: new rows, and
/// no detail until a row opens again.
#[component]
pub fn ProList(
    matches: Vec<ProMatch>,
    now_ms: u64,
    lang: Lang,
    assets: Shared<Assets>,
    detail_assets: Callback<(), Shared<Assets>>,
    generation: u64,
    expanded: bool,
    open: Option<usize>,
    on_toggle: Callback<usize>,
    on_favorite: Callback<usize>,
) -> Element {
    rsx! {
        for (index, m) in matches.iter().enumerate() {
            ProRow {
                key: "{generation}-{index}",
                m: m.clone(),
                index,
                now_ms,
                lang,
                assets: assets.clone(),
                detail_assets,
                hidden: index >= INITIAL_ROWS && !expanded,
                open: open == Some(index),
                on_toggle,
                on_favorite,
            }
        }
        if matches.is_empty() {
            div { class: "rec-empty", {i18n_ctx::tr(lang, "builds.proEmpty").as_ref()} }
        }
    }
}

fn count(value: Option<i64>) -> String {
    value.map_or_else(|| "\u{2013}".to_owned(), |value| value.to_string())
}

#[component]
fn ProRow(
    m: ProMatch,
    index: usize,
    now_ms: u64,
    lang: Lang,
    assets: Shared<Assets>,
    detail_assets: Callback<(), Shared<Assets>>,
    hidden: bool,
    open: bool,
    on_toggle: Callback<usize>,
    on_favorite: Callback<usize>,
) -> Element {
    // The detail is built once, on the first opening, and then only hidden
    // and shown: its elements and their image attempts stay with the row.
    let built = use_hook(|| Rc::new(RefCell::new(None::<Shared<Assets>>)));
    if open && built.borrow().is_none() {
        *built.borrow_mut() = Some(detail_assets.call(()));
    }
    let detail = built.borrow().clone();
    let shared = assets.clone();
    let assets = &shared.0;
    let win = m.win == Some(true);
    let outcome = if win { "win" } else { "loss" };
    let team = [m.team.as_deref(), m.league.as_deref()]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    let opponent = m.opponent_champion_id.filter(|id| *id != 0);
    // A plain table lookup, not `champ_by_id`: the old UI reads
    // `LolData.champs?.[id]?.name`, so a +60000 special-mode id has an icon
    // but no title.
    let opponent_name = opponent
        .and_then(|id| assets.champs.as_ref()?.get(&id))
        .map(|champ| champ.name.clone())
        .unwrap_or_default();
    let when = time_ago_in(m.timestamp.unwrap_or(0.0), now_ms as f64, lang);
    let icon = |id: i64| icon_fallback(assets, id);
    let item_name = |id: i64| item_title(assets, id);
    let row_class = format!("pb-row {outcome}{}", if open { " open" } else { "" });

    rsx! {
        div { class: "{row_class}", hidden,
            div { class: "pb-top",
                div {
                    class: "pb-head",
                    tabindex: "0",
                    role: "button",
                    "aria-expanded": if open { "true" } else { "false" },
                    onclick: move |_| on_toggle.call(index),
                    onkeydown: move |event| {
                        if event.key() == Key::Enter || event.key() == Key::Character(" ".to_owned()) {
                            event.prevent_default();
                            on_toggle.call(index);
                        }
                    },
                    span { class: "pb-badge {outcome}", {if win { "S" } else { "N" }} }
                    div { class: "pb-who",
                        span { class: "pb-name", {m.name.clone().unwrap_or_default()} }
                        span { class: "pb-team", "{team}" }
                    }
                    span { class: "pb-kda", "{count(m.kills)}/{count(m.deaths)}/{count(m.assists)}" }
                    if let Some(id) = opponent {
                        span { class: "pb-vs",
                            "vs "
                            FallbackImg { class: "pb-vs-icon".to_owned(), title: opponent_name.clone(), primary: assets.champ_icon_url(id) }
                        }
                    }
                    div { class: "pb-items",
                        for id in m.final_build.iter().take(7).copied() {
                            FallbackImg { class: "pb-item".to_owned(), title: item_name(id), primary: icon(id) }
                        }
                    }
                    span { class: "pb-time", "{when}" }
                }
                // Beside the header, not inside it: nested interactive
                // controls are not allowed in a button-role element.
                button {
                    class: "pb-fav",
                    title: "Diesen Build als Favorit speichern und im Live-Tab nutzen",
                    onclick: move |event| {
                        event.stop_propagation();
                        on_favorite.call(index);
                    },
                    "\u{2605} Favorit"
                }
            }
            div {
                class: "pb-detail",
                hidden: !open,
                onclick: move |_| on_toggle.call(index),
                if let Some(assets) = detail {
                    ProDetail { m: m.clone(), assets }
                }
            }
        }
    }
}

/// The expanded body of one match: runes, spells, item path, skill matrix and
/// the stat line. The labels are the German literals of the old UI.
#[component]
fn ProDetail(m: ProMatch, assets: Shared<Assets>) -> Element {
    let assets = &assets.0;
    let rune_name = |id: i64| {
        companion_core::profile_history::rune_name(assets, id)
            .unwrap_or_default()
            .to_owned()
    };
    let spell_name = |id: i64| {
        assets
            .spells
            .as_ref()
            .and_then(|spells| spells.get(&id))
            .map(|spell| spell.name.clone())
            .unwrap_or_default()
    };
    let minutes = m.duration_sec.unwrap_or(0) / 60;
    let gold = grouped_number(m.gold.unwrap_or(0), Lang::De);
    let stat = format!("{minutes} Min \u{b7} {} CS \u{b7} {gold} Gold", count(m.cs));
    rsx! {
        div { class: "pbd-block",
            div { class: "item-group-label", "Runen" }
            div { class: "rune-page",
                div { class: "rune-row",
                    for (slot, id) in m.runes.primary_slots() {
                        FallbackImg {
                            class: (if slot == KEYSTONE_SLOT { "rune-icon keystone" } else { "rune-icon" }).to_owned(),
                            title: rune_name(id),
                            primary: assets.rune_icon_url(id),
                        }
                    }
                }
                div { class: "rune-row",
                    for id in m.runes.secondary_ids() {
                        FallbackImg { class: "rune-icon".to_owned(), title: rune_name(id), primary: assets.rune_icon_url(id) }
                    }
                    for slot in m.runes.shard_slots() {
                        {
                            let label = shard_label(slot);
                            match slot.and_then(|id| assets.rune_shard_icon_url(id)) {
                                Some(url) => rsx! { FallbackImg { class: "shard-icon".to_owned(), title: label.clone(), primary: Some(url) } },
                                None => rsx! { span { class: "shard", "{label}" } },
                            }
                        }
                    }
                }
            }
        }
        div { class: "pbd-block",
            div { class: "item-group-label", "Beschw\u{f6}rerzauber" }
            div { class: "spell-row",
                for id in m.spell_ids() {
                    FallbackImg { class: "spell-icon".to_owned(), title: spell_name(id), primary: assets.spell_icon_url(id) }
                }
            }
        }
        if !m.item_path.is_empty() {
            div { class: "pbd-block",
                div { class: "item-group-label", "Item-Pfad" }
                div { class: "icon-row pb-path",
                    for (position, id) in m.item_path.iter().copied().enumerate() {
                        if position > 0 {
                            span { class: "arrow", "\u{2192}" }
                        }
                        FallbackImg {
                            class: "pb-item".to_owned(),
                            title: item_title(assets, id),
                            primary: icon_fallback(assets, id),
                        }
                    }
                }
            }
        }
        if !m.skill_order.is_empty() {
            div { class: "pbd-block",
                div { class: "item-group-label", "Skill-Reihenfolge" }
                SkillMatrix { order: m.skill_order.clone() }
            }
        }
        div { class: "stat", "{stat}" }
    }
}

/// The level grid for Q, W, E and R over levels 1-18 (`skillMatrix`).
#[component]
pub fn SkillMatrix(order: Vec<String>) -> Element {
    rsx! {
        div { class: "skill-matrix",
            for key in ["Q", "W", "E", "R"] {
                div { class: "sm-row",
                    span { class: "sm-key sk-{key}", "{key}" }
                    for level in 0..18usize {
                        {
                            let taken = order.get(level).is_some_and(|skill| skill == key);
                            rsx! {
                                span {
                                    class: if taken { "sm-cell on sk-{key}" } else { "sm-cell" },
                                    if taken { "{level + 1}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
