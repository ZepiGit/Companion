//! The trends page in a mounted column: a new page is a new DOM in the old UI
//! (`renderTrends` empties the host and builds again), so the champion icon
//! starts over with a fresh attempt; a language change leaves what is shown as
//! it was painted and the next render takes the new language; the view's
//! context follows the champion page's controls in the old handlers' order
//! (a rank or region change keeps the lane AUTO resolved to, even while the
//! reload it starts fails) and a trends link opens the view after the champion
//! it names.

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::{ChampionAsset, StaticMeta};
use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::prefs::RemoteChange;
use companion_core::rec_model::{browse_context, AfterMeta, AfterRec, EmptyBox};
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
    json!([
        { "version": "16.14", "rate": base - 0.2, "rank": 12 },
        { "version": "16.15", "rate": base, "rank": 10, "average": base - 1.0 },
    ])
}

/// The markup without the points' `<title>`s (their average line follows the
/// current language at hover).
fn without_titles(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find("<title>") {
        out.push_str(&rest[..start]);
        let end = rest[start..].find("</title>").expect("the title closes") + start;
        rest = &rest[end + "</title>".len()..];
    }
    out.push_str(rest);
    out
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
fn a_language_change_keeps_the_shown_page_and_the_next_render_takes_it() {
    let slot: Slot = Rc::default();
    let mut page = mounted_content(slot.clone());
    page.settle();
    give_up(&mut page);
    let before = page.listener_count("error");
    assert_eq!(missing(&page.html()), 1);
    let english = page.html();
    assert!(english.contains(">Win rate<"));

    let average = |lang: Lang| {
        format!(
            "{}: 51.00%</title>",
            companion_core::i18n::t("trends.championAverage", lang)
        )
    };
    assert!(english.contains(&average(Lang::En)), "{english}");

    let state = slot.borrow().clone().expect("the page mounted");
    page.update(|| remote(&state, PrefKeys::UI_LANG_V1, "de"));
    page.run_effects();
    let html = page.html();
    assert_eq!(
        without_titles(&html),
        without_titles(&english),
        "the painted page keeps the language it was painted in"
    );
    assert_eq!(page.listener_count("error"), before, "nothing was rebuilt");
    // A hover reads the average's name now: the titles say it in German, the
    // point's own line stays as it was painted.
    assert!(html.contains(&average(Lang::De)), "{html}");
    assert!(!html.contains(&average(Lang::En)), "{html}");
    assert!(html.contains("\nWin rate: 52.00% · 10th\n"), "{html}");

    // The next render is in the language of its moment.
    let german = companion_core::i18n::t("trends.winRate", Lang::De).into_owned();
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
            let request = trends.load(env).expect("a request");
            trends.settled(&request, Ok(answer()), |_| icon);
        });
    });
    let html = page.html();
    assert!(html.contains(&format!(">{german}<")), "{html}");
    assert!(!html.contains(">Win rate<"), "{html}");
    assert!(
        html.contains("52.00%"),
        "the numbers are the answer's: {html}"
    );
}

#[test]
fn a_state_box_keeps_its_language_too() {
    let slot: Slot = Rc::default();
    let mut page = Page::new({
        let slot = slot.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            use_hook(|| {
                seed_meta(&state);
                let next = TrendsNext {
                    champion_id: Some(266.0),
                    position: Some("ADC".to_owned()),
                    ..TrendsNext::default()
                };
                state.data.champs.trends.run(&state, |page, env| {
                    page.set_context(&next, env);
                    page.open(env, true);
                });
                slot.replace(Some(state.clone()));
            });
            rsx! { TrendsContent {} }
        }
    });
    page.settle();
    let loading = companion_core::i18n::t("trends.loading", Lang::En).into_owned();
    assert!(page.html().contains(&loading));
    let state = slot.borrow().clone().expect("the page mounted");
    page.update(|| remote(&state, PrefKeys::UI_LANG_V1, "es"));
    page.run_effects();
    assert!(
        page.html().contains(&loading),
        "the loading line stays: {}",
        page.html()
    );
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

