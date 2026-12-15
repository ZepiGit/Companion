//! The item search of the builds tab: the popularity quick pick (the
//! champion's most bought items that the build lacks), the search field with
//! its results grid, and the loader that fetches the recommendation behind
//! the quick pick.

use companion_core::builds_model::{
    popular_items, popularity_rows, quick_pick_empty_key, quick_pick_label_key, BuildAction,
    PopularItem,
};
use companion_core::format::{js_fixed, pct};
use companion_core::items::Purpose;
use companion_core::items::DEFAULT_SEARCH_LIMIT;
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use dioxus::html::Key;
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::{focus_element, icon_fallback, BuildsCtx, QuickRequest};
use crate::i18n_ctx;
use crate::image::FallbackImg;

/// `addItemToBuild`: appends an item to the active build unless the shop
/// does not offer it in the current mode.
fn add_item(ctx: &BuildsCtx, id: i64) {
    let Some(champion) = ctx.champion_id() else {
        return;
    };
    let legal = ctx
        .db
        .read()
        .as_ref()
        .is_some_and(|db| db.0.item_allowed(id, &ctx.item_context(), Purpose::Shop));
    if legal {
        ctx.dispatch(BuildAction::AddItem { champion, id });
    }
}

/// The item Enter in the search field adds: the best hit the results grid
/// shows, skipping the hits the quick pick already highlights — the grid
/// hides those, so Enter must not add one behind the grid's back.
fn enter_target(hit_ids: &[i64], highlighted: &[i64]) -> Option<i64> {
    hit_ids.iter().find(|id| !highlighted.contains(id)).copied()
}

/// The popularity quick pick of the card: what the recommendation offers
/// for the active build.
#[derive(Clone, PartialEq)]
struct Popular {
    items: Vec<PopularItem>,
    label_key: &'static str,
    empty_key: &'static str,
    hidden: bool,
}

