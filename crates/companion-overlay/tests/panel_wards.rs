//! Oracle for the control ward panel (`#wards` in `ui/overlay.html`): the
//! inventory decreases the store observed for each ally, drawn the way
//! `ui/ward-counter.js` renders them.
//!
//! The numbers and texts come from `companion_core::overlay::wards`, whose
//! golden file pins them to the running JS; these tests prove the store folds
//! every `live` tick when it arrives, that the panel draws what the model
//! says, and that the shell shows it under the same switches as the JS.

mod common;
#[path = "common/hangul_font.rs"]
mod hangul_font;

use std::cell::Cell as StdCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::i18n::Lang;
use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::AssetVersions;
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::overlay::skills::ChampionTable;
use companion_core::overlay::wards::{Cell, WardsModel};
use companion_core::prefs::Mutation;
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::app::{apply_event, OverlayApp, Shell};
use companion_overlay::catalog::{asset_versions_of, ItemCatalog};
use companion_overlay::icons::IconCache;
use companion_overlay::panels::wards;
use companion_overlay::panels::PanelCtx;
use companion_overlay::store::OverlayState;
use companion_overlay::theme::{css_color, Theme};
use egui::accesskit::Role;
use egui_kittest::{
    kittest::{NodeT, Queryable},
    Harness,
};
use serde_json::{json, Value};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The `get_static_meta` reply of the roster below.
fn meta_reply() -> Value {
    json!({ "champions": {
        "86": { "slug": "Garen" }, "64": { "slug": "LeeSin" }, "103": { "slug": "Ahri" },
        "81": { "slug": "Ezreal" }, "40": { "slug": "Janna" },
    }})
}

/// The preview catalog behind the Playwright overlay specs, pushed through the
/// reply shape the host answers with.
fn item_db() -> ItemDb {
    let path = repo_root().join("crates/companion-core/tests/fixtures/items-preview-16.18.1.json");
    let fixture: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("preview catalog exists"))
            .expect("preview catalog is JSON");
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        "16.18.1",
        "en_US",
    )
    .expect("catalog normalizes");
    let items = serde_json::to_value(db.items()).expect("items serialize");
    item_db_from_replies(&items, Some(&meta_reply())).expect("the reply is an item table")
}

/// The champion table of the roster, which loads apart from the item table.
fn champion_table() -> ChampionTable {
    ChampionTable::from_meta(&meta_reply()).expect("the reply has champions")
}

/// What the shell hands the model next to the roster: the item table, the
/// champion table and the patches. Each one can be missing on its own.
struct Tables {
    items: Option<ItemDb>,
    champions: Option<ChampionTable>,
    versions: AssetVersions,
}

impl Tables {
    /// Both loads arrived, the patches are the table's.
    fn loaded() -> Self {
        let db = item_db();
        let versions = asset_versions_of(&db);
        Self {
            items: Some(db),
            champions: Some(champion_table()),
            versions,
        }
    }

    /// Nothing has loaded yet.
    fn none() -> Self {
        Self {
            items: None,
            champions: None,
            versions: AssetVersions::default(),
        }
    }

    /// What `catalog` holds now, the way the shell reads it.
    fn of(catalog: &ItemCatalog) -> Self {
        Self {
            items: catalog.get().map(|db| (*db).clone()),
            champions: catalog.champions().map(|table| (*table).clone()),
            versions: catalog.asset_versions(),
        }
    }
}

fn event(name: EventName, payload: Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(&payload).expect("payload serializes"),
    }
}

/// The own player of `tools/preview/fixtures.js` (`W2_ME_KEY`).
const ME: &str = "Zeptarus#EUW";
const SUPPORT: &str = "W2Ally5#EUW";

type Inventory = Vec<(i64, u64, u8)>;

fn items_json(items: &Inventory) -> Value {
    Value::Array(
        items
            .iter()
            .map(|(id, count, slot)| json!({ "id": id, "count": count, "slot": slot }))
            .collect(),
    )
}

/// A `live` tick with the roster of `w2Wards` (tools/preview/fixtures.js):
/// five allies, one enemy. The own player carries `me` control wards in slot
/// 2, or an unknown inventory for `None`; the ally in the support seat holds
/// `support_items`; the ally in slot 1 holds a 3868, which is not a support
/// item.
fn tick_with(session: &str, me: Option<u64>, support_items: Inventory) -> Value {
    let me_items = me.map(|count| {
        let mut items: Inventory = vec![(3089, 1, 0), (3020, 1, 1)];
        if count > 0 {
            items.push((2055, count, 2));
        }
        items
    });
    let player = |key: &str, champion: &str, team: &str, items: Option<Inventory>| {
        json!({
            "key": key, "team": team, "champion": champion, "championKey": champion,
            "items": items.map(|items| items_json(&items)),
        })
    };
    json!({
        "inGame": true, "sessionKey": session, "team": "ORDER", "gameTime": 600,
        "queueId": 420, "gameMode": "CLASSIC", "mapId": 11,
        "players": [
            player("W2Ally1#EUW", "Garen", "ORDER", Some(vec![(3868, 1, 0), (2055, 1, 1)])),
            player("W2Ally2#EUW", "LeeSin", "ORDER", Some(vec![(6653, 1, 0), (2055, 1, 3)])),
            player(ME, "Ahri", "ORDER", me_items),
            player("W2Ally4#EUW", "Ezreal", "ORDER", Some(vec![(3031, 1, 0)])),
            player(SUPPORT, "Janna", "ORDER", Some(support_items)),
            player("W2Enemy1#EUW", "Jax", "CHAOS", Some(vec![(3074, 1, 0), (2055, 2, 1)])),
        ],
    })
}

/// `w2Wards`: session A, the support ally holds a support item (3865).
fn tick(me: Option<u64>) -> Value {
    tick_with("A", me, vec![(3865, 1, 0), (2055, 1, 1)])
}

fn prefs(extra: &[(&str, &str)]) -> BTreeMap<String, String> {
    // `storageSeeds["overlay-w2-wards"]`: the opt-in, and the hold always on.
    let mut prefs = BTreeMap::from([
        ("wards_v1".to_owned(), "1".to_owned()),
        (
            "overlayHold_v1".to_owned(),
            json!({ "wards": { "mode": "always", "key": "Tab" } }).to_string(),
        ),
    ]);
    for (key, value) in extra {
        prefs.insert((*key).to_owned(), (*value).to_owned());
    }
    prefs
}

fn game(prefs: BTreeMap<String, String>) -> OverlayState {
    let mut state = OverlayState::new();
    state.apply_storage_snapshot(prefs);
    state
}

fn feed(state: &mut OverlayState, live: Value) {
    state.apply(&event(EventName::Live, live), Duration::ZERO);
}

fn used(state: &OverlayState, key: &str) -> u64 {
    state.wards().players[key].used
}

