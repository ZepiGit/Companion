//! The rules of the builds tab judge with the patch of the table in use
//! (`LolData.itemVersion || LolData.version`, ui/main.js:1406-1411), not with
//! the patch of whichever row sorts first: a historic row the newest table
//! lacks keeps its old patch (`this.items = { ...this.items, ...next.items }`)
//! and may sort before every current row.

use std::collections::BTreeMap;

use companion_core::assets_url::{ChampionAsset, StaticMeta};
use companion_core::item_status::ManifestNews;
use companion_core::items::{ItemDb, Purpose, DEFAULT_SEARCH_LIMIT};
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::{item_context_of, item_db_of, item_version};
use crate::champs::detail::asset_version_of;
use crate::data::static_data::{item_reply_of, CatalogState, StaticDataState};
use companion_core::shell::Mode;

const OLD: &str = "16.18.1";
const NEW: &str = "16.19.1";
/// Sorts before every id of the fixture.
const HISTORIC: i64 = 1001;
const CURRENT: i64 = 3074;

/// The fixture's rows of `patch`, with the historic id when `historic`.
fn rows(patch: &str, historic: bool) -> Value {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../companion-core/tests/fixtures/items-16.18.1.json"
    ))
    .expect("the item fixture parses");
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        OLD,
        "en_US",
    )
    .expect("the fixture normalizes");
    let mut rows = serde_json::to_value(db.items()).expect("rows serialize");
    let table = rows.as_object_mut().expect("a table");
    for row in table.values_mut() {
        row["assetVersion"] = json!(patch);
    }
    if historic {
        let mut row = table[&CURRENT.to_string()].clone();
        row["name"] = json!("Boots");
        table.insert(HISTORIC.to_string(), row);
    }
    rows
}

fn envelope(rows: Value, patch: &str) -> Value {
    json!({
        "items": rows, "version": patch, "manifestVersion": patch, "manifestStale": false,
        "manifestRecheckAfterMs": 21_600_000, "evidenceComplete": true,
    })
}

fn news(patch: &str) -> ManifestNews {
    ManifestNews {
        version: Some(patch.to_owned()),
        stale: false,
        recheck_after_ms: Some(21_600_000),
        previous: None,
    }
}

/// The old patch's table with the historic id, then the newest one without
/// it: the merged rows keep the historic id under the old patch.
fn loaded() -> StaticDataState {
    let mut loaded = StaticDataState::knowing_manifest(OLD, 0);
    let first = loaded
        .request_items("en_US", 0)
        .expect("the old table loads");
    assert!(loaded.apply_items(first, item_reply_of(Ok(envelope(rows(OLD, true), OLD))), 1));
    loaded.manifest_told(news(NEW), 2);
    let second = loaded
        .request_items("en_US", 3)
        .expect("the new patch loads");
    assert!(loaded.apply_items(
        second,
        item_reply_of(Ok(envelope(rows(NEW, false), NEW))),
        4
    ));
    loaded.meta = CatalogState::Ready(StaticMeta {
        version: NEW.to_owned(),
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
    });
    loaded
}

#[test]
fn a_historic_row_that_sorts_first_does_not_pin_the_rules_to_its_patch() {
    let loaded = loaded();
    let rows = loaded.item_rows.as_ref().expect("rows");
    assert_eq!(
        rows[HISTORIC.to_string()]["assetVersion"],
        OLD,
        "the historic row stays"
    );
    let db = item_db_of(&loaded).expect("the table");
    assert_eq!(db.items().keys().next(), Some(&HISTORIC), "it sorts first");

    let version = item_version(Some(&db));
    assert_eq!(
        version.as_deref(),
        Some(NEW),
        "the table in use, not the first row"
    );
    let context = item_context_of(Mode::Rift, version, Some(131));
    // The search finds the current rows, and the build takes them.
    let hits = db.search_items("hydra", DEFAULT_SEARCH_LIMIT, &context);
    assert!(
        hits.iter().any(|hit| hit.id == CURRENT),
        "the current row is found"
    );
    assert!(
        db.item_allowed(CURRENT, &context, Purpose::Shop),
        "and may be added"
    );
    // The historic row is never sold.
    assert!(!db.item_allowed(HISTORIC, &context, Purpose::Shop));

    // The champion page's context reads the same patch.
    assert_eq!(asset_version_of(&loaded).as_deref(), Some(NEW));
}

