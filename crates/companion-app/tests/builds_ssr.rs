//! SSR oracle for the builds tab: the ids, classes, ARIA wiring and texts of
//! `#tab-builds` in ui/index.html and of the rows ui/main.js renders into it.
//! The old UI's contract tests key on these (feature-regressions.test.mjs
//! reads the HTML structure, preview.spec.js drives the elements by id), and
//! the Playwright suite of the Dioxus build keys on them too.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_app::builds::probuilds_card::{pro_summary, ProBuildsCard, ProList, SkillMatrix};
use companion_app::builds::{use_builds_ctx_with_clock, BuildsCtx, BuildsTab, Clock, Shared};
use companion_app::data::champion::SelectOptions;
use companion_app::data::static_data::{CatalogState, StaticDataState};
use companion_app::AppState;
use companion_core::assets_url::{parse_item_db, Assets, ChampionAsset, StaticMeta};
use companion_core::builds_model::Shown;
use companion_core::i18n::{t, Lang};
use companion_core::items::ItemDb;
use companion_ipc::payloads::{ProBuildsResponse, ProMatch};
use dioxus::core::NoOpMutations;
use dioxus::prelude::*;
use serde_json::{json, Value};

const VERSION: &str = "16.18.1";

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../companion-core/tests/fixtures/items-16.18.1.json"
    ))
    .expect("the item fixture parses")
}

/// The item rows the backend answers: the fixture through `normalizeItemData`.
fn item_rows() -> Value {
    let fixture = fixture();
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        VERSION,
        "en_US",
    )
    .expect("the fixture normalizes");
    serde_json::to_value(db.items()).expect("rows serialize")
}

fn meta() -> StaticMeta {
    let champ = |slug: &str, name: &str| ChampionAsset {
        slug: slug.to_owned(),
        name: name.to_owned(),
        title: String::new(),
        abilities: BTreeMap::new(),
    };
    StaticMeta {
        version: VERSION.to_owned(),
        champions: BTreeMap::from([
            (131, champ("Diana", "Diana")),
            (222, champ("Jinx", "Jinx")),
            (103, champ("Ahri", "Ahri")),
        ]),
        runes: BTreeMap::new(),
        spells: BTreeMap::new(),
        rune_trees: None,
    }
}

/// What a test sets before the first render.
#[derive(Clone, Default)]
struct Setup {
    /// The stored `builds_v2` text.
    builds: Option<String>,
    /// The edited champion.
    champion: Option<(i64, &'static str)>,
    /// Whether the catalogs are loaded.
    catalogs: bool,
    lang: Option<&'static str>,
    prefs: Vec<(&'static str, &'static str)>,
}

/// Renders the tab the way the renderers mount it: the state is provided
/// like the app shell does, then the catalogs, the stored builds and the
/// selection are put in place.
fn render_tab(setup: Setup) -> String {
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            let setup = setup.clone();
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            use_hook({
                let state = state.clone();
                move || prepare(&state, &setup)
            });
            rsx! { BuildsTab {} }
        },
        (),
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn prepare(state: &AppState, setup: &Setup) {
    let mut prefs = state.prefs();
    {
        let mut store = prefs.write();
        if let Some(builds) = &setup.builds {
            store.set_item("builds_v2", builds);
        }
        if let Some(lang) = setup.lang {
            store.set_item("uiLang_v1", lang);
        }
        for (key, value) in &setup.prefs {
            store.set_item(key, value);
        }
    }
    if setup.catalogs {
        let mut catalogs = state.data.static_data.state;
        let mut loaded = StaticDataState::default();
        let rows = item_rows();
        loaded.items = CatalogState::Ready(parse_item_db(&rows).expect("rows parse"));
        loaded.item_rows = Some(rows);
        loaded.meta = CatalogState::Ready(meta());
        catalogs.set(loaded);
    }
    if let Some((id, name)) = setup.champion {
        state
            .data
            .champion
            .select(state, id, name, SelectOptions::default());
    }
}

/// A document as the JS writes it: Diana has three builds, the second one is
/// the favorite and carries a source, a patch and tags.
fn diana_document() -> String {
    json!({
        "default": { "builds": [{ "name": "Standard", "items": [], "off": [] }], "active": 0 },
        "perChamp": {
            "131": {
                "builds": [
                    { "name": "Mond", "items": [3074, 1053, 3077, 3133], "off": [1] },
                    {
                        "name": "Zweiter",
                        "items": [3003, 3040, 220007],
                        "off": [],
                        "fav": true,
                        "src": "ProBuild",
                        "patch": "16.18",
                        "tags": ["SoloQ", "Pro", "X"]
                    },
                    { "name": "Dritter", "items": [], "off": [] }
                ],
                "active": 0
            }
        }
    })
    .to_string()
}

fn loaded() -> Setup {
    Setup {
        builds: Some(diana_document()),
        champion: Some((131, "Diana")),
        catalogs: true,
        ..Setup::default()
    }
}

/// The text of the first element with `id` (up to its closing tag).
fn element_of<'a>(html: &'a str, id: &str) -> &'a str {
    let marker = format!(r#"id="{id}""#);
    let start = html
        .find(&marker)
        .unwrap_or_else(|| panic!("missing #{id} in the output: {html}"));
    let open = html[..start].rfind('<').expect("an opening tag");
    &html[open..]
}