/// The model of the store as it is, the way the shell builds it.
fn model_in(state: &OverlayState, lang: Lang, tables: &Tables) -> Option<WardsModel> {
    WardsModel::build(
        state.wards(),
        state.live().map(|live| live.value.raw.as_ref()),
        lang,
        tables.items.as_ref(),
        tables.champions.as_ref(),
        &tables.versions,
    )
}

fn cell<'a>(model: &'a WardsModel, key: &str) -> &'a Cell {
    &model
        .rows
        .iter()
        .find(|row| row.key == key)
        .unwrap_or_else(|| panic!("{key} is on the roster"))
        .cell
}

fn used_without_icon(count: u64) -> Cell {
    Cell::Used {
        count,
        icon_url: None,
    }
}

#[test]
fn fiddle_sticks_uses_the_canonical_data_dragon_portrait() {
    let mut live = tick(Some(1));
    live["queueId"] = json!(420);
    live["players"][2]["championKey"] = json!("FiddleSticks");
    let mut state = game(prefs(&[]));
    feed(&mut state, live);
    let mut tables = Tables::loaded();
    tables.champions = ChampionTable::from_meta(&json!({ "champions": {
        "9": { "slug": "Fiddlesticks", "name": "Fiddlesticks" }
    }}));
    let model = model_in(&state, Lang::En, &tables).expect("Rift roster");
    let row = model
        .rows
        .iter()
        .find(|row| row.key == ME)
        .expect("own row");
    assert!(row
        .portrait_url
        .as_deref()
        .is_some_and(|url| url.ends_with("/Fiddlesticks.png")));
}

#[test]
fn ward_panel_is_visible_only_in_verified_rift_contexts() {
    for (context, visible) in [
        (
            json!({ "queueId": 420, "gameMode": "CLASSIC", "mapId": 11 }),
            true,
        ),
        (json!({ "gameMode": "PRACTICETOOL", "mapId": 11 }), true),
        (
            json!({ "queueId": 450, "gameMode": "ARAM", "mapId": 12 }),
            false,
        ),
        (
            json!({ "queueId": 2400, "gameMode": "ARAM", "mapId": 12 }),
            false,
        ),
        (json!({ "gameMode": "CHERRY", "mapId": 30 }), false),
        (json!({}), false),
    ] {
        let mut live = tick(Some(1));
        for key in ["queueId", "gameMode", "mapId"] {
            live.as_object_mut().expect("live object").remove(key);
        }
        live.as_object_mut()
            .expect("live object")
            .extend(context.as_object().expect("context").clone());
        let mut state = game(prefs(&[]));
        feed(&mut state, live);
        assert_eq!(
            model_in(&state, Lang::En, &Tables::loaded()).is_some(),
            visible,
            "{context}"
        );
    }
}

#[test]
fn every_tick_is_folded_when_it_arrives() {
    // overlay.js:749 — the listener updates the state on every event, not on
    // the next paint. Four ticks reach the store before any frame: 2 -> 1 is a
    // use, 1 -> 3 a purchase, 3 -> 0 three more uses.
    let mut state = game(prefs(&[]));
    for count in [2, 1, 3, 0] {
        feed(&mut state, tick(Some(count)));
    }
    assert_eq!(used(&state, ME), 4);
    assert_eq!(state.wards().players[ME].previous_count, Some(0));
}

#[test]
fn a_purchase_a_placement_a_sale_and_a_support_item_play_out_in_order() {
    // The ticks of one game, as the Live Client reports the inventories. Each
    // step names what the inventory did; the model says what the screen shows.
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(1)));
    let first = model_in(&state, Lang::En, &Tables::none()).expect("a roster in a game");
    assert_eq!(
        cell(&first, ME),
        &Cell::Empty,
        "the first inventory is the baseline, nothing was used yet"
    );

    // A purchase: 1 -> 2. Nothing is used.
    feed(&mut state, tick(Some(2)));
    assert_eq!(used(&state, ME), 0);

    // A placement: 2 -> 1.
    feed(&mut state, tick(Some(1)));
    let placed = model_in(&state, Lang::En, &Tables::none()).expect("shown");
    assert_eq!(cell(&placed, ME), &used_without_icon(1));

    // A sale looks the same as a placement: the inventory fell by one.
    feed(&mut state, tick(Some(0)));
    let sold = model_in(&state, Lang::En, &Tables::none()).expect("shown");
    assert_eq!(cell(&sold, ME), &used_without_icon(2));
    let row = sold.rows.iter().find(|row| row.key == ME).expect("me");
    assert_eq!(row.label, "Ahri, Control wards used: 2");

    // A purchase after that adds nothing, and a repeated tick counts once.
    feed(&mut state, tick(Some(1)));
    feed(&mut state, tick(Some(1)));
    assert_eq!(used(&state, ME), 2);

    // The support seat held a support item from the first tick on: a dash,
    // whatever its inventory does, and it stays one after the item is sold.
    assert_eq!(cell(&sold, SUPPORT), &Cell::Untrackable);
    feed(&mut state, tick_with("A", Some(1), vec![(2055, 0, 0)]));
    let after_sale = model_in(&state, Lang::En, &Tables::none()).expect("shown");
    assert_eq!(cell(&after_sale, SUPPORT), &Cell::Untrackable);
    // The ally with a 3868 is counted like everyone else.
    assert_eq!(cell(&after_sale, "W2Ally1#EUW"), &Cell::Empty);
}

#[test]
fn a_support_item_bought_later_takes_the_player_out_from_then_on() {
    let mut state = game(prefs(&[]));
    feed(&mut state, tick_with("A", Some(2), vec![(2055, 2, 0)]));
    feed(&mut state, tick_with("A", Some(1), vec![(2055, 1, 0)]));
    let before = model_in(&state, Lang::En, &Tables::none()).expect("shown");
    assert_eq!(cell(&before, SUPPORT), &used_without_icon(1));
    feed(
        &mut state,
        tick_with("A", Some(1), vec![(2055, 1, 0), (3877, 1, 1)]),
    );
    let after = model_in(&state, Lang::En, &Tables::none()).expect("shown");
    assert_eq!(cell(&after, SUPPORT), &Cell::Untrackable);
    assert_eq!(used(&state, SUPPORT), 1, "the counter keeps running inside");
}

#[test]
fn an_unknown_inventory_is_no_sale() {
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(3)));
    feed(&mut state, tick(None));
    let unknown = model_in(&state, Lang::En, &Tables::none()).expect("shown");
    assert_eq!(cell(&unknown, ME), &Cell::Unknown);
    assert_eq!(used(&state, ME), 0);
    feed(&mut state, tick(Some(1)));
    assert_eq!(used(&state, ME), 2, "the drop across the gap counts once");
}

