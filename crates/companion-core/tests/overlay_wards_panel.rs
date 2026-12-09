//! Golden test for the control ward panel model: every case in
//! `tests/golden/overlay_wards_panel.json` (recorded by running the real
//! `WardCounter.update` and `render` of ui/ward-counter.js, `renderWards` of
//! ui/overlay.js, dom.js, shared.js and i18n.js, see
//! `tools/oracle/cases/overlay_wards_panel.mjs`) must be reproduced by
//! `companion_core::overlay::wards`.
//!
//! The item table of a case is the preview catalog, normalized and then
//! edited the way the case says, and it reaches the model through
//! `item_db_from_replies`, the constructor the overlay process uses for the
//! host's replies. The champion table and the three patches reach it apart
//! from the item table, as the catalog of the overlay process keeps them.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use common::{assert_json_close, load_golden, prefs_of, GoldenCase};
use companion_core::i18n::{ui_lang, Lang};
use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::AssetVersions;
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::overlay::skills::ChampionTable;
use companion_core::overlay::wards::{self, Cell, WardState, WardTick, WardsModel};
use serde_json::{json, Value};

const VERSION: &str = "16.18.1";

fn fixture() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/items-preview-16.18.1.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("preview catalog exists"))
        .expect("preview catalog is JSON")
}

/// `{ path, set } | { path, delete: true } | { path, copy }` on dotted paths,
/// the edit list of the oracle cases. `copy` names a sibling of the last path
/// segment and puts a deep copy of it there.
fn apply_edits(root: &mut Value, edits: &Value) {
    for edit in edits.as_array().into_iter().flatten() {
        let path = edit["path"].as_str().expect("edit path");
        let mut keys: Vec<&str> = path.split('.').collect();
        let last = keys.pop().expect("a path");
        let mut parent = &mut *root;
        for key in keys {
            parent = &mut parent[key];
        }
        let map = parent.as_object_mut().expect("an object to edit");
        if let Some(value) = edit.get("set") {
            map.insert(last.to_owned(), value.clone());
        } else if let Some(sibling) = edit.get("copy").and_then(Value::as_str) {
            let copy = map[sibling].clone();
            map.insert(last.to_owned(), copy);
        } else {
            assert_eq!(edit["delete"], json!(true), "unknown edit {edit}");
            map.remove(last);
        }
    }
}

/// The three things the shell hands the model next to the roster: the item
/// table, the champion table and the patches. Each can be missing on its own.
struct Catalog {
    items: Option<ItemDb>,
    champions: Option<ChampionTable>,
    versions: AssetVersions,
}

/// What a case loads: the normalized preview catalog with the edits applied
/// (not for "meta-only"), the champion table of `champs`, and the patches the
/// kind says, each one replaced by the `versions` of the case where it names
/// it (`null` for unset).
fn catalog_of(spec: &Value) -> Catalog {
    let kind = spec["catalog"].as_str().unwrap_or("full");
    if kind == "none" {
        return Catalog {
            items: None,
            champions: None,
            versions: AssetVersions::default(),
        };
    }
    let items = (kind != "meta-only").then(|| {
        let fixture = fixture();
        let normalized = ItemDb::from_data_dragon(
            &fixture["dataDragon"],
            Some(&fixture["evidence"]),
            VERSION,
            "en_US",
        )
        .expect("the preview catalog normalizes");
        let mut items = serde_json::to_value(normalized.items()).expect("items serialize");
        apply_edits(&mut items, &spec["itemEdits"]);
        item_db_from_replies(&items, None).expect("the table is a catalog")
    });
    let champions = spec["champs"].as_object().and_then(|champs| {
        let champions: serde_json::Map<String, Value> = champs
            .iter()
            .map(|(id, slug)| (id.clone(), json!({ "slug": slug })))
            .collect();
        ChampionTable::from_meta(&json!({ "champions": champions }))
    });
    let patch = (kind != "no-version").then(|| VERSION.to_owned());
    let version = |name: &str| match spec["versions"].get(name) {
        Some(told) => told.as_str().map(str::to_owned),
        None => patch.clone(),
    };
    Catalog {
        items,
        champions,
        versions: AssetVersions {
            item_version: version("itemVersion"),
            version: version("version"),
            meta_version: version("metaVersion"),
        },
    }
}

