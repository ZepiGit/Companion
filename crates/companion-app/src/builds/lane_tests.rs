//! The quick pick of the builds tab asks for the lane the champions tab has
//! chosen (`browseDataContext` reads `recPos`), not for a lane of its own.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::assets_url::{parse_item_db, ChampionAsset, StaticMeta};
use companion_core::items::ItemDb;
use dioxus::prelude::*;
use serde_json::Value;

use super::use_builds_ctx_with_clock;
use crate::data::champion::SelectOptions;
use crate::data::static_data::{CatalogState, StaticDataState};
use crate::dom_tests::Page;
use crate::state::AppState;

const VERSION: &str = "16.18.1";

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

/// A page that mounts the builds state with Diana picked and the catalogs
/// loaded, and writes the quick pick's request into the markup. The state
/// handle comes out through `holder` so a test can move the champions tab.
fn probe(holder: Rc<RefCell<Option<AppState>>>) -> Page {
    Page::new(move || {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook({
            let state = state.clone();
            let holder = holder.clone();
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
                *holder.borrow_mut() = Some(state);
            }
        });
        let ctx = use_builds_ctx_with_clock(&state, Rc::new(|| 0));
        let request = ctx.quick_request.read().clone();
        let text = match request {
            Some(request) => format!(
                "position={} role={}",
                request.context.position,
                request.context.role.as_deref().unwrap_or("none")
            ),
            None => "no request".to_owned(),
        };
        rsx! { p { id: "quick-request", "{text}" } }
    })
}

fn request_text(page: &Page) -> String {
    let html = page.html();
    let start = html.find(r#"id="quick-request">"#).expect("the probe") + 19;
    let end = html[start..].find("</p>").expect("the probe end") + start;
    html[start..end].to_owned()
}

#[test]
fn the_quick_pick_asks_for_the_lane_the_champions_tab_chose() {
    let holder = Rc::new(RefCell::new(None));
    let mut page = probe(holder.clone());
    page.settle();
    assert_eq!(
        request_text(&page),
        "position=AUTO role=none",
        "the champions tab starts on the automatic lane"
    );

    for (chosen, position, role) in [
        ("MID", "MID", "MID"),
        ("JUNGLE", "JUNGLE", "JUNGLE"),
        ("BOTTOM", "BOTTOM", "ADC"),
    ] {
        page.update(|| {
            let state = holder.borrow().clone().expect("the page mounted");
            let mut rec_pos = state.data.champs.rec_pos;
            rec_pos.set(chosen.to_owned());
        });
        assert_eq!(
            request_text(&page),
            format!("position={position} role={role}"),
            "the lane {chosen} of the champions tab reaches the request"
        );
    }

    page.update(|| {
        let state = holder.borrow().clone().expect("the page mounted");
        let mut rec_pos = state.data.champs.rec_pos;
        rec_pos.set("AUTO".to_owned());
    });
    assert_eq!(request_text(&page), "position=AUTO role=none");
}