impl Popular {
    /// The tiles from the build, the shop rules and the cached
    /// recommendation, which is borrowed, never copied.
    fn of(ctx: &BuildsCtx) -> Self {
        let db = ctx.db.read();
        let list = ctx.list();
        let build = list.active_build();
        let quick = ctx.quick.read();
        let rec = quick.rec();
        let items = match (db.as_ref(), rec) {
            (Some(db), Some(rec)) => popular_items(
                &db.0,
                &ctx.item_context(),
                &popularity_rows(rec),
                build
                    .map(|build| build.items.as_slice())
                    .unwrap_or_default(),
            ),
            _ => Vec::new(),
        };
        let has_rows = rec.is_some_and(|rec| {
            rec["itemPopularity"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
        });
        Self {
            items,
            label_key: quick_pick_label_key(
                rec.and_then(|rec| rec["itemPopularity"][0]["metric"].as_str()),
            ),
            empty_key: quick_pick_empty_key(quick.status(), has_rows),
            hidden: db.is_none() || build.is_none(),
        }
    }
}

/// The card with the search field, the quick pick and the results grid.
#[component]
pub fn ItemSearch() -> Element {
    let ctx = use_context::<BuildsCtx>();
    let lang = ctx.lang();
    let mut query = ctx.item_query;
    // The quick pick does not depend on the search text: a keystroke reuses
    // it instead of reading the recommendation again.
    let popular = use_memo({
        let ctx = ctx.clone();
        move || Popular::of(&ctx)
    });

    let db = ctx.db.read().clone();
    let item_ctx = ctx.item_context();
    let Popular {
        items: popular,
        label_key,
        empty_key,
        hidden: panel_hidden,
    } = popular.read().clone();

    // The results leave out what the quick pick already shows.
    let highlighted: Vec<i64> = popular.iter().map(|item| item.id).collect();
    let hits = db
        .as_ref()
        .filter(|_| ctx.scope.read().is_some())
        .map(|db| {
            db.0.search_items(&query.read(), DEFAULT_SEARCH_LIMIT, &item_ctx)
                .into_iter()
                .filter(|hit| !highlighted.contains(&hit.id))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let assets = ctx.assets.read().clone();
    let icon_of = |id: i64| icon_fallback(&assets.0, id);
    let placeholder = i18n_ctx::tr(lang, "builds.itemSearch").into_owned();
    let enter_ctx = ctx.clone();
    let enter_highlighted = highlighted.clone();
    let tile_ctx = ctx.clone();
    let cell_ctx = ctx.clone();
    let hit_count = hits.len();

    rsx! {
        section { class: "card",
            h2 {
                span { "data-i18n": "builds.addItem", {i18n_ctx::tr(lang, "builds.addItem").as_ref()} }
                " "
                span { id: "build-item-popularity-label", class: "tag", "data-i18n": "{label_key}", {i18n_ctx::tr(lang, label_key).as_ref()} }
            }
            div { class: "search-box",
                input {
                    id: "item-search",
                    "type": "text",
                    placeholder: "{placeholder}",
                    "data-i18n-ph": "builds.itemSearch",
                    value: "{query}",
                    oninput: move |event| query.set(event.value()),
                    // Enter takes the best match directly.
                    onkeydown: move |event| {
                        if event.key() != Key::Enter {
                            return;
                        }
                        let top = enter_ctx.db.read().as_ref().and_then(|db| {
                            let ids: Vec<i64> = db.0.search_items(&query.read(), DEFAULT_SEARCH_LIMIT, &enter_ctx.item_context()).iter().map(|hit| hit.id).collect();
                            enter_target(&ids, &enter_highlighted)
                        });
                        if let Some(id) = top {
                            add_item(&enter_ctx, id);
                        }
                    },
                }
                button {
                    class: "mini",
                    id: "search-clear",
                    title: "Clear",
                    onclick: move |_| {
                        query.set(String::new());
                        focus_element("item-search");
                    },
                    "\u{d7}"
                }
            }
            div { class: "build-item-qp", id: "build-item-qp", hidden: panel_hidden,
                div { class: "qp-grid", id: "build-item-qp-grid",
                    for item in popular.iter() {
                        {
                            let id = item.id;
                            let ctx = tile_ctx.clone();
                            let rate = if item.metric == "buy-rate" {
                                i18n_ctx::tr(lang, "items.buyRate").replace("{n}", &js_fixed(item.pick_rate, 2))
                            } else {
                                i18n_ctx::tr(lang, "items.pickRate").replace("{n}", &pct(item.pick_rate))
                            };
                            let gold = if item.gold > 0 {
                                format!("{} g", companion_core::builds_model::grouped_number(item.gold, lang))
                            } else {
                                String::new()
                            };
                            let title = [item.name.clone(), rate, gold]
                                .into_iter()
                                .filter(|part| !part.is_empty())
                                .collect::<Vec<_>>()
                                .join(" \u{b7} ");
                            rsx! {
                                button {
                                    key: "{id}",
                                    class: "qp-tile",
                                    "type": "button",
                                    title: "{title}",
                                    onclick: move |_| add_item(&ctx, id),
                                    FallbackImg { class: "qp-tile-icon".to_owned(), title: item.name.clone(), primary: icon_of(id) }
                                    span { class: "qp-tile-name", "{item.name}" }
                                }
                            }
                        }
                    }
                }
                p {
                    class: "settings-hint",
                    id: "build-item-qp-empty",
                    hidden: !popular.is_empty(),
                    "data-i18n": "{empty_key}",
                    {i18n_ctx::tr(lang, empty_key).as_ref()}
                }
            }
            div { class: "item-grid", id: "search-results",
                for hit in hits.iter() {
                    {
                        let id = hit.id;
                        let ctx = cell_ctx.clone();
                        let title = format!(
                            "{} \u{2014} {} G{}",
                            hit.name,
                            hit.gold,
                            if hit.is_final { "" } else { " (Komponente)" }
                        );
                        rsx! {
                            button {
                                key: "{id}",
                                class: if hit.is_final { "item-cell" } else { "item-cell comp" },
                                title: "{title}",
                                onclick: move |_| add_item(&ctx, id),
                                if let Some(url) = icon_of(id) {
                                    // The whole item catalog, in a tab hidden at
                                    // start: fetched when the grid is shown.
                                    FallbackImg { class: String::new(), title: hit.name.clone(), primary: Some(url), loading: Some("lazy".to_owned()) }
                                }
                                span { class: "cost", "{hit.gold}" }
                            }
                        }
                    }
                }
                if hit_count == 0 && db.is_some() {
                    div { class: "grid-empty", "Keine Treffer." }
                }
            }
        }
    }
}

/// Loads the recommendation the quick pick draws on. The effect re-runs when
/// the champion, mode, rank filters or catalogs move and after every edit of
/// the builds (which is when the old page re-checked the cache age); the
/// cache itself decides whether a request is needed.
pub fn use_quick_pick_loader(ctx: &BuildsCtx) {
    let mut quick = ctx.quick;
    use_drop(move || {
        // Eine abgebrochene Anfrage darf beim Wiederöffnen nicht als laufend gelten.
        if quick.peek().status() == companion_core::builds_model::QuickPickStatus::Loading {
            quick.set(Default::default());
        }
    });
    let ctx = ctx.clone();
    use_effect(move || {
        let Some(request) = ctx.quick_request.read().clone() else {
            return;
        };
        let _ = ctx.data.read();
        let ctx = ctx.clone();
        spawn(async move { load_quick_pick(ctx, request).await });
    });
}

async fn load_quick_pick(ctx: BuildsCtx, request: QuickRequest) {
    let mut quick = ctx.quick;
    // The tab's clock: the wall clock, read synchronously (a test moves it).
    let now = (ctx.clock)();
    let Some(seq) = quick.write().request(&request.context, now) else {
        return;
    };
    let context = &request.context;
    let args = json!({
        "slug": request.slug,
        "championId": context.champion_id,
        "position": context.position,
        "tier": context.tier,
        "region": context.region,
        "modeVariant": Value::Null,
    });
    // `LolData.loadMeta().then(...)` (ui/main.js:5389): the request waits for
    // the names of the language asked for, also while the catalog of the
    // previous one is still in use; a failed meta load is the quick pick's
    // error.
    let result = match ctx.state.data.static_data.load_meta().await {
        Ok(()) => {
            ctx.state
                .backend()
                .invoke(CommandName::FetchRecommendations, args)
                .await
        }
        Err(error) => Err(error),
    };
    // `await LolData.load()` before a recommendation shows (ui/main.js:2357):
    // the item table the quick pick filters with is loaded again once its
    // time is up, without waiting for a language switch.
    if result
        .as_ref()
        .is_ok_and(|rec| rec["status"].as_str() != Some("unavailable"))
    {
        ctx.state.data.static_data.load_items().await;
    }
    let now = (ctx.clock)();
    // The page may have moved on while the request ran.
    let Some(current) = ctx.quick_request.peek().clone() else {
        return;
    };
    quick
        .write()
        .arrive(seq, &request.context, &current.context, result, now);
}

#[cfg(test)]
mod tests {
    use super::enter_target;

    #[test]
    fn enter_skips_a_top_hit_the_quick_pick_already_shows() {
        assert_eq!(enter_target(&[10, 20, 30], &[10]), Some(20));
        assert_eq!(enter_target(&[10, 20], &[10, 20]), None);
        assert_eq!(enter_target(&[10], &[]), Some(10));
        assert_eq!(enter_target(&[], &[10]), None);
    }
}
