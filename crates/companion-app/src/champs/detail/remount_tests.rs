//! Each section remounts on a new answer, even when its image URLs are unchanged.
//! Fail the images on each tab, replay the answers and check that they retry.

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::{parse_item_db, StaticMeta};
use companion_core::rec_model::{AfterItems, AfterMeta, AfterRec};
use companion_core::shell::TabId;
use companion_ipc::payloads::ProBuildsResponse;
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::{context_of, item_db, with_inputs, DetailColumn};
use crate::data::static_data::CatalogState;
use crate::dom_tests::Page;
use crate::state::AppState;

const VERSION: &str = "16.18.1";

pub(super) fn static_meta() -> StaticMeta {
    let trees: Value = serde_json::from_str(include_str!(
        "../../../../companion-backend/tests/fixtures/runes_reforged_16.18.1_en_US.json"
    ))
    .expect("the rune fixture parses");
    let mut runes = serde_json::Map::new();
    for tree in trees.as_array().expect("a tree list") {
        runes.insert(
            tree["id"].to_string(),
            json!({ "icon": tree["icon"], "name": tree["name"] }),
        );
        for slot in tree["slots"].as_array().into_iter().flatten() {
            for rune in slot["runes"].as_array().into_iter().flatten() {
                runes.insert(
                    rune["id"].to_string(),
                    json!({ "icon": rune["icon"], "name": rune["name"], "tree": tree["id"] }),
                );
            }
        }
    }
    let champion = |slug: &str| {
        json!({
            "slug": slug, "name": slug, "title": "", "tags": [],
            "abilities": { "Q": format!("{slug}Q.png"), "W": format!("{slug}W.png"), "E": format!("{slug}E.png"), "R": format!("{slug}R.png") }
        })
    };
    StaticMeta::from_value(&json!({
        "version": VERSION,
        "champions": { "103": champion("Ahri"), "86": champion("Garen"), "55": champion("Katarina"), "222": champion("Jinx") },
        "runes": runes,
        "spells": {
            "4": { "img": "SummonerFlash.png", "name": "Flash" },
            "14": { "img": "SummonerDot.png", "name": "Ignite" },
        },
        "runeTrees": trees,
    }))
    .expect("the meta parses")
}

fn recommendation() -> Value {
    json!({
        "provider": "Preview",
        "championId": 103,
        "context": { "championId": 103, "queue": "SR", "position": "MID", "region": "GLOBAL", "tier": "emerald", "patch": VERSION },
        "itemPopularity": [],
        "position": "MID",
        "patch": VERSION,
        "runePages": [
            { "runes": [8112, 8126, 8137, 8135], "secondary": [8009, 8014], "shards": [5005, 5008, 5011], "winRate": 0.538, "games": 8200 },
            { "runes": [8005, 8009, 9104, 8014], "secondary": [8126, 8137], "shards": [5005, 5008, 5011], "winRate": 0.512, "games": 6100 },
        ],
        "spells": [{ "ids": [4, 14], "pickRate": 0.68, "winRate": 0.534, "games": 12500 }],
        "skills": { "priority": ["Q", "W", "E"], "order": ["Q", "W", "E", "Q", "Q", "R"], "winRate": 0.52, "games": 12500 },
        "starter": [{ "ids": [1052], "winRate": 0.51, "games": 9000 }],
        "core": [{ "ids": [6653, 3020, 3089], "winRate": 0.54, "games": 8000 }],
        "boots": [{ "ids": [3020], "winRate": 0.52, "games": 6000 }],
        "prism": [],
        "late": [6653, 3089],
    })
}

fn pro_builds() -> (ProBuildsResponse, usize) {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../companion-ipc/tests/fixtures/probuilds_preview.json"
    ))
    .expect("the pro fixture parses");
    let response: ProBuildsResponse =
        serde_json::from_value(fixture).expect("the pro answer parses");
    let rows = response.matches.len();
    (response, rows)
}

