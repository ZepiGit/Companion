//! The DOM of the champion pool, the collection and the lightbox for the states
//! they can be in: ids, classes, roles, ARIA, the translated texts and the
//! order of what the old UI builds. The expectations come from
//! ui/profile-view.js, `tests/preview/profile-v2-contract.spec.js` and the
//! recorded sessions of the running JS; the web-level counterpart is
//! `tests/preview/next/collection.spec.js`. The pool's data is the case the
//! oracle recorded (`golden/profile_pool.json`), the collection's the preview
//! fixture.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::assets_url::{Assets, ChampionAsset};
use companion_core::i18n::{t, Lang};
use companion_core::prefs::{keys as PrefKeys, RemoteChange};
use companion_core::profile_collection::{lightbox_view, Category, Grouping, LightboxSkin, Rarity};
use companion_core::profile_overview::replace_tokens;
use companion_ipc::{ProfilePayload, ProfileStatsPayload};
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::collection::CollectionPage;
use super::lightbox::{Lightbox, OpenLightbox};
use super::pool::PoolSubtab;
use super::state::{Aggregates, Displayed};
use super::AssetsMemo;
use crate::builds::Shared;
use crate::dom_tests::Page;
use crate::state::AppState;

const POOL_GOLDEN: &str = include_str!("../../../companion-core/tests/golden/profile_pool.json");
const COLLECTION_GOLDEN: &str =
    include_str!("../../../companion-core/tests/golden/profile_collection.json");

fn golden(source: &'static str, id: &str) -> Value {
    let file: Value = serde_json::from_str(source).expect("the golden file parses");
    file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == id)
        .unwrap_or_else(|| panic!("the golden file records `{id}`"))
        .clone()
}

/// The catalog the oracle ran against.
fn oracle_assets(source: &'static str) -> Assets {
    let catalog = golden(source, "catalog")["result"].clone();
    let version = catalog["version"].as_str().expect("a version").to_owned();
    let champs: BTreeMap<i64, ChampionAsset> = catalog["champs"]
        .as_object()
        .expect("a table")
        .iter()
        .map(|(id, row)| {
            (
                id.parse().expect("an id"),
                serde_json::from_value(row.clone()).expect("a champion"),
            )
        })
        .collect();
    Assets {
        version: Some(version.clone()),
        meta_version: Some(version),
        champs: Some(champs),
        ..Assets::default()
    }
}

fn count(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

fn position(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is rendered: {html}"))
}

/// The start tag that carries `needle`.
fn element_of<'a>(html: &'a str, needle: &str) -> &'a str {
    let at = position(html, needle);
    let start = html[..at].rfind('<').unwrap_or(0);
    let end = html[at..].find('>').map_or(html.len(), |end| at + end + 1);
    &html[start..end]
}

/// SSR escapes the characters of text and attributes.
fn escaped(text: &str) -> String {
    text.replace('&', "&#38;")
        .replace('<', "&#60;")
        .replace('>', "&#62;")
        .replace('"', "&#34;")
        .replace('\'', "&#39;")
}

/// Every `data-i18n` attribute of the page names a key of the dictionary, and
/// the text of its element is that key's translation in the language of the
/// page.
fn assert_translated(html: &str, lang: Lang) {
    let mut seen = 0;
    let mut rest = html;
    while let Some(at) = rest.find("data-i18n=\"") {
        let after = &rest[at + "data-i18n=\"".len()..];
        let key = &after[..after.find('"').expect("a closed attribute")];
        let translation = t(key, lang);
        assert_ne!(translation, key, "`{key}` is a key of the dictionary");
        let text = &after[after.find('>').expect("a start tag") + 1..];
        assert!(
            text.starts_with(&escaped(&translation)),
            "`{key}` shows its {lang:?} text `{translation}`, not `{}`",
            &text[..text.len().min(60)]
        );
        seen += 1;
        rest = after;
    }
    assert!(seen > 0, "the page carries data-i18n attributes");
}

// The pool.

fn pool_case(id: &str) -> (Displayed, Aggregates) {
    let spec = golden(POOL_GOLDEN, id)["args"][1].clone();
    let profile: ProfilePayload =
        serde_json::from_value(spec["profile"].clone()).expect("a profile");
    let stats: Option<ProfileStatsPayload> = spec
        .get("stats")
        .filter(|stats| !stats.is_null())
        .map(|stats| serde_json::from_value(stats.clone()).expect("stats"));
    (
        Displayed {
            data: profile,
            foreign: false,
            cached: false,
        },
        Aggregates::Loaded {
            stats: stats.map(Box::new),
            history: Default::default(),
        },
    )
}

fn pool_page(displayed: Displayed, aggregates: Aggregates, lang: Lang) -> Page {
    let assets = oracle_assets(POOL_GOLDEN);
    Page::new(move || {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        let catalog = assets.clone();
        let memo: AssetsMemo = use_memo(move || Shared(Rc::new(catalog.clone())));
        use_context_provider(|| memo);
        rsx! {
            PoolSubtab { displayed: displayed.clone(), aggregates: aggregates.clone(), lang }
        }
    })
}