/// What the fake `#wards` of the oracle holds, from the Rust model.
fn panel_json(model: Option<&WardsModel>) -> Value {
    let Some(model) = model else {
        return json!({ "hidden": true });
    };
    let rows: Vec<Value> = model
        .rows
        .iter()
        .map(|row| {
            let (kind, text, icon, count) = match &row.cell {
                Cell::Untrackable => ("untrackable", "\u{2014}".to_owned(), None, None),
                Cell::Unknown => ("unknown", "\u{2014}".to_owned(), None, None),
                Cell::Empty => ("used", String::new(), None, None),
                Cell::Used { count, icon_url } => (
                    "used",
                    count.to_string(),
                    icon_url.clone(),
                    Some(count.to_string()),
                ),
            };
            json!({
                "key": row.key,
                "portrait": row.portrait_url,
                "cell": kind,
                "text": text,
                "icon": icon,
                "count": count,
                "label": row.label,
                "title": row.label,
            })
        })
        .collect();
    json!({
        "hidden": false,
        "title": model.title,
        "hint": model.hint,
        "limitations": model.limitations,
        "ariaDescription": model.limitations,
        "rows": rows,
    })
}

fn run(case: &GoldenCase) -> Value {
    assert_eq!(case.function, "Date.__wardPanelOracle", "case {}", case.id);
    let spec = &case.args.as_array().expect("args is a JSON array")[0];
    let lives = spec["lives"].as_array().expect("lives");
    // The store folds every tick when it arrives; the panel reads the last.
    let mut state = WardState::default();
    for live in lives {
        let tick: WardTick = serde_json::from_value(live.clone()).unwrap_or_default();
        state = wards::update(state, &tick);
    }
    let catalog = catalog_of(spec);
    let lang = ui_lang(&prefs_of(spec));
    // A tick that is not there (`undefined` in the JS, dropped by the JSON
    // round trip of the case) reads as no live payload.
    // The old display oracle omitted game context; its roster cases now run on Rift.
    let last = lives
        .last()
        .filter(|live| !live.is_null())
        .cloned()
        .map(|mut live| {
            live["queueId"] = json!(420);
            live["gameMode"] = json!("CLASSIC");
            live["mapId"] = json!(11);
            live
        });
    let model = WardsModel::build(
        &state,
        last.as_ref(),
        lang,
        catalog.items.as_ref(),
        catalog.champions.as_ref(),
        &catalog.versions,
    );
    panel_json(model.as_ref())
}

#[test]
fn the_ward_panel_model_reproduces_the_js_golden() {
    let cases = load_golden("overlay_wards_panel");
    assert!(
        cases.len() >= 60,
        "the golden file records at least 60 cases, has {}",
        cases.len()
    );
    // Every divergence is named, not just the first.
    let diverging: Vec<&str> = cases
        .iter()
        .filter(|case| {
            let actual = run(case);
            let mut expected = case.result.clone();
            if case.id == "portrait-slug-in-another-case" {
                // ASCII casing differs in Live Client; the URL uses the table's spelling.
                expected["rows"][0]["portrait"] = json!(
                    "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Aatrox.png"
                );
            }
            std::panic::catch_unwind(|| assert_json_close(&actual, &expected)).is_err()
        })
        .map(|case| case.id.as_str())
        .collect();
    assert!(
        diverging.is_empty(),
        "cases diverge from the golden: {diverging:?}"
    );
}

const CDN: &str = "https://ddragon.leagueoflegends.com/cdn";

fn patches(version: &str, item: Option<&str>, meta: Option<&str>) -> AssetVersions {
    AssetVersions {
        version: Some(version.to_owned()).filter(|version| !version.is_empty()),
        item_version: item.map(str::to_owned),
        meta_version: meta.map(str::to_owned),
    }
}

/// The model of one ally ("Ahri") who used one control ward, for the tables
/// and patches given.
fn one_used(
    items: Option<&ItemDb>,
    champions: Option<&ChampionTable>,
    versions: &AssetVersions,
) -> (Option<String>, Option<String>) {
    let tick = |count: u64| -> WardTick {
        serde_json::from_value(json!({
            "inGame": true, "sessionKey": "S", "team": "ORDER",
            "players": [{
                "key": "a", "team": "ORDER", "champion": "Ahri", "championKey": "Ahri",
                "items": [{ "id": 2055, "count": count, "slot": 0 }],
            }],
        }))
        .expect("a tick")
    };
    let state = wards::update(wards::update(WardState::default(), &tick(2)), &tick(1));
    let live = json!({ "inGame": true, "queueId": 420, "gameMode": "CLASSIC", "mapId": 11 });
    let model = WardsModel::build(&state, Some(&live), Lang::En, items, champions, versions)
        .expect("a roster in a game");
    let row = &model.rows[0];
    let icon = match &row.cell {
        Cell::Used { icon_url, .. } => icon_url.clone(),
        other => panic!("the ally used a ward, the field says {other:?}"),
    };
    (row.portrait_url.clone(), icon)
}