fn synergies() -> Value {
    json!({
        "position": "MID",
        "synergies": [],
        "favored": [{ "championId": 86, "position": "MID", "winRate": 0.552, "games": 8420 }],
        "counters": [{ "championId": 55, "position": "MID", "winRate": 0.461, "games": 9140 }],
    })
}

/// The answers of one load: the page shows the recommendation, the pro list
/// and the matchups.
pub(super) fn answer_everything(state: &AppState, seq: u64, pro_key: &str, syn_key: &str) {
    let now = context_of(state, Some(103));
    let lang = state.lang_peek();
    let mut page = state.data.champs.detail.page;
    assert!(page.write().pro_settled(
        seq,
        pro_key,
        Ok(pro_builds()),
        &now,
        1_700_000_000_000,
        lang
    ));
    let db = item_db(state).expect("the item table builds");
    let assets = state.data.static_data.state.peek().assets();
    with_inputs(state, &db, &assets, |inputs| {
        assert!(page
            .write()
            .syn_settled(seq, syn_key, Ok(synergies()), &now, inputs));
    });
}

/// Seeds the catalogs and runs one load of Ahri through the chain; returns
/// the load and the keys of its ProBuilds and synergies requests.
pub(super) fn seed(state: &AppState) -> (u64, String, String) {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../../../crates/companion-core/tests/fixtures/item-db-preview-16.18.1.json"
    ))
    .expect("the preview item rows parse");
    {
        let mut data = state.data.static_data.state;
        let mut data = data.write();
        data.items = CatalogState::Ready(parse_item_db(&rows).expect("the rows parse"));
        data.item_rows = Some(rows);
        data.meta = CatalogState::Ready(static_meta());
    }
    let lang = state.lang_peek();
    let mut page = state.data.champs.detail.page;
    let now = context_of(state, Some(103));
    let seq = page.write().begin(103, now.clone());
    let champ = static_meta().champions.get(&103).cloned();
    let AfterMeta::Proceed { pro, .. } =
        page.write()
            .meta_settled(seq, Ok(()), &now, champ.as_ref(), lang)
    else {
        panic!("a loaded meta lets the load proceed");
    };
    let after = page
        .write()
        .rec_settled(seq, Ok(recommendation()), &now, lang);
    assert!(matches!(after, AfterRec::WaitItems));
    let db = item_db(state).expect("the item table builds");
    let assets = state.data.static_data.state.peek().assets();
    let after = with_inputs(state, &db, &assets, |inputs| {
        page.write().items_settled(seq, Ok(()), &now, inputs)
    });
    let AfterItems::Rendered { syn: Some(syn) } = after else {
        panic!("the page renders and asks for the synergies");
    };
    let pro = pro.expect("Rift asks for pro builds");
    (seq, pro.key, syn.key)
}

/// The images of the column that gave up: hidden with `img-missing`.
fn missing(html: &str, from: &str, to: &str) -> usize {
    let start = html
        .find(from)
        .unwrap_or_else(|| panic!("{from} is missing"));
    let end = start
        + html[start..]
            .find(to)
            .unwrap_or_else(|| panic!("{to} is missing"));
    html[start..end].matches("img-missing").count()
}