#[test]
fn a_new_game_starts_with_an_empty_counter() {
    // ward-counter.js:114 — another `sessionKey` discards every counter and
    // exclusion before the new roster sets its baseline.
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(3)));
    feed(&mut state, tick(Some(1)));
    assert_eq!(used(&state, ME), 2);
    assert!(!state.wards().players[SUPPORT].trackable);

    // The next game: the support seat holds no support item this time.
    feed(&mut state, tick_with("B", Some(5), vec![(2055, 1, 0)]));
    assert_eq!(state.wards().session_key.as_deref(), Some("B"));
    assert_eq!(used(&state, ME), 0, "no delta against the game before");
    assert_eq!(state.wards().players[ME].previous_count, Some(5));
    assert!(
        state.wards().players[SUPPORT].trackable,
        "the exclusion of the last game is gone"
    );
    let model = model_in(&state, Lang::En, &Tables::none()).expect("shown");
    assert_eq!(cell(&model, ME), &Cell::Empty);
    assert_eq!(cell(&model, SUPPORT), &Cell::Empty);
}

#[test]
fn the_same_game_after_a_tick_outside_it_keeps_its_counters() {
    // `inGame: false` is no reset (ward-counter.js:52): the session key decides.
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(3)));
    feed(&mut state, json!({ "inGame": false }));
    assert_eq!(
        model_in(&state, Lang::En, &Tables::none()),
        None,
        "outside a game the panel is hidden (overlay.js:718)"
    );
    feed(&mut state, tick(Some(1)));
    assert_eq!(used(&state, ME), 2);
    assert!(model_in(&state, Lang::En, &Tables::none()).is_some());
}

#[test]
fn a_payload_nobody_can_read_changes_nothing() {
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(3)));
    feed(&mut state, tick(Some(1)));
    let before = state.wards().clone();
    for payload in [Value::Null, json!("live"), json!(7), json!([]), json!({})] {
        feed(&mut state, payload);
        assert_eq!(state.wards(), &before);
    }
    // A tick of the wrong shape inside a readable payload is no tick either.
    feed(
        &mut state,
        json!({ "inGame": true, "sessionKey": "A", "team": "ORDER", "players": {} }),
    );
    assert_eq!(state.wards(), &before);
}

#[test]
fn the_counter_runs_while_nothing_is_painted() {
    // overlay.js:710-713 — observation does not wait for the display: the
    // panel switch is off and the master switch has never said yes.
    let mut state = game(BTreeMap::new());
    assert!(!state.overlays_allowed());
    feed(&mut state, tick(Some(2)));
    feed(&mut state, tick(Some(0)));
    assert_eq!(used(&state, ME), 2);
}

#[test]
fn a_tick_outside_a_game_before_any_roster_leaves_the_state_empty() {
    let mut state = game(prefs(&[]));
    feed(&mut state, json!({ "inGame": false }));
    assert_eq!(state.wards(), &Default::default());
    assert_eq!(model_in(&state, Lang::En, &Tables::none()), None);
}

fn install_test_fonts(ctx: &egui::Context) {
    let dir = repo_root().join("crates/companion-app/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    hangul_font::install_fonts(ctx, regular, bold);
}

/// What one frame of the panel alone reported: the plate it painted and the
/// size `plate_size` named for the same model before.
#[derive(Clone, Copy)]
struct Painted {
    plate: egui::Rect,
    planned: egui::Vec2,
}

/// The panel alone, on a 420 x 520 canvas.
fn panel_harness(
    model: WardsModel,
    icons: IconCache,
    language: &'static str,
) -> (Harness<'static>, Rc<StdCell<Painted>>) {
    let theme = Theme::overlay();
    let painted = Rc::new(StdCell::new(Painted {
        plate: egui::Rect::NOTHING,
        planned: egui::Vec2::ZERO,
    }));
    let seen = Rc::clone(&painted);
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 520.0))
        .build_ui(move |ui| {
            if !fonts_ready {
                install_test_fonts(ui.ctx());
                fonts_ready = true;
            }
            theme.apply(ui.ctx());
            let ctx = PanelCtx {
                theme: &theme,
                language,
                scale: 1.0,
            };
            let planned = wards::plate_size(ui, &model);
            let plate = wards::paint(ui, &model, &ctx, &icons);
            seen.set(Painted { plate, planned });
        });
    harness.run();
    (harness, painted)
}

/// A running game: the own player used two control wards, the support seat is
/// excluded.
fn running_game() -> OverlayState {
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(3)));
    feed(&mut state, tick(Some(1)));
    state
}

fn running_model() -> WardsModel {
    model_in(&running_game(), Lang::En, &Tables::loaded()).expect("a roster in a game")
}

const ME_LABEL: &str = "Ahri, Control wards used: 2";
const SUPPORT_LABEL: &str = "Janna, Not trackable with a support item";

#[test]
fn the_panel_paints_the_texts_and_one_field_per_player() {
    let (harness, _) = panel_harness(running_model(), IconCache::detached(), "en");
    harness.get_by_label("Control wards used");
    harness.get_by_label("Since observation began");
    harness.get_by_label(ME_LABEL);
    harness.get_by_label("Garen, Control wards used: 0");
    harness.get_by_label(SUPPORT_LABEL);
    assert_eq!(
        harness.query_all_by_role(Role::Image).count(),
        5,
        "one accessible field per ally, no node for the images"
    );
    // The enemy is not on the list.
    assert!(harness.query_by_label_contains("Jax").is_none());
}

#[test]
fn a_used_field_paints_its_count_and_an_empty_one_no_zero() {
    let (harness, _) = panel_harness(running_model(), IconCache::detached(), "en");
    // Ahri used two; Garen, LeeSin and Ezreal nothing.
    harness.get_by_label("2");
    assert!(
        harness.query_by_label("0").is_none(),
        "an empty field has no visible 0"
    );
    assert_eq!(harness.query_all_by_label("1").count(), 0);
}

#[test]
fn an_excluded_and_an_unknown_field_paint_a_dash() {
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(2)));
    feed(&mut state, tick(None));
    let model = model_in(&state, Lang::En, &Tables::none()).expect("shown");
    let (harness, _) = panel_harness(model, IconCache::detached(), "en");
    harness.get_by_label("Ahri, Inventory unavailable");
    harness.get_by_label(SUPPORT_LABEL);
    assert_eq!(
        harness.query_all_by_label("\u{2014}").count(),
        2,
        "one dash for the excluded and one for the unknown inventory"
    );
}

#[test]
fn the_limitations_describe_the_hint_for_assistive_tools() {
    // ward-counter.js:245 — `title` and `aria-description` of the hint.
    let model = running_model();
    let (harness, _) = panel_harness(model.clone(), IconCache::detached(), "en");
    let hint = harness.get_by_label("Since observation began");
    assert_eq!(
        hint.accesskit_node().description().as_deref(),
        Some(model.limitations.as_str())
    );
}