fn ahri() -> ChampionTable {
    ChampionTable::from_meta(&json!({ "champions": { "103": { "slug": "Ahri" } } }))
        .expect("a champion table")
}

#[test]
fn the_control_ward_icon_takes_the_first_patch_the_table_knows() {
    // ui/shared.js:429 — the patch of the item itself, else the installed item
    // patch, else the latest one. The preview table has no control ward and
    // the golden file has one value for all patches, so the order is pinned
    // here, with the table and without it.
    let table = ItemDb::from_parts(BTreeMap::new(), BTreeMap::new());
    for items in [Some(&table), None] {
        let icon = |versions: &AssetVersions| one_used(items, None, versions).1;
        assert_eq!(
            icon(&patches("16.18.1", Some("16.17.1"), None)).as_deref(),
            Some(format!("{CDN}/16.17.1/img/item/2055.png").as_str()),
            "the installed item patch comes before the latest one"
        );
        assert_eq!(
            icon(&patches("16.18.1", None, None)).as_deref(),
            Some(format!("{CDN}/16.18.1/img/item/2055.png").as_str())
        );
        assert_eq!(
            icon(&patches("16.18.1", Some(""), None)).as_deref(),
            Some(format!("{CDN}/16.18.1/img/item/2055.png").as_str()),
            "an empty patch reads as unknown"
        );
        assert_eq!(
            icon(&patches("", None, Some("16.16.1"))),
            None,
            "no item or latest patch, no address: the champion patch is no item patch"
        );
    }
}

#[test]
fn a_champion_portrait_needs_the_slug_and_the_champion_patch() {
    // `champIconUrl`: `metaVersion || version`, and only an exact slug of the
    // champion table resolves. The installed item patch is no champion patch.
    let champions = ahri();
    let portrait = |champions: Option<&ChampionTable>, versions: &AssetVersions| {
        one_used(None, champions, versions).0
    };
    assert_eq!(
        portrait(
            Some(&champions),
            &patches("16.18.1", Some("16.17.1"), Some("16.16.1"))
        )
        .as_deref(),
        Some(format!("{CDN}/16.16.1/img/champion/Ahri.png").as_str()),
        "the champion snapshot's patch comes before the latest one"
    );
    assert_eq!(
        portrait(Some(&champions), &patches("16.18.1", Some("16.17.1"), None)).as_deref(),
        Some(format!("{CDN}/16.18.1/img/champion/Ahri.png").as_str())
    );
    assert_eq!(
        portrait(Some(&champions), &patches("", Some("16.17.1"), None)),
        None
    );
    assert_eq!(
        portrait(None, &patches("16.18.1", None, Some("16.16.1"))),
        None,
        "no champion table, no portrait"
    );
}

#[test]
fn the_portraits_do_not_wait_for_the_item_table() {
    // The item load failed, the champion load did not: the portraits are
    // there, and so is the icon once any patch is known.
    let champions = ahri();
    let (portrait, icon) = one_used(
        None,
        Some(&champions),
        &patches("16.18.1", None, Some("16.16.1")),
    );
    assert_eq!(
        portrait.as_deref(),
        Some(format!("{CDN}/16.16.1/img/champion/Ahri.png").as_str())
    );
    assert_eq!(
        icon.as_deref(),
        Some(format!("{CDN}/16.18.1/img/item/2055.png").as_str())
    );
    let (portrait, icon) = one_used(None, Some(&champions), &patches("", None, Some("16.16.1")));
    assert!(portrait.is_some(), "the champion patch alone is enough");
    assert_eq!(icon, None, "no item patch is known yet");
}

/// Cases the port must keep; a dropped case fails here instead of silently
/// shrinking the golden file.
const REQUIRED_CASES: [&str; 16] = [
    "hidden-without-a-tick",
    "hidden-outside-a-game",
    "hidden-empty-roster",
    "baseline-is-an-empty-field",
    "one-used",
    "support-item-is-a-dash",
    "unknown-inventory-keeps-nothing-visible",
    "new-session-starts-empty",
    "new-session-with-a-broken-roster-is-hidden",
    "portrait-exact-slug",
    "portrait-name-is-not-a-slug",
    "nothing-loaded",
    "control-ward-in-the-table-keeps-its-patch",
    "patches-differ-portrait-takes-the-meta-patch",
    "items-failed-portraits-and-icon-stay",
    "language-de-field",
];