/// Every section the rebuild covers: (from, to) markers around it.
const BUILDS_SECTIONS: &[(&str, &str)] = &[
    (r#"id="rec-champion-head""#, r#"id="champion-detail-tabs""#),
    (r#"id="rec-variants-list""#, r#"data-elem="spells""#),
    (r#"id="rec-spells""#, r#"data-elem="starter""#),
    (r#"id="rec-starter""#, r#"data-elem="completed""#),
    (r#"id="rec-completed""#, r#"class="champion-loadout-left""#),
    (r#"id="rec-rune-head""#, r#"id="rec-runes""#),
    (r#"id="rec-runes""#, r#"data-elem="skills""#),
    (r#"id="rec-skills""#, r#"data-elem="probuilds""#),
    (r#"id="rec-probuilds""#, r#"id="rec-probuilds-toggle""#),
];

const CHAMPS_SECTIONS: &[(&str, &str)] = &[
    (r#"id="rec-champion-head""#, r#"id="champion-detail-tabs""#),
    (r#"id="rec-favored""#, r#"id="rec-col-ctr""#),
    (r#"id="rec-counters""#, r#"id="champion-trends-panel""#),
];

/// The seeded state with its load and the keys of its pro and synergies
/// requests, handed out of the component.
type Seeded = Rc<RefCell<Option<(AppState, u64, String, String)>>>;

/// A settled page over one seeded load of Ahri: the component hands its
/// state, the load and the pro and synergies keys out through the slot.
pub(super) fn seeded_page() -> (Page, Seeded) {
    mount_page(TabId::Builds, TabId::Builds)
}

fn mount_page(tab: TabId, active: TabId) -> (Page, Seeded) {
    let slot: Seeded = Rc::default();
    let mut page = Page::new({
        let slot = slot.clone();
        move || {
            let state = use_hook(|| {
                let mut state = AppState::new();
                state.active_tab.set(active);
                state
            });
            use_context_provider(|| state.clone());
            use_context_provider(|| tab);
            use_hook(|| {
                let (seq, pro, syn) = seed(&state);
                answer_everything(&state, seq, &pro, &syn);
                slot.replace(Some((state.clone(), seq, pro, syn)));
            });
            rsx! { DetailColumn { builds: tab == TabId::Builds } }
        }
    });
    page.settle();
    (page, slot)
}

#[test]
fn a_dormant_champion_page_releases_its_images_and_restores_the_loaded_champion() {
    for tab in [TabId::Builds, TabId::Recs] {
        let (mut page, slot) = mount_page(tab, TabId::Live);
        let mut active = slot.borrow().as_ref().expect("mounted").0.active_tab;
        assert_eq!(page.listener_count("error"), 0);
        page.update(|| active.set(tab));
        assert!(page.html().contains("Ahri"));
        assert!(page.listener_count("error") > 0);
        page.update(|| active.set(TabId::Live));
        assert!(!page.html().contains("<img"));
        assert!(!page.html().contains("Ahri"));
        page.update(|| active.set(tab));
        let html = page.html();
        assert!(html.contains("Ahri"));
        assert_eq!(
            html.contains(r#"id="champion-build-panel""#),
            tab == TabId::Builds
        );
        assert_eq!(html.contains(r#"id="sec-matchups""#), tab == TabId::Recs);
    }
}

#[test]
fn a_rebuild_gives_every_image_of_the_page_a_fresh_attempt() {
    for (tab, sections) in [
        (TabId::Builds, BUILDS_SECTIONS),
        (TabId::Recs, CHAMPS_SECTIONS),
    ] {
        let (mut page, slot) = mount_page(tab, tab);

        // Every image fails: the https sources wait, retry once, then give up.
        let images = page.listener_count("error");
        if tab == TabId::Builds {
            assert!(images > 30, "the page has many images, found {images}");
        }
        for _ in 0..4 {
            for nth in 0..images {
                page.fire_image("error", nth);
            }
        }
        let html = page.html();
        for &(from, to) in sections {
            assert!(
                missing(&html, from, to) > 0,
                "every image of {from} failed: {html}"
            );
        }

        // The same answers again: a new render, a new pro list, new matchups.
        let (state, seq, pro, syn) = slot.borrow().clone().expect("the page seeded");
        page.update(|| {
            let mut detail = state.data.champs.detail.page;
            let rec = detail
                .peek()
                .last_rec
                .clone()
                .expect("a shown recommendation");
            let champ = detail.peek().last_champ.clone();
            let db = item_db(&state).expect("the item table builds");
            let assets = state.data.static_data.state.peek().assets();
            with_inputs(&state, &db, &assets, |inputs| {
                detail.write().render(&rec, champ.as_ref(), inputs);
            });
            answer_everything(&state, seq, &pro, &syn);
        });
        let html = page.html();
        for &(from, to) in sections {
            assert_eq!(
                missing(&html, from, to),
                0,
                "the rebuilt {from} starts every image over: {html}"
            );
        }
    }
}