#[test]
fn the_plate_measures_what_the_css_lays_out() {
    // `.ward-counter`: 140 px wide, border 1 px, padding 8 px; the title is
    // two 18 px lines at 14 px, the hint a 4 px margin and two 14 px lines at
    // 10 px, the list 12 px above, 4 px below and a 32 px row with a 12 px gap
    // per ally.
    let model = running_model();
    let (harness, painted) = panel_harness(model.clone(), IconCache::detached(), "en");
    let painted = painted.get();
    assert_eq!(painted.plate.width(), 140.0);
    let title = harness.get_by_label("Control wards used").rect();
    let hint = harness.get_by_label("Since observation began").rect();
    assert_eq!(title.height(), 2.0 * 18.0, "{title:?}");
    assert_eq!(hint.height(), 2.0 * 14.0, "{hint:?}");
    let rows = model.rows.len() as f32;
    assert_eq!(
        painted.plate.height(),
        1.0 + 8.0 + 36.0 + 4.0 + 28.0 + 12.0 + rows * 44.0 + 4.0 + 8.0 + 1.0
    );
    assert_eq!(
        painted.planned,
        painted.plate.size(),
        "the size the shell places with is the size the panel paints"
    );
}

#[test]
fn the_panel_paints_its_korean_texts() {
    // The Hangul title and hint reach a face behind the plate's monospace
    // instead of a missing glyph.
    let model = model_in(&running_game(), Lang::Ko, &Tables::none()).expect("shown");
    let (title, hint) = (model.title.clone(), model.hint.clone());
    assert_ne!(title, "Control wards used", "the title is Korean");
    let (harness, painted) = panel_harness(model, IconCache::detached(), "ko");
    harness.get_by_label(&title);
    harness.get_by_label(&hint);
    let painted = painted.get();
    assert_eq!(painted.planned, painted.plate.size());
}

#[test]
fn a_longer_title_takes_more_lines_and_the_plate_follows() {
    // German "Kontrollaugen verbraucht" wraps like the English title, and a
    // long word cannot make the plate wider than its 140 px.
    let model = model_in(&running_game(), Lang::De, &Tables::none()).expect("shown");
    let (_, painted) = panel_harness(model.clone(), IconCache::detached(), "de");
    let painted = painted.get();
    assert_eq!(painted.plate.width(), 140.0);
    assert_eq!(painted.planned, painted.plate.size());
}

#[test]
fn the_rows_sit_centered_with_a_portrait_beside_a_square_field() {
    // `.ward-counter__row`: centered flex, portrait 32 px, 8 px gap, field
    // 32 px; the rows are 44 px apart (32 px and a 12 px margin).
    let model = running_model();
    let (harness, painted) = panel_harness(model, IconCache::detached(), "en");
    let plate = painted.get().plate;
    let fields: Vec<egui::Rect> = [ME_LABEL, "Garen, Control wards used: 0", SUPPORT_LABEL]
        .iter()
        .map(|label| harness.get_by_label(label).rect())
        .collect();
    for field in &fields {
        assert_eq!(field.size(), egui::vec2(32.0, 32.0));
        // Border 1 + padding 8 + (122 - 72) / 2 + the portrait and its gap.
        assert_eq!(field.left(), plate.left() + 9.0 + 25.0 + 40.0);
    }
    let garen = fields[1];
    let me = fields[0];
    assert_eq!(
        me.top() - garen.top(),
        2.0 * 44.0,
        "Ahri is the third ally, Garen the first"
    );
}

/// A PNG of one colour, base64, the way `get_image` answers.
fn png_of(edge: u32, color: [u8; 4]) -> String {
    use base64::Engine;
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, edge, edge);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        let pixels: Vec<u8> = (0..edge * edge)
            .flat_map(|index| {
                let (x, y) = (index % edge, index / edge);
                if x < 2 || y < 2 || x + 2 >= edge || y + 2 >= edge {
                    [0x2a, 0x2a, 0x2a, 0xff]
                } else {
                    color
                }
            })
            .collect();
        writer.write_image_data(&pixels).expect("png data");
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

const CDN: &str = "https://ddragon.leagueoflegends.com/cdn/16.18.1/img";

#[test]
fn the_images_are_asked_for_once_by_their_address() {
    // ward-counter.js:159-175 — the exact slug of the champion table, and the
    // control ward item (2055) once for every field that shows it.
    let (cache, mut requests) = IconCache::new();
    let (mut harness, _) = panel_harness(running_model(), cache.clone(), "en");
    let mut asked = Vec::new();
    while let Ok(url) = requests.try_recv() {
        asked.push(url);
    }
    asked.sort();
    assert_eq!(
        asked,
        vec![
            format!("{CDN}/champion/Ahri.png"),
            format!("{CDN}/champion/Ezreal.png"),
            format!("{CDN}/champion/Garen.png"),
            format!("{CDN}/champion/Janna.png"),
            format!("{CDN}/champion/LeeSin.png"),
            format!("{CDN}/item/2055.png"),
        ]
    );
    for url in &asked {
        cache.deliver(url, Ok(png_of(32, [0xc8, 0x96, 0x3c, 0xff])));
    }
    harness.run();
    assert!(
        requests.try_recv().is_err(),
        "an arrived image asks no more"
    );
    harness.get_by_label(ME_LABEL);
}

#[test]
fn a_failed_image_leaves_the_field_and_its_count() {
    let (cache, _requests) = IconCache::new();
    let (mut harness, painted) = panel_harness(running_model(), cache.clone(), "en");
    let before = painted.get().plate;
    cache.deliver(
        &format!("{CDN}/item/2055.png"),
        Err("host refused".to_owned()),
    );
    cache.deliver(
        &format!("{CDN}/champion/Ahri.png"),
        Err("host refused".to_owned()),
    );
    harness.run();
    harness.get_by_label(ME_LABEL);
    harness.get_by_label("2");
    assert_eq!(painted.get().plate, before, "the layout does not move");
}

#[test]
fn a_hidden_model_paints_nothing() {
    // `paint` is only called for a model; the shell keeps the panel off the
    // screen by building none.
    let state = game(prefs(&[]));
    assert_eq!(model_in(&state, Lang::En, &Tables::loaded()), None);
}

fn snapshot(name: &str, model: WardsModel, language: &'static str, deliver: bool) {
    let (cache, mut requests) = IconCache::new();
    let (mut harness, _) = panel_harness(model, cache.clone(), language);
    if deliver {
        while let Ok(url) = requests.try_recv() {
            let color = if url.contains("/champion/") {
                [0x4a, 0x6f, 0xa5, 0xff]
            } else {
                [0xc8, 0x96, 0x3c, 0xff]
            };
            cache.deliver(&url, Ok(png_of(32, color)));
        }
        harness.run();
    }
    harness.fit_contents();
    harness.snapshot(name);
}