/// The opening tag that contains `needle`, from `<` to `>`.
fn tag_with<'a>(html: &'a str, needle: &str) -> &'a str {
    let at = html
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} is missing in the output: {html}"));
    let open = html[..at].rfind('<').expect("an opening tag");
    let close = at + html[at..].find('>').expect("a closing bracket");
    &html[open..=close]
}

#[test]
fn the_tab_keeps_the_reference_split_layout() {
    // feature-regressions.test.mjs "Champions und Builds behalten ihre
    // Referenz-Split-Layouts": the ids appear in this order, inside the
    // builds panel.
    let html = render_tab(loaded());
    let mut from = 0;
    for needle in [
        r#"class="builds-head card""#,
        r#"id="build-champ-pill""#,
        r#"id="build-set-live""#,
        r#"class="builds-split""#,
        r#"id="build-list""#,
        r#"id="build-gold-total""#,
        r#"id="build-item-qp""#,
        r#"id="builds-probuilds-card""#,
    ] {
        let at = html[from..]
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} is missing or out of order after byte {from}"));
        from += at;
    }
}

#[test]
fn the_header_carries_the_champion_search_wiring() {
    let html = render_tab(loaded());
    let input = element_of(&html, "build-champ");
    for attribute in [
        r#"role="combobox""#,
        r#"aria-autocomplete="list""#,
        r#"aria-controls="build-champ-ac""#,
        r#"aria-expanded="false""#,
        r#"data-i18n-ph="builds.champSearch""#,
        r#"value="Diana""#,
        r#"autocomplete="off""#,
    ] {
        assert!(
            input[..input.find('>').unwrap_or(input.len())].contains(attribute),
            "the search input lacks {attribute}: {}",
            &input[..200]
        );
    }
    let listbox = element_of(&html, "build-champ-ac");
    assert!(listbox.starts_with("<div") && listbox.contains(r#"role="listbox""#));
    assert!(listbox.contains(r#"class="champ-ac""#));
    // The pill shows the champion.
    assert!(element_of(&html, "build-champ-pill-name").starts_with("<strong"));
    assert!(html.contains(">Diana</strong>"));
}

#[test]
fn without_a_champion_only_the_hint_shows() {
    let html = render_tab(Setup {
        catalogs: true,
        ..Setup::default()
    });
    let empty = element_of(&html, "build-empty");
    let tag = &empty[..empty.find('>').expect("a tag")];
    assert!(!tag.contains("hidden"), "the hint is visible: {tag}");
    assert!(tag.contains(r#"class="state-card state-card--needs-context""#));
    assert!(tag.contains(r#"role="status""#));
    assert!(html.contains("Choose a champion above"));
    let manager = element_of(&html, "build-manager");
    assert!(
        manager[..manager.find('>').expect("a tag")].contains("hidden"),
        "the two-column manager stays hidden"
    );
    let live = element_of(&html, "build-set-live");
    assert!(live[..live.find('>').expect("a tag")].contains("hidden"));
}

#[test]
fn with_a_champion_the_manager_shows_and_the_hint_hides() {
    let html = render_tab(loaded());
    let empty = element_of(&html, "build-empty");
    assert!(empty[..empty.find('>').expect("a tag")].contains("hidden"));
    let manager = element_of(&html, "build-manager");
    assert!(!manager[..manager.find('>').expect("a tag")].contains("hidden"));
}

#[test]
fn chips_show_name_count_source_patch_tags_and_the_favorite() {
    let html = render_tab(loaded());
    let chips = element_of(&html, "build-chips");
    let chips = &chips[..chips
        .find(r#"id="build-set-live""#)
        .expect("the live button")];
    // Three chips; the first is active, the second the favorite.
    assert_eq!(
        chips.matches(r#"<button class="chip"#).count(),
        3,
        "{chips}"
    );
    assert!(chips.contains(r#"class="chip active""#));
    assert!(chips.contains(r#"class="chip fav""#));
    assert!(chips.contains(r#"class="chip-fav on""#));
    assert!(chips.contains(">Zweiter</span>"));
    assert!(chips.contains(r#"<span class="chip-fav-badge">"#));
    assert!(chips.contains(r#"<span class="chip-count">3</span>"#));
    // A provider is never named: Custom, Pro or Statistics.
    assert!(chips.contains(r#"<span class="chip-src">Custom</span>"#));
    assert!(chips.contains(r#"<span class="chip-src">Pro</span>"#));
    // The patch stamp and at most two tags plus a +N marker.
    assert!(chips.contains(r#"<span class="tag">"#) && chips.contains("16.18"));
    assert!(chips.contains(r#"<span class="chip-tag">SoloQ</span>"#));
    assert!(chips.contains(r#"<span class="chip-tag">Pro</span>"#));
    assert!(chips.contains(r#"<span class="chip-tag">+1</span>"#));
    assert!(!chips.contains(">X</span>"), "the third tag folds into +1");
}

#[test]
fn the_set_live_button_marks_when_the_active_build_is_the_favorite() {
    let mut setup = loaded();
    let html = render_tab(setup.clone());
    let live = element_of(&html, "build-set-live");
    assert!(
        live[..live.find('>').expect("a tag")].contains(r#"class="build-live-btn""#),
        "build 0 is active and not the favorite"
    );
    // Make the favorite the active build.
    setup.builds = Some(diana_document().replace(r#""active":0}}"#, r#""active":1}}"#));
    let html = render_tab(setup);
    let live = element_of(&html, "build-set-live");
    assert!(live[..live.find('>').expect("a tag")].contains(r#"class="build-live-btn is-active""#));
}

#[test]
fn the_build_order_renders_rows_with_state_gold_and_controls() {
    let html = render_tab(loaded());
    let list = element_of(&html, "build-list");
    let list = &list[..list.find("</ol>").expect("the list closes")];
    assert_eq!(list.matches("<li").count(), 4, "{list}");
    // Mouse sorting: every row is draggable and carries its position.
    assert_eq!(list.matches(r#"draggable="true""#).count(), 4);
    for index in 0..4 {
        assert!(list.contains(&format!(r#"data-index="{index}""#)));
    }
    // The first open step is the next one; the second row (off) is struck.
    assert!(list.contains(r#"class="next""#), "{list}");
    assert!(list.contains(r#"class="off""#));
    // Each row: handle, number, checkbox, name, price, arrows, remove.
    assert!(list.contains(r#"class="build-drag-handle""#));
    assert!(list.contains(r#"<span class="build-idx">1</span>"#));
    assert!(list.contains(r#"type="checkbox""#));
    assert!(list.contains(r#"class="item-name""#));
    assert!(list.contains(">Ravenous Hydra</span>"));
    assert!(list.contains(r#"<span class="build-gold">3,300 g</span>"#));
    assert_eq!(list.matches(r#"class="move""#).count(), 8);
    assert_eq!(list.matches(r#"class="remove""#).count(), 4);
    // The off row's checkbox is unchecked, the others checked.
    assert_eq!(list.matches("checked=true").count(), 3);
}

#[test]
fn the_total_counts_only_active_legal_rows() {
    let html = render_tab(loaded());
    // 3074 (3300) + 3077 (1200) + 3133 (1050); 1053 is off.
    assert!(
        element_of(&html, "build-gold-total")
            .starts_with(r#"<strong id="build-gold-total">5,550 g</strong>"#),
        "{}",
        &element_of(&html, "build-gold-total")[..80]
    );
}

#[test]
fn an_unavailable_item_is_marked_and_not_counted() {
    let mut setup = loaded();
    setup.builds = Some(
        json!({
            "default": { "builds": [{ "name": "Standard", "items": [], "off": [] }], "active": 0 },
            "perChamp": { "131": { "builds": [{ "name": "A", "items": [3074, 220007, 999999], "off": [] }], "active": 0 } }
        })
        .to_string(),
    );
    let html = render_tab(setup);
    let list = element_of(&html, "build-list");
    let list = &list[..list.find("</ol>").expect("the list closes")];
    let unavailable = t("builds.itemUnavailable", Lang::En);
    assert_eq!(
        list.matches(r#"class="item-unavailable""#).count(),
        2,
        "{list}"
    );
    assert!(list.contains(&format!(
        r#"<span class="item-acquisition">{unavailable}</span>"#
    )));
    assert!(list.contains(&format!(r#"title="{unavailable}""#)));
    assert!(list.contains("Item 999999"), "an unknown item shows its id");
    // Only the legal item counts and shows a price.
    assert!(list.contains(r#"<span class="build-gold">3,300 g</span>"#));
    assert_eq!(list.matches("build-gold").count(), 1);
    assert!(element_of(&html, "build-gold-total")
        .starts_with(r#"<strong id="build-gold-total">3,300 g</strong>"#));
    // An unavailable row cannot be included or targeted: its checkbox is disabled.
    assert_eq!(list.matches("disabled=true").count(), 2);
}

#[test]
fn an_empty_build_shows_a_dash_total() {
    let html = render_tab(Setup {
        builds: Some(
            json!({
                "default": { "builds": [{ "name": "Standard", "items": [], "off": [] }], "active": 0 },
                "perChamp": { "131": { "builds": [{ "name": "Leer", "items": [], "off": [] }], "active": 0 } }
            })
            .to_string(),
        ),
        ..loaded()
    });
    assert!(element_of(&html, "build-gold-total")
        .starts_with("<strong id=\"build-gold-total\">\u{2013}</strong>"));
}

#[test]
fn the_target_mode_radios_follow_the_stored_mode_and_target() {
    let html = render_tab(loaded());
    // Build order is the default.
    assert!(tag_with(&html, r#"value="build""#).contains("checked=true"));
    assert!(!tag_with(&html, r#"value="manual""#).contains("checked"));
    assert!(tag_with(&html, r#"value="manual""#).contains(r#"name="tmode""#));

    let mut setup = loaded();
    setup.prefs = vec![("targetMode_v1", "manual"), ("flexTarget_v1", "3077")];
    let html = render_tab(setup);
    assert!(tag_with(&html, r#"value="manual""#).contains("checked=true"));
    assert!(!tag_with(&html, r#"value="build""#).contains("checked"));
    // The clicked item carries the target mark.
    assert!(html.contains(r#"class="target""#), "{html}");
    assert!(html.contains(r#"<span class="badge">"#));
}

#[test]
fn the_import_box_has_the_old_markup() {
    let html = render_tab(loaded());
    assert!(html.contains(r#"<details class="import-box">"#));
    assert!(html.contains(r#"data-i18n="builds.import""#));
    let input = element_of(&html, "build-input");
    assert!(input.starts_with("<textarea") && input.contains(r#"rows="4""#));
    assert!(input.contains(r#"placeholder="One item per line""#));
    assert!(html.contains(r#"<button id="build-import" data-i18n="builds.importBtn">"#));
}

#[test]
fn the_search_lists_finished_items_for_an_empty_query() {
    let html = render_tab(loaded());
    let grid = element_of(&html, "search-results");
    let grid = &grid[..grid.find("</section>").expect("the card closes")];
    // Finished items of at least 2200 gold: Archangel's Staff (2900),
    // Seraph's (2900) and Ravenous Hydra (3300); components stay out.
    assert!(
        grid.contains(
            r#"title="Ravenous Hydra \u{2014} 3300 G""#.replace(r"\u{2014}", "\u{2014}").as_str()
        ),
        "{grid}"
    );
    assert!(grid.contains(r#"class="item-cell""#));
    assert!(!grid.contains(r#"class="item-cell comp""#));
    assert!(grid.contains(r#"<span class="cost">3300</span>"#));
    assert!(!grid.contains("grid-empty"));
}

#[test]
fn the_search_field_and_the_clear_button_keep_their_markup() {
    let html = render_tab(loaded());
    let input = element_of(&html, "item-search");
    assert!(input.contains(r#"data-i18n-ph="builds.itemSearch""#));
    assert!(input.contains(r#"type="text""#));
    let clear = element_of(&html, "search-clear");
    assert!(
        clear.starts_with("<button")
            && clear.contains(r#"title="Clear""#)
            && clear.contains("\u{d7}")
    );
}

#[test]
fn the_quick_pick_hides_until_a_recommendation_is_there() {
    let html = render_tab(loaded());
    let panel = element_of(&html, "build-item-qp");
    // The panel shows with an active build and the item table...
    assert!(!panel[..panel.find('>').expect("a tag")].contains("hidden"));
    // ...says why it has no tile, with the default label.
    let empty = element_of(&html, "build-item-qp-empty");
    assert!(!empty[..empty.find('>').expect("a tag")].contains("hidden"));
    assert!(
        empty.contains(&*t("builds.popularityUnavailable", Lang::En)),
        "{}",
        &empty[..200]
    );
    let label = element_of(&html, "build-item-popularity-label");
    assert!(label.contains(r#"data-i18n="builds.itemPopularity""#));
}

#[test]
fn before_the_catalogs_load_the_panels_wait() {
    let mut setup = loaded();
    setup.catalogs = false;
    let html = render_tab(setup);
    let panel = element_of(&html, "build-item-qp");
    assert!(panel[..panel.find('>').expect("a tag")].contains("hidden"));
    assert!(element_of(&html, "build-gold-total")
        .starts_with("<strong id=\"build-gold-total\">\u{2013}</strong>"));
    assert!(!element_of(&html, "build-list").starts_with("<ol id=\"build-list\"><li"));
}

#[test]
fn the_language_switches_the_visible_texts() {
    let mut setup = loaded();
    setup.lang = Some("de");
    let html = render_tab(setup);
    for key in [
        "builds.orderTitle",
        "builds.total",
        "builds.modeBuild",
        "builds.import",
    ] {
        let german = t(key, Lang::De);
        assert!(html.contains(&*german), "{key} renders as {german}");
    }
    assert_ne!(
        t("builds.orderTitle", Lang::De),
        t("builds.orderTitle", Lang::En)
    );
}

#[test]
fn the_tag_row_lists_presets_custom_tags_and_the_add_chip() {
    let mut setup = loaded();
    setup.builds = Some(diana_document().replace(r#""active":0}}"#, r#""active":1}}"#));
    let html = render_tab(setup);
    let row = element_of(&html, "build-tags");
    let row = &row[..row.find("</div>").expect("the row closes")];
    assert!(
        row.contains(r#"class="tag-chip on""#),
        "SoloQ and Pro are on: {row}"
    );
    assert!(row.contains(r#"title="Tag entfernen""#));
    assert!(row.contains(r#"title="Tag setzen""#));
    assert!(row.contains(r#"class="tag-chip on custom""#));
    assert!(row.contains("X \u{d7}"));
    assert!(row.contains(r#"class="tag-chip add""#));
    assert!(row.contains("+ eigener"));
}

#[test]
fn the_pro_card_has_the_old_markup_and_stays_hidden_until_loaded() {
    let html = render_tab(loaded());
    let card = element_of(&html, "builds-probuilds-card");
    assert!(card[..card.find('>').expect("a tag")].contains("hidden"));
    assert!(html.contains(r#"data-i18n="builds.probuildsTitle""#));
    let actions = element_of(&html, "builds-pro-actions");
    assert!(actions[..actions.find('>').expect("a tag")].contains("hidden"));
    assert!(html.contains(r#"id="builds-pro-import""#));
    // feature-regressions.test.mjs: the toggle controls the list and starts
    // collapsed, and holds the expand and collapse labels.
    let toggle = element_of(&html, "builds-probuilds-toggle");
    let tag = &toggle[..toggle.find('>').expect("a tag")];
    assert!(tag.contains(r#"aria-controls="builds-probuilds""#));
    assert!(tag.contains(r#"aria-expanded="false""#));
    assert!(tag.contains(r#"class="mini pb-list-toggle""#));
    assert!(tag.contains("hidden"), "no rows, no toggle");
    assert!(toggle.contains(r#"data-i18n="rec.probuildsExpand""#));
    assert!(toggle.contains(r#"data-i18n="rec.probuildsCollapse""#));
}

// The pro list renders from loaded matches, so it is rendered on its own.

fn pro_matches(count: usize) -> Vec<ProMatch> {
    let matches: Vec<Value> = (0..count)
        .map(|index| {
            json!({
                "name": format!("Pro{index}"),
                "team": "T1",
                "league": "LCK",
                "win": index % 3 != 2,
                "kills": 2 + index,
                "deaths": 1,
                "assists": 4,
                "cs": 280,
                "gold": 18250,
                "durationSec": 1923,
                "opponentChampionId": 222,
                "finalBuild": [6653, 3020, 3089, 3135, 4645, 3157, 3041, 3074],
                "runes": { "primary": [8112, 8126, 8137, 8135], "secondary": [8009, 8014], "shards": [5005, 5008, 5011, 9999] },
                "spells": [4, 14],
                "itemPath": [1052, 3020, 6653],
                "skillOrder": ["Q", "W", "E", "Q", "Q", "R"],
                "timestamp": 1_699_000_000_000u64,
            })
        })
        .collect();
    serde_json::from_value::<ProBuildsResponse>(json!({ "matches": matches }))
        .expect("matches parse")
        .matches
}

fn render_list(matches: Vec<ProMatch>, expanded: bool, open: Option<usize>) -> String {
    render_list_in(Lang::En, matches, expanded, open)
}

fn render_list_in(
    lang: Lang,
    matches: Vec<ProMatch>,
    expanded: bool,
    open: Option<usize>,
) -> String {
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            let assets = Assets::from_catalogs(None, Some(meta()));
            rsx! {
                ProList {
                    matches: matches.clone(),
                    now_ms: 1_700_000_000_000u64,
                    lang,
                    assets: Shared(Rc::new(assets)),
                    detail_assets: move |_| Shared(Rc::new(Assets::from_catalogs(None, Some(meta())))),
                    generation: 0,
                    expanded,
                    open,
                    on_toggle: move |_: usize| {},
                    on_favorite: move |_: usize| {},
                }
            }
        },
        (),
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// Renders the list over a given catalog state, with the first row open.
fn render_list_over(assets: Assets, matches: Vec<ProMatch>) -> String {
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            rsx! {
                ProList {
                    matches: matches.clone(),
                    now_ms: 1_700_000_000_000u64,
                    lang: Lang::En,
                    assets: Shared(Rc::new(assets.clone())),
                    detail_assets: {
                        let assets = assets.clone();
                        move |_| Shared(Rc::new(assets.clone()))
                    },
                    generation: 0,
                    expanded: false,
                    open: Some(0),
                    on_toggle: move |_: usize| {},
                    on_favorite: move |_: usize| {},
                }
            }
        },
        (),
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// The value of one attribute inside a tag, if the tag has it.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let open = format!(" {name}=\"");
    let from = tag.find(&open)? + open.len();
    Some(tag[from..from + tag[from..].find('"')?].to_owned())
}

/// `(title, alt)` of every `<img>` of one class in a fragment, in order.
fn img_labels(fragment: &str, class: &str) -> Vec<(Option<String>, String)> {
    let needle = format!(r#"class="{class}""#);
    fragment
        .split("<img ")
        .skip(1)
        .map(|rest| rest.split('>').next().unwrap_or_default())
        .filter(|tag| tag.contains(&needle))
        .map(|tag| {
            (
                attribute(tag, "title"),
                attribute(tag, "alt").expect("every image has an alt"),
            )
        })
        .collect()
}

/// The two item groups of an open row: the header bar and the item path.
fn item_groups(html: &str) -> (&str, &str) {
    let detail = html.find(r#"class="pb-detail""#).expect("the detail");
    let path = html.find("icon-row pb-path").expect("the item path");
    (&html[..detail], &html[path..])
}

/// A match whose items are named, nameless and unknown in the catalog below.
fn match_with_catalog_items() -> ProMatch {
    serde_json::from_value(json!({
        "name": "Faker",
        "finalBuild": [3020, 3089, 3135],
        "itemPath": [3020, 3089, 3135],
    }))
    .expect("the match parses")
}

#[test]
fn item_titles_use_the_catalog_name_and_fall_back_to_the_id() {
    // probuilds.js:55 and :189: `LolData.items?.[id]?.name || `Item ${id}``,
    // so an empty name falls back like a missing row does.
    let items = parse_item_db(&json!({
        "3020": { "name": "Sorcerer Boots" },
        "3089": { "name": "" },
    }))
    .expect("the items parse");
    let loaded = Assets::from_catalogs(Some(items), Some(meta()));
    let html = render_list_over(loaded, vec![match_with_catalog_items()]);
    let (bar, path) = item_groups(&html);
    let expected = |name: &str| (Some(name.to_owned()), name.to_owned());
    let named = vec![
        expected("Sorcerer Boots"),
        expected("Item 3089"),
        expected("Item 3135"),
    ];
    assert_eq!(img_labels(bar, "pb-item"), named, "the item bar");
    assert_eq!(img_labels(path, "pb-item"), named, "the item path");

    let bare = render_list_over(
        Assets::from_catalogs(None, Some(meta())),
        vec![match_with_catalog_items()],
    );
    let (bar, path) = item_groups(&bare);
    let ids = vec![
        expected("Item 3020"),
        expected("Item 3089"),
        expected("Item 3135"),
    ];
    assert_eq!(img_labels(bar, "pb-item"), ids, "the bar without a catalog");
    assert_eq!(
        img_labels(path, "pb-item"),
        ids,
        "the path without a catalog"
    );
}

#[test]
fn the_other_image_titles_have_no_id_fallback() {
    // probuilds.js:45, :154, :159, :174: `LolData.<table>?.[id]?.name` with no
    // `||`, so a missing or empty name leaves the image without a title. The
    // opponent is a plain table lookup there, without the +60000 offset that
    // only the icon URL resolves.
    let meta = StaticMeta::from_value(&json!({
        "version": VERSION,
        "champions": { "222": { "slug": "Jinx", "name": "Jinx" } },
        "runes": {
            "8112": { "icon": "perk-images/a.png", "name": "Electrocute" },
            "8126": { "icon": "perk-images/b.png", "name": "" },
        },
        "spells": {
            "4": { "img": "SummonerFlash.png", "name": "Flash" },
        },
    }))
    .expect("the meta parses");
    let m = |opponent: i64| -> ProMatch {
        serde_json::from_value(json!({
            "name": "Faker",
            "opponentChampionId": opponent,
            "runes": { "primary": [8112, 8126, 8137], "secondary": [], "shards": [] },
            "spells": [4, 14],
        }))
        .expect("the match parses")
    };
    let html = render_list_over(
        Assets::from_catalogs(None, Some(meta.clone())),
        vec![m(222)],
    );
    let label = |title: &str| (Some(title.to_owned()), title.to_owned());
    let empty = || (None, String::new());
    assert_eq!(img_labels(&html, "pb-vs-icon"), vec![label("Jinx")]);
    assert_eq!(
        img_labels(&html, "rune-icon keystone"),
        vec![label("Electrocute")]
    );
    assert_eq!(img_labels(&html, "rune-icon"), vec![empty(), empty()]);
    assert_eq!(
        img_labels(&html, "spell-icon"),
        vec![label("Flash"), empty()]
    );

    let offset = render_list_over(Assets::from_catalogs(None, Some(meta)), vec![m(60222)]);
    assert_eq!(img_labels(&offset, "pb-vs-icon"), vec![empty()]);
    assert!(
        offset.contains("img/champion/Jinx.png"),
        "the offset id still draws the base champion icon"
    );

    let bare = render_list_over(Assets::default(), vec![m(222)]);
    assert_eq!(img_labels(&bare, "pb-vs-icon"), vec![empty()]);
    assert_eq!(img_labels(&bare, "spell-icon"), vec![empty(), empty()]);
}

/// How many pro rows carry the hidden attribute.
fn hidden_rows(html: &str) -> usize {
    html.split("<div class=\"pb-row ")
        .skip(1)
        .filter(|row| {
            row.split('>')
                .next()
                .is_some_and(|tag| tag.contains("hidden"))
        })
        .count()
}

#[test]
fn the_list_shows_six_rows_at_first_and_all_when_expanded() {
    // feature-regressions.test.mjs "ProBuilds: 6 initial, statischer Toggle
    // expandiert auf alle (max. 15)".
    let collapsed = render_list(pro_matches(15), false, None);
    assert_eq!(collapsed.matches("<div class=\"pb-row ").count(), 15);
    assert_eq!(hidden_rows(&collapsed), 9, "rows 7..15 start hidden");
    assert_eq!(
        hidden_rows(&render_list(pro_matches(15), true, None)),
        0,
        "expanded shows every row"
    );
    assert_eq!(
        hidden_rows(&render_list(pro_matches(6), false, None)),
        0,
        "six rows need no toggle"
    );
}

#[test]
fn a_row_shows_result_player_kda_opponent_items_and_the_favorite_button() {
    let html = render_list(pro_matches(1), false, None);
    assert!(html.contains(r#"class="pb-row win""#));
    assert!(html.contains(r#"class="pb-head""#) && html.contains(r#"role="button""#));
    assert!(html.contains(r#"aria-expanded="false""#) && html.contains(r#"tabindex="0""#));
    assert!(html.contains(r#"<span class="pb-badge win">S</span>"#));
    assert!(html.contains(r#"<span class="pb-name">Pro0</span>"#));
    assert!(html.contains("T1 \u{b7} LCK"));
    assert!(html.contains(r#"<span class="pb-kda">2/1/4</span>"#));
    assert!(html.contains("vs <img"), "the opponent follows 'vs '");
    assert!(html.contains(r#"alt="Jinx""#));
    // At most seven items of the eight.
    assert_eq!(html.matches(r#"class="pb-item""#).count(), 7);
    // The favorite button sits beside the header, not inside it: the header's
    // children end (items, time) before the button starts.
    assert!(html.contains("\u{2605} Favorit"));
    assert!(html.find("pb-time").expect("the time") < html.find("pb-fav").expect("the button"));
    assert!(html.contains(r#"<span class="pb-time">"#));
    assert!(html.contains("days ago"));
}

#[test]
fn the_age_of_a_match_follows_the_language_of_the_ui() {
    // dom.js `timeAgo` asks the UI language: the rows are about 11.6 days old.
    let age = |lang| {
        let html = render_list_in(lang, pro_matches(1), false, None);
        let open_tag = r#"<span class="pb-time">"#;
        let from = html.find(open_tag).expect("the time") + open_tag.len();
        html[from..html[from..].find("</span>").expect("closed") + from].to_owned()
    };
    assert_eq!(age(Lang::En), "11 days ago");
    assert_eq!(age(Lang::De), "vor 11 Tagen");
    assert_eq!(age(Lang::Es), "hace 11 d\u{ed}as");
    assert_eq!(age(Lang::Ko), "11\u{c77c} \u{c804}");
    assert_eq!(age(Lang::Fr), "Baguette Baguette Baguette");
}

/// The text of the first `pb-time` span.
fn first_age(html: &str) -> String {
    let open_tag = r#"<span class="pb-time">"#;
    let from = html.find(open_tag).expect("the time") + open_tag.len();
    html[from..html[from..].find("</span>").expect("closed") + from].to_owned()
}

#[test]
fn a_memoised_card_counts_the_age_from_the_time_of_each_render() {
    // loadBuildsProbuilds renders a memoised answer again on every render of
    // the manager, and timeAgo asks Date.now() each time: the age must not stay
    // at the moment the answer arrived.
    const ARRIVED: u64 = 1_700_000_000_000;
    const TWO_DAYS: u64 = 2 * 24 * 3_600_000;
    let now = Rc::new(Cell::new(ARRIVED));
    let ctx_out: Rc<RefCell<Option<BuildsCtx>>> = Rc::new(RefCell::new(None));
    let clock_cell = now.clone();
    let slot = ctx_out.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            let clock: Clock = {
                let clock_cell = clock_cell.clone();
                Rc::new(move || clock_cell.get())
            };
            let ctx = use_builds_ctx_with_clock(&state, clock);
            use_context_provider(|| ctx.clone());
            use_hook({
                let ctx = ctx.clone();
                let slot = slot.clone();
                move || {
                    let shown = Shown {
                        champion: Some(131),
                        rift: true,
                    };
                    let mut pro = ctx.pro;
                    let seq = pro.write().sync(Some(131), true).expect("the first fetch");
                    let response = ProBuildsResponse {
                        source: None,
                        matches: pro_matches(1),
                    };
                    assert!(pro.write().arrive(seq, 131, shown, Ok(response)));
                    *slot.borrow_mut() = Some(ctx);
                }
            });
            rsx! { ProBuildsCard {} }
        },
        (),
    );
    dom.rebuild_in_place();
    assert_eq!(first_age(&dioxus_ssr::render(&dom)), "11 days ago");

    // Two days pass. Syncing the same champion again takes the memo path: no
    // fetch, the card renders the answer it already holds.
    now.set(ARRIVED + TWO_DAYS);
    let ctx = ctx_out.borrow().clone().expect("the tab state");
    let refetch = dom.in_scope(ScopeId::APP, || {
        let mut pro = ctx.pro;
        let seq = pro.write().sync(Some(131), true);
        seq
    });
    assert_eq!(refetch, None, "the memo answers, nothing is fetched again");
    dom.render_immediate(&mut NoOpMutations);
    assert_eq!(first_age(&dioxus_ssr::render(&dom)), "13 days ago");
}

#[test]
fn a_loss_is_marked_n_and_an_empty_list_says_so() {
    let mut matches = pro_matches(1);
    matches[0].win = Some(false);
    let html = render_list(matches, false, None);
    assert!(html.contains(r#"class="pb-row loss""#));
    assert!(html.contains(r#"<span class="pb-badge loss">N</span>"#));
    let empty = render_list(Vec::new(), false, None);
    assert!(empty.contains(&format!(
        r#"<div class="rec-empty">{}</div>"#,
        t("builds.proEmpty", Lang::En)
    )));
}

#[test]
fn the_open_row_expands_its_detail() {
    let closed = render_list(pro_matches(2), false, None);
    assert_eq!(closed.matches("class=\"pbd-block\"").count(), 0);
    let html = render_list(pro_matches(2), false, Some(1));
    assert!(
        html.contains(r#"class="pb-row win open""#) || html.contains(r#"class="pb-row loss open""#)
    );
    assert!(html.contains(r#"aria-expanded="true""#));
    // Runes, spells, item path and skills, with the old German labels.
    for label in [
        "Runen",
        "Beschw\u{f6}rerzauber",
        "Item-Pfad",
        "Skill-Reihenfolge",
    ] {
        assert!(
            html.contains(&format!(r#"<div class="item-group-label">{label}</div>"#)),
            "{label}"
        );
    }
    assert!(html.contains(r#"class="rune-icon keystone""#));
    // The stat line: minutes, creep score and gold in the German grouping.
    assert!(
        html.contains("32 Min \u{b7} 280 CS \u{b7} 18.250 Gold"),
        "{html}"
    );
    // The fourth shard has no icon file, so it shows its label.
    assert!(html.contains(r#"<span class="shard">Shard 9999</span>"#));
}

/// A match the way the backend builds it when the provider lacks entries: the
/// rune slots, the shard list and the spell list carry explicit `null`s.
fn match_with_empty_slots() -> ProMatch {
    serde_json::from_value(json!({
        "name": "Caps",
        "finalBuild": [3020],
        "runes": {
            "primary": [null, 8126, 8137, null],
            "secondary": [8009, null],
            "shards": null,
        },
        "spells": null,
    }))
    .expect("the match parses")
}

#[test]
fn an_empty_keystone_slot_does_not_promote_the_next_rune() {
    let html = render_list(vec![match_with_empty_slots()], false, Some(0));
    assert_eq!(
        html.matches(r#"class="rune-icon keystone""#).count(),
        0,
        "slot 0 is empty, so no icon is the keystone"
    );
    // Slots 1 and 2 render, the empty slots 0 and 3 do not; the secondary
    // page adds one more icon.
    assert_eq!(html.matches(r#"class="rune-icon""#).count(), 3);

    let full = render_list(pro_matches(1), false, Some(0));
    assert_eq!(full.matches(r#"class="rune-icon keystone""#).count(), 1);
}

#[test]
fn an_empty_shard_slot_shows_the_fallback_text_of_the_old_ui() {
    // probuilds.js labels every slot of the list, and a `null` slot has no
    // table entry: it reads "Shard null".
    let m: ProMatch = serde_json::from_value(json!({
        "name": "Humanoid",
        "runes": { "shards": [5005, null, 5011] },
    }))
    .expect("the match parses");
    let html = render_list(vec![m], false, Some(0));
    let tail = &html[html.find("shard").expect("the shards render")..];
    let first = tail
        .find("alt=\"AS\"")
        .expect("5005 is the attack speed shard");
    let empty = tail.find(r#"<span class="shard">Shard null</span>"#);
    let last = tail.find("alt=\"HP\"").expect("5011 is the health shard");
    assert!(
        empty.is_some_and(|empty| first < empty && empty < last),
        "the empty slot keeps its place between the two shards: {html}"
    );
}

#[test]
fn the_saved_summary_keeps_the_empty_slots_in_place() {
    let summary = pro_summary(&match_with_empty_slots());
    assert_eq!(summary["runes"]["primary"], json!([null, 8126, 8137, null]));
    assert_eq!(summary["runes"]["secondary"], json!([8009, null]));
    assert_eq!(summary["runes"]["shards"], Value::Null);
    assert_eq!(
        summary["spells"],
        json!([]),
        "the old UI saves `m.spells || []`"
    );
}

#[test]
fn the_skill_matrix_has_four_rows_of_eighteen_levels() {
    let order: Vec<String> = ["Q", "W", "E", "Q", "Q", "R"]
        .iter()
        .map(|key| (*key).to_owned())
        .collect();
    let mut dom =
        VirtualDom::new_with_props(move |_| rsx! { SkillMatrix { order: order.clone() } }, ());
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    assert_eq!(html.matches(r#"class="sm-row""#).count(), 4);
    assert_eq!(html.matches("sm-cell").count(), 72);
    assert_eq!(html.matches(r#"class="sm-cell on sk-Q""#).count(), 3);
    assert!(html.contains(r#"<span class="sm-key sk-R">R</span>"#));
    assert!(html.contains(r#"<span class="sm-cell on sk-R">6</span>"#));
}

#[test]
fn the_saved_pro_summary_keeps_the_keys_the_live_tab_reads() {
    let m = pro_matches(1).remove(0);
    let summary = pro_summary(&m);
    let keys: Vec<&str> = summary
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        ["name", "runes", "spells", "skillOrder", "finalBuild"]
    );
    assert_eq!(summary["name"], "Pro0");
    assert_eq!(
        summary["finalBuild"].as_array().map(Vec::len),
        Some(8),
        "the raw final build, unfiltered"
    );
    assert_eq!(summary["runes"]["primary"], json!([8112, 8126, 8137, 8135]));
    let mut nameless = m;
    nameless.name = None;
    assert_eq!(pro_summary(&nameless)["name"], "Match");
}

#[test]
fn every_text_key_of_the_tab_exists_in_the_four_languages() {
    // feature-regressions.test.mjs "Neue UI-Texte sind in allen regulaeren
    // Sprachen vorhanden", for the keys of this tab.
    for key in [
        "builds.empty",
        "builds.champSearch",
        "builds.setLive",
        "builds.new",
        "builds.rename",
        "builds.delete",
        "builds.orderTitle",
        "builds.total",
        "builds.modeBuild",
        "builds.modeManual",
        "builds.import",
        "builds.importBtn",
        "builds.addItem",
        "builds.itemSearch",
        "builds.itemPopularity",
        "builds.itemQp",
        "builds.itemPickRate",
        "builds.lastItemPicks",
        "builds.itemQpEmpty",
        "builds.popularityLoading",
        "builds.popularityError",
        "builds.popularityIncluded",
        "builds.popularityUnavailable",
        "builds.probuildsTitle",
        "builds.probuildsHint",
        "builds.proImport",
        "builds.proEmpty",
        "builds.itemUnavailable",
        "builds.includeItem",
        "builds.setTarget",
        "builds.target",
        "builds.favTitleOn",
        "builds.favTitleOff",
        "builds.favBadge",
        "builds.savedVersion",
        "builds.origin.custom",
        "builds.origin.pro",
        "builds.origin.meta",
        "builds.newPrompt",
        "builds.renamePrompt",
        "builds.tagPrompt",
        "builds.savedToast",
        "builds.importFailed",
        "builds.importedToast",
        "builds.favToast",
        "builds.favRemovedToast",
        "items.buyRate",
        "items.pickRate",
        "rec.probuildsExpand",
        "rec.probuildsCollapse",
        "rec.probuildsLoading",
        "state.loading",
        "state.error",
        "state.needsContext",
    ] {
        for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko] {
            let text = t(key, lang);
            assert_ne!(text, key, "{key} is missing for {lang:?}");
            assert!(!text.is_empty(), "{key} is empty for {lang:?}");
        }
    }
}
