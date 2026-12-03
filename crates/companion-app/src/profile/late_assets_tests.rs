//! Late catalog data never rewrites what is already on the page. The old UI
//! builds an image source once per render (`profileIconImage`, `imgEl`):
//! `loadProfileMeta` only updates `LolData`, and the next normal render picks
//! the new catalog up (ui/profile-view.js:397-406, 308-310, 633-680). Here
//! the catalog is a signal that changes under mounted components — the
//! language switch or a patch that arrives after the profile opened — and no
//! image may move: not one that already loaded, not one waiting for its retry,
//! not one that fell back to its second source, and no block (runes, spells)
//! may appear inside a row or detail that was built without it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::assets_url::{Assets, ChampionAsset, RuneAsset, SpellAsset};
use companion_core::i18n::Lang;
use companion_core::profile_history::data::{HistoryRow, MatchDetail};
use companion_core::rune_trees::parse_rune_trees;
use companion_ipc::ProfilePayload;
use dioxus::prelude::*;
use serde_json::json;

use super::history::row::MatchEntry;
use super::history::state::PanelLoad;
use super::identity::Hero;
use super::teammates::TeammatesCard;
use super::AssetsMemo;
use crate::builds::Shared;
use crate::data::static_data::CatalogState;
use crate::dom_tests::Page;
use crate::remount::Remount;
use crate::state::AppState;

/// What the test keeps of the page: the catalog signal and the app state.
#[derive(Default)]
struct Harness {
    catalog: Cell<Option<Signal<Assets>>>,
    state: RefCell<Option<AppState>>,
}

type Catalog = Rc<Harness>;

/// A page whose catalog the test can replace while the components are
/// mounted.
fn page_over(
    initial: Assets,
    seed: impl Fn(&AppState) + Clone + 'static,
    child: impl Fn() -> Element + Clone + 'static,
) -> (Page, Catalog) {
    let handle: Catalog = Rc::default();
    let page = Page::new({
        let handle = handle.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            let catalog = use_signal(|| initial.clone());
            handle.catalog.set(Some(catalog));
            *handle.state.borrow_mut() = Some(state.clone());
            let memo: AssetsMemo = use_memo(move || Shared(Rc::new(catalog.read().clone())));
            use_context_provider(|| memo);
            use_hook(|| seed(&state));
            child()
        }
    });
    (page, handle)
}

fn replace_catalog(page: &mut Page, handle: &Catalog, next: Assets) {
    let mut catalog = handle.catalog.get().expect("the page rendered once");
    page.update(|| catalog.set(next));
}

fn versioned(version: &str) -> Assets {
    Assets {
        version: Some(version.to_owned()),
        meta_version: Some(version.to_owned()),
        item_version: Some(version.to_owned()),
        ..Assets::default()
    }
}

fn with_catalog(version: &str) -> Assets {
    let champion = |slug: &str| ChampionAsset {
        slug: slug.to_owned(),
        name: slug.to_owned(),
        title: String::new(),
        abilities: BTreeMap::new(),
    };
    Assets {
        champs: Some(BTreeMap::from([(222, champion("Jinx"))])),
        runes: Some(BTreeMap::from([
            (
                8005,
                RuneAsset {
                    icon: "perk-images/PressTheAttack.png".to_owned(),
                    name: "Press the Attack".to_owned(),
                    tree: Some(8000),
                },
            ),
            (
                8126,
                RuneAsset {
                    icon: "perk-images/CheapShot.png".to_owned(),
                    name: "Cheap Shot".to_owned(),
                    tree: Some(8100),
                },
            ),
        ])),
        spells: Some(BTreeMap::from([(
            4,
            SpellAsset {
                img: "SummonerFlash.png".to_owned(),
                name: "Flash".to_owned(),
            },
        )])),
        ..versioned(version)
    }
}