#[test]
fn snapshot_running_game() {
    snapshot("wards_running-game", running_model(), "en", true);
}

#[test]
fn snapshot_first_sight() {
    // The first inventories are baselines: every field is empty on purpose.
    let mut state = game(prefs(&[]));
    feed(&mut state, tick_with("A", Some(2), vec![(2055, 1, 0)]));
    let model = model_in(&state, Lang::En, &Tables::loaded()).expect("shown");
    snapshot("wards_first-sight", model, "en", true);
}

#[test]
fn snapshot_unknown_and_excluded() {
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(2)));
    feed(&mut state, tick(None));
    let model = model_in(&state, Lang::En, &Tables::loaded()).expect("shown");
    snapshot("wards_unknown-and-excluded", model, "en", true);
}

#[test]
fn snapshot_german() {
    let model = model_in(&running_game(), Lang::De, &Tables::loaded()).expect("shown");
    snapshot("wards_german", model, "de", true);
}

#[test]
fn snapshot_images_not_there_yet() {
    snapshot("wards_images-pending", running_model(), "en", false);
}

/// The declarations of the first rule whose selector starts with `selector`,
/// up to the closing brace.
fn rule(html: &str, selector: &str) -> String {
    let start = html
        .find(&format!("{selector} {{"))
        .unwrap_or_else(|| panic!("rule {selector} is missing"));
    let body = &html[start..];
    body[..body.find('}').expect("rule ends")].to_owned()
}

/// Every shape one frame of the panel put on the canvas under `theme`,
/// flattened.
fn painted_shapes(theme: &Theme, model: &WardsModel) -> Vec<egui::Shape> {
    fn flatten(shape: egui::Shape, into: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.into_iter().for_each(|inner| flatten(inner, into)),
            other => into.push(other),
        }
    }
    let ctx = egui::Context::default();
    install_test_fonts(&ctx);
    let icons = IconCache::detached();
    let canvas = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 520.0));
    let mut shapes = Vec::new();
    // The fonts take effect on the second pass.
    for _ in 0..2 {
        shapes.clear();
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(canvas),
                ..egui::RawInput::default()
            },
            |ui| {
                theme.apply(ui.ctx());
                let panel = PanelCtx {
                    theme,
                    language: "en",
                    scale: 1.0,
                };
                wards::paint(ui, model, &panel, &icons);
            },
        );
        let mut output = output;
        let drawn = std::mem::take(&mut output.shapes);
        // Nothing here renders, so the texture deltas have no taker.
        output.drop_without_applying_deltas();
        for clipped in drawn {
            flatten(clipped.shape, &mut shapes);
        }
    }
    shapes
}

#[test]
fn the_panel_takes_its_colours_from_the_theme_it_is_given() {
    // spec.md:155 — a panel reads the shell's theme, never a hex of its own.
    // Every token below is a distinct value that no panel has a constant for,
    // so a swapped or hard-coded colour shows.
    let mut theme = Theme::overlay();
    theme.line = css_color("#112233");
    theme.bg2 = css_color("#223344");
    theme.text = css_color("#334455");
    theme.muted = css_color("#445566");
    theme.card = css_color("#556677");
    theme.bg = css_color("#667788");
    let model = running_model();
    let shapes = painted_shapes(&theme, &model);

    let rects: Vec<(egui::Color32, egui::Color32)> = shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) => Some((rect.fill, rect.stroke.color)),
            _ => None,
        })
        .collect();
    assert!(
        rects.contains(&(theme.bg2, theme.line)),
        "the plate is --bg2 inside a --line border: {rects:?}"
    );
    assert_eq!(
        rects.iter().filter(|(fill, _)| *fill == theme.card).count(),
        model.rows.len(),
        "one --card field per ally"
    );
    assert!(
        rects.iter().any(|(fill, _)| *fill == theme.bg),
        "the count badge is --bg"
    );

    let text_color = |text: &str| -> egui::Color32 {
        shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.galley.job.sections[0].format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {text:?} was painted"))
    };
    assert_eq!(text_color(&model.title), theme.text);
    assert_eq!(text_color(&model.hint), theme.muted);
    assert_eq!(text_color("2"), theme.text, "the count");
    assert_eq!(
        text_color("\u{2014}"),
        theme.muted,
        "the dash of an excluded field"
    );
}

#[test]
fn the_panel_colours_and_sizes_match_overlay_html() {
    // The rules of the deleted `ui/overlay.html`, frozen by Ticket 63.
    let html = std::fs::read_to_string(
        repo_root().join("crates/companion-overlay/tests/fixtures/legacy-overlay.css"),
    )
    .expect("the frozen overlay rules");
    let colors = wards::Colors::from_theme(&Theme::overlay());
    // Every colour is a token the CSS names; the overlay document computes
    // the colour of each element.
    let checks = [
        ("wards.border", colors.border),
        ("wards.background", colors.background),
        ("wards.text", colors.text),
        ("wards.hint", colors.muted),
        ("wards.field", colors.field),
        ("wards.badge", colors.badge),
        // The panel paints the count and the cell text in `--text`, a field
        // that cannot be tracked or is unknown in `--muted`.
        ("wards.badge_text", colors.text),
        ("wards.cell_text", colors.text),
        ("wards.cell_untrackable", colors.muted),
        ("wards.cell_unknown", colors.muted),
    ];
    for (key, expected) in checks {
        assert_eq!(
            expected,
            common::overlay_element(key),
            "{key} differs from the computed overlay document"
        );
    }

    let counter = rule(&html, ".ward-counter");
    assert!(counter.contains("width:140px") && counter.contains("padding:8px"));
    assert_eq!(wards::WIDTH, 140.0);
    assert_eq!(wards::PADDING, 8.0);
    let title = rule(&html, ".ward-counter__title");
    assert!(title.contains("font-size:14px") && title.contains("line-height:18px"));
    assert!(title.contains("font-weight:700"));
    assert_eq!((wards::TITLE_FONT, wards::TITLE_LINE), (14.0, 18.0));
    let hint = rule(&html, ".ward-counter__hint");
    assert!(hint.contains("margin:4px 0 0") && hint.contains("font-size:10px"));
    assert!(hint.contains("line-height:14px"));
    assert_eq!(
        (wards::HINT_GAP, wards::HINT_FONT, wards::HINT_LINE),
        (4.0, 10.0, 14.0)
    );
    let list = rule(&html, ".ward-counter__list");
    assert!(list.contains("padding:12px 0 4px"));
    assert_eq!((wards::LIST_TOP, wards::LIST_BOTTOM), (12.0, 4.0));
    let row = rule(&html, ".ward-counter__row");
    assert!(row.contains("margin-bottom:12px"));
    assert_eq!(wards::ROW_GAP, 12.0);
    let portrait = rule(&html, ".ward-counter__portrait");
    assert!(portrait.contains("width:32px") && portrait.contains("height:32px"));
    assert!(portrait.contains("margin-right:8px"));
    assert_eq!((wards::SQUARE, wards::PORTRAIT_GAP), (32.0, 8.0));
    let field = rule(&html, ".ward-counter__cell");
    assert!(field.contains("width:32px") && field.contains("height:32px"));
    let badge = rule(&html, ".ward-counter__count");
    assert!(badge.contains("padding:0 4px") && badge.contains("font-size:11px"));
    assert!(badge.contains("line-height:14px"));
    assert_eq!(
        (wards::BADGE_PADDING, wards::BADGE_FONT, wards::BADGE_LINE),
        (4.0, 11.0, 14.0)
    );
    // The panel host itself has no plate of its own.
    assert!(html.contains("#itemdiff, #wards { background: none; border: 0; padding: 0;"));
}