/// The champion page of `champion` after a recommendation that resolved the
/// lane tab AUTO to `lane`.
fn resolved(state: &AppState, champion: i64, slug: &str, lane: &str) {
    begin(state, champion);
    let mut page = state.data.champs.detail.page;
    let mut page = page.write();
    page.last_rec = Some(json!({ "position": lane, "championId": champion }));
    page.last_champ = Some(
        serde_json::from_value::<ChampionAsset>(json!({ "slug": slug, "name": slug }))
            .expect("a champion row"),
    );
}

/// The recommendation load the page waits for fails: its meta half settles,
/// then the provider answer is a rejection.
fn fail_the_held_recommendation(state: &AppState) {
    let mut page = state.data.champs.detail.page;
    let now = page.peek().requested().cloned().expect("a load is running");
    let seq = page.peek().seq();
    let champ: ChampionAsset =
        serde_json::from_value(json!({ "slug": "Ahri", "name": "Ahri" })).expect("a champion row");
    let rec = match page
        .write()
        .meta_settled(seq, Ok(()), &now, Some(&champ), Lang::En)
    {
        AfterMeta::Proceed { rec, .. } => rec,
        other => panic!("the held load reaches its provider call: {other:?}"),
    };
    let after = page
        .write()
        .rec_settled(rec.seq, Err("provider down".to_owned()), &now, Lang::En);
    assert!(matches!(after, AfterRec::Failed), "{after:?}");
}

#[test]
fn the_context_follows_the_champion_pages_controls() {
    let slot: Slot = Rc::default();
    let mut page = mounted_column(slot.clone());
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();
    let context = || trends.page.peek().context().cloned();

    // No champion yet: nothing to follow.
    page.run_effects();
    assert!(context().is_none());

    // A pick: the reload emptied the recommendation, AUTO stays AUTO.
    page.update_in_app(|| state.data.champs.detail.select(&state, 103, false));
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

    // A lane tab.
    page.update_in_app(|| state.data.champs.set_rec_pos(&state, "MID"));
    assert_eq!(context().expect("a context").position, "MID");

    // The rank and the region controls. (The stub backend refuses the
    // writes, so the store rolls each one back afterwards; the view took the
    // value the handler stored.)
    page.update_in_app(|| state.data.champs.choose_rank(&state, "diamond"));
    assert_eq!(
        context().expect("a context").tier.as_deref(),
        Some("diamond")
    );
    page.update_in_app(|| state.data.champs.choose_region(&state, "EUW"));
    assert_eq!(context().expect("a context").region.as_deref(), Some("EUW"));
    assert_eq!(
        trends.page.peek().seq(),
        0,
        "still no load: the panel is closed"
    );

    // A setting another window stored reaches no handler of this page: the
    // old page's view keeps its context (nothing calls `syncChampionTrends`).
    let triple = |context: companion_core::trends::TrendsContext| {
        (context.position, context.tier, context.region)
    };
    let before = triple(context().expect("a context"));
    page.update(|| remote(&state, PrefKeys::REC_TIER_V1, "gold"));
    page.update(|| remote(&state, PrefKeys::REC_REGION_V1, "KR"));
    page.update(|| state.data.champs.rec_pos.clone().set("TOP".to_owned()));
    page.run_effects();
    assert_eq!(triple(context().expect("a context")), before);
    assert_eq!(before.0, "MID");
}