fn count(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

fn profile_with_icon() -> ProfilePayload {
    serde_json::from_value(json!({
        "puuid": "own", "gameName": "Zeptarus", "tagLine": "EUW", "level": 215, "profileIconId": 29,
        "ranked": {}, "matches": [],
    }))
    .expect("a profile")
}

/// The hero of a profile whose icon id the test can change. A new profile
/// render starts a fresh hero (`ProfileContent` is mounted under the render
/// number), which the epoch stands for here.
fn hero_over(initial: Assets) -> (Page, Catalog) {
    page_over(
        initial,
        |_| {},
        || {
            let icon = use_signal(|| 29_i64);
            ICON_ID.with(|cell| cell.set(Some(icon)));
            let mut data = profile_with_icon();
            data.profile_icon_id = Some(icon());
            rsx! {
                Remount { epoch: icon(),
                    Hero { data: data.clone(), lang: Lang::En }
                }
            }
        },
    )
}

thread_local! {
    static ICON_ID: Cell<Option<Signal<i64>>> = const { Cell::new(None) };
}

const ICON_V1: &str = "/cdn/16.1.1/img/profileicon/29.png";
const ICON_V2: &str = "/cdn/16.2.1/img/profileicon/29.png";
const ICON_FALLBACK: &str = "/profile-icons/29.jpg";

/// The profile icon is the first image of the hero (no splash).
const ICON: usize = 0;

#[test]
fn a_profile_icon_that_loaded_keeps_its_source_when_the_patch_changes() {
    let (mut page, catalog) = hero_over(versioned("16.1.1"));
    assert_eq!(count(&page.html(), ICON_V1), 1, "{}", page.html());
    page.fire_image("load", ICON);
    replace_catalog(&mut page, &catalog, versioned("16.2.1"));
    let html = page.html();
    assert_eq!(count(&html, ICON_V1), 1, "{html}");
    assert_eq!(count(&html, ICON_V2), 0, "{html}");
}

#[test]
fn an_icon_waiting_for_its_retry_keeps_the_source_it_retries() {
    let (mut page, catalog) = hero_over(versioned("16.1.1"));
    page.fire_image("error", ICON);
    replace_catalog(&mut page, &catalog, versioned("16.2.1"));
    let html = page.html();
    assert_eq!(
        count(&html, &format!("{ICON_V1}?_lolc_retry=1")),
        1,
        "the retry loads the same source with the cache-buster: {html}"
    );
    assert_eq!(count(&html, ICON_V2), 0, "{html}");
}

#[test]
fn an_icon_on_its_fallback_stays_there_when_the_patch_changes() {
    let (mut page, catalog) = hero_over(versioned("16.1.1"));
    page.fire_image("error", ICON);
    page.fire_image("error", ICON);
    assert_eq!(count(&page.html(), ICON_FALLBACK), 1, "{}", page.html());
    replace_catalog(&mut page, &catalog, versioned("16.2.1"));
    let html = page.html();
    assert_eq!(count(&html, ICON_FALLBACK), 1, "{html}");
    assert_eq!(count(&html, "/cdn/16.2.1/"), 0, "{html}");
    assert_eq!(count(&html, ICON_V1), 0, "{html}");
}

#[test]
fn a_catalog_that_arrives_late_does_not_replace_the_fallback_icon() {
    // The patch is unknown when the profile renders: the icon starts on the
    // CDragon source and stays there; the next render uses the patch.
    let (mut page, catalog) = hero_over(Assets::default());
    assert_eq!(count(&page.html(), ICON_FALLBACK), 1, "{}", page.html());
    replace_catalog(&mut page, &catalog, versioned("16.1.1"));
    let html = page.html();
    assert_eq!(count(&html, ICON_FALLBACK), 1, "{html}");
    assert_eq!(count(&html, ICON_V1), 0, "{html}");
}

#[test]
fn a_genuinely_new_identity_still_changes_the_icon() {
    let (mut page, catalog) = hero_over(versioned("16.1.1"));
    replace_catalog(&mut page, &catalog, versioned("16.2.1"));
    // A new render of the profile (another account, a reload) builds from the
    // catalog of that moment.
    let mut icon = ICON_ID.with(Cell::get).expect("the hero rendered once");
    page.update(|| icon.set(30));
    let html = page.html();
    assert_eq!(
        count(&html, "/cdn/16.2.1/img/profileicon/30.png"),
        1,
        "{html}"
    );
}

fn teammates() -> Vec<companion_core::profile::Teammate> {
    serde_json::from_value(json!([
        { "name": "Nebula", "tagLine": "EUW", "profileIconId": 29, "puuid": "n", "games": 8, "wins": 6 },
    ]))
    .expect("teammates")
}

#[test]
fn the_teammate_avatars_keep_their_sources_too() {
    let rows = teammates();
    let (mut page, catalog) = page_over(
        versioned("16.1.1"),
        |_| {},
        move || {
            let rows = rows.clone();
            rsx! { TeammatesCard { rows, window_label: String::new(), lang: Lang::En } }
        },
    );
    assert_eq!(count(&page.html(), ICON_V1), 1, "{}", page.html());
    page.fire_image("error", 0);
    replace_catalog(&mut page, &catalog, versioned("16.2.1"));
    let html = page.html();
    assert_eq!(
        count(&html, &format!("{ICON_V1}?_lolc_retry=1")),
        1,
        "{html}"
    );
    assert_eq!(count(&html, ICON_V2), 0, "{html}");
}

// ---- the match rows and their details ---------------------------------------

fn game() -> HistoryRow {
    serde_json::from_value(json!({
        "gameId": 9_000_001, "championId": 222, "queueId": 420, "gameMode": "CLASSIC", "win": true,
        "kills": 8, "deaths": 3, "assists": 7, "durationSec": 1860, "items": [3153], "spells": [4],
        "runes": { "keystone": 8005, "primary": [8005], "secondary": [8126], "shards": [5008] },
    }))
    .expect("a row")
}

fn row_page(initial: Assets) -> (Page, Catalog) {
    page_over(
        initial,
        |_| {},
        || rsx! { MatchEntry { row: game(), lang: Lang::En } },
    )
}

const CHAMPION_V1: &str = "/cdn/16.1.1/img/champion/Jinx.png";

#[test]
fn a_row_keeps_the_sources_of_its_images_when_the_patch_changes() {
    let (mut page, catalog) = row_page(with_catalog("16.1.1"));
    let before = page.html();
    assert_eq!(count(&before, CHAMPION_V1), 1, "{before}");
    page.fire_image("error", 0);
    replace_catalog(&mut page, &catalog, with_catalog("16.2.1"));
    let html = page.html();
    // The image that failed is retried with its own source; nothing moved.
    assert_eq!(
        count(&html, "/cdn/16.1.1/img/item/3153.png?_lolc_retry=1"),
        1,
        "{html}"
    );
    assert_eq!(count(&html, CHAMPION_V1), 1, "{html}");
    assert_eq!(
        count(&html, "/cdn/16.2.1/"),
        0,
        "no image of the row moved: {html}"
    );
}

#[test]
fn a_row_built_without_the_catalog_gains_no_runes_spells_or_icon_later() {
    let (mut page, catalog) = row_page(versioned("16.1.1"));
    let before = page.html();
    assert_eq!(
        count(&before, "match-runes"),
        0,
        "no rune icons, no preview: {before}"
    );
    assert_eq!(count(&before, "detail-spell"), 0);
    assert_eq!(count(&before, CHAMPION_V1), 0);
    replace_catalog(&mut page, &catalog, with_catalog("16.1.1"));
    let html = page.html();
    assert_eq!(
        count(&html, "match-runes"),
        0,
        "the rune preview does not appear later: {html}"
    );
    assert_eq!(count(&html, "detail-spell"), 0, "{html}");
    assert_eq!(count(&html, CHAMPION_V1), 0, "{html}");
    assert_eq!(
        count(&html, "<img"),
        count(&before, "<img"),
        "no image was added or changed"
    );
}

fn detail_page(initial: Assets) -> (Page, Catalog) {
    let detail: MatchDetail = serde_json::from_value(json!({
        "gameId": 9_000_001, "gameMode": "CLASSIC", "queueId": 420,
        "participants": [
            { "participantId": 1, "teamId": 100, "championId": 222, "puuid": "me", "name": "Me #EUW",
              "kills": 1, "deaths": 1, "assists": 1, "spells": [4], "items": [3153],
              "runes": { "keystone": 8005, "primary": [8005], "secondary": [8126], "shards": [5008] } },
            { "participantId": 2, "teamId": 200, "championId": 222, "puuid": "foe", "name": "Foe #EUW",
              "spells": [4], "items": [3153] },
        ],
    }))
    .expect("a detail");
    page_over(
        initial,
        move |app| {
            let mut history = app.profile.history;
            history.write().panels.insert(
                9_000_001,
                super::history::state::PanelSlot {
                    request: 0,
                    load: PanelLoad::Ready(Rc::new(detail.clone())),
                },
            );
        },
        || {
            let mut row = game();
            row.puuid = companion_core::profile_history::field::Field::Value("me".to_owned());
            rsx! { super::history::detail::MatchDetailPanel { row, game_id: 9_000_001, hidden: false, lang: Lang::En } }
        },
    )
}

#[test]
fn an_opened_detail_gains_no_blocks_and_changes_no_source_when_meta_arrives() {
    let (mut page, catalog) = detail_page(versioned("16.1.1"));
    let before = page.html();
    assert_eq!(
        count(&before, "md-rune-board"),
        1,
        "the compact board exists (empty icons)"
    );
    let loadouts = count(&before, "lo-spell");
    assert_eq!(loadouts, 0, "no spell catalog yet: {before}");
    replace_catalog(&mut page, &catalog, with_catalog("16.1.1"));
    let html = page.html();
    assert_eq!(
        count(&html, "lo-spell"),
        0,
        "no spell icons appear in a built detail: {html}"
    );
    assert_eq!(count(&html, "lo-key"), count(&before, "lo-key"), "{html}");
    assert_eq!(count(&html, "<img"), count(&before, "<img"), "{html}");
}

/// `assets` plus the runesReforged trees of the two styles the detail's
/// player runes belong to.
fn with_trees(assets: Assets) -> Assets {
    Assets {
        rune_trees: parse_rune_trees(Some(&json!([
            { "id": 8000, "name": "Precision", "slots": [
                { "runes": [{ "id": 8005 }, { "id": 8010 }] },
                { "runes": [{ "id": 8009 }, { "id": 9111 }] },
            ] },
            { "id": 8100, "name": "Domination", "slots": [
                { "runes": [{ "id": 8112 }, { "id": 8128 }] },
                { "runes": [{ "id": 8126 }, { "id": 8139 }] },
            ] },
        ]))),
        ..assets
    }
}

#[test]
fn an_opened_detail_built_without_trees_stays_compact_when_the_trees_arrive() {
    let (mut page, catalog) = detail_page(with_catalog("16.1.1"));
    let before = page.html();
    assert_eq!(count(&before, "md-rune-board"), 1, "{before}");
    assert_eq!(
        count(&before, "md-rune-rowline trees"),
        0,
        "no trees yet, so the compact board: {before}"
    );
    replace_catalog(&mut page, &catalog, with_trees(with_catalog("16.1.1")));
    let html = page.html();
    assert_eq!(
        count(&html, "md-rune-rowline trees"),
        0,
        "the board is not redrawn full later: {html}"
    );
    assert_eq!(count(&html, "md-tree"), 0, "{html}");
    assert_eq!(count(&html, "<img"), count(&before, "<img"), "{html}");
}

#[test]
fn an_opened_detail_built_with_trees_keeps_the_full_board_when_the_catalog_changes() {
    let (mut page, catalog) = detail_page(with_trees(with_catalog("16.1.1")));
    let before = page.html();
    assert_eq!(
        count(&before, "md-rune-rowline trees"),
        2,
        "the full board: {before}"
    );
    replace_catalog(&mut page, &catalog, with_catalog("16.1.1"));
    let html = page.html();
    assert_eq!(
        count(&html, "md-rune-rowline trees"),
        2,
        "the board is not flattened later: {html}"
    );
    assert_eq!(count(&html, "md-tree"), count(&before, "md-tree"), "{html}");
    assert_eq!(count(&html, "<img"), count(&before, "<img"), "{html}");
}

#[test]
fn an_opened_detail_keeps_every_source_when_the_patch_changes() {
    let (mut page, catalog) = detail_page(with_catalog("16.1.1"));
    let before = page.html();
    assert!(
        count(&before, "/cdn/16.1.1/img/item/3153.png") >= 2,
        "{before}"
    );
    page.fire_image("error", 1);
    replace_catalog(&mut page, &catalog, with_catalog("16.2.1"));
    let html = page.html();
    assert_eq!(count(&html, "/cdn/16.2.1/"), 0, "{html}");
    assert_eq!(
        count(&html, "/cdn/img/perk-images"),
        count(&before, "/cdn/img/perk-images")
    );
}

// ---- the render boundaries of the history -------------------------------------

/// The history page over a shown selection of one game.
fn history_page(initial: Assets) -> (Page, Catalog) {
    page_over(
        initial,
        |app| show_selection(app, 1),
        || rsx! { super::history::HistoryView { lang: Lang::En } },
    )
}

/// What a fill does to the state: a new list of the same game replaces the
/// body and counts a generation.
fn show_selection(app: &AppState, generation: u64) {
    let mut history = app.profile.history;
    let mut history = history.write();
    history.body = super::history::state::HistoryBody::Matches {
        rows: vec![game()],
        source: companion_core::profile_history::source::HistorySource::Stored,
    };
    history.generation = generation;
}

/// The `src` of every image of `class` that has one.
fn sources_of(html: &str, class: &str) -> Vec<String> {
    html.split("<img")
        .skip(1)
        .filter(|tag| tag.contains(class))
        .filter_map(|tag| {
            let tag = tag.split('>').next().unwrap_or_default();
            let start = tag.find("src=\"")? + 5;
            Some(tag[start..].split('"').next()?.to_owned())
        })
        .collect()
}

#[test]
fn a_rebuilt_selection_reads_the_catalog_again_in_the_chart_the_recap_and_the_rows() {
    let (mut page, catalog) = history_page(versioned("16.1.1"));
    let before = page.html();
    assert!(
        sources_of(&before, "recap-champ-icon").is_empty(),
        "the recap was built without champions: {before}"
    );
    assert_eq!(count(&before, CHAMPION_V1), 0, "{before}");
    // Late meta changes nothing on the page.
    replace_catalog(&mut page, &catalog, with_catalog("16.1.1"));
    let late = page.html();
    assert!(sources_of(&late, "recap-champ-icon").is_empty(), "{late}");
    assert_eq!(count(&late, CHAMPION_V1), 0, "{late}");
    // A queue change or a sync replaces the selection (`matchesSection`): all of
    // it is built again, from the catalog of that moment.
    let app = handle_app(&catalog);
    page.update(|| show_selection(&app, 2));
    let html = page.html();
    assert_eq!(
        sources_of(&html, "recap-champ-icon"),
        [format!("https://ddragon.leagueoflegends.com{CHAMPION_V1}")],
        "the recap reads the catalog of the new selection: {html}"
    );
    assert!(
        sources_of(&html, "match-champ")
            .iter()
            .all(|source| source.ends_with(CHAMPION_V1)),
        "{html}"
    );
}

fn handle_app(handle: &Catalog) -> AppState {
    handle
        .state
        .borrow()
        .clone()
        .expect("the page rendered once")
}

#[test]
fn a_rune_strip_is_built_from_the_catalog_of_its_first_expansion() {
    // The detail is built before the catalog has runes; the strip of a player
    // is built when that player is first expanded (`mdPlayerDetailStrip`).
    let (mut page, catalog) = detail_page(versioned("16.1.1"));
    assert_eq!(
        count(&page.html(), r#"class="md-player-detail""#),
        0,
        "{}",
        page.html()
    );
    replace_catalog(&mut page, &catalog, with_catalog("16.1.1"));
    assert_eq!(count(&page.html(), "pd-key"), 0, "{}", page.html());
    page.click(0);
    let html = page.html();
    assert_eq!(count(&html, r#"class="md-player-detail""#), 1, "{html}");
    assert_eq!(
        count(&html, "pd-key"),
        1,
        "the strip carries the keystone of the catalog at the expansion: {html}"
    );
    // Once built it stays as it is, even when the catalog loses its runes (a
    // language switch that is still loading).
    let sources = sources_of(&html, "pd-key");
    assert_eq!(sources.len(), 1, "{html}");
    replace_catalog(&mut page, &catalog, versioned("16.2.1"));
    assert_eq!(sources_of(&page.html(), "pd-key"), sources);
}

// ---- the rail chip -------------------------------------------------------------

fn publish_patch(page: &mut Page, handle: &Catalog, version: &str) {
    let app = handle
        .state
        .borrow()
        .clone()
        .expect("the page rendered once");
    page.update(|| {
        let mut data = app.data.static_data.state;
        data.write().meta = CatalogState::Ready(companion_core::assets_url::StaticMeta {
            version: version.to_owned(),
            ..Default::default()
        });
    });
}

fn fail_meta(page: &mut Page, handle: &Catalog) {
    let app = handle
        .state
        .borrow()
        .clone()
        .expect("the page rendered once");
    page.update(|| {
        let mut data = app.data.static_data.state;
        data.write().meta = CatalogState::Error("CDN HTTP 503".to_owned());
    });
}

#[test]
fn the_rail_chip_builds_its_source_once_per_icon() {
    let (mut page, handle) = page_over(
        Assets::default(),
        |app| {
            let mut profile = app.profile.state;
            profile.write().chip = Some(super::state::ProfileChip {
                icon_id: Some(29),
                title: "Zeptarus #EUW".to_owned(),
            });
        },
        || rsx! { crate::router::ProfileChipAvatar {} },
    );
    // The patch is unknown: `updateProfileChip` waits for `loadMeta()` and sets
    // no source at all, not even the CDragon one.
    assert_eq!(count(&page.html(), ICON_FALLBACK), 0, "{}", page.html());
    assert_eq!(count(&page.html(), "/profileicon/"), 0);
    assert_eq!(count(&page.html(), "src="), 0, "{}", page.html());
    // A failed catalog load leaves it empty (`.catch(() => {})`).
    fail_meta(&mut page, &handle);
    assert_eq!(count(&page.html(), "src="), 0, "{}", page.html());
    // The icon is set once when the patch arrives (`loadMeta().then(setIcon)`).
    publish_patch(&mut page, &handle, "16.1.1");
    assert_eq!(count(&page.html(), ICON_V1), 1, "{}", page.html());
    // A later patch does not touch it.
    publish_patch(&mut page, &handle, "16.2.1");
    let html = page.html();
    assert_eq!(count(&html, ICON_V1), 1, "{html}");
    assert_eq!(count(&html, "/cdn/16.2.1/"), 0, "{html}");
    // Another icon builds again, from the patch of that moment.
    let app = handle
        .state
        .borrow()
        .clone()
        .expect("the page rendered once");
    page.update(|| {
        let mut profile = app.profile.state;
        profile.write().chip = Some(super::state::ProfileChip {
            icon_id: Some(30),
            title: "Zeptarus #EUW".to_owned(),
        });
    });
    assert_eq!(
        count(&page.html(), "/cdn/16.2.1/img/profileicon/30.png"),
        1,
        "{}",
        page.html()
    );
}

#[test]
fn the_rail_chip_keeps_its_source_while_the_catalog_reloads_and_after_the_reload_failed() {
    // Ready → Loading → Error: `LolData.version` stays set through a language
    // switch and its failure, so `updateProfileChip` (ui/profile-view.js:
    // 275-288) builds the icon from it, also for an icon id that is only
    // known now.
    let (mut page, handle) = page_over(
        Assets::default(),
        |_| {},
        || rsx! { crate::router::ProfileChipAvatar {} },
    );
    publish_patch(&mut page, &handle, "16.1.1");
    let app = handle
        .state
        .borrow()
        .clone()
        .expect("the page rendered once");
    let set_icon = |page: &mut Page, icon: i64| {
        let app = app.clone();
        page.update(move || {
            let mut profile = app.profile.state;
            profile.write().chip = Some(super::state::ProfileChip {
                icon_id: Some(icon),
                title: "Zeptarus #EUW".to_owned(),
            });
        });
    };
    // The language switch starts the reload of the catalog.
    let chain = Rc::new(Cell::new(0));
    page.update({
        let app = app.clone();
        let chain = Rc::clone(&chain);
        move || {
            let mut data = app.data.static_data.state;
            let mut state = data.write();
            // The manifest step of the reload: the patch stays.
            let step = state.start("de_DE", 0).meta;
            let companion_core::catalog_loads::MetaStep::Waiting { attempt, .. } = step else {
                panic!("the first load asks the manifest");
            };
            state.manifest_told(
                companion_core::item_status::ManifestNews {
                    version: Some("16.1.1".to_owned()),
                    stale: false,
                    recheck_after_ms: Some(21_600_000),
                    previous: None,
                },
                0,
            );
            chain.set(
                state
                    .take_meta(attempt)
                    .flatten()
                    .expect("a meta load of its own"),
            );
        }
    });
    // The summoner's icon arrives while the catalog reloads.
    set_icon(&mut page, 29);
    assert_eq!(count(&page.html(), ICON_V1), 1, "{}", page.html());
    // The reload fails: the source stays.
    page.update({
        let app = app.clone();
        let chain = chain.get();
        move || {
            let mut data = app.data.static_data.state;
            data.write()
                .apply_meta(chain, Err("CDN HTTP 503".to_owned()), 0);
        }
    });
    assert_eq!(count(&page.html(), ICON_V1), 1, "{}", page.html());
    // Another icon after the failure builds from the patch still known.
    set_icon(&mut page, 30);
    assert_eq!(
        count(&page.html(), "/cdn/16.1.1/img/profileicon/30.png"),
        1,
        "{}",
        page.html()
    );
}

/// The click listener of the match row: the second of the page, after the
/// recap tile.
const ROW_CLICK: usize = 1;

#[test]
fn a_new_selection_builds_its_rows_closed_and_a_late_catalog_leaves_them_open() {
    // `matchesSection` builds the rows of a selection, closed; the row of the
    // old selection that is open does not survive into the new one. A render
    // that is not a new selection (the catalog arrives) keeps it open.
    let (mut page, catalog) = history_page(versioned("16.1.1"));
    page.click(ROW_CLICK);
    assert!(page.html().contains(r#"aria-expanded="true""#));
    replace_catalog(&mut page, &catalog, with_catalog("16.1.1"));
    assert!(
        page.html().contains(r#"aria-expanded="true""#),
        "the same selection keeps its open row"
    );
    let app = handle_app(&catalog);
    page.update(|| show_selection(&app, 2));
    assert!(
        !page.html().contains(r#"aria-expanded="true""#),
        "a new selection is built closed: {}",
        page.html()
    );
}