/// A host that takes every write and does nothing with it.
struct QuietShell;

impl Shell for QuietShell {
    fn save_panel_pos(&self, _mutation: Mutation) {}

    fn finish_move_mode(&self) {}
}

struct ShellRig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    catalog: ItemCatalog,
}

impl ShellRig {
    /// One event of the pipe loop: applied to the shared store under its lock.
    fn feed(&self, name: EventName, payload: Value) {
        let mut state = self.shared.lock().expect("state");
        apply_event(
            &mut state,
            &event(name, payload),
            Duration::ZERO,
            self.catalog.get().as_deref(),
            &QuietShell,
        );
    }
}

fn shell_rig_with(state: OverlayState, icons: IconCache) -> ShellRig {
    shell_rig_loaded(state, icons, true)
}

/// Both loads of the catalog answered, as `load_item_db` installs them.
fn load_everything(catalog: &ItemCatalog) {
    catalog.set(item_db());
    catalog.set_champions(champion_table());
}

/// A rig whose catalog holds both tables from the start, or nothing yet.
fn shell_rig_loaded(state: OverlayState, icons: IconCache, loaded: bool) -> ShellRig {
    shell_rig_set_up(state, icons, |catalog| {
        if loaded {
            load_everything(catalog);
        }
    })
}

/// A rig whose catalog `set_up` fills before the first frame.
fn shell_rig_set_up(
    state: OverlayState,
    icons: IconCache,
    set_up: impl FnOnce(&ItemCatalog),
) -> ShellRig {
    let mut state = state;
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    let shared = Arc::new(Mutex::new(state.clone()));
    let catalog = ItemCatalog::new();
    set_up(&catalog);
    let app = OverlayApp::new(state, true)
        .with_shared(Arc::clone(&shared))
        .with_shell(Arc::new(QuietShell) as Arc<dyn Shell>)
        .with_catalog(catalog.clone())
        .with_icons(icons);
    // The eframe variant hands the app the whole window as its Ui, like the
    // real shell gets it.
    let harness = Harness::builder()
        .with_size(egui::vec2(1920.0, 1080.0))
        .with_step_dt(0.05)
        .build_eframe(move |cc| {
            install_test_fonts(&cc.egui_ctx);
            app
        });
    ShellRig {
        harness,
        shared,
        catalog,
    }
}

fn shell_rig(state: OverlayState) -> ShellRig {
    shell_rig_with(state, IconCache::detached())
}

/// A rig that has painted one frame of a running game.
fn playing(prefs: BTreeMap<String, String>) -> ShellRig {
    let mut state = game(prefs);
    feed(&mut state, tick(Some(2)));
    let mut rig = shell_rig(state);
    rig.harness.run_steps(2);
    rig
}

fn storage_changed(rig: &ShellRig, key: &str, value: &str) {
    rig.feed(
        EventName::AppStorageChanged,
        json!({ "key": key, "value": value, "sourceId": "main" }),
    );
}

#[test]
fn the_shell_paints_the_counter_of_a_running_game() {
    let rig = playing(prefs(&[]));
    rig.harness.get_by_label("Control wards used");
    rig.harness.get_by_label("Ahri, Control wards used: 0");
    rig.harness
        .get_by_label("Janna, Not trackable with a support item");
}

#[test]
fn the_counter_follows_the_ticks_between_two_frames() {
    // Three ticks arrive and one frame paints them: the placement, the
    // purchase after it and the next placement all count.
    let mut rig = playing(prefs(&[]));
    for count in [1, 2, 0] {
        rig.feed(EventName::Live, tick(Some(count)));
    }
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 3");
}

#[test]
fn a_tick_while_the_switch_is_off_is_counted_for_later() {
    // overlay-w2.spec.js:28 — default off, counts net decreases while off.
    let mut rig = playing(prefs(&[("wards_v1", "0")]));
    assert!(rig.harness.query_by_label("Control wards used").is_none());
    rig.feed(EventName::Live, tick(Some(1)));
    rig.feed(EventName::Live, tick(Some(0)));
    rig.harness.run_steps(1);
    assert!(rig.harness.query_by_label("Control wards used").is_none());

    storage_changed(&rig, "wards_v1", "1");
    rig.feed(EventName::Live, tick(Some(0)));
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 2");
}

#[test]
fn the_switch_is_off_until_the_stored_value_is_a_one() {
    // shared.js:1008 — only "1" turns the panel on; a missing or broken value
    // stays off.
    for stored in [None, Some(""), Some("true"), Some("on"), Some("2")] {
        let mut stored_prefs = prefs(&[]);
        stored_prefs.remove("wards_v1");
        if let Some(value) = stored {
            stored_prefs.insert("wards_v1".to_owned(), value.to_owned());
        }
        let rig = playing(stored_prefs);
        assert!(
            rig.harness.query_by_label("Control wards used").is_none(),
            "{stored:?}"
        );
    }
}

#[test]
fn the_hold_key_decides_and_the_counter_keeps_counting() {
    // overlay-w2.spec.js:47 — the ward hold is bound to key X: hidden until
    // X is down, and the ticks in between still count.
    let hold = json!({ "wards": { "mode": "hold", "key": "X" } }).to_string();
    let mut rig = playing(prefs(&[("overlayHold_v1", hold.as_str())]));
    assert!(rig.harness.query_by_label("Control wards used").is_none());
    rig.feed(EventName::Live, tick(Some(1)));
    rig.feed(EventName::GlobalKey, json!({ "key": "X", "down": true }));
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 1");
    rig.feed(EventName::GlobalKey, json!({ "key": "X", "down": false }));
    rig.harness.run_steps(1);
    assert!(rig.harness.query_by_label("Control wards used").is_none());
}

