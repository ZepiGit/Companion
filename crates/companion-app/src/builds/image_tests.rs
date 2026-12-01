//! The builds tab's images go through the shared fallback image: a first
//! failed load gets the one retry with the cache-buster (`imgEl` of
//! ui/dom.js), and a second failure hides the image instead of leaving a
//! broken one. The pages run headless: the timer of the retry ends as soon as
//! the page settles (see `dom_tests`).

use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::assets_url::{parse_item_db, Assets, ChampionAsset, StaticMeta};
use companion_core::items::ItemDb;
use companion_ipc::payloads::{ProBuildsResponse, ProMatch};
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::probuilds_card::ProList;
use super::{BuildsTab, Shared};
use crate::data::champion::SelectOptions;
use crate::data::static_data::{CatalogState, StaticDataState};
use crate::dom_tests::Page;
use crate::state::AppState;

const VERSION: &str = "16.18.1";

fn meta() -> StaticMeta {
    StaticMeta {
        version: VERSION.to_owned(),
        champions: BTreeMap::from([(
            131,
            ChampionAsset {
                slug: "Diana".to_owned(),
                name: "Diana".to_owned(),
                title: String::new(),
                abilities: BTreeMap::new(),
            },
        )]),
        runes: BTreeMap::new(),
        spells: BTreeMap::new(),
        rune_trees: None,
    }
}

fn item_rows() -> Value {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../companion-core/tests/fixtures/items-16.18.1.json"
    ))
    .expect("the item fixture parses");
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        VERSION,
        "en_US",
    )
    .expect("the fixture normalizes");
    serde_json::to_value(db.items()).expect("rows serialize")
}

/// The number of `<img` tags in front of the first one that carries `needle`:
/// the position of that image among the page's image listeners, which the page
/// numbers in creation order.
fn image_index(html: &str, needle: &str) -> usize {
    let at = html
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} is missing in the output: {html}"));
    let open = html[..at].rfind("<img").expect("an img tag in front");
    html[..open].matches("<img").count()
}

/// The `<img ...>` tag that carries `needle`.
fn img_tag<'a>(html: &'a str, needle: &str) -> &'a str {
    let at = html
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} is missing in the output: {html}"));
    let open = html[..at].rfind("<img").expect("an img tag in front");
    let close = at + html[at..].find('>').expect("a closing bracket");
    &html[open..=close]
}

fn pro_page() -> Page {
    let matches: Vec<ProMatch> = serde_json::from_value::<ProBuildsResponse>(json!({
        "matches": [{
            "name": "Pro0",
            "win": true,
            "finalBuild": [6653, 3020],
            "timestamp": 1_699_000_000_000u64,
        }]
    }))
    .expect("the match parses")
    .matches;
    Page::new(move || {
        let assets = Assets::from_catalogs(None, Some(meta()));
        rsx! {
            ProList {
                matches: matches.clone(),
                now_ms: 1_700_000_000_000u64,
                lang: companion_core::i18n::Lang::En,
                assets: Shared(Rc::new(assets)),
                detail_assets: move |_| Shared(Rc::new(Assets::from_catalogs(None, Some(meta())))),
                generation: 0,
                expanded: false,
                open: None,
                on_toggle: move |_: usize| {},
                on_favorite: move |_: usize| {},
            }
        }
    })
}

