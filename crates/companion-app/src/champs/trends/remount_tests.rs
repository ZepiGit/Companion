//! The trends page in a mounted column: a new page is a new DOM in the old UI
//! (`renderTrends` empties the host and builds again), so the champion icon
//! starts over with a fresh attempt; a language change repaints the texts and
//! rebuilds nothing; the view's context follows the champion page and a trends
//! link opens the view after the champion it names.

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::StaticMeta;
use companion_core::prefs::keys as PrefKeys;
use companion_core::prefs::RemoteChange;
use companion_core::rec_model::browse_context;
use companion_core::shell::{Mode, TabId};
use companion_core::trends::page::Content;
use companion_core::trends::TrendsNext;
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::TrendsContent;
use crate::champs::detail::{DetailColumn, DetailTab};
use crate::data::static_data::CatalogState;
use crate::dom_tests::Page;
use crate::state::AppState;

fn meta() -> StaticMeta {
    let champion = |slug: &str| json!({ "slug": slug, "name": slug, "title": "", "tags": [], "abilities": {} });
    StaticMeta::from_value(&json!({
        "version": "16.18.1",
        "champions": { "103": champion("Ahri"), "266": champion("Aatrox") },
        "runes": {}, "spells": {}, "runeTrees": [],
    }))
    .expect("the meta parses")
}

fn series(base: f64) -> Value {
    json!([{ "version": "16.14", "rate": base - 0.2, "rank": 12 }, { "version": "16.15", "rate": base, "rank": 10 }])
}

fn answer() -> Value {
    json!({
        "status": "available", "mode": "RIFT", "position": "ADC", "championId": 266,
        "patch": "16.15", "population": 44,
        "metrics": { "winRate": series(52.0), "pickRate": series(7.0), "banRate": series(2.0) },
        "gameLength": [],
    })
}

fn seed_meta(state: &AppState) {
    let mut data = state.data.static_data.state;
    data.write().meta = CatalogState::Ready(meta());
}

/// Opens the view for Aatrox in the ADC lane and answers at once.
fn show_page(state: &AppState) {
    let trends = state.data.champs.trends.clone();
    let next = TrendsNext {
        champion_id: Some(266.0),
        position: Some("ADC".to_owned()),
        tier: Some("emerald".to_owned()),
        region: Some("GLOBAL".to_owned()),
        ..TrendsNext::default()
    };
    let icon = state
        .data
        .static_data
        .state
        .peek()
        .assets()
        .champ_icon_url(266)
        .expect("the icon url");
    trends.run(state, |page, env| {
        page.set_context(&next, env);
        let request = page.open(env, true).fetch.expect("a request");
        page.settled(&request, Ok(answer()), |_| icon);
    });
}

type Slot = Rc<RefCell<Option<AppState>>>;

/// A setting the backend reports: it stays, where a write of the page would be
/// rolled back by the stub backend that refuses it.
fn remote(state: &AppState, key: &str, value: &str) {
    let change = RemoteChange {
        key: key.to_owned(),
        value: Some(value.to_owned()),
        source_id: "backend".to_owned(),
    };
    let mut prefs = state.prefs();
    prefs.write().apply_remote_change(&change);
}

fn mounted_content(slot: Slot) -> Page {
    Page::new(move || {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook(|| {
            seed_meta(&state);
            show_page(&state);
            slot.replace(Some(state.clone()));
        });
        rsx! { TrendsContent {} }
    })
}

fn missing(html: &str) -> usize {
    html.matches("img-missing").count()
}

fn give_up(page: &mut Page) {
    let images = page.listener_count("error");
    assert!(images >= 1, "the page has its champion icon");
    for _ in 0..4 {
        for nth in 0..images {
            page.fire_image("error", nth);
        }
    }
}

#[test]
fn a_new_page_gives_the_champion_icon_a_fresh_attempt() {
    let slot: Slot = Rc::default();
    let mut page = mounted_content(slot.clone());
    page.settle();
    assert!(page.html().contains("trends-champion-icon"));
    give_up(&mut page);
    assert_eq!(
        missing(&page.html()),
        1,
        "the icon that failed gave up: {}",
        page.html()
    );

    // The same answer again is a new render: a new DOM, a new image.
    let state = slot.borrow().clone().expect("the page mounted");
    let before = page.listener_count("error");
    page.update(|| {
        let icon = state
            .data
            .static_data
            .state
            .peek()
            .assets()
            .champ_icon_url(266)
            .expect("the icon url");
        state.data.champs.trends.run(&state, |trends, env| {
            let request = trends.open(env, true).fetch.expect("a request");
            trends.settled(&request, Ok(answer()), |_| icon);
        });
    });
    assert_eq!(
        missing(&page.html()),
        0,
        "the rebuilt page starts the icon over: {}",
        page.html()
    );
    assert!(
        page.listener_count("error") > before,
        "the rebuilt image is a new element"
    );
}

#[test]
fn a_language_change_repaints_the_texts_and_rebuilds_nothing() {
    let slot: Slot = Rc::default();
    let mut page = mounted_content(slot.clone());
    page.settle();
    give_up(&mut page);
    let before = page.listener_count("error");
    assert_eq!(missing(&page.html()), 1);
    assert!(page.html().contains("Win rate"));

    let state = slot.borrow().clone().expect("the page mounted");
    page.update(|| remote(&state, PrefKeys::UI_LANG_V1, "de"));
    let html = page.html();
    assert!(
        !html.contains(">Win rate<"),
        "the labels are translated: {html}"
    );
    assert!(html.contains("52.00%"), "the numbers stay: {html}");
    assert_eq!(
        missing(&html),
        1,
        "nothing was rebuilt: the icon stays as it was"
    );
    assert_eq!(page.listener_count("error"), before);
}