#[test]
fn a_new_game_on_screen_starts_empty() {
    // overlay-w2.spec.js:52 — session B: 2 then 1 reads one, whatever session
    // A had counted.
    let mut rig = playing(prefs(&[]));
    rig.feed(EventName::Live, tick(Some(0)));
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 2");
    rig.feed(EventName::Live, tick_with("B", Some(2), vec![(2055, 1, 0)]));
    rig.feed(EventName::Live, tick_with("B", Some(1), vec![(2055, 1, 0)]));
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 1");
    assert!(
        rig.harness
            .query_by_label("Janna, Not trackable with a support item")
            .is_none(),
        "the exclusion of the game before is gone"
    );
}

#[test]
fn the_counter_leaves_the_screen_with_the_game_and_comes_back_with_it() {
    let mut rig = playing(prefs(&[]));
    rig.feed(EventName::Live, json!({ "inGame": false }));
    rig.harness.run_steps(1);
    assert!(rig.harness.query_by_label("Control wards used").is_none());
    rig.feed(EventName::Live, tick(Some(1)));
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 1");
}

#[test]
fn the_counter_lives_on_without_a_fresh_event() {
    // overlay.js:715-726 renders off the last payload; the 1200 ms evidence
    // life belongs to the panels that ask for it, not to this one.
    let mut rig = playing(prefs(&[]));
    rig.harness.run_steps(60);
    rig.harness.get_by_label("Ahri, Control wards used: 0");
}

#[test]
fn the_master_switch_takes_the_counter_off_the_screen() {
    let mut rig = playing(prefs(&[]));
    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": false, "revision": 2 }),
    );
    rig.harness.run_steps(1);
    assert!(rig.harness.query_by_label("Control wards used").is_none());
}

#[test]
fn the_shell_reads_the_ui_language_from_the_store_only() {
    let rig = playing(prefs(&[("uiLang_v1", "de")]));
    rig.harness.get_by_label("Kontrollaugen verbraucht");
    rig.harness.get_by_label("Seit Beobachtungsbeginn");
    let mut german_client = game(prefs(&[]));
    german_client.apply(
        &event(EventName::Locale, json!({ "locale": "de_DE" })),
        Duration::ZERO,
    );
    feed(&mut german_client, tick(Some(2)));
    let mut rig = shell_rig(german_client);
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Control wards used");
}

#[test]
fn a_language_change_redraws_the_texts_and_keeps_the_counters() {
    // overlay.js:865-872 — the language redraws the text and never resets the
    // ward history; ward-counter.test.mjs reads the same pipeline.
    let mut rig = playing(prefs(&[]));
    rig.feed(EventName::Live, tick(Some(0)));
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 2");
    storage_changed(&rig, "uiLang_v1", "de");
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Kontrollaugen verbraucht");
    rig.harness
        .get_by_label("Ahri, Kontrollaugen verbraucht: 2");
    assert!(rig.harness.query_by_label("Control wards used").is_none());
    storage_changed(&rig, "uiLang_v1", "en");
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 2");
}

#[test]
fn a_catalog_that_arrives_later_is_used_by_the_next_frame() {
    // ward-counter.test.mjs: "Metadaten-/Katalogrefresh wird beim nächsten
    // Render übernommen (kein Cache)". Without a table the fields and their
    // counts are there and no image is asked for; the table that arrives
    // later brings the portraits and the control ward icon with it.
    let (cache, mut requests) = IconCache::new();
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(2)));
    feed(&mut state, tick(Some(1)));
    let mut rig = shell_rig_loaded(state, cache, false);
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Ahri, Control wards used: 1");
    assert!(
        requests.try_recv().is_err(),
        "no table, no address, no request"
    );
    load_everything(&rig.catalog);
    rig.harness.run_steps(2);
    let mut asked = Vec::new();
    while let Ok(url) = requests.try_recv() {
        asked.push(url);
    }
    assert!(asked.contains(&format!("{CDN}/item/2055.png")), "{asked:?}");
    assert!(
        asked.contains(&format!("{CDN}/champion/Ahri.png")),
        "{asked:?}"
    );
}

#[test]
fn the_shell_asks_for_the_images_the_roster_names() {
    let (cache, mut requests) = IconCache::new();
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(2)));
    feed(&mut state, tick(Some(1)));
    let mut rig = shell_rig_with(state, cache);
    rig.harness.run_steps(2);
    let mut asked = Vec::new();
    while let Ok(url) = requests.try_recv() {
        asked.push(url);
    }
    asked.sort();
    assert_eq!(
        asked,
        vec![
            format!("{CDN}/champion/Ahri.png"),
            format!("{CDN}/champion/Ezreal.png"),
            format!("{CDN}/champion/Garen.png"),
            format!("{CDN}/champion/Janna.png"),
            format!("{CDN}/champion/LeeSin.png"),
            format!("{CDN}/item/2055.png"),
        ]
    );
}

/// A rig on a running game whose catalog `set_up` fills, after two frames:
/// the addresses the shell asked for, sorted.
fn asked_with(set_up: impl FnOnce(&ItemCatalog)) -> Vec<String> {
    let (cache, mut requests) = IconCache::new();
    let mut state = game(prefs(&[]));
    feed(&mut state, tick(Some(2)));
    feed(&mut state, tick(Some(1)));
    let mut rig = shell_rig_set_up(state, cache, set_up);
    rig.harness.run_steps(2);
    let mut asked = Vec::new();
    while let Ok(url) = requests.try_recv() {
        asked.push(url);
    }
    asked.sort();
    asked
}

fn portraits_at(version: &str) -> Vec<String> {
    ["Ahri", "Ezreal", "Garen", "Janna", "LeeSin"]
        .iter()
        .map(|slug| {
            format!("https://ddragon.leagueoflegends.com/cdn/{version}/img/champion/{slug}.png")
        })
        .collect()
}

fn ward_at(version: &str) -> String {
    format!("https://ddragon.leagueoflegends.com/cdn/{version}/img/item/2055.png")
}

fn patches(version: &str, item: &str, meta: &str) -> AssetVersions {
    let told = |patch: &str| Some(patch.to_owned()).filter(|patch| !patch.is_empty());
    AssetVersions {
        version: told(version),
        item_version: told(item),
        meta_version: told(meta),
    }
}

#[test]
fn the_shell_names_the_images_after_the_three_patches_of_the_catalog() {
    // `champIconUrl` is named after `metaVersion || version`, `itemIconUrl`
    // after `items[id].assetVersion || itemVersion || version`: with three
    // different patches the portraits and the icon are three different
    // addresses, as in the item panel.
    let asked = asked_with(|catalog| {
        load_everything(catalog);
        catalog.note_asset_versions(patches("16.18.1", "16.17.1", "16.16.1"));
    });
    let mut expected = portraits_at("16.16.1");
    expected.push(ward_at("16.17.1"));
    expected.sort();
    assert_eq!(asked, expected);

    let asked = asked_with(|catalog| {
        load_everything(catalog);
        catalog.note_asset_versions(patches("16.18.1", "16.17.1", ""));
    });
    let mut expected = portraits_at("16.18.1");
    expected.push(ward_at("16.17.1"));
    expected.sort();
    assert_eq!(
        asked, expected,
        "without a champion patch the portraits take the latest one"
    );
}

