//! The outer boundaries of the profile: what replaces the whole profile or its
//! sub-view and so starts every control, snapshot and image attempt below it
//! over. The old UI has two of them. A language change calls
//! `renderProfile(displayedProfileData, …)`, which clears the body and goes back
//! to the overview (`onI18nApply`, `renderProfile`); the arrival of the
//! aggregates (`get_profile_stats`, also when it failed) calls `renderSubview()`,
//! which clears the sub-view and builds the active one anew. Nothing below them
//! survives either: not the filters of the collection, not the open rows of the
//! pool, not an image that gave up.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::assets_url::{Assets, ChampionAsset, StaticMeta};
use companion_core::i18n::{t, Lang};
use companion_core::prefs::{keys as PrefKeys, RemoteChange};
use companion_core::profile_collection::{Category, Grouping};
use companion_ipc::{ProfilePayload, ProfileStatsPayload};
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::local_time::PinnedYear;
use super::state::{Aggregates, ProfileHost, ProfileState, ProfileView, Subtab};
use super::test_support::{err, ok, wait_immediate, FakeHost, Script};
use super::{state, ProfilePanel};
use crate::data::static_data::CatalogState;
use crate::dom_tests::Page;
use crate::state::AppState;

const PUUID: &str = "preview-own-puuid";

fn profile() -> ProfilePayload {
    serde_json::from_value(json!({
        "puuid": PUUID, "gameName": "Zeptarus", "tagLine": "EUW", "level": 215, "profileIconId": 4568,
        "ranked": {},
        "matches": [{ "gameId": 1, "championId": 103, "queueId": 420, "gameMode": "CLASSIC", "win": true,
                      "kills": 5, "deaths": 2, "assists": 6, "durationSec": 1800 }],
        "mastery": [{ "championId": 103, "level": 7, "points": 100_000 }],
    }))
    .expect("a profile")
}

fn stats() -> ProfileStatsPayload {
    serde_json::from_value(json!({
        "championPerformance": [{
            "championId": 103, "games": 3, "wins": 2, "resultGames": 3, "kdaGames": 3,
            "kills": 5.0, "deaths": 2.0, "assists": 6.0, "kda": 5.5,
        }],
        "recentlyPlayedWith": [], "queueRecords": [], "recentByQueue": {},
    }))
    .expect("stats")
}

fn loaded() -> Aggregates {
    Aggregates::Loaded {
        stats: Some(Box::new(stats())),
        history: Default::default(),
    }
}

fn ahri_collection() -> Value {
    json!({ "skins": [
        { "skinId": 103014, "championId": 103, "num": 14, "name": "Star Guardian Ahri", "rarity": "epic" }
    ] })
}

/// The catalog the window holds: Ahri with the given Data Dragon slug.
fn catalog(slug: &str) -> CatalogState<StaticMeta> {
    CatalogState::Ready(StaticMeta {
        version: "16.18.1".to_owned(),
        champions: BTreeMap::from([(
            103,
            ChampionAsset {
                slug: slug.to_owned(),
                name: "Ahri".to_owned(),
                title: String::new(),
                abilities: BTreeMap::new(),
            },
        )]),
        ..StaticMeta::default()
    })
}

/// A mounted profile panel over the own profile, on the given sub-tab, with the
/// collection of the account already in the session cache (no request goes out).
fn panel(subtab: Subtab, aggregates: Aggregates) -> (Page, Rc<RefCell<Option<AppState>>>) {
    let handle: Rc<RefCell<Option<AppState>>> = Rc::default();
    let page = Page::new({
        let handle = handle.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            use_context_provider(|| PinnedYear(2026));
            use_hook({
                let (state, aggregates) = (state.clone(), aggregates.clone());
                move || {
                    let mut catalogs = state.data.static_data.state;
                    catalogs.write().meta = catalog("Ahri");
                    let mut collection = state.profile.collection;
                    let assets: Rc<Assets> = Rc::default();
                    let (page, fetch) = collection.write().begin_page(Some(PUUID), assets.clone());
                    collection.write().finish(
                        page,
                        &fetch.expect("a request"),
                        Ok(ahri_collection()),
                        assets,
                    );
                    collection.write().end_page(page);
                    let mut profile = state.profile.state;
                    let mut tab = profile.write();
                    tab.view = ProfileView::Own;
                    tab.show_profile(profile_value(), false, false);
                    tab.aggregates = aggregates;
                    tab.subtab = subtab;
                }
            });
            *handle.borrow_mut() = Some(state.clone());
            rsx! { ProfilePanel {} }
        }
    });
    // The first run of the effects: the panel records the language it starts with.
    let mut page = page;
    page.run_effects();
    (page, handle)
}