#[test]
fn a_pro_row_item_that_fails_once_loads_on_the_retry() {
    let mut page = pro_page();
    let html = page.html();
    let first = "/item/6653.png";
    assert!(
        img_tag(&html, first).contains(r#"class="pb-item""#),
        "{html}"
    );
    let index = image_index(&html, first);

    page.fire_image("error", index);
    let retried = page.html();
    let tag = img_tag(&retried, "_lolc_retry=1");
    assert!(
        tag.contains(&format!("{first}?_lolc_retry=1")) && !tag.contains("img-missing"),
        "the failed item loads again with the cache-buster: {retried}"
    );
    assert!(
        !retried.contains("3020.png?_lolc_retry"),
        "only the image that failed is retried: {retried}"
    );

    page.fire_image("load", index);
    assert!(
        page.html().contains("6653.png?_lolc_retry=1"),
        "a load after the retry keeps the retry source"
    );
}

#[test]
fn a_pro_row_item_that_fails_twice_hides_itself() {
    let mut page = pro_page();
    let index = image_index(&page.html(), "/item/6653.png");
    page.fire_image("error", index);
    page.fire_image("error", index);
    let html = page.html();
    assert!(
        html.contains("pb-item img-missing"),
        "a second failure marks the image missing: {html}"
    );
    assert!(
        !html.contains("6653.png"),
        "the missing image carries no src: {html}"
    );
}

/// A catalog whose keystone rune carries `name`.
fn rune_catalog(name: &str) -> Assets {
    let mut meta = meta();
    meta.runes.insert(
        8112,
        companion_core::assets_url::RuneAsset {
            icon: "perk-images/Styles/Domination/Electrocute/Electrocute.png".to_owned(),
            name: name.to_owned(),
            tree: Some(8100),
        },
    );
    Assets::from_catalogs(None, Some(meta))
}

type Handles =
    Rc<std::cell::Cell<Option<(Signal<Option<usize>>, Signal<Shared<Assets>>, Signal<u64>)>>>;

/// One pro row with runes, its open row, the catalog of the moment and the
/// list's generation all driven from outside. The rows are built with the
/// catalog the page starts with.
fn detail_page() -> (Page, Handles) {
    let handles: Handles = Rc::default();
    let matches: Vec<ProMatch> = serde_json::from_value::<ProBuildsResponse>(json!({
        "matches": [{
            "name": "Pro0",
            "win": true,
            "finalBuild": [6653],
            "runes": { "primary": [8112], "secondary": [], "shards": [] },
            "timestamp": 1_699_000_000_000u64,
        }]
    }))
    .expect("the match parses")
    .matches;
    let page = Page::new({
        let handles = handles.clone();
        move || {
            let open = use_signal(|| None);
            let catalog = use_signal(|| Shared(Rc::new(rune_catalog("Electrocute"))));
            let generation = use_signal(|| 0_u64);
            let rows = use_hook(|| catalog.peek().clone());
            handles.set(Some((open, catalog, generation)));
            rsx! {
                ProList {
                    matches: matches.clone(),
                    now_ms: 1_700_000_000_000u64,
                    lang: companion_core::i18n::Lang::En,
                    assets: rows.clone(),
                    detail_assets: move |_| catalog.peek().clone(),
                    generation: generation(),
                    expanded: false,
                    open: open(),
                    on_toggle: move |_: usize| {},
                    on_favorite: move |_: usize| {},
                }
            }
        }
    });
    (page, handles)
}

/// The detail of a pro row is built on its first opening, with the catalog
/// of that moment (`buildProDetail` reads `LolData` then), not with the one
/// the rows were built with.
#[test]
fn a_pro_detail_takes_the_catalog_of_its_first_opening() {
    let (mut page, handles) = detail_page();
    let (mut open, mut catalog, _) = handles.get().expect("the page rendered");
    assert!(
        !page.html().contains("rune-icon"),
        "no detail before the first opening"
    );
    page.update(|| catalog.set(Shared(Rc::new(rune_catalog("Renamed keystone")))));
    page.update(|| open.set(Some(0)));
    let html = page.html();
    assert!(
        img_tag(&html, "rune-icon keystone").contains(r#"title="Renamed keystone""#),
        "the detail reads the catalog of its first opening: {html}"
    );
    // A later catalog does not rebuild a detail that exists.
    page.update(|| open.set(None));
    page.update(|| catalog.set(Shared(Rc::new(rune_catalog("Third name")))));
    page.update(|| open.set(Some(0)));
    assert!(img_tag(&page.html(), "rune-icon keystone").contains(r#"title="Renamed keystone""#));
}

/// Collapsing only hides the detail, like `row._collapse()`: its elements and
/// what their images went through stay until the list is built anew.
#[test]
fn a_collapsed_pro_detail_keeps_its_elements_and_image_attempts() {
    let (mut page, handles) = detail_page();
    let (mut open, _, mut generation) = handles.get().expect("the page rendered");
    page.update(|| open.set(Some(0)));
    let html = page.html();
    let index = image_index(&html, "rune-icon keystone");
    page.fire_image("error", index);
    page.fire_image("error", index);
    assert!(
        page.html().contains("rune-icon keystone img-missing"),
        "{}",
        page.html()
    );

    page.update(|| open.set(None));
    let closed = page.html();
    assert!(
        closed.contains("rune-icon keystone img-missing"),
        "the collapsed detail stays in the document: {closed}"
    );
    assert!(closed.contains(r#"class="pb-detail" hidden"#), "{closed}");
    page.update(|| open.set(Some(0)));
    assert!(
        page.html().contains("rune-icon keystone img-missing"),
        "reopening shows the same elements, no new attempt: {}",
        page.html()
    );

    // A new list builds new rows and details.
    page.update(|| open.set(None));
    page.update(|| generation.set(1));
    assert!(
        !page.html().contains("rune-icon"),
        "the new rows have no detail yet"
    );
    page.update(|| open.set(Some(0)));
    let fresh = page.html();
    assert!(
        fresh.contains("rune-icon keystone") && !fresh.contains("img-missing"),
        "the new detail starts over: {fresh}"
    );
}

/// The tab with Diana, her builds and the item catalog, the way the shell
/// mounts it.
fn tab_page() -> Page {
    Page::new(|| {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook({
            let state = state.clone();
            move || {
                let mut catalogs = state.data.static_data.state;
                let mut loaded = StaticDataState::default();
                let rows = item_rows();
                loaded.items = CatalogState::Ready(parse_item_db(&rows).expect("rows parse"));
                loaded.item_rows = Some(rows);
                loaded.meta = CatalogState::Ready(meta());
                catalogs.set(loaded);
                state
                    .data
                    .champion
                    .select(&state, 131, "Diana", SelectOptions::default());
            }
        });
        rsx! { BuildsTab {} }
    })
}

#[test]
fn a_search_result_that_fails_once_loads_on_the_retry() {
    let mut page = tab_page();
    let html = page.html();
    let grid = &html[html
        .find(r#"id="search-results""#)
        .expect("the grid renders")..];
    let source = grid
        .split(r#"src=""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("a result with an icon")
        .to_owned();
    let index = image_index(&html, &format!(r#"src="{source}""#));

    page.fire_image("error", index);
    let retried = page.html();
    assert!(
        retried.contains(&format!(r#"src="{source}?_lolc_retry=1""#)),
        "the failed result loads again with the cache-buster: {retried}"
    );
}

#[test]
fn the_champion_pill_icon_keeps_its_id_through_the_retry() {
    let mut page = tab_page();
    let html = page.html();
    let tag = img_tag(&html, r#"id="build-champ-pill-icon""#);
    assert!(tag.contains("/champion/Diana.png"), "{tag}");
    let index = image_index(&html, r#"id="build-champ-pill-icon""#);

    page.fire_image("error", index);
    let retried = page.html();
    let tag = img_tag(&retried, r#"id="build-champ-pill-icon""#);
    assert!(
        tag.contains("Diana.png?_lolc_retry=1"),
        "the pill icon retries once: {tag}"
    );
}

/// Every image of the tab is a shared fallback image; a plain `img` element
/// would show a broken picture after one failed CDN request.
#[test]
fn no_builds_component_renders_a_plain_img() {
    for (file, source) in [
        ("mod.rs", include_str!("mod.rs")),
        ("list.rs", include_str!("list.rs")),
        ("search.rs", include_str!("search.rs")),
        ("probuilds_card.rs", include_str!("probuilds_card.rs")),
        ("import_export.rs", include_str!("import_export.rs")),
    ] {
        assert!(
            !source.contains("img {"),
            "builds/{file} renders a plain img: use FallbackImg"
        );
    }
}