#[test]
fn a_failed_item_load_takes_neither_the_portraits_nor_the_icon_with_it() {
    // The item load failed and the champion load did not: the champion table
    // and the patch it names are there, the item table is not. The portraits
    // are asked for, and so is the icon, since the latest patch is known.
    let asked = asked_with(|catalog| {
        catalog.set_champions(champion_table());
        catalog.note_asset_versions(patches("16.18.1", "", "16.16.1"));
    });
    let mut expected = portraits_at("16.16.1");
    expected.push(ward_at("16.18.1"));
    expected.sort();
    assert_eq!(asked, expected);
}

#[test]
fn without_any_patch_for_items_only_the_portraits_are_there() {
    // Only the champion snapshot's patch is known (`get_static_meta` carries
    // it, the item reply carries none): the portraits come, and the control
    // ward icon waits for a patch (ticket 67 hands the newest manifest patch
    // over for this case).
    let asked = asked_with(|catalog| {
        catalog.set_champions(champion_table());
        catalog.note_asset_versions(patches("", "", "16.16.1"));
    });
    assert_eq!(asked, portraits_at("16.16.1"));
}

#[test]
fn the_default_position_is_next_to_the_chat() {
    // overlay-w2.spec.js:45 — `Math.round(box.x)` is 220 at 1920 x 1080.
    let rig = playing(prefs(&[]));
    let title = rig.harness.get_by_label("Control wards used").rect();
    assert_eq!(title.left(), 220.0 + 9.0, "border 1 px and padding 8 px");
    assert_eq!(title.top(), 684.0 + 9.0);
}

fn saved_at(x: f64, y: f64) -> BTreeMap<String, String> {
    prefs(&[(
        "overlayPanelPos_v1",
        json!({ "wards": { "x": x, "y": y } }).to_string().as_str(),
    )])
}

#[test]
fn a_panel_saved_near_the_right_edge_is_clamped_with_its_real_width() {
    // overlay.js:136-145 — at x = 1850 the 160 px placeholder would not fit
    // either; the plate is 140 px wide and ends flush with the screen.
    let rig = playing(saved_at(1850.0, 100.0));
    let title = rig.harness.get_by_label("Control wards used").rect();
    assert_eq!(title.left(), 1920.0 - 140.0 + 9.0);
}

#[test]
fn a_panel_saved_at_the_edge_of_the_measured_width_is_not_pushed_in() {
    // 1780 + 140 = 1920: the real width fits exactly, the placeholder's 160 px
    // would have moved it to 1760.
    let rig = playing(saved_at(1780.0, 100.0));
    let title = rig.harness.get_by_label("Control wards used").rect();
    assert_eq!(title.left(), 1780.0 + 9.0);
}

#[test]
fn a_panel_saved_near_the_bottom_edge_is_clamped_with_its_real_height() {
    let rig = playing(saved_at(300.0, 1070.0));
    let model = model_in(
        &rig.shared.lock().expect("state"),
        Lang::En,
        &Tables::of(&rig.catalog),
    )
    .expect("shown");
    let (_, painted) = panel_harness(model, IconCache::detached(), "en");
    let height = painted.get().plate.height();
    let title = rig.harness.get_by_label("Control wards used").rect();
    assert_eq!(title.top(), 1080.0 - height + 9.0);
}

#[test]
fn the_counter_counts_across_every_gate() {
    // overlay-w2-integration.test.mjs: "ward observation continues while
    // hidden, disabled, hold-hidden, moving or master off". Each tick below
    // arrives behind another gate; the one count at the end is the sum of
    // them. What move mode shows is not this panel's business.
    let mut stored = prefs(&[]);
    stored.remove("wards_v1");
    stored.remove("overlayHold_v1");
    let mut rig = playing(stored);
    assert!(rig.harness.query_by_label("Control wards used").is_none());

    // Switch off: 2 -> 1.
    rig.feed(EventName::Live, tick(Some(1)));
    // Moving, switch on: 1 -> 1.
    rig.feed(EventName::MoveMode, json!({ "on": true }));
    storage_changed(&rig, "wards_v1", "1");
    rig.feed(EventName::Live, tick(Some(1)));
    rig.feed(EventName::MoveMode, json!({ "on": false }));
    // Master switch off: 1 -> 0.
    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": false, "revision": 2 }),
    );
    rig.feed(EventName::Live, tick(Some(0)));
    rig.harness.run_steps(1);
    assert!(rig.harness.query_by_label("Control wards used").is_none());
    rig.feed(
        EventName::OverlayControl,
        json!({ "enabled": true, "revision": 3 }),
    );
    rig.feed(EventName::Live, tick(Some(0)));
    rig.harness.run_steps(1);
    // No hold config: the default Tab hold keeps it off the screen.
    assert!(rig.harness.query_by_label("Control wards used").is_none());

    let hold = json!({ "wards": { "mode": "always", "key": "Tab" } }).to_string();
    storage_changed(&rig, "overlayHold_v1", &hold);
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Ahri, Control wards used: 2");
}

#[test]
fn move_mode_keeps_the_counter_and_puts_the_outline_over_it() {
    // The rows the renderer built stay; the plate's title is the panel's own
    // and there is no second one for a placeholder.
    let mut rig = playing(prefs(&[]));
    rig.harness.get_by_label("Ahri, Control wards used: 0");
    rig.feed(EventName::MoveMode, json!({ "on": true }));
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Ahri, Control wards used: 0");
    rig.harness.get_by_label("Control wards used");

    rig.feed(EventName::MoveMode, json!({ "on": false }));
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Ahri, Control wards used: 0");
}

#[test]
fn a_counter_behind_its_hold_still_shows_in_move_mode() {
    let mut stored = prefs(&[]);
    stored.remove("overlayHold_v1");
    let mut rig = playing(stored);
    assert!(rig.harness.query_by_label("Control wards used").is_none());

    rig.feed(EventName::MoveMode, json!({ "on": true }));
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Ahri, Control wards used: 0");

    rig.feed(EventName::MoveMode, json!({ "on": false }));
    rig.harness.run_steps(3);
    assert!(rig.harness.query_by_label("Control wards used").is_none());
}

#[test]
fn a_counter_that_is_off_shows_its_name_in_move_mode() {
    let mut stored = prefs(&[]);
    stored.remove("wards_v1");
    let mut rig = playing(stored);
    rig.feed(EventName::MoveMode, json!({ "on": true }));
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Control wards used");
    assert!(rig
        .harness
        .query_by_label("Ahri, Control wards used: 0")
        .is_none());
}