fn profile_value() -> ProfilePayload {
    profile()
}

fn with_state<R>(
    page: &mut Page,
    handle: &Rc<RefCell<Option<AppState>>>,
    change: impl FnOnce(&AppState) -> R,
) -> R {
    let state = handle.borrow().clone().expect("the panel rendered");
    page.update_with(|| change(&state))
}

fn switch_language(page: &mut Page, handle: &Rc<RefCell<Option<AppState>>>, code: &str) {
    with_state(page, handle, |state| {
        let remote = RemoteChange {
            key: PrefKeys::UI_LANG_V1.to_owned(),
            value: Some(code.to_owned()),
            source_id: "backend".to_owned(),
        };
        let mut prefs = state.prefs();
        prefs.write().apply_remote_change(&remote);
    });
    // The profile reacts in an effect, which the event loop runs between renders.
    page.run_effects();
}

fn position(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is rendered: {html}"))
}

/// The card of the first skin.
fn card_of(html: &str) -> String {
    let from = position(html, r#"<article class="col-card"#);
    html[from..from + html[from..].find("</article>").expect("a card")].to_owned()
}

fn picker_of(html: &str) -> String {
    let from = position(html, "col-champ-grid");
    html[from..from + html[from..].find("</aside>").expect("a rail")].to_owned()
}

fn selected_subtab(html: &str) -> &'static str {
    for tab in Subtab::ALL {
        let from = position(html, &format!(r#"id="profile-subtab-btn-{}""#, tab.id()));
        let tag = &html[from..from + html[from..].find('>').expect("a start tag")];
        if tag.contains(r#"aria-selected="true""#) {
            return tab.id();
        }
    }
    panic!("a sub-tab is selected: {html}");
}

/// Exhausts every image the collection was built with last (two errors each:
/// the request and its retry).
fn exhaust_images(page: &mut Page) {
    for _ in 0..2 {
        page.fire_latest_images("error");
    }
}

/// Whether the first pool row is open.
fn expanded_row(html: &str) -> bool {
    let from = position(html, r#"id="champ-pool-row-103""#);
    html[from..from + 200].contains(r#"aria-expanded="true""#)
}

/// The click listener of the first pool row of a panel on the pool sub-tab: the
/// seventh of its first render (the hero, the three sub-tabs and the rows).
const POOL_ROW: usize = 6;

#[test]
fn a_language_change_replaces_the_whole_profile_and_returns_to_the_overview() {
    // Open collection, an image that gave up, then the metadata arrives late: the
    // old UI re-renders the profile on a language change, so reopening the
    // collection builds new cards, new portraits, new snapshots and new attempts.
    let (mut page, handle) = panel(Subtab::Collection, loaded());
    let before = page.html();
    assert_eq!(selected_subtab(&before), "collection");
    assert!(before.contains("splash/Ahri_14.jpg"), "{before}");
    exhaust_images(&mut page);
    assert!(card_of(&page.html()).contains("img-missing"));

    // The metadata arrives late: the page keeps its sources.
    with_state(&mut page, &handle, |state| {
        let mut catalogs = state.data.static_data.state;
        catalogs.write().meta = catalog("AhriNewest");
    });
    let late = page.html();
    assert!(!late.contains("AhriNewest"), "no source moved: {late}");
    assert!(card_of(&late).contains("img-missing"));

    // The language changes: the whole profile is rendered again.
    let render_before = with_state(&mut page, &handle, |state| {
        state.profile.state.peek().render_seq.current()
    });
    switch_language(&mut page, &handle, "de");
    let german = page.html();
    assert_eq!(
        selected_subtab(&german),
        "overview",
        "`renderProfile` starts on the overview: {german}"
    );
    assert!(german.contains("profile-overview-grid"), "{german}");
    assert!(!german.contains("col-page"), "the collection is gone");
    let render_after = with_state(&mut page, &handle, |state| {
        state.profile.state.peek().render_seq.current()
    });
    assert!(render_after > render_before, "a new render of the profile");

    // Reopening the collection: fresh cards, portraits and attempts, and the
    // catalog of this moment.
    with_state(&mut page, &handle, |state| {
        let mut profile = state.profile.state;
        profile.write().select_subtab(Subtab::Collection);
    });
    let reopened = page.html();
    assert_eq!(selected_subtab(&reopened), "collection");
    assert!(
        reopened.contains("splash/AhriNewest_14.jpg"),
        "the page is built from the catalog of now, not the old snapshot"
    );
    let card = card_of(&reopened);
    assert!(!card.contains("img-missing"), "a fresh attempt: {card}");
    assert!(
        !picker_of(&reopened).contains("img-missing"),
        "a fresh portrait: {reopened}"
    );
    assert!(
        picker_of(&reopened).contains("champion/AhriNewest.png"),
        "the picker holds the catalog of now: {reopened}"
    );
}

#[test]
fn a_language_change_rebuilds_the_overview_and_the_pool_like_the_old_render() {
    // The pool: an open row is closed again; the sub-tab is the overview anyway.
    let (mut page, handle) = panel(Subtab::Pool, loaded());
    page.click(POOL_ROW);
    assert!(page.html().contains(r#"champ-pool-row"#));
    assert!(expanded_row(&page.html()));
    switch_language(&mut page, &handle, "de");
    let german = page.html();
    assert_eq!(selected_subtab(&german), "overview");
    assert!(!german.contains("champ-pool"), "{german}");
    with_state(&mut page, &handle, |state| {
        let mut profile = state.profile.state;
        profile.write().select_subtab(Subtab::Pool);
    });
    let pool = page.html();
    // The aggregates are loaded again by the new render (the headless backend
    // has none, so the pool shows its empty state); no row survives open.
    assert!(
        !pool.contains(r#"aria-expanded="true" aria-controls="champ-pool-detail"#),
        "{pool}"
    );
    assert!(
        pool.contains(&t("profile.window.pool", Lang::De).replace('&', "&#38;")),
        "and in German: {pool}"
    );
}

#[test]
fn a_language_change_that_names_no_other_language_does_not_render_the_profile_again() {
    // The language is validated like `I18N.getLang()`: an unknown code reads as
    // English, so a window that is English already renders nothing again.
    let (mut page, handle) = panel(Subtab::Collection, loaded());
    let seq = |page: &mut Page| {
        with_state(page, &handle, |state| {
            state.profile.state.peek().render_seq.current()
        })
    };
    let before = seq(&mut page);
    switch_language(&mut page, &handle, "xx");
    assert_eq!(seq(&mut page), before, "an unknown code is English");
    assert_eq!(selected_subtab(&page.html()), "collection");
    switch_language(&mut page, &handle, "en");
    assert_eq!(seq(&mut page), before, "English again is no change");
    switch_language(&mut page, &handle, "es");
    assert!(seq(&mut page) > before);
}

#[test]
fn a_language_change_without_a_profile_on_display_renders_nothing() {
    // `displayedProfileData && (profileView === "own" || "foreign")`.
    let handle: Rc<RefCell<Option<AppState>>> = Rc::default();
    let mut page = Page::new({
        let handle = handle.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            *handle.borrow_mut() = Some(state.clone());
            rsx! { ProfilePanel {} }
        }
    });
    let before = with_state(&mut page, &handle, |state| {
        state.profile.state.peek().render_seq.current()
    });
    switch_language(&mut page, &handle, "de");
    let after = with_state(&mut page, &handle, |state| {
        state.profile.state.peek().render_seq.current()
    });
    assert_eq!(before, after);
}

// The aggregates arrive.

fn collection_state_of(page: &mut Page, handle: &Rc<RefCell<Option<AppState>>>) -> (u64, u64) {
    with_state(page, handle, |state| {
        let collection = state.profile.collection.peek();
        let open = collection.page().expect("the collection is open");
        (open.id, open.build)
    })
}

#[test]
fn the_arrival_of_the_aggregates_replaces_the_open_collection_with_a_new_one() {
    // The aggregates are late; the collection opens, its filters change, an image
    // gives up. When `get_profile_stats` completes, `renderSubview()` builds the
    // collection anew: defaults, and images built from the catalog of now.
    let (mut page, handle) = panel(Subtab::Collection, Aggregates::Loading);
    let (first_page, _) = collection_state_of(&mut page, &handle);
    // Filters: the rarity grouping and a search.
    let current = first_page;
    with_state(&mut page, &handle, |state| {
        let mut collection = state.profile.collection;
        let assets = Rc::new(state.data.static_data.state.peek().assets());
        collection
            .write()
            .set_grouping(current, Grouping::Rarity, assets.clone());
        collection
            .write()
            .set_category(current, Category::Skins, assets);
    });
    let filtered = page.html();
    assert!(
        filtered.contains(r#"aria-pressed="true">Rarity"#),
        "{filtered}"
    );
    exhaust_images(&mut page);
    assert!(card_of(&page.html()).contains("img-missing"));

    // The metadata arrives late; nothing moves.
    with_state(&mut page, &handle, |state| {
        let mut catalogs = state.data.static_data.state;
        catalogs.write().meta = catalog("AhriNewest");
    });
    assert!(card_of(&page.html()).contains("img-missing"));

    // The aggregates arrive.
    with_state(&mut page, &handle, |state| {
        let mut profile = state.profile.state;
        profile.write().set_aggregates(loaded());
    });
    let arrived = page.html();
    assert_eq!(selected_subtab(&arrived), "collection", "the sub-tab stays");
    assert!(
        arrived.contains(r#"aria-pressed="true">Champion"#),
        "the controls are back to their defaults: {arrived}"
    );
    assert!(
        arrived.contains("splash/AhriNewest_14.jpg"),
        "the cards are built with the catalog of now: {arrived}"
    );
    assert!(
        !card_of(&arrived).contains("img-missing"),
        "a fresh attempt: {arrived}"
    );
    assert!(
        picker_of(&arrived).contains("champion/AhriNewest.png"),
        "{arrived}"
    );
    let (second_page, _) = collection_state_of(&mut page, &handle);
    assert!(second_page > first_page, "a new page of the collection");
}

#[test]
fn the_arrival_of_the_aggregates_also_replaces_the_pool_and_the_overview() {
    // `renderSubview()` builds whichever sub-view is active.
    let (mut page, handle) = panel(Subtab::Overview, Aggregates::Loading);
    let before = page.html();
    assert!(before.contains("state-card--loading"), "{before}");
    with_state(&mut page, &handle, |state| {
        let mut profile = state.profile.state;
        profile.write().set_aggregates(loaded());
    });
    let epoch_overview = with_state(&mut page, &handle, |state| {
        state.profile.state.peek().subview_epoch
    });
    assert!(epoch_overview > 0, "the sub-view was rendered");

    let (mut page, handle) = panel(Subtab::Pool, loaded());
    page.click(POOL_ROW);
    assert!(page.html().contains(r#"champ-pool-row"#));
    assert!(expanded_row(&page.html()));
    with_state(&mut page, &handle, |state| {
        let mut profile = state.profile.state;
        profile.write().set_aggregates(loaded());
    });
    assert!(
        !expanded_row(&page.html()),
        "the pool rows are built anew, closed"
    );
}

#[test]
fn a_click_on_the_active_sub_tab_builds_the_sub_view_anew() {
    // `switchTo(id)` renders the sub-view whether or not the tab changed.
    let (mut page, handle) = panel(Subtab::Pool, loaded());
    page.click(POOL_ROW);
    assert!(page.html().contains(r#"champ-pool-row"#));
    assert!(expanded_row(&page.html()));
    with_state(&mut page, &handle, |state| {
        let mut profile = state.profile.state;
        profile.write().select_subtab(Subtab::Pool);
    });
    assert!(!expanded_row(&page.html()));
}

// The chain: the aggregates assign through the one method that renders the
// sub-view, and an overtaken answer does not.

fn answers() -> Script {
    Script::default()
        .answer("get_season_ranks", vec![ok(json!([]))])
        .answer(
            "get_profile_stats",
            vec![ok(serde_json::to_value(stats()).unwrap())],
        )
        .answer("get_rank_history", vec![ok(json!([])), ok(json!([]))])
}

fn shown_of(host: &FakeHost) -> state::Shown {
    host.with_state(|tab| {
        tab.session.begin();
        tab.view = ProfileView::Own;
        tab.show_profile(profile(), false, false)
    })
}

#[test]
fn the_aggregates_render_the_sub_view_when_they_arrive_ok_or_failed_and_not_when_overtaken() {
    use state::load_details;
    for (label, script) in [
        ("answered", answers()),
        (
            "failed",
            Script::default()
                .answer("get_season_ranks", vec![ok(json!([]))])
                .answer("get_profile_stats", vec![err("db locked")])
                .answer("get_rank_history", vec![ok(json!([])), ok(json!([]))]),
        ),
    ] {
        let host = FakeHost::new();
        let shown = shown_of(&host);
        let before = host.with_state(|tab| tab.subview_epoch);
        wait_immediate(load_details(&host, &script, shown));
        let after = host.with_state(|tab| tab.subview_epoch);
        assert!(after > before, "{label}: the sub-view is rendered");
    }
    // An answer of an older render of the profile renders nothing.
    let host = FakeHost::new();
    let old = shown_of(&host);
    let newer = shown_of(&host);
    let before = host.with_state(|tab| tab.subview_epoch);
    wait_immediate(load_details(&host, &answers(), old));
    assert_eq!(host.with_state(|tab| tab.subview_epoch), before);
    wait_immediate(load_details(&host, &answers(), newer));
    assert!(host.with_state(|tab| tab.subview_epoch) > before);
}

#[test]
fn a_language_change_starts_the_detail_chains_of_the_new_render() {
    use state::on_language_change;
    let host = FakeHost::new();
    shown_of(&host);
    host.with_state(|tab| tab.subtab = Subtab::Collection);
    let started = host.started().len();
    on_language_change(&host);
    let tab = host.state.borrow();
    assert_eq!(tab.subtab, Subtab::Overview);
    assert!(matches!(tab.aggregates, Aggregates::Loading));
    drop(tab);
    assert_eq!(
        host.started().len(),
        started + 1,
        "the season ranks and the aggregates load again, like `renderProfile` does"
    );
    // Nothing on display: nothing to render.
    let empty = FakeHost::new();
    on_language_change(&empty);
    assert!(empty.started().is_empty());
    let _ = (Cell::new(0), ProfileState::default());
}

/// The part of the page between two markers.
fn between(html: &str, from: &str, to: &str) -> String {
    let start = position(html, from);
    let end = html[start..].find(to).map_or(html.len(), |end| start + end);
    html[start..end].to_owned()
}

#[test]
fn a_language_change_on_the_overview_builds_the_hero_and_the_overview_anew() {
    // The old render clears the body, so the images of the identity and of the
    // overview start their attempts over, whichever sub-tab is open.
    let (mut page, handle) = panel(Subtab::Overview, loaded());
    exhaust_images(&mut page);
    let exhausted = page.html();
    assert!(
        exhausted.contains("img-missing"),
        "an image gave up: {exhausted}"
    );
    switch_language(&mut page, &handle, "de");
    let german = page.html();
    assert!(
        !german.contains("img-missing"),
        "every image of the new render has a fresh attempt: {german}"
    );
}

#[test]
fn the_arrival_of_the_aggregates_builds_the_overview_anew() {
    // The history and the recap belong to the overview, which `renderSubview()`
    // builds again: their images start their attempts over.
    let (mut page, handle) = panel(Subtab::Overview, Aggregates::Loading);
    exhaust_images(&mut page);
    let before = page.html();
    let main = |html: &str| between(html, r#"class="profile-main""#, "</section></div></div>");
    assert!(
        main(&before).contains("img-missing"),
        "the history gave up: {before}"
    );
    with_state(&mut page, &handle, |state| {
        let mut profile = state.profile.state;
        profile.write().set_aggregates(loaded());
    });
    let after = page.html();
    assert!(
        !main(&after).contains("img-missing"),
        "the overview is new: {after}"
    );
}