fn mounted_column(slot: Slot) -> Page {
    Page::new(move || {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook(|| {
            seed_meta(&state);
            slot.replace(Some(state.clone()));
        });
        rsx! { DetailColumn {} }
    })
}

fn begin(state: &AppState, champion: i64) {
    let mut page = state.data.champs.detail.page;
    let now = browse_context(
        Some(champion),
        Mode::Rift,
        "AUTO",
        "GLOBAL",
        "emerald",
        None,
    );
    page.write().begin(champion, now);
}

#[test]
fn the_context_follows_the_champion_page() {
    let slot: Slot = Rc::default();
    let mut page = mounted_column(slot.clone());
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();
    let context = || trends.page.peek().context().cloned();

    // No champion yet: nothing to follow.
    page.run_effects();
    assert!(context().is_none());

    page.update(|| begin(&state, 103));
    page.run_effects();
    let shown = context().expect("a context for Ahri");
    assert_eq!(
        (
            shown.champion_id,
            shown.position.as_str(),
            shown.name.as_str()
        ),
        (103, "AUTO", "Ahri")
    );
    assert_eq!(shown.tier.as_deref(), Some("emerald"));
    assert_eq!(shown.region.as_deref(), Some("GLOBAL"));
    assert!(
        !trends.page.peek().is_active(),
        "a closed panel loads nothing"
    );

    page.update(|| state.data.champs.rec_pos.clone().set("MID".to_owned()));
    page.run_effects();
    assert_eq!(context().expect("a context").position, "MID");

    page.update(|| remote(&state, PrefKeys::REC_TIER_V1, "diamond"));
    page.update(|| remote(&state, PrefKeys::REC_REGION_V1, "EUW"));
    page.run_effects();
    let shown = context().expect("a context");
    assert_eq!(shown.tier.as_deref(), Some("diamond"));
    assert_eq!(shown.region.as_deref(), Some("EUW"));
    assert_eq!(
        trends.page.peek().seq(),
        0,
        "still no load: the panel is closed"
    );
}

#[test]
fn an_open_panel_loads_again_when_the_rank_changes() {
    let slot: Slot = Rc::default();
    let mut page = mounted_column(slot.clone());
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();
    page.update(|| state.data.champs.rec_pos.clone().set("ADC".to_owned()));
    page.update(|| begin(&state, 266));
    page.run_effects();
    page.update_in_app(|| trends.open(&state));
    page.run_effects();
    let seq = trends.page.peek().seq();
    assert!(seq >= 1);
    assert!(trends.page.peek().is_active());

    page.update(|| remote(&state, PrefKeys::REC_TIER_V1, "diamond"));
    page.run_effects();
    assert!(
        trends.page.peek().seq() > seq,
        "a new rank is a new load of the open panel"
    );
    assert_eq!(
        trends.hash.peek().as_str(),
        "#/champions/266/trends/adc?region=GLOBAL&tier=diamond"
    );
}

#[test]
fn a_trends_link_opens_the_view_after_the_champion_it_names() {
    let slot: Slot = Rc::default();
    let mut page = mounted_column(slot.clone());
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();

    page.update(|| {
        trends.hash_changed("#/champions/266/trends/adc?region=global&tier=diamond".to_owned())
    });
    page.run_effects();

    assert_eq!(
        *state.active_tab.peek(),
        TabId::Recs,
        "the link opens the champs tab"
    );
    assert_eq!(state.data.champs.rec_pos.peek().as_str(), "ADC");
    let picked = state
        .data
        .champion
        .current
        .peek()
        .clone()
        .expect("the champion was picked");
    assert_eq!((picked.id, picked.name.as_str()), (266, "Aatrox"));
    assert!(
        !state.data.champion.picks.peek().1,
        "the pick does not bring the build view back"
    );
    assert_eq!(*state.data.champs.detail.tab.peek(), DetailTab::Trends);
    let shown = trends.page.peek();
    assert!(shown.is_active());
    assert_eq!(
        shown.context().map(|context| context.champion_id),
        Some(266)
    );
    assert!(
        matches!(shown.content, Content::Message(_)),
        "the view loads or has failed"
    );
}

#[test]
fn a_link_waits_for_the_names_and_other_hashes_are_left_alone() {
    let slot: Slot = Rc::default();
    let mut page = Page::new({
        let slot = slot.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            use_hook(|| {
                slot.replace(Some(state.clone()));
            });
            rsx! { DetailColumn {} }
        }
    });
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();

    page.update(|| trends.hash_changed("#/champions/266/trends/adc".to_owned()));
    page.run_effects();
    assert_ne!(
        *state.active_tab.peek(),
        TabId::Recs,
        "the names are not in yet"
    );
    assert!(!trends.page.peek().is_active());

    page.update(|| seed_meta(&state));
    page.run_effects();
    assert_eq!(*state.active_tab.peek(), TabId::Recs);
    assert!(trends.page.peek().is_active());

    // Another hash neither restores nor clears anything.
    let seq = trends.page.peek().seq();
    page.update(|| trends.hash_changed("#/profile".to_owned()));
    page.run_effects();
    assert_eq!(trends.page.peek().seq(), seq);
}