#[test]
fn an_open_panel_loads_again_when_the_rank_changes() {
    let slot: Slot = Rc::default();
    let mut page = mounted_column(slot.clone());
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();
    page.update(|| state.data.champs.rec_pos.clone().set("ADC".to_owned()));
    page.update_in_app(|| state.data.champs.detail.select(&state, 266, false));
    page.update_in_app(|| trends.open(&state));
    let seq = trends.page.peek().seq();
    assert!(seq >= 1);
    assert!(trends.page.peek().is_active());

    page.update_in_app(|| state.data.champs.choose_rank(&state, "diamond"));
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
fn auto_keeps_its_resolved_lane_when_the_rank_changes_and_the_reload_fails() {
    let slot: Slot = Rc::default();
    let mut page = mounted_column(slot.clone());
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();

    // Ahri's recommendation resolved the lane tab AUTO to MID; Trends is open.
    page.update(|| resolved(&state, 103, "Ahri", "MID"));
    page.update_in_app(|| {
        trends.sync(&state);
        trends.open(&state);
    });
    assert_eq!(
        trends.hash.peek().as_str(),
        "#/champions/103/trends/mid?region=GLOBAL&tier=emerald"
    );
    let seq = trends.page.peek().seq();

    // A new rank: the reload empties the recommendation and waits for it, the
    // view already asks for MID in the new rank.
    page.update_in_app(|| state.data.champs.choose_rank(&state, "diamond"));
    assert!(
        state.data.champs.detail.page.peek().last_rec.is_none(),
        "the reload emptied the recommendation"
    );
    let asked = trends.page.peek().context().cloned().expect("a context");
    assert_eq!(
        (asked.position.as_str(), asked.tier.as_deref()),
        ("MID", Some("diamond"))
    );
    assert!(trends.page.peek().seq() > seq, "a new load");
    // The load went out (the stub backend fails it at once); the view does
    // not wait for a lane.
    assert!(
        matches!(&trends.page.peek().content, Content::Message(message)
            if message.key == "trends.loading" || message.key == "trends.failed"),
        "the view loads: {:?}",
        trends.page.peek().content
    );
    assert_eq!(
        trends.hash.peek().as_str(),
        "#/champions/103/trends/mid?region=GLOBAL&tier=diamond"
    );
    let seq = trends.page.peek().seq();

    // The held recommendation fails: the view keeps its context and its load.
    page.update(|| fail_the_held_recommendation(&state));
    page.run_effects();
    assert!(matches!(
        state.data.champs.detail.page.peek().empty,
        EmptyBox::Card { .. }
    ));
    let kept = trends.page.peek().context().cloned().expect("a context");
    assert_eq!(
        (kept.position.as_str(), kept.tier.as_deref()),
        ("MID", Some("diamond"))
    );
    assert_eq!(trends.page.peek().seq(), seq, "nothing asked again");

    // The next rank change has no resolved lane any more, like the old page.
    page.update_in_app(|| state.data.champs.choose_rank(&state, "master"));
    assert_eq!(
        trends
            .page
            .peek()
            .context()
            .map(|context| context.position.clone()),
        Some("AUTO".to_owned())
    );
}

#[test]
fn auto_keeps_its_resolved_lane_when_the_region_changes() {
    let slot: Slot = Rc::default();
    let mut page = mounted_column(slot.clone());
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();
    page.update(|| resolved(&state, 103, "Ahri", "MID"));
    page.update_in_app(|| {
        trends.sync(&state);
        trends.open(&state);
    });
    page.update_in_app(|| state.data.champs.choose_region(&state, "KR"));
    assert_eq!(
        trends.hash.peek().as_str(),
        "#/champions/103/trends/mid?region=KR&tier=emerald"
    );

    // A pick of another champion is AUTO again (the pick reloads first).
    page.update_in_app(|| state.data.champs.detail.select(&state, 266, false));
    assert_eq!(
        trends
            .page
            .peek()
            .context()
            .map(|context| (context.champion_id, context.position.clone())),
        Some((266, "AUTO".to_owned()))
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
    // The champion page replaced the link's rank with the stored one before
    // the view loaded.
    assert_eq!(
        trends.hash.peek().as_str(),
        "#/champions/266/trends/adc?region=GLOBAL&tier=emerald"
    );
}

#[test]
fn a_link_takes_the_stored_rank_and_region_of_the_champion_page() {
    let slot: Slot = Rc::default();
    let mut page = mounted_column(slot.clone());
    page.settle();
    let state = slot.borrow().clone().expect("the column mounted");
    let trends = state.data.champs.trends.clone();
    page.update(|| {
        remote(&state, PrefKeys::REC_TIER_V1, "platinum");
        remote(&state, PrefKeys::REC_REGION_V1, "EUW");
    });
    // The page shows Ahri; the link names Aatrox with its own rank and region.
    page.update_in_app(|| state.data.champs.detail.select(&state, 103, false));
    let before = trends.page.peek().seq();
    // The restore itself, before the champion page loads the pick: the view
    // asks once, already for the stored rank and region.
    let link = companion_core::trends::route::parse_deep_link(
        "#/champions/266/trends/adc?region=kr&tier=diamond",
    )
    .expect("a trends link");
    page.update_in_app(|| trends.restore(&state, link));
    let asked = trends.page.peek().context().cloned().expect("a context");
    assert_eq!(
        (asked.tier.as_deref(), asked.region.as_deref()),
        (Some("platinum"), Some("EUW"))
    );
    assert_eq!(
        trends.hash.peek().as_str(),
        "#/champions/266/trends/adc?region=EUW&tier=platinum"
    );
    assert_eq!(
        trends.page.peek().seq(),
        before + 2,
        "`showBuild` of the pick and one load"
    );
    assert!(trends.page.peek().is_active());

    // The champion page then loads the pick and hands over the same context.
    page.run_effects();
    let shown = trends.page.peek().context().cloned().expect("a context");
    assert_eq!(
        (
            shown.champion_id,
            shown.position.as_str(),
            shown.tier.as_deref(),
            shown.region.as_deref()
        ),
        (266, "ADC", Some("platinum"), Some("EUW"))
    );
    assert_eq!(
        trends.hash.peek().as_str(),
        "#/champions/266/trends/adc?region=EUW&tier=platinum"
    );
    // One load: the panel was closed while the hand-offs moved the context
    // (the `showBuild` of the pick counts once), and the champion page's own
    // load of the pick hands over the same context.
    assert_eq!(trends.page.peek().seq(), before + 2);
    assert_eq!(state.data.champs.detail.page.peek().champion, Some(266));
}

#[test]
fn the_charts_lay_out_at_the_measured_width() {
    let sixteen = json!({
        "status": "available", "mode": "RIFT", "position": "ADC", "championId": 266,
        "patch": "16.16", "population": 44,
        "metrics": {
            "winRate": (1..=16).map(|at| json!({ "version": format!("16.{at}"), "rate": 50.0 + f64::from(at % 4) / 2.0, "rank": 6 })).collect::<Vec<_>>(),
            "pickRate": [], "banRate": [],
        },
        "gameLength": [],
    });
    let slot: Slot = Rc::default();
    let mut page = Page::new({
        let slot = slot.clone();
        let sixteen = sixteen.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            let sixteen = sixteen.clone();
            use_hook(|| {
                seed_meta(&state);
                let next = TrendsNext {
                    champion_id: Some(266.0),
                    position: Some("ADC".to_owned()),
                    ..TrendsNext::default()
                };
                state.data.champs.trends.run(&state, |page, env| {
                    page.set_context(&next, env);
                    let request = page.open(env, true).fetch.expect("a request");
                    page.settled(&request, Ok(sixteen), |_| String::new());
                });
                slot.replace(Some(state.clone()));
            });
            rsx! { TrendsContent {} }
        }
    });
    page.settle();
    let labels = |html: &str| html.matches("trend-axis-label trend-axis-x").count();
    // Before the container is measured: the canvas of the 1080x720 window.
    assert_eq!(labels(&page.html()), 8, "460 wide: every second label");
    assert!(page.html().contains(r#"viewBox="0 0 460 205""#));

    let state = slot.borrow().clone().expect("the page mounted");
    let mut width = state.data.champs.trends.width;
    page.update(|| width.set(Some(465.0)));
    let html = page.html();
    assert_eq!(labels(&html), 16, "465 wide: every label fits");
    assert!(html.contains(r#"viewBox="0 0 465 205""#), "{html}");
    assert!(html.contains(r#"width="465""#) && html.contains(r#"height="205""#));
    page.update(|| width.set(Some(464.0)));
    assert_eq!(
        labels(&page.html()),
        8,
        "464 wide: every second label again"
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