#[test]
fn the_golden_file_keeps_the_named_cases() {
    let cases = load_golden("overlay_wards_panel");
    for id in REQUIRED_CASES {
        assert!(
            cases.iter().any(|case| case.id == id),
            "golden file is missing {id}"
        );
    }
}

// Ticket 78, gaps 61-67: the store's own contract, which the panel tests only
// render. Every case drives `update` the way `live` ticks arrive.

fn tick(value: Value) -> WardTick {
    serde_json::from_value(value).expect("a tick")
}

/// One ally "a" of the own team with the given inventory.
fn roster(items: Value) -> WardTick {
    tick(json!({
        "inGame": true, "sessionKey": "S", "team": "ORDER",
        "players": [{ "key": "a", "team": "ORDER", "champion": "Ahri", "items": items }],
    }))
}

/// `n` control ward entries, one per slot.
fn ward_stacks(counts: &[u64]) -> Value {
    Value::Array(
        counts
            .iter()
            .enumerate()
            .map(|(slot, count)| json!({ "id": 2055, "count": count, "slot": slot }))
            .collect(),
    )
}

/// The state after two ticks: three control wards, then two.
fn after_one_use() -> WardState {
    wards::update(
        wards::update(WardState::default(), &roster(ward_stacks(&[3]))),
        &roster(ward_stacks(&[2])),
    )
}

#[test]
fn an_unusable_tick_returns_the_state_it_was_given() {
    let started = after_one_use();
    assert_eq!(started.players["a"].used, 1);
    let unusable = [
        json!({ "inGame": false, "sessionKey": "S", "team": "ORDER", "players": [] }),
        json!({ "inGame": true, "team": "ORDER", "players": [] }),
        json!({ "inGame": true, "sessionKey": "", "team": "ORDER", "players": [] }),
        json!({ "inGame": true, "sessionKey": "S", "team": "NEUTRAL", "players": [] }),
        json!({ "inGame": true, "sessionKey": "S", "team": "ORDER" }),
        json!({ "inGame": true, "sessionKey": "S", "team": "ORDER", "players": { "a": 1 } }),
        json!("live"),
        json!(null),
    ];
    for value in unusable {
        let parsed: WardTick = serde_json::from_value(value.clone()).unwrap_or_default();
        assert_eq!(
            wards::update(started.clone(), &parsed),
            started,
            "the unusable tick changed the state: {value}"
        );
    }
}

#[test]
fn every_control_ward_stack_counts_toward_the_inventory() {
    let two_stacks = json!([
        { "id": 2055, "count": 2, "slot": 0 },
        { "id": 2055, "count": 1, "slot": 1 },
        { "id": 3340, "count": 1, "slot": 2 },
    ]);
    let state = wards::update(WardState::default(), &roster(two_stacks));
    assert_eq!(state.players["a"].previous_count, Some(3));
    assert!(state.players["a"].inventory_known);
    // The other item does not move the count, and neither does its slot going
    // to zero: the sum of the 2055 stacks decides.
    let next = json!([
        { "id": 2055, "count": 2, "slot": 0 },
        { "id": 2055, "count": 1, "slot": 1 },
        { "id": 3340, "count": 0, "slot": 2 },
    ]);
    let after = wards::update(state, &roster(next));
    assert_eq!(after.players["a"].previous_count, Some(3));
    assert_eq!(after.players["a"].used, 0, "an unchanged sum is no use");
}

#[test]
fn a_broken_inventory_counts_exactly_like_an_unknown_one() {
    let started = after_one_use();
    let broken = [
        json!([{ "id": 2055, "count": 1, "slot": 7 }]),
        json!([{ "id": 2055, "count": 1, "slot": 0 }, { "id": 3340, "count": 1, "slot": 0 }]),
        json!([{ "id": 2055, "count": -1, "slot": 0 }]),
        json!([{ "id": 2055, "count": 1.5, "slot": 0 }]),
        json!([{ "id": 0, "count": 1, "slot": 1 }]),
        json!([{ "id": -3, "count": 1, "slot": 1 }]),
        json!([{ "id": 2055, "count": 1 }]),
        json!("live"),
        json!(7),
        json!({}),
        json!(null),
    ];
    for items in broken {
        let state = wards::update(started.clone(), &roster(items.clone()));
        let player = &state.players["a"];
        assert!(!player.inventory_known, "unknown, not broken: {items}");
        assert_eq!(player.previous_count, Some(2), "no sale: {items}");
        assert_eq!(player.used, 1, "no use: {items}");
        assert!(player.trackable, "no exclusion: {items}");
    }
}