/// The current row alone. The held table's other rows stay, so they
/// outnumber it.
fn one_current_row() -> Value {
    let mut rows = rows(NEW, false);
    let table = rows.as_object_mut().expect("a table");
    let current = table.remove(&CURRENT.to_string()).expect("the current row");
    table.clear();
    table.insert(CURRENT.to_string(), current);
    rows
}

/// Signals need a runtime. A panic inside the component is carried out.
fn in_runtime(check: impl Fn() + Clone + 'static) {
    let outcome = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = outcome.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            *slot.borrow_mut() = Some(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                &check,
            )));
            rsx! {}
        },
        (),
    );
    dom.rebuild_in_place();
    let outcome = outcome.borrow_mut().take();
    match outcome {
        Some(Ok(())) => {}
        Some(Err(panic)) => std::panic::resume_unwind(panic),
        None => panic!("the check never ran"),
    }
}

#[test]
fn the_detail_constructor_judges_with_the_installed_patch() {
    in_runtime(|| {
        // The held table is entirely the old patch, plus the historic id.
        // One current row then replaces only its own id, so the old rows
        // stay and outnumber it. A complete table stands for VERSION_TTL_MS.
        let mut loaded = StaticDataState::knowing_manifest(OLD, 0);
        let first = loaded
            .request_items("en_US", 0)
            .expect("the old table loads");
        assert!(loaded.apply_items(first, item_reply_of(Ok(envelope(rows(OLD, true), OLD))), 1));
        // The manifest moved, so the old table is no longer the asked key
        // and the narrow load of the new patch starts at once.
        loaded.manifest_told(news(NEW), 2);
        let second = loaded
            .request_items("en_US", 3)
            .expect("the narrow table loads");
        assert!(loaded.apply_items(
            second,
            item_reply_of(Ok(envelope(one_current_row(), NEW))),
            4
        ));
        loaded.meta = CatalogState::Ready(StaticMeta {
            version: NEW.to_owned(),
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
        });
        let rows = loaded.item_rows.as_ref().expect("rows");
        let table = rows.as_object().expect("a table");
        let old = table
            .values()
            .filter(|row| row["assetVersion"] == OLD)
            .count();
        assert!(
            old + 1 == table.len() && old > 1,
            "historic rows are the majority, got {old} of {}",
            table.len()
        );
        let mut state = crate::state::AppState::new();
        state.data.static_data.state.set(loaded);
        let db = crate::champs::detail::item_db(&state).expect("the detail table");
        let version = item_version(Some(&db));
        assert_eq!(version.as_deref(), Some(NEW), "the installed patch");
        // `item_allowed` is false for a missing id too, so the row itself
        // has to be in the detail table, still under the old patch.
        let historic = db.item(HISTORIC).expect("the historic row is kept");
        assert_eq!(historic.asset_version, OLD, "under its own patch");
        let context = item_context_of(Mode::Rift, version, Some(131));
        assert!(db.item_allowed(CURRENT, &context, Purpose::Shop));
        assert!(!db.item_allowed(HISTORIC, &context, Purpose::Shop));
    });
}

#[test]
fn without_an_installed_patch_the_newest_one_judges() {
    // `LolData.itemVersion || LolData.version`.
    let db = ItemDb::from_parts(BTreeMap::new(), BTreeMap::new())
        .with_versions(Some(NEW.to_owned()), None);
    assert_eq!(item_version(Some(&db)).as_deref(), Some(NEW));
    assert_eq!(item_version(None), None);
}