#[test]
fn the_pool_lists_the_champions_with_games_as_buttons_in_the_order_the_backend_sent() {
    let (displayed, aggregates) = pool_case("fixture-stats");
    let html = pool_page(displayed, aggregates, Lang::En).html();
    assert!(html.contains(r#"class="settings-hint""#));
    assert!(
        html.contains(&escaped(&t("profile.window.pool", Lang::En))),
        "{html}"
    );
    let ids: Vec<usize> = ["15", "222", "40", "51"]
        .iter()
        .map(|id| position(&html, &format!(r#"id="champ-pool-row-{id}""#)))
        .collect();
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
    assert_eq!(count(&html, r#"class="side-row champ-pool-row""#), 4);
    for id in ["15", "222", "40", "51"] {
        let row = element_of(&html, &format!(r#"id="champ-pool-row-{id}""#));
        for part in [
            r#"role="button""#,
            r#"tabindex="0""#,
            r#"aria-expanded="false""#,
            &format!(r#"aria-controls="champ-pool-detail-{id}""#),
            r#"title="Show champion details""#,
            r#"class="side-row champ-pool-row""#,
        ] {
            assert!(row.contains(part), "{id}: missing {part} in {row}");
        }
    }
    assert_eq!(
        count(&html, "champ-pool-detail"),
        4,
        "only the aria-controls name the panels; none is built before its row opens: {html}"
    );
    assert!(!html.contains(r#"id="champ-pool-detail-"#));
    // The row texts are the recorded ones.
    let recorded = golden(POOL_GOLDEN, "fixture-stats")["result"]["rows"].clone();
    for row in recorded.as_array().expect("rows") {
        assert!(
            html.contains(&escaped(row["detail"].as_str().expect("a detail"))),
            "{html}"
        );
        assert!(html.contains(&escaped(row["record"]["text"].as_str().expect("a record"))));
        assert!(html.contains(&format!(
            r#"class="{}""#,
            row["wr"]["cls"].as_str().expect("a class")
        )));
    }
    assert!(html.contains("\u{25be}"), "the decorative caret");
    assert!(html.contains(r#"aria-hidden="true""#));
}

#[test]
fn a_row_opens_its_panel_once_and_only_shows_and_hides_it_afterwards() {
    let (displayed, aggregates) = pool_case("fixture-stats");
    let mut page = pool_page(displayed, aggregates, Lang::En);
    // The row of Jinx is the second.
    page.click(1);
    let html = page.html();
    let row = element_of(&html, r#"id="champ-pool-row-222""#);
    assert!(row.contains(r#"aria-expanded="true""#), "{row}");
    let panel = element_of(&html, r#"id="champ-pool-detail-222""#);
    assert!(panel.contains(r#"class="champ-pool-detail""#), "{panel}");
    assert!(!panel.contains("hidden"), "an open panel is shown: {panel}");
    let recorded = golden(POOL_GOLDEN, "fixture-stats-open-all")["result"]["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["id"] == "champ-pool-row-222")
        .expect("the Jinx row")["panel"]
        .clone();
    assert_eq!(recorded["head"]["mastery"]["text"], "M7");
    assert!(html.contains(r#"class="cp-mastery""#));
    assert!(html.contains(">M7<"));
    assert!(html.contains(">100%<"), "the win rate: {html}");
    assert!(html.contains(">3W 0L<"));
    assert_eq!(count(&html, r#"class="cp-match win""#), 3);
    assert_eq!(count(&html, "cp-builds-btn"), 1);
    assert!(
        html.contains(r#"aria-label="Open builds &#38; recommendations: Jinx""#),
        "{html}"
    );
    // Closing hides the panel and keeps it.
    page.click(1);
    let closed = page.html();
    let row = element_of(&closed, r#"id="champ-pool-row-222""#);
    assert!(row.contains(r#"aria-expanded="false""#));
    assert!(
        element_of(&closed, r#"id="champ-pool-detail-222""#).contains("hidden"),
        "the old UI keeps the built panel and hides it"
    );
    // A second row opens next to the first; both panels may be open.
    page.click(1);
    page.click(0);
    let both = page.html();
    assert_eq!(count(&both, r#"class="champ-pool-detail""#), 2);
}

#[test]
fn the_pool_without_games_or_stats_is_the_empty_state_and_loading_is_a_card() {
    for case in [
        "empty-no-stats",
        "empty-stats-without-rows",
        "empty-rows-without-games",
    ] {
        let (displayed, aggregates) = pool_case(case);
        let html = pool_page(displayed, aggregates, Lang::En).html();
        assert!(html.contains("state-card--nodata"), "{case}: {html}");
        assert!(html.contains(r#"data-i18n="profile.pool.empty""#), "{case}");
        assert_translated(&html, Lang::En);
        assert!(!html.contains("champ-pool-row"), "{case}");
    }
    let (displayed, _) = pool_case("fixture-stats");
    let html = pool_page(displayed, Aggregates::Loading, Lang::En).html();
    assert!(html.contains("state-card--loading"), "{html}");
    assert!(html.contains(r#"data-i18n="profile.side.statsLoading""#));
    for lang in [Lang::De, Lang::Es, Lang::Ko] {
        let (displayed, _) = pool_case("fixture-stats");
        assert_translated(
            &pool_page(displayed, Aggregates::Loading, lang).html(),
            lang,
        );
        let (displayed, aggregates) = pool_case("empty-no-stats");
        assert_translated(&pool_page(displayed, aggregates, lang).html(), lang);
    }
}

/// A pool whose catalog the test can replace while the rows are mounted.
fn late_pool(initial: Assets) -> (Page, Rc<Cell<Option<Signal<Assets>>>>) {
    let (displayed, aggregates) = pool_case("fixture-stats");
    let handle: Rc<Cell<Option<Signal<Assets>>>> = Rc::default();
    let page = Page::new({
        let handle = handle.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            let live = use_signal(|| initial.clone());
            handle.set(Some(live));
            let memo: AssetsMemo = use_memo(move || Shared(Rc::new(live.read().clone())));
            use_context_provider(|| memo);
            rsx! {
                PoolSubtab { displayed: displayed.clone(), aggregates: aggregates.clone(), lang: Lang::En }
            }
        }
    });
    (page, handle)
}

#[test]
fn a_catalog_that_arrives_late_moves_no_pool_row_and_changes_no_open_panel() {
    // The old UI builds the rows once per render; the metadata that arrives
    // later only updates the catalog and is picked up by the next render.
    let (mut page, handle) = late_pool(Assets::default());
    page.click(1);
    let before = page.html();
    assert!(
        !before.contains("champion/Jinx.png"),
        "no catalog yet: {before}"
    );
    assert!(before.contains(r#"aria-expanded="true""#));
    let mut live = handle.get().expect("the page rendered");
    page.update(|| live.set(oracle_assets(POOL_GOLDEN)));
    assert_eq!(
        page.html(),
        before,
        "the rows keep the sources they were built with, and an open panel stays open"
    );
}

/// A pool whose language is the window's (`uiLang_v1`), so a storage event
/// changes it under the mounted rows.
fn pool_in_window_language() -> (Page, Rc<RefCell<Option<AppState>>>) {
    let (displayed, aggregates) = pool_case("fixture-stats");
    let assets = oracle_assets(POOL_GOLDEN);
    let handle: Rc<RefCell<Option<AppState>>> = Rc::default();
    let page = Page::new({
        let handle = handle.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            let catalog = assets.clone();
            let memo: AssetsMemo = use_memo(move || Shared(Rc::new(catalog.clone())));
            use_context_provider(|| memo);
            *handle.borrow_mut() = Some(state.clone());
            let lang = state.lang();
            rsx! {
                PoolSubtab { displayed: displayed.clone(), aggregates: aggregates.clone(), lang }
            }
        }
    });
    (page, handle)
}

/// The `app-storage-changed` event of another window that sets the language.
fn switch_language(page: &mut Page, handle: &Rc<RefCell<Option<AppState>>>, code: &str) {
    let state = handle.borrow().clone().expect("the page rendered");
    page.update(|| {
        let remote = RemoteChange {
            key: PrefKeys::UI_LANG_V1.to_owned(),
            value: Some(code.to_owned()),
            source_id: "backend".to_owned(),
        };
        let mut prefs = state.prefs();
        prefs.write().apply_remote_change(&remote);
    });
}

#[test]
fn a_language_switch_retranslates_an_open_panel_and_the_panel_that_is_opened_again() {
    // `onI18nApply` renders the profile again, and a panel is built with the
    // current `I18N.t`: its headings, result labels, relative times and the
    // builds button follow the language, open or closed.
    let (mut page, handle) = pool_in_window_language();
    page.click(1);
    let english = page.html();
    for text in [
        "Averages",
        "Recent games on Jinx",
        "Victory",
        "Open builds &#38; recommendations",
    ] {
        assert!(english.contains(text), "{text}: {english}");
    }
    switch_language(&mut page, &handle, "de");
    let tr = |key: &str| escaped(&t(key, Lang::De));
    let german = page.html();
    let panel = &german[position(&german, r#"id="champ-pool-detail-222""#)..];
    for key in [
        "profile.pool.stats",
        "profile.pool.openBuilds",
        "profile.match.victory",
    ] {
        assert!(
            panel.contains(&tr(key)),
            "the open panel shows `{key}` in German: {panel}"
        );
    }
    assert!(
        panel.contains(&escaped(&replace_tokens(
            &t("profile.pool.matches", Lang::De),
            &[("champ", "Jinx".to_owned())]
        ))),
        "{panel}"
    );
    assert!(
        !panel.contains("Averages") && !panel.contains("Victory"),
        "{panel}"
    );
    assert!(
        !german.contains("days ago") && !german.contains("hours ago"),
        "the relative times are German too: {german}"
    );
    let row = element_of(&german, r#"id="champ-pool-row-222""#);
    assert!(
        row.contains(r#"aria-expanded="true""#),
        "the panel stays open: {row}"
    );

    // Closed and opened again: still German.
    page.click(1);
    page.click(1);
    let reopened = page.html();
    let panel = &reopened[position(&reopened, r#"id="champ-pool-detail-222""#)..];
    assert!(panel.contains(&tr("profile.pool.stats")), "{panel}");
    assert!(!panel.contains("Averages"), "{panel}");
    // A closed panel is translated while it is closed, too.
    page.click(1);
    switch_language(&mut page, &handle, "es");
    let closed = page.html();
    let panel = &closed[position(&closed, r#"id="champ-pool-detail-222""#)..];
    assert!(
        panel.contains(&escaped(&t("profile.pool.stats", Lang::Es))),
        "{panel}"
    );
    assert!(element_of(&closed, r#"id="champ-pool-detail-222""#).contains("hidden"));
}

#[test]
fn the_pool_texts_follow_the_language() {
    for lang in [Lang::De, Lang::Es, Lang::Ko] {
        let (displayed, aggregates) = pool_case("fixture-stats");
        let mut page = pool_page(displayed, aggregates, lang);
        page.click(1);
        let html = page.html();
        let tr = |key: &str| escaped(&t(key, lang));
        assert!(
            html.contains(&format!(r#"title="{}""#, tr("profile.pool.expand"))),
            "{lang:?}"
        );
        assert!(html.contains(&tr("profile.pool.stats")), "{lang:?}");
        assert!(html.contains(&tr("profile.pool.openBuilds")), "{lang:?}");
        assert!(html.contains(&tr("profile.window.pool")), "{lang:?}");
    }
}

// The collection.

fn collection_json() -> Value {
    golden(COLLECTION_GOLDEN, "fixture-collection")["result"].clone()
}

/// A catalog with the champions of the fixture and the preview's others.
fn collection_assets() -> Assets {
    let mut assets = oracle_assets(COLLECTION_GOLDEN);
    // The picker lists every champion of the catalog.
    let champs = assets.champs.get_or_insert_with(Default::default);
    for (id, name) in [(1, "Annie"), (2, "Olaf"), (3, "Galio"), (4, "TwistedFate")] {
        champs.entry(id).or_insert(ChampionAsset {
            slug: name.to_owned(),
            name: name.to_owned(),
            title: String::new(),
            abilities: BTreeMap::new(),
        });
    }
    assets
}

/// What a test does to the app state once the page exists.
type Prepare = Rc<dyn Fn(&AppState, u64)>;

/// The page state a test seeds: an open page over `data`, ready or in
/// another phase.
struct Seed {
    data: Option<Value>,
    answer: Option<Result<Value, String>>,
    prepare: Option<Prepare>,
    assets: Assets,
}

#[derive(Default)]
struct Harness {
    state: RefCell<Option<AppState>>,
    page: Cell<u64>,
    live: Cell<Option<Signal<Assets>>>,
}

fn seeded(seed: Seed, lang: Lang) -> (Page, Rc<Harness>) {
    let harness = Rc::new(Harness::default());
    let page = Page::new({
        let harness = harness.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            let live = use_signal(|| seed.assets.clone());
            harness.live.set(Some(live));
            let memo: AssetsMemo = use_memo(move || Shared(Rc::new(live.read().clone())));
            use_context_provider(|| memo);
            let page = use_hook({
                let (state, seed_assets) = (state.clone(), Rc::new(seed.assets.clone()));
                let (data, answer, prepare) =
                    (seed.data.clone(), seed.answer.clone(), seed.prepare.clone());
                move || {
                    let mut collection = state.profile.collection;
                    let (page, fetch) = collection.write().begin_page(None, seed_assets.clone());
                    let outcome = match (data, answer) {
                        (_, Some(outcome)) => Some(outcome),
                        (Some(data), None) => Some(Ok(data)),
                        (None, None) => None,
                    };
                    if let (Some(fetch), Some(outcome)) = (fetch, outcome) {
                        collection
                            .write()
                            .finish(page, &fetch, outcome, seed_assets);
                    }
                    if let Some(prepare) = prepare {
                        prepare(&state, page);
                    }
                    page
                }
            });
            harness.page.set(page);
            *harness.state.borrow_mut() = Some(state);
            rsx! { CollectionPage { page, lang } }
        }
    });
    (page, harness)
}

fn ready_page(lang: Lang) -> (Page, Rc<Harness>) {
    seeded(
        Seed {
            data: Some(collection_json()),
            answer: None,
            prepare: None,
            assets: collection_assets(),
        },
        lang,
    )
}

#[test]
fn the_page_has_the_controls_of_the_old_contract_with_exact_counts() {
    let (page, _) = ready_page(Lang::En);
    let html = page.html();
    // tests/preview/interaction-manifest.js `collection` and the contract spec.
    assert_eq!(count(&html, r#"class="col-seg""#), 1);
    assert_eq!(count(&html, r#"class="col-seg right""#), 1);
    let segments: usize = ["col-seg\"", "col-seg right\""]
        .iter()
        .map(|seg| {
            let from = position(&html, seg);
            let to = html[from..].find("</div>").expect("a closed group") + from;
            count(&html[from..to], "<button")
        })
        .sum();
    assert_eq!(segments, 6, "4 categories and 2 groupings");
    assert_eq!(count(&html, r#"class="col-search""#), 1);
    assert_eq!(count(&html, r#"class="col-switch""#), 1);
    assert_eq!(count(&html, "col-preview"), 6, "a preview per owned skin");
    assert_eq!(count(&html, r#"class="col-rarity-cell"#), 6);
    // "All" and one chip per champion of the catalog.
    let chips = count(&html, r#"class="col-champ""#) + count(&html, r#"class="col-champ dim""#);
    assert_eq!(chips, 1 + collection_assets().champs.expect("champs").len());
    // The page is a labelled region, the rail a labelled aside.
    assert!(
        html.contains(r#"<section class="col-page" aria-label="Collection""#),
        "{html}"
    );
    assert!(html.contains(r#"<aside class="col-rail""#));
    // Rarity cells: the order of the showcase, the counts of the fixture.
    let cells: Vec<&str> = [
        "Mythic",
        "Ultimate",
        "Prestige",
        "Legendary",
        "Epic",
        "Rare",
    ]
    .to_vec();
    let positions: Vec<usize> = cells
        .iter()
        .map(|name| position(&html, &format!("<span>{name}</span>")))
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(html.contains(r#"class="col-rarity-cell r-mythic zero""#));
    assert!(html.contains(r#"class="col-rarity-cell r-epic""#));
    assert!(html.contains(r#"role="list""#) && html.contains(r#"role="listitem""#));
    // The groups of the champion grouping: Ahri, Caitlyn, Garen, Jinx.
    let groups: Vec<usize> = ["Ahri", "Caitlyn", "Garen", "Jinx"]
        .iter()
        .map(|name| {
            position(
                &html,
                &format!(r#"<h3 class="col-group-title">{name}</h3>"#),
            )
        })
        .collect();
    assert!(groups.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(count(&html, r#"<section class="col-group""#), 4);
    assert_eq!(count(&html, r#"class="col-card r-"#), 6);
}

#[test]
fn the_cards_carry_the_tier_the_splash_the_badge_and_the_preview_button() {
    let (page, _) = ready_page(Lang::En);
    let html = page.html();
    // Star Guardian Ahri: epic, eight chromas.
    assert!(html.contains(r#"class="col-card r-epic""#));
    assert!(html.contains(r#"class="col-card r-legendary""#));
    assert!(
        html.contains(r#"class="col-card r-prestige""#),
        "Prestige by its name"
    );
    assert!(
        html.contains("https://ddragon.leagueoflegends.com/cdn/img/champion/splash/Ahri_14.jpg")
    );
    assert!(html.contains(r#"loading="lazy""#));
    assert!(
        html.contains(r#"class="col-badge" title="8 chromas available""#),
        "{html}"
    );
    assert!(html.contains("\u{25c8} 8"));
    assert!(html.contains(r#"class="col-name" title="Star Guardian Ahri""#));
    assert!(html.contains(r#"class="col-gem" aria-hidden="true""#));
    let button = element_of(&html, "col-preview");
    assert!(button.contains(r#"type="button""#), "{button}");
    assert!(
        button.contains(r#"aria-label="View splash art of Star Guardian Ahri""#),
        "{button}"
    );
    assert!(button.contains(r#"data-skin-id="103014""#), "{button}");
    // The arrow and the label.
    assert!(html.contains("<em>\u{25b6}</em>View splash"), "{html}");
}

#[test]
fn every_data_i18n_attribute_of_the_page_is_translated_in_every_language() {
    for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko] {
        let (page, _) = ready_page(lang);
        assert_translated(&page.html(), lang);
    }
    // The other states carry them too.
    for (seed, label) in [
        (
            Seed {
                data: None,
                answer: Some(Err("boom".to_owned())),
                prepare: None,
                assets: collection_assets(),
            },
            "unavailable",
        ),
        (
            Seed {
                data: Some(json!({})),
                answer: None,
                prepare: None,
                assets: collection_assets(),
            },
            "empty",
        ),
        (
            Seed {
                data: None,
                answer: None,
                prepare: None,
                assets: collection_assets(),
            },
            "loading",
        ),
    ] {
        let (page, _) = seeded(seed, Lang::De);
        assert_translated(&page.html(), Lang::De);
        let _ = label;
    }
}

#[test]
fn the_loading_unavailable_and_empty_states_are_state_cards_without_controls() {
    for (answer, kind, body) in [
        (None, "loading", "profile.collection.loading"),
        (
            Some(Err("lcu down".to_owned())),
            "unavailable",
            "profile.collection.unavailable",
        ),
        (Some(Ok(json!({}))), "nodata", "profile.collection.empty"),
        (Some(Ok(Value::Null)), "nodata", "profile.collection.empty"),
        (Some(Ok(json!("x"))), "nodata", "profile.collection.empty"),
    ] {
        let (page, _) = seeded(
            Seed {
                data: None,
                answer,
                prepare: None,
                assets: collection_assets(),
            },
            Lang::En,
        );
        let html = page.html();
        assert!(
            html.contains(&format!("state-card--{kind}")),
            "{kind}: {html}"
        );
        assert!(
            html.contains(&format!(r#"data-i18n="{body}""#)),
            "{kind}: {html}"
        );
        assert_eq!(count(&html, "<button"), 0, "{kind}: no controls");
        assert!(html.contains(r#"class="col-topbar""#) && html.contains(r#"class="col-rail""#));
        assert!(!html.contains("col-card"));
    }
    // Content comes before the retry card of an error: the error is an alert.
    let (page, _) = seeded(
        Seed {
            data: None,
            answer: Some(Err("x".to_owned())),
            prepare: None,
            assets: collection_assets(),
        },
        Lang::En,
    );
    assert!(page.html().contains(r#"role="status""#));
}

#[test]
fn the_categories_the_grouping_and_the_empty_search_follow_the_controls() {
    let prepare_icons: Prepare = Rc::new(|state, page| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_category(page, Category::Icons, Rc::new(Assets::default()));
    });
    let (page, _) = seeded(
        Seed {
            data: Some(collection_json()),
            answer: None,
            prepare: Some(prepare_icons),
            assets: collection_assets(),
        },
        Lang::En,
    );
    let html = page.html();
    assert_eq!(
        count(&html, r#"class="col-seg right""#),
        0,
        "icons have no grouping"
    );
    assert_eq!(count(&html, "col-rarity-grid"), 0);
    assert_eq!(count(&html, "col-champ-grid"), 0);
    assert_eq!(count(&html, "col-switch"), 0, "show all is for skins");
    assert!(html.contains(r#"class="col-grid tiles""#));
    assert_eq!(
        count(&html, r#"class="col-card""#),
        6,
        "bare ids and enriched entries"
    );
    assert!(
        html.contains(r##"title="#23""##),
        "the id as the tooltip of a bare icon: {html}"
    );
    assert!(html.contains("Search by name or ID\u{2026}") || html.contains("placeholder"));

    let prepare_rarity: Prepare = Rc::new(|state, page| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_grouping(page, Grouping::Rarity, Rc::new(collection_assets()));
    });
    let (page, _) = seeded(
        Seed {
            data: Some(collection_json()),
            answer: None,
            prepare: Some(prepare_rarity),
            assets: collection_assets(),
        },
        Lang::En,
    );
    let html = page.html();
    let groups: Vec<usize> = ["Prestige", "Legendary", "Epic"]
        .iter()
        .map(|name| {
            position(
                &html,
                &format!(r#"<h3 class="col-group-title">{name}</h3>"#),
            )
        })
        .collect();
    assert!(groups.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(count(&html, r#"<section class="col-group""#), 3);

    let empty_search: Prepare = Rc::new(|state, page| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_query(page, "zzzz".to_owned(), Rc::new(collection_assets()));
    });
    let (page, _) = seeded(
        Seed {
            data: Some(collection_json()),
            answer: None,
            prepare: Some(empty_search),
            assets: collection_assets(),
        },
        Lang::En,
    );
    let html = page.html();
    let card = element_of(&html, "state-card--nodata");
    assert!(
        card.contains("profile-state"),
        "the empty state is a profile state: {card}"
    );
    assert!(html.contains(r#"data-i18n="profile.col.resetSearch""#));
    assert!(html.contains(r#"class="mini""#));
}

#[test]
fn a_ward_without_an_emblem_path_shows_its_monogram_and_asks_for_the_emblem() {
    let data = json!({
        "wards": [
            { "id": 1, "name": "Bat-o-lantern Ward", "group": "Harrowing 2012" },
            { "id": 20, "name": "Imaged Ward", "group": "Event",
              "img": "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/ward-skins/20.png" },
            { "id": 9, "name": "Evil Ward", "img": "https://evil.example/w.png" },
            15
        ]
    });
    let prepare: Prepare = Rc::new(|state, page| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_category(page, Category::Wards, Rc::new(Assets::default()));
    });
    let (page, _) = seeded(
        Seed {
            data: Some(data),
            answer: None,
            prepare: Some(prepare),
            assets: collection_assets(),
        },
        Lang::En,
    );
    let html = page.html();
    assert!(html.contains(r#"class="col-art ward""#));
    assert!(
        html.contains(r#"<span class="col-mono" aria-hidden="true">B</span>"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<span class="col-mono" aria-hidden="true">?</span>"#),
        "a ward without a name"
    );
    assert!(
        html.contains("ward-skins/20.png"),
        "an emblem the metadata knows is an image"
    );
    assert!(
        !html.contains("evil.example"),
        "a foreign host is never a source"
    );
    // The groups: by description, the nameless under the category name.
    for group in ["Harrowing 2012", "Event", "Ward skins"] {
        assert!(
            html.contains(&format!(r#"<h3 class="col-group-title">{group}</h3>"#)),
            "{group}: {html}"
        );
    }
}

/// A page over a catalog the test can replace while it is mounted.
fn late_catalog_page() -> (Page, Rc<Harness>) {
    ready_page_with(Assets::default())
}

fn ready_page_with(assets: Assets) -> (Page, Rc<Harness>) {
    seeded(
        Seed {
            data: Some(collection_json()),
            answer: None,
            prepare: None,
            assets,
        },
        Lang::En,
    )
}

#[test]
fn a_catalog_that_arrives_late_moves_no_image_until_the_page_renders_again() {
    let (mut page, harness) = late_catalog_page();
    let before = page.html();
    assert!(
        !before.contains("splash/Ahri_14.jpg"),
        "no champion catalog yet: {before}"
    );
    // The catalog arrives while the page is mounted.
    let mut live = harness.live.get().expect("the page rendered");
    page.update(|| live.set(collection_assets()));
    let after = page.html();
    assert!(
        !after.contains("splash/Ahri_14.jpg"),
        "a card that is on the page keeps the sources it was built with: {after}"
    );
    // A control that renders the page again builds the sources from the catalog
    // of that moment (the handlers of the controls take `live.peek()`).
    let state = harness.state.borrow().clone().expect("the state");
    let current = harness.page.get();
    page.update(|| {
        let snapshot = Rc::new(live.peek().clone());
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_grouping(current, Grouping::Rarity, snapshot);
    });
    let rendered = page.html();
    assert!(
        rendered.contains("splash/Ahri_14.jpg"),
        "the next render picks the catalog up: {rendered}"
    );
}

#[test]
fn a_control_of_a_page_that_left_changes_nothing_on_the_page_that_replaced_it() {
    let (mut page, harness) = ready_page(Lang::En);
    let state = harness.state.borrow().clone().expect("the state");
    let current = harness.page.get();
    let html = page.html();
    page.update(|| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_category(current + 100, Category::Icons, Rc::new(Assets::default()));
    });
    assert_eq!(page.html(), html);
}

// The lightbox.

fn open_lightbox(skin: LightboxSkin, assets: &Assets, lang: Lang) -> Page {
    let view = lightbox_view(&skin, assets, &|key: &str| t(key, lang).into_owned());
    Page::new(move || {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook({
            let (state, view) = (state.clone(), view.clone());
            move || {
                let mut open = state.profile.lightbox;
                open.set(Some(OpenLightbox {
                    view,
                    trigger: "103014".to_owned(),
                }));
            }
        });
        rsx! { Lightbox {} }
    })
}

fn ahri() -> LightboxSkin {
    LightboxSkin {
        champion_id: Some(103),
        num: Some(14),
        name: Some("Star Guardian Ahri".to_owned()),
        champion_name: "Ahri".to_owned(),
        rarity: Rarity::Epic,
        owned: true,
    }
}

#[test]
fn the_lightbox_is_a_modal_dialog_with_the_splash_the_bar_and_one_focus_target() {
    let page = open_lightbox(ahri(), &collection_assets(), Lang::En);
    let html = page.html();
    let dialog = element_of(&html, "col-lightbox");
    for part in [
        r#"role="dialog""#,
        r#"aria-modal="true""#,
        r#"aria-label="Splash preview""#,
    ] {
        assert!(dialog.contains(part), "missing {part} in {dialog}");
    }
    assert!(html.contains("splash/Ahri_14.jpg"));
    assert!(html.contains(r#"alt="View splash art of Star Guardian Ahri""#));
    assert!(html.contains(r#"class="col-lb-bar r-epic""#));
    assert!(html.contains(r#"<span class="t">Star Guardian Ahri</span>"#));
    assert!(html.contains(r#"<span class="col-sub"><span class="col-gem" aria-hidden="true"></span><span>Epic</span></span>"#), "{html}");
    assert_eq!(
        count(&html, "<button"),
        1,
        "the close button is the only focus target"
    );
    assert!(
        html.contains(r#"<button class="col-lb-close" type="button">Close</button>"#),
        "{html}"
    );
    // Closed: nothing in the shell.
    let closed = Page::new(|| {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        rsx! { Lightbox {} }
    });
    assert_eq!(closed.html(), "");
}

#[test]
fn the_lightbox_names_a_nameless_skin_by_its_champion_and_an_unowned_one_as_such() {
    let nameless = LightboxSkin {
        name: None,
        owned: false,
        ..ahri()
    };
    let html = open_lightbox(nameless, &collection_assets(), Lang::De).html();
    assert!(html.contains(r#"<span class="t">Ahri</span>"#), "{html}");
    assert!(
        html.contains(&escaped(&t("profile.col.notOwned", Lang::De))),
        "{html}"
    );
    assert!(html.contains(&escaped(&t("profile.col.close", Lang::De))));
    assert!(html.contains(&format!(
        r#"aria-label="{}""#,
        escaped(&t("profile.col.zoomAria", Lang::De))
    )));
}

#[test]
fn a_click_on_the_lightbox_closes_it() {
    let mut page = open_lightbox(ahri(), &collection_assets(), Lang::En);
    assert!(page.html().contains("col-lightbox"));
    page.click(0);
    assert_eq!(
        page.html(),
        "",
        "any click closes: the image and the bar included"
    );
}

/// One Ahri skin over a catalog that knows only Ahri.
fn ahri_only_page() -> (Page, Rc<Harness>) {
    let mut assets = oracle_assets(COLLECTION_GOLDEN);
    assets.champs = assets
        .champs
        .map(|champs| champs.into_iter().filter(|(id, _)| *id == 103).collect());
    seeded(
        Seed {
            data: Some(json!({ "skins": [
                { "skinId": 103014, "championId": 103, "num": 14, "name": "Star Guardian Ahri", "rarity": "epic" }
            ] })),
            answer: None,
            prepare: None,
            assets,
        },
        Lang::En,
    )
}

#[test]
fn a_splash_that_gave_up_loads_again_after_a_content_rebuild_and_not_after_an_incidental_render() {
    // The old page clears the content and builds new images on every control
    // that renders it; an image that failed its retry stays hidden only until
    // then. A render of the framework that the old page does not have must not
    // start the attempts over.
    let (mut page, harness) = ahri_only_page();
    assert!(page.html().contains("splash/Ahri_14.jpg"));
    // The first `error` listener is the splash (the picker's portrait follows).
    page.fire_image("error", 0);
    page.fire_image("error", 0);
    // The portrait of the picker gives up too.
    page.fire_image("error", 1);
    page.fire_image("error", 1);
    let exhausted = page.html();
    let picker_of = |html: &str| {
        let from = position(html, "col-champ-grid");
        html[from..from + html[from..].find("</aside>").expect("a rail")].to_owned()
    };
    assert!(picker_of(&exhausted).contains("img-missing"), "{exhausted}");
    let card_of = |html: &str| {
        let from = position(html, r#"<article class="col-card"#);
        html[from..from + html[from..].find("</article>").expect("a card")].to_owned()
    };
    assert!(
        card_of(&exhausted).contains("img-missing"),
        "the splash gave up: {exhausted}"
    );
    let state = harness.state.borrow().clone().expect("the state");

    // An incidental render: the table of the name order changes.
    page.update(|| {
        let mut ranks = state.profile.name_ranks;
        ranks.write().request(&["Ahri".to_owned()]);
    });
    assert!(
        card_of(&page.html()).contains("img-missing"),
        "attempts survive renders the old page does not have"
    );

    // The grouping switch is a content rebuild: the same skin, the same URL,
    // a new image.
    let current = harness.page.get();
    let assets = Rc::new(oracle_assets(COLLECTION_GOLDEN));
    page.update(|| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_grouping(current, Grouping::Rarity, assets);
    });
    let recovered = page.html();
    assert!(
        recovered.contains(
            r#"src="https://ddragon.leagueoflegends.com/cdn/img/champion/splash/Ahri_14.jpg""#
        ),
        "the splash is requested again: {recovered}"
    );
    assert!(!card_of(&recovered).contains("img-missing"), "{recovered}");
    assert!(
        !picker_of(&recovered).contains("img-missing"),
        "the picker is built anew by a full render: {recovered}"
    );
}

#[test]
fn late_meta_and_then_a_catalog_toggle_change_the_content_and_not_the_champion_rail() {
    let (mut page, harness) = late_catalog_page();
    let state = harness.state.borrow().clone().expect("the state");
    let current = harness.page.get();
    // The metadata arrives while the page is mounted: nothing moves.
    let mut live = harness.live.get().expect("the page rendered");
    page.update(|| live.set(collection_assets()));
    let rail_of = |html: &str| {
        let from = position(html, r#"<aside class="col-rail""#);
        let to = html[from..].find("</aside>").expect("a rail") + from;
        html[from..to].to_owned()
    };
    let before = page.html();
    let rail = rail_of(&before);
    assert!(!rail.contains("champion/"), "no portraits yet: {rail}");
    assert!(!before.contains("splash/Ahri_14.jpg"));

    // The catalog switch builds the content anew, with the catalog of this
    // moment, and leaves the picker alone.
    let snapshot = Rc::new(live.peek().clone());
    let fetch = page.update_with(|| {
        let mut collection = state.profile.collection;
        let fetch = collection
            .write()
            .toggle_show_all(current, snapshot.clone());
        fetch
    });
    let toggled = page.html();
    assert!(
        toggled.contains("splash/Ahri_14.jpg"),
        "the content takes the catalog of the switch: {toggled}"
    );
    assert_eq!(
        rail_of(&toggled),
        rail,
        "the rail is not rebuilt by the switch"
    );

    // Its answer is a content refresh as well.
    let fetch = fetch.expect("the switch asks for the catalog");
    let snapshot = Rc::new(live.peek().clone());
    page.update(|| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .finish(current, &fetch, Ok(collection_json()), snapshot);
    });
    assert_eq!(rail_of(&page.html()), rail, "nor is it by the answer");

    // A control that renders the whole page refreshes the picker too.
    let snapshot = Rc::new(live.peek().clone());
    page.update(|| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_grouping(current, Grouping::Rarity, snapshot);
    });
    assert!(
        rail_of(&page.html()).contains("champion/Ahri.png"),
        "a full render builds the portraits"
    );
}

#[test]
fn the_reset_builds_the_search_input_anew_and_nothing_else_does() {
    // An input keeps what is typed, so it is only built again where the old page
    // builds it again: the reset of the empty state. An element that is built
    // again creates its listeners again.
    let (mut page, harness) = ahri_only_page();
    let state = harness.state.borrow().clone().expect("the state");
    let current = harness.page.get();
    let assets = Rc::new(oracle_assets(COLLECTION_GOLDEN));
    let inputs = page.listener_count("input");
    assert_eq!(inputs, 1, "one search input");
    // A search, a champion pick and a catalog switch render the page, not the input.
    page.update(|| {
        let mut collection = state.profile.collection;
        let mut collection = collection.write();
        collection.set_query(current, "a".to_owned(), assets.clone());
        collection.pick_champion(current, Some(103), assets.clone());
        collection.set_grouping(current, Grouping::Rarity, assets.clone());
    });
    assert_eq!(
        page.listener_count("input"),
        inputs,
        "the input is the same element"
    );
    // The reset builds it anew.
    page.update(|| {
        let mut collection = state.profile.collection;
        collection.write().reset_search(current, assets.clone());
    });
    assert_eq!(page.listener_count("input"), inputs + 1, "a new input");
}

#[test]
fn every_render_of_the_content_asks_for_the_ward_emblems_again_with_new_cards() {
    // The emblem belongs to its card, and the card is built anew by every render of
    // the content: a request per card, so the hook state of the cards starts over.
    let data = json!({ "wards": [
        { "id": 1, "name": "Bat-o-lantern Ward", "group": "Harrowing 2012" },
        { "id": 6, "name": "Deathbloom Ward", "group": "Harrowing 2012" },
    ] });
    let prepare: Prepare = Rc::new(|state, page| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_category(page, Category::Wards, Rc::new(Assets::default()));
    });
    let (mut page, harness) = seeded(
        Seed {
            data: Some(data),
            answer: None,
            prepare: Some(prepare),
            assets: collection_assets(),
        },
        Lang::En,
    );
    let state = harness.state.borrow().clone().expect("the state");
    let current = harness.page.get();
    let asked = |state: &AppState| state.profile.wards.peek().asked();
    let first = asked(&state);
    assert_eq!(first, 2, "a card per ward without an emblem path");
    page.update(|| {
        let mut collection = state.profile.collection;
        collection
            .write()
            .set_query(current, "ward".to_owned(), Rc::new(Assets::default()));
    });
    assert_eq!(asked(&state), first + 2, "new cards ask anew");
}