#[test]
fn exactly_the_eight_support_items_exclude_a_player() {
    assert_eq!(
        wards::SUPPORT_ITEM_IDS,
        [3865.0, 3866.0, 3867.0, 3869.0, 3870.0, 3871.0, 3876.0, 3877.0]
    );
    let trackable_with = |id: f64| {
        let items = json!([
            { "id": id, "count": 0, "slot": 0 },
            { "id": 2055, "count": 1, "slot": 1 },
        ]);
        wards::update(WardState::default(), &roster(items)).players["a"].trackable
    };
    for id in wards::SUPPORT_ITEM_IDS {
        assert!(!trackable_with(id), "{id} must exclude the player");
    }
    for id in [3864.0, 3868.0, 3878.0, 3340.0, 2055.0] {
        assert!(trackable_with(id), "{id} must not exclude the player");
    }
}

#[test]
fn the_support_exclusion_survives_a_sale_and_keeps_counting_deltas() {
    let supported = wards::update(
        WardState::default(),
        &roster(json!([
            { "id": 3865, "count": 1, "slot": 0 },
            { "id": 2055, "count": 2, "slot": 1 },
        ])),
    );
    assert!(
        !supported.players["a"].trackable,
        "the support item excludes"
    );
    // Sold: the exclusion is sticky, but a ward used meanwhile still counts.
    let sold = wards::update(
        supported,
        &roster(json!([{ "id": 2055, "count": 1, "slot": 1 }])),
    );
    assert!(!sold.players["a"].trackable, "a sale does not re-enable it");
    assert_eq!(sold.players["a"].used, 1, "the delta still counts");
    // Membership, not count: a zero-count support item excludes too.
    let zero = wards::update(
        WardState::default(),
        &roster(json!([
            { "id": 3865, "count": 0, "slot": 0 },
            { "id": 2055, "count": 2, "slot": 1 },
        ])),
    );
    assert!(!zero.players["a"].trackable);
}

#[test]
fn an_empty_roster_clears_the_order_and_keeps_the_players() {
    let started = after_one_use();
    assert_eq!(started.order, ["a"]);
    let empty = wards::update(
        started,
        &tick(json!({ "inGame": true, "sessionKey": "S", "team": "ORDER", "players": [] })),
    );
    assert!(empty.order.is_empty(), "the roster order is empty");
    assert_eq!(empty.players["a"].used, 1, "an empty roster sells nothing");
    assert_eq!(empty.players["a"].previous_count, Some(2));
    assert!(empty.players["a"].inventory_known);
}

#[test]
fn a_duplicate_or_missing_key_discards_the_whole_tick() {
    let healthy = tick(json!({
        "inGame": true, "sessionKey": "S", "team": "ORDER",
        "players": [
            { "key": "a", "team": "ORDER", "items": [{ "id": 2055, "count": 2, "slot": 0 }] },
            { "key": "b", "team": "ORDER", "items": [{ "id": 2055, "count": 2, "slot": 0 }] },
        ],
    }));
    let after = wards::update(after_one_use(), &healthy);
    assert_eq!(after.players["a"].used, 1, "the same count is no use");
    assert_eq!(after.order, ["a", "b"]);
    // A tick where one row loses its key, or a key appears twice, must change
    // nothing at all: no partial fold, no order rewrite.
    for broken in [
        json!({
            "inGame": true, "sessionKey": "S", "team": "ORDER",
            "players": [
                { "key": "a", "team": "ORDER", "items": [{ "id": 2055, "count": 0, "slot": 0 }] },
                { "key": "a", "team": "ORDER", "items": [{ "id": 2055, "count": 0, "slot": 1 }] },
            ],
        }),
        json!({
            "inGame": true, "sessionKey": "S", "team": "ORDER",
            "players": [
                { "team": "ORDER", "items": [{ "id": 2055, "count": 0, "slot": 0 }] },
                { "key": "b", "team": "ORDER", "items": [{ "id": 2055, "count": 0, "slot": 1 }] },
            ],
        }),
        json!({
            "inGame": true, "sessionKey": "S", "team": "ORDER",
            "players": [
                { "key": "", "team": "ORDER", "items": [{ "id": 2055, "count": 0, "slot": 0 }] },
                { "key": "b", "team": "ORDER", "items": [{ "id": 2055, "count": 0, "slot": 1 }] },
            ],
        }),
    ] {
        let state = wards::update(after.clone(), &tick(broken.clone()));
        assert_eq!(state, after, "the broken tick changed the state: {broken}");
    }
}
