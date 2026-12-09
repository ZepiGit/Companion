//! Oracle for the skill order panel (`#skills` in `ui/overlay.html`): the four
//! skill keys, the next one lit, and the line that names it.
//!
//! The numbers come from the scenario files the core crate records. The skill
//! order and the champion table are what the main window and the host serve;
//! the tests seed them the way `ui/main.js:1475` saves them and
//! `get_static_meta` answers. Each case names the JS branch it replaces
//! (ui/overlay.js:635-690) and the old Node test it stands for
//! (`ui/tests/overlay-skills.test.mjs`).

mod common;
#[path = "common/hangul_font.rs"]
mod hangul_font;

use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::i18n::Lang;
use companion_core::items::ItemDb;
use companion_core::overlay::next_buy::{CatalogStatus, NextBuyModel, View as NextBuyView};
use companion_core::overlay::skills::{ChampionTable, Line, Skills, SkillsModel, View};
use companion_core::prefs::{Mutation, PrefStore};
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::app::{OverlayApp, Shell};
use companion_overlay::catalog::{CatalogSync, Clock, Followed, ItemCatalog, REVALIDATE_BACKOFF};
use companion_overlay::panels::skills;
use companion_overlay::panels::PanelCtx;
use companion_overlay::preview::Scenario;
use companion_overlay::store::OverlayState;
use companion_overlay::theme::Theme;
use companion_overlay::writes::WriteHost;
use egui_kittest::{
    kittest::{NodeT, Queryable},
    Harness,
};
use serde_json::{json, Value};
use tokio::sync::Notify;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The item table the host serves (`get_item_db`): the preview catalog.
fn preview_items() -> Value {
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
    serde_json::to_value(db.items()).expect("items serialize")
}

/// The champion table of a `get_static_meta` reply, built the way the overlay
/// builds it.
fn table_of(champions: Value) -> ChampionTable {
    ChampionTable::from_meta(&json!({ "champions": champions }))
        .expect("the reply has a champion object")
}

fn champion_table() -> ChampionTable {
    table_of(json!({
        "103": { "slug": "Ahri", "name": "Ahri" },
        "145": { "slug": "Kaisa", "name": "Kai'Sa" },
        "222": { "slug": "Jinx", "name": "Jinx" },
    }))
}

fn event(name: EventName, payload: Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(&payload).expect("payload serializes"),
    }
}

/// `LolData.normalizeContext` of a Summoner's Rift game, as it is saved next to
/// the order (ui/main.js:1475).
fn rift() -> Value {
    json!({
        "championId": 103, "mode": "RIFT", "queueId": 420, "gameMode": "CLASSIC",
        "modeVariant": null, "mapId": 11, "role": null, "region": null, "tier": null,
        "sourcePatch": null, "assetVersion": null,
        "runesApplicable": true, "augmentsApplicable": false,
    })
}

const AHRI_ORDER: [&str; 18] = [
    "Q", "W", "E", "Q", "Q", "R", "Q", "E", "Q", "E", "R", "E", "E", "W", "W", "R", "W", "W",
];
const JINX_ORDER: [&str; 18] = [
    "Q", "W", "E", "W", "W", "R", "W", "Q", "W", "Q", "R", "Q", "Q", "E", "E", "R", "E", "E",
];

/// The `skillOrder_v1` map the main window keeps: one entry per champion.
fn saved_orders(context: &Value) -> String {
    json!({
        "103": { "order": AHRI_ORDER, "priority": ["Q", "E", "W"], "context": context },
        "222": { "order": JINX_ORDER, "priority": ["W", "Q", "E"], "context": context },
    })
    .to_string()
}

/// The saved orders and the hold entry that lets the panel show without a key.
fn seeded_prefs() -> BTreeMap<String, String> {
    let mut prefs = BTreeMap::new();
    prefs.insert("skillOrder_v1".to_owned(), saved_orders(&rift()));
    prefs.insert(
        "overlayHold_v1".to_owned(),
        json!({ "skills": { "mode": "always", "key": "Tab" } }).to_string(),
    );
    prefs
}

/// A scenario's events with the `live` payload edited, played at `received`.
fn play(
    scenario: &str,
    prefs: BTreeMap<String, String>,
    edit: impl FnOnce(&mut Value),
    received: Duration,
) -> OverlayState {
    let path = repo_root()
        .join("crates/companion-core/tests/fixtures/scenarios")
        .join(format!("{scenario}.json"));
    let mut pairs: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("scenario exists"))
            .expect("scenario is JSON");
    let live = pairs
        .iter_mut()
        .find(|pair| pair[0] == "live")
        .expect("every scenario has a live event");
    edit(&mut live[1]);
    let edited = Scenario::parse(scenario, &serde_json::to_string(&pairs).expect("pairs"))
        .expect("the edited scenario parses");
    let mut state = OverlayState::new();
    state.apply_storage_snapshot(prefs);
    edited.play_into(&mut state, received);
    state
}

fn scenario(name: &str) -> OverlayState {
    play(name, seeded_prefs(), |_| {}, Duration::ZERO)
}

fn with_pref(mut state: OverlayState, key: &str, value: &str) -> OverlayState {
    state.prefs_mut().set_item(key, value);
    state
}

/// The model of the store as it is, the way the shell builds it.
fn model_in(state: &OverlayState) -> SkillsModel {
    SkillsModel::build(
        state.live().map(|live| live.value.raw.as_ref()),
        Some(&champion_table()),
        state.prefs(),
    )
}

/// The model with `uiLang_v1` set to `lang`.
fn model_of(state: &OverlayState, lang: Lang) -> SkillsModel {
    model_in(&with_pref(state.clone(), "uiLang_v1", lang.code()))
}

fn shown(model: &SkillsModel) -> &Skills {
    match &model.view {
        View::Shown(skills) => skills,
        View::Hidden => panic!("expected the panel, got a hidden view"),
    }
}

/// The keys as (letter, next, max).
fn keys(skills: &Skills) -> Vec<(char, bool, bool)> {
    skills
        .keys
        .iter()
        .map(|key| (key.key, key.next, key.max))
        .collect()
}

#[test]
fn skills_resolve_fiddle_sticks_against_the_canonical_champion_table() {
    let table = table_of(json!({ "9": { "slug": "Fiddlesticks", "name": "Fiddlesticks" } }));
    let mut prefs = seeded_prefs();
    prefs.insert(
        "skillOrder_v1".into(),
        json!({ "9": { "order": AHRI_ORDER, "context": rift() } }).to_string(),
    );
    let state = play(
        "ingame-early",
        prefs,
        |live| live["champion"] = json!("FiddleSticks"),
        Duration::ZERO,
    );
    let model = SkillsModel::build(
        state.live().map(|live| live.value.raw.as_ref()),
        Some(&table),
        state.prefs(),
    );
    assert!(matches!(shown(&model).line, Line::Next { key: 'Q', .. }));
}

#[test]
fn free_ultimate_ranks_do_not_skip_missing_basic_skills() {
    for r in [1, 2, 3] {
        let state = play(
            "ingame-early",
            seeded_prefs(),
            |live| {
                live["abilities"] = json!({ "Q": 1, "W": 0, "E": 0, "R": r });
            },
            Duration::ZERO,
        );
        assert!(matches!(
            shown(&model_in(&state)).line,
            Line::Next { key: 'W', .. }
        ));
    }
}

#[test]
fn a_deviation_names_the_earliest_missing_entry_even_at_eighteen_points() {
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| {
            live["abilities"] = json!({ "Q": 4, "W": 6, "E": 5, "R": 3 });
        },
        Duration::ZERO,
    );
    assert!(matches!(
        shown(&model_in(&state)).line,
        Line::Next { key: 'Q', .. }
    ));
}

#[test]
fn following_the_order_keeps_the_next_skill_at_every_level() {
    let mut points = json!({ "Q": 0, "W": 0, "E": 0, "R": 0 });
    for (spent, next) in AHRI_ORDER.iter().enumerate() {
        let state = play(
            "ingame-early",
            seeded_prefs(),
            |live| {
                live["level"] = json!(spent + 1);
                live["abilities"] = points.clone();
            },
            Duration::ZERO,
        );
        assert!(
            matches!(shown(&model_in(&state)).line, Line::Next { key, .. } if key.to_string() == *next),
            "level {}",
            spent + 1
        );
        points[*next] = json!(points[*next].as_u64().expect("rank") + 1);
    }
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| live["abilities"] = points,
        Duration::ZERO,
    );
    assert!(matches!(shown(&model_in(&state)).line, Line::Maxed(_)));
}

#[tokio::test]
async fn missing_champions_retry_on_live_after_failure_and_stop_after_success() {
    let (sync, host, clock) = meta_failed_once().await;
    host.meta_answers(Ok(ahri_meta()));
    clock.advance(REVALIDATE_BACKOFF - Duration::from_secs(1));
    assert!(sync.on_live(true).is_none());
    clock.advance(Duration::from_secs(1));
    assert!(sync.on_live(false).is_none(), "no retry outside a game");
    let ticket = sync
        .on_live(true)
        .expect("missing champions must retry without another locale event");
    assert!(
        sync.on_live(true).is_none(),
        "only one request may be in flight"
    );
    sync.load(&ticket).await.expect("retry succeeds");
    assert_eq!(host.asked("get_static_meta"), 2);
    assert_eq!(host.asked("get_item_db"), 1);
    let model = SkillsModel::build(
        scenario("ingame-early")
            .live()
            .map(|live| live.value.raw.as_ref()),
        sync.catalog().champions().as_deref(),
        &PrefStore::with_snapshot("overlay", seeded_prefs()),
    );
    assert!(matches!(shown(&model).line, Line::Next { key: 'Q', .. }));
    clock.advance(REVALIDATE_BACKOFF * 2);
    assert!(
        sync.on_live(true).is_none(),
        "loaded champions stop retries"
    );
}

#[test]
fn missing_champions_retry_policy_uses_completion_time_and_resets_for_locale() {
    use companion_core::item_status::ManifestNews;
    let catalog = ItemCatalog::new();
    catalog.manifest_told(
        ManifestNews {
            version: Some("16.24.1".into()),
            previous: None,
            stale: false,
            recheck_after_ms: None,
        },
        Duration::ZERO,
    );
    let first = catalog
        .request(Some("en_US".into()), Duration::ZERO)
        .expect("initial request");
    catalog
        .claim_champions(&first)
        .expect("claim")
        .finish(Err("down".into()), Duration::from_secs(10))
        .expect_err("failed");
    for ended in [10, 70, 130, 190] {
        assert!(catalog.retry(Duration::from_secs(ended + 59)).is_none());
        let ticket = catalog
            .retry(Duration::from_secs(ended + 60))
            .expect("bounded retry after each failure");
        assert!(catalog.retry(Duration::from_secs(ended + 60)).is_none());
        catalog
            .claim_champions(&ticket)
            .expect("champion retry claim")
            .finish(Err("down".into()), Duration::from_secs(ended + 60))
            .expect_err("failed again");
    }
    let new_locale = catalog
        .request(Some("de_DE".into()), Duration::from_secs(251))
        .expect("locale resets the failed key");
    assert!(catalog.claim_champions(&new_locale).is_some());
}

#[test]
fn the_next_skill_is_the_earliest_unmet_entry_of_the_order() {
    // ingame-early has ranks Q2 W2 E1 R1 and follows its order, so the first
    // six entries are met and the seventh, a Q, is next. Nothing is at its
    // cap yet.
    let model = model_of(&scenario("ingame-early"), Lang::En);
    let skills = shown(&model);
    assert_eq!(
        keys(skills),
        vec![
            ('Q', true, false),
            ('W', false, false),
            ('E', false, false),
            ('R', false, false)
        ]
    );
    assert_eq!(skills.title, "Skill order");
    assert_eq!(
        skills.line,
        Line::Next {
            label: "Next: ".to_owned(),
            key: 'Q'
        }
    );
}

#[test]
fn a_skill_at_its_rank_cap_is_marked_and_the_next_one_still_named() {
    // Q and R are capped; E is the earliest missing entry despite surplus W ranks.
    let model = model_of(&scenario("ingame-gold-short"), Lang::En);
    assert_eq!(
        keys(shown(&model)),
        vec![
            ('Q', false, true),
            ('W', false, false),
            ('E', true, false),
            ('R', false, true)
        ]
    );
}

#[test]
fn spending_every_point_names_no_next_skill() {
    // overlay.js:648-649, :681-683 — at 18 points the order is used up.
    for name in ["ingame-mid", "ingame-late", "ingame-full-build"] {
        let model = model_of(&scenario(name), Lang::En);
        let skills = shown(&model);
        assert_eq!(
            keys(skills),
            vec![
                ('Q', false, true),
                ('W', false, true),
                ('E', false, true),
                ('R', false, true)
            ],
            "{name}"
        );
        assert_eq!(skills.line, Line::Maxed("All skills maxed".to_owned()));
    }
}

#[test]
fn a_new_recommendation_changes_the_next_skill_at_identical_points() {
    // ui/tests/overlay-skills.test.mjs — the same ability levels under the
    // order [Q, W, E], then [W, Q, E], then [E, W, Q]: the lit key follows the
    // order, with no level-up in between.
    let mut state = scenario("ingame-early");
    let live = json!({
        "inGame": true, "mode": "RIFT", "gameMode": "CLASSIC", "queueId": 420, "mapId": 11,
        "championId": 103, "champion": "Akali",
        "abilities": { "Q": 0, "W": 0, "E": 0, "R": 0 },
    });
    state.apply(&event(EventName::Live, live), Duration::ZERO);
    let akali = json!({ "84": { "order": ["Q", "W", "E"], "context": rift() } });
    let table = table_of(json!({ "84": { "slug": "Akali", "name": "Akali" } }));
    let next_after = |state: &mut OverlayState, order: Value| {
        let mut saved = akali.clone();
        saved["84"]["order"] = order;
        state
            .prefs_mut()
            .set_item("skillOrder_v1", &saved.to_string());
        let model = SkillsModel::build(
            state.live().map(|live| live.value.raw.as_ref()),
            Some(&table),
            state.prefs(),
        );
        match &shown(&model).line {
            Line::Next { key, .. } => *key,
            Line::Maxed(_) => panic!("no points are spent"),
        }
    };
    assert_eq!(next_after(&mut state, json!(["Q", "W", "E"])), 'Q');
    assert_eq!(next_after(&mut state, json!(["W", "Q", "E"])), 'W');
    assert_eq!(next_after(&mut state, json!(["E", "W", "Q"])), 'E');
}

#[test]
fn without_a_saved_order_the_panel_is_empty() {
    // overlay.js:640 — `!so`: nothing is guessed. The empty state.
    let mut prefs = seeded_prefs();
    prefs.remove("skillOrder_v1");
    let state = play("ingame-early", prefs, |_| {}, Duration::ZERO);
    assert_eq!(model_in(&state).view, View::Hidden);

    // An order that is saved but empty is no order either.
    let empty = with_pref(
        scenario("ingame-early"),
        "skillOrder_v1",
        &json!({ "103": { "order": [], "context": rift() } }).to_string(),
    );
    assert_eq!(model_in(&empty).view, View::Hidden);
}

#[test]
fn the_order_of_another_champion_is_not_used() {
    // shared.js:1048 — the entry is keyed by the champion id. The saved map
    // only knows Ahri, and the game is Jinx's.
    let only_ahri = json!({ "103": { "order": AHRI_ORDER, "context": rift() } }).to_string();
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| {
            live["champion"] = json!("Jinx");
            live["championId"] = json!(222);
        },
        Duration::ZERO,
    );
    assert!(matches!(model_in(&state).view, View::Shown(_)));
    let state = with_pref(state, "skillOrder_v1", &only_ahri);
    assert_eq!(model_in(&state).view, View::Hidden);
}

#[test]
fn each_champion_reads_its_own_order() {
    // Jinx's seventh entry is a W, Ahri's a Q: the two differ at six points.
    let jinx = play(
        "ingame-early",
        seeded_prefs(),
        |live| {
            live["champion"] = json!("Jinx");
            live["championId"] = json!(222);
        },
        Duration::ZERO,
    );
    assert_eq!(
        keys(shown(&model_in(&jinx))),
        vec![
            ('Q', false, false),
            ('W', true, false),
            ('E', false, false),
            ('R', false, false)
        ]
    );
}

#[test]
fn the_champion_is_found_by_name_or_slug() {
    // shared.js:1032 champId — `Kai'Sa` is the name and `Kaisa` the slug of one
    // champion, and both normalize to the same key.
    for champion in ["Kai'Sa", "Kaisa", "kai sa"] {
        let state = play(
            "ingame-early",
            {
                let mut prefs = seeded_prefs();
                prefs.insert(
                    "skillOrder_v1".to_owned(),
                    json!({ "145": { "order": AHRI_ORDER, "context": rift() } }).to_string(),
                );
                prefs
            },
            |live| live["champion"] = json!(champion),
            Duration::ZERO,
        );
        assert!(
            matches!(model_in(&state).view, View::Shown(_)),
            "{champion} is a champion of the table"
        );
    }
}

#[test]
fn without_a_champion_table_the_panel_is_empty() {
    // overlay.js:638 — `LolData.champs` is null until the metadata is loaded.
    let state = scenario("ingame-early");
    let model = SkillsModel::build(
        state.live().map(|live| live.value.raw.as_ref()),
        None,
        state.prefs(),
    );
    assert_eq!(model.view, View::Hidden);
}

#[test]
fn outside_a_game_the_panel_is_empty() {
    // overlay.js:638-640 — `!p.inGame`, and no payload at all.
    assert_eq!(
        model_in(&scenario("overlay-hidden")).view,
        View::Hidden,
        "a payload outside a game"
    );
    assert_eq!(model_in(&OverlayState::new()).view, View::Hidden);
}

#[test]
fn an_order_saved_for_another_mode_is_not_used() {
    // shared.js:1052 — the saved context has to be the running game's: this
    // Mayhem game must not show an order saved for the Rift.
    let state = scenario("ingame-aram-mayhem");
    assert_eq!(model_in(&state).view, View::Hidden);
    let mayhem = json!({
        "mode": "MAYHEM", "queueId": 2400, "gameMode": "KIWI", "modeVariant": null, "mapId": 12,
    });
    let state = with_pref(state, "skillOrder_v1", &saved_orders(&mayhem));
    assert!(matches!(model_in(&state).view, View::Shown(_)));
}

#[test]
fn an_order_without_a_variant_key_does_not_match_a_game_without_variant() {
    // shared.js:1052 — `undefined !== null`. The main window always writes
    // `modeVariant: null`; an entry that lacks the key is another entry.
    let state = with_pref(
        scenario("ingame-early"),
        "skillOrder_v1",
        &saved_orders(&json!({ "mode": "RIFT", "queueId": 420 })),
    );
    assert_eq!(model_in(&state).view, View::Hidden);
    // The explicit null of the producer survives and matches.
    assert!(matches!(
        model_in(&scenario("ingame-early")).view,
        View::Shown(_)
    ));
}

#[test]
fn a_gap_in_the_order_hides_the_panel() {
    // overlay.js:651-657 — "Invalid or empty entry (gap in the order): do not
    // guess, hide the panel". The JS test lets "" through; the model does not.
    let mut order: Vec<&str> = AHRI_ORDER.to_vec();
    order[3] = "";
    let state = with_pref(
        scenario("ingame-early"),
        "skillOrder_v1",
        &json!({ "103": { "order": order, "context": rift() } }).to_string(),
    );
    assert_eq!(model_in(&state).view, View::Hidden);
    // A gap further on matters once the points reach it, and not before.
    let mut later: Vec<&str> = AHRI_ORDER.to_vec();
    later[10] = "";
    let state = with_pref(
        scenario("ingame-early"),
        "skillOrder_v1",
        &json!({ "103": { "order": later, "context": rift() } }).to_string(),
    );
    assert!(matches!(model_in(&state).view, View::Shown(_)));
}

#[test]
fn the_client_locale_is_not_the_ui_language() {
    // ui/i18n.js:22 — without a valid `uiLang_v1` the texts are English,
    // whatever the game client reports.
    let mut german_client = scenario("ingame-early");
    german_client.apply(
        &event(EventName::Locale, json!({ "locale": "de_DE" })),
        Duration::ZERO,
    );
    assert_eq!(shown(&model_in(&german_client)).title, "Skill order");
}

#[test]
fn an_invalid_stored_ui_language_reads_as_english() {
    for stored in ["xx", "de_DE", "DE", "", " de"] {
        let state = with_pref(scenario("ingame-early"), "uiLang_v1", stored);
        assert_eq!(
            shown(&model_in(&state)).title,
            "Skill order",
            "{stored:?} is no language code"
        );
    }
}

#[test]
fn the_texts_follow_the_ui_language() {
    // overlay.js:667, :682, :686 — `I18N.t` of the three keys.
    let next = model_of(&scenario("ingame-early"), Lang::De);
    let skills = shown(&next);
    assert_eq!(skills.title, "Skill-Reihenfolge");
    assert_eq!(
        skills.line,
        Line::Next {
            label: "Als Nächstes: ".to_owned(),
            key: 'Q'
        }
    );
    let maxed = model_of(&scenario("ingame-late"), Lang::Ko);
    assert_eq!(
        shown(&maxed).line,
        Line::Maxed("모든 스킬 최대 레벨".to_owned())
    );
}

#[test]
fn a_language_switch_shows_at_the_next_frame_without_a_level_up() {
    // The JS keeps the box it built while the points and the order stay the
    // same, so a switch made in the main window stays unseen until the next
    // level-up; the model draws from the current language.
    let english = scenario("ingame-early");
    assert_eq!(shown(&model_in(&english)).title, "Skill order");
    let german = with_pref(english, "uiLang_v1", "de");
    assert_eq!(shown(&model_in(&german)).title, "Skill-Reihenfolge");
}

#[test]
fn the_plate_follows_the_opacity_slider() {
    // overlay.js:74 — the same `--ov-plate` colours every `.opanel`.
    assert_eq!(
        model_in(&scenario("ingame-early")).opacity_percent,
        companion_overlay::app::DEFAULT_OPACITY_PERCENT
    );
    let state = with_pref(scenario("ingame-early"), "overlayOpacity_v1", "80");
    assert_eq!(model_in(&state).opacity_percent, 80.0);
}

fn install_test_fonts(ctx: &egui::Context) {
    let dir = repo_root().join("crates/companion-app/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    hangul_font::install_fonts(ctx, regular, bold);
}

fn panel_harness(model: SkillsModel) -> Harness<'static> {
    let theme = Theme::overlay();
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(260.0, 140.0))
        .build_ui(move |ui| {
            if !fonts_ready {
                install_test_fonts(ui.ctx());
                fonts_ready = true;
            }
            theme.apply(ui.ctx());
            let ctx = PanelCtx {
                theme: &theme,
                language: "en",
                scale: 1.0,
            };
            skills::paint(ui, &model, &ctx);
        });
    harness.run();
    harness
}

/// Whether the key's node is the lit one (`.next`) and whether it is dimmed
/// (`.max`): the toggled and the disabled state of its node.
fn key_state<S>(harness: &Harness<'_, S>, letter: &str) -> (bool, bool) {
    let node = harness.get_by_label(letter);
    let lit = node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True);
    (lit, node.accesskit_node().is_disabled())
}

#[test]
fn the_panel_paints_title_keys_and_the_line() {
    let harness = panel_harness(model_of(&scenario("ingame-early"), Lang::En));
    harness.get_by_label("Skill order");
    harness.get_by_label("Next: Q");
    let rects: Vec<egui::Rect> = ["Q", "W", "E", "R"]
        .iter()
        .map(|letter| harness.get_by_label(letter).rect())
        .collect();
    for rect in &rects {
        assert_eq!(rect.size(), egui::vec2(24.0, 22.0), "22x20 plus its border");
    }
    for pair in rects.windows(2) {
        assert!(
            (pair[1].left() - pair[0].right() - 5.0).abs() < 0.01,
            "the keys sit 5 px apart"
        );
        assert_eq!(pair[0].top(), pair[1].top(), "one row");
    }
    let title = harness.get_by_label("Skill order").rect();
    let line = harness.get_by_label("Next: Q").rect();
    assert!(
        title.bottom() < rects[0].top(),
        "the title is above the keys"
    );
    assert!(rects[0].bottom() < line.top(), "the line is below the keys");
}

#[test]
fn only_the_next_key_is_lit() {
    let harness = panel_harness(model_of(&scenario("ingame-early"), Lang::En));
    assert_eq!(key_state(&harness, "Q"), (true, false));
    for letter in ["W", "E", "R"] {
        assert_eq!(key_state(&harness, letter), (false, false), "{letter}");
    }
}

#[test]
fn keys_at_their_cap_are_dimmed() {
    let harness = panel_harness(model_of(&scenario("ingame-gold-short"), Lang::En));
    assert_eq!(key_state(&harness, "Q"), (false, true));
    assert_eq!(key_state(&harness, "W"), (false, false));
    assert_eq!(key_state(&harness, "E"), (true, false));
    assert_eq!(key_state(&harness, "R"), (false, true));
    harness.get_by_label("Next: E");
}

#[test]
fn a_maxed_panel_names_no_skill() {
    let harness = panel_harness(model_of(&scenario("ingame-late"), Lang::En));
    harness.get_by_label("All skills maxed");
    for letter in ["Q", "W", "E", "R"] {
        assert_eq!(key_state(&harness, letter), (false, true), "{letter}");
    }
    assert!(harness.query_by_label_contains("Next").is_none());
}

#[test]
fn a_hidden_panel_paints_nothing() {
    let mut prefs = seeded_prefs();
    prefs.remove("skillOrder_v1");
    let without_order = play("ingame-early", prefs, |_| {}, Duration::ZERO);
    for (name, state) in [
        ("no saved order", without_order),
        ("not in a game", scenario("overlay-hidden")),
    ] {
        let harness = panel_harness(model_in(&state));
        assert!(
            harness.query_by_label("Skill order").is_none(),
            "{name}: no title"
        );
        assert!(harness.query_by_label("Q").is_none(), "{name}: no keys");
        assert!(
            harness.query_by_label_contains("Next").is_none(),
            "{name}: no line"
        );
    }
}

#[test]
fn the_texts_of_the_panel_follow_the_language() {
    let harness = panel_harness(model_of(&scenario("ingame-early"), Lang::De));
    harness.get_by_label("Skill-Reihenfolge");
    harness.get_by_label("Als Nächstes: Q");
}

#[test]
fn the_panel_paints_its_korean_texts() {
    // The Hangul title, line and "all skills maxed" reach a face behind the
    // plate's monospace instead of a missing glyph.
    let model = model_of(&scenario("ingame-early"), Lang::Ko);
    let (title, line) = {
        let skills = shown(&model);
        let Line::Next { label, key } = &skills.line else {
            panic!("an early game names the next key");
        };
        (skills.title.clone(), format!("{label}{key}"))
    };
    assert_ne!(title, "Skill order", "the title is Korean");
    let harness = panel_harness(model);
    harness.get_by_label(&title);
    harness.get_by_label(&line);

    let harness = panel_harness(model_of(&scenario("ingame-late"), Lang::Ko));
    harness.get_by_label("모든 스킬 최대 레벨");
}

fn snapshot(name: &str, model: SkillsModel) {
    let mut harness = panel_harness(model);
    harness.fit_contents();
    harness.snapshot(name);
}

#[test]
fn snapshot_ingame_early() {
    snapshot(
        "skills_ingame-early",
        model_of(&scenario("ingame-early"), Lang::En),
    );
}

#[test]
fn snapshot_ingame_gold_short() {
    snapshot(
        "skills_ingame-gold-short",
        model_of(&scenario("ingame-gold-short"), Lang::En),
    );
}

#[test]
fn snapshot_maxed() {
    snapshot("skills_maxed", model_of(&scenario("ingame-late"), Lang::En));
}

#[test]
fn snapshot_german() {
    snapshot(
        "skills_ingame-early-de",
        model_of(&scenario("ingame-early"), Lang::De),
    );
}

/// The declarations of the first rule whose selector line starts with
/// `selector`, up to the closing brace.
fn rule(html: &str, selector: &str) -> String {
    let start = html
        .find(&format!("{selector} {{"))
        .unwrap_or_else(|| panic!("rule {selector} is missing"));
    let body = &html[start..];
    body[..body.find('}').expect("rule ends")].to_owned()
}

/// The value of `property` in the rule, up to the semicolon.
fn declared(rule: &str, property: &str) -> String {
    let (_, body) = rule.split_once('{').expect("a rule has a body");
    body.split(';')
        .filter_map(|declaration| declaration.split_once(':'))
        .find(|(name, _)| name.trim() == property)
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_else(|| panic!("`{property}` is not declared in {rule}"))
}

#[test]
fn the_panel_colours_are_the_computed_styles_of_the_overlay_document() {
    let colors = skills::Colors::css();
    let checks = [
        ("skills.title", colors.title),
        ("skills.title_rule", colors.title_rule),
        ("skills.key_border", colors.key_border),
        ("skills.key", colors.key),
        ("skills.next_border", colors.next_border),
        ("skills.next", colors.next),
        ("skills.line", colors.line),
        ("skills.line_key", colors.line_key),
        ("skills.border", colors.border),
    ];
    for (key, expected) in checks {
        assert_eq!(
            expected,
            common::overlay_element(key),
            "{key} differs from the computed overlay document"
        );
    }
    // The rules of the deleted `ui/overlay.html`, frozen by Ticket 63.
    let html = std::fs::read_to_string(
        repo_root().join("crates/companion-overlay/tests/fixtures/legacy-overlay.css"),
    )
    .expect("the frozen overlay rules");
    let plate = rule(&html, "#panel, #timers, .opanel");
    assert!(plate.contains("padding: 7px 9px"));
    assert_eq!(skills::PLATE_PADDING, egui::vec2(9.0, 7.0));
}

#[test]
fn the_panel_measures_match_overlay_html() {
    // The rules of the deleted `ui/overlay.html`, frozen by Ticket 63.
    let html = std::fs::read_to_string(
        repo_root().join("crates/companion-overlay/tests/fixtures/legacy-overlay.css"),
    )
    .expect("the frozen overlay rules");
    let key = rule(&html, ".sk-key");
    assert_eq!(declared(&key, "width"), "22px");
    assert_eq!(declared(&key, "height"), "20px");
    assert_eq!(declared(&key, "font-size"), "11px");
    assert_eq!(declared(&rule(&html, ".sk-keys"), "gap"), "5px");
    assert_eq!(declared(&rule(&html, ".sk-key.max"), "opacity"), "0.4");
    let line = rule(&html, ".sk-next");
    assert_eq!(declared(&line, "margin-top"), "5px");
    assert_eq!(declared(&line, "font-size"), "10px");
    let title = rule(&html, ".op-title");
    assert_eq!(declared(&title, "font-size"), "10px");
    assert_eq!(declared(&title, "letter-spacing"), "0.08em");
    assert_eq!(declared(&title, "text-transform"), "uppercase");
    assert_eq!(declared(&title, "margin"), "0 0 6px");
    assert_eq!(declared(&title, "padding-bottom"), "5px");
}

/// Records the storage writes the shell hands to its host.
#[derive(Default)]
struct RecordingShell {
    writes: Mutex<Vec<Mutation>>,
}

impl Shell for RecordingShell {
    fn save_panel_pos(&self, mutation: Mutation) {
        self.writes.lock().expect("recording mutex").push(mutation);
    }

    fn finish_move_mode(&self) {}
}

struct ShellRig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    shell: Arc<RecordingShell>,
    catalog: ItemCatalog,
}

fn shell_rig_with(state: OverlayState, table: Option<ChampionTable>) -> ShellRig {
    let catalog = ItemCatalog::new();
    if let Some(table) = table {
        catalog.set_champions(table);
    }
    shell_rig_on(state, catalog)
}

fn shell_rig_on(state: OverlayState, catalog: ItemCatalog) -> ShellRig {
    let mut state = state;
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    let shared = Arc::new(Mutex::new(state.clone()));
    let shell = Arc::new(RecordingShell::default());
    let app = OverlayApp::new(state, true)
        .with_shared(Arc::clone(&shared))
        .with_shell(Arc::clone(&shell) as Arc<dyn Shell>)
        .with_catalog(catalog.clone());
    // The eframe variant hands the app the whole window as its Ui, like the
    // real shell gets it. 50 ms frames, as in the next-buy shell tests.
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
        shell,
        catalog,
    }
}

fn shell_rig(state: OverlayState) -> ShellRig {
    shell_rig_with(state, Some(champion_table()))
}

#[test]
fn the_shell_paints_the_panel_for_a_game_with_a_saved_order() {
    let mut rig = shell_rig(scenario("ingame-early"));
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Skill order");
    rig.harness.get_by_label("Next: Q");
}

#[test]
fn the_shell_draws_nothing_without_a_saved_order() {
    let mut prefs = seeded_prefs();
    prefs.remove("skillOrder_v1");
    let mut rig = shell_rig(play("ingame-early", prefs, |_| {}, Duration::ZERO));
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("Skill order").is_none());
    assert!(rig.harness.query_by_label("Q").is_none());
}

#[test]
fn the_shell_follows_a_saved_order_that_arrives_later() {
    // `app-storage-changed` for `skillOrder_v1` redraws at once
    // (overlay.js:782); here the next frame reads the store.
    let mut prefs = seeded_prefs();
    prefs.remove("skillOrder_v1");
    let mut rig = shell_rig(play("ingame-early", prefs, |_| {}, Duration::ZERO));
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("Skill order").is_none());
    rig.shared.lock().expect("state").apply(
        &event(
            EventName::AppStorageChanged,
            json!({ "key": "skillOrder_v1", "value": saved_orders(&rift()), "sourceId": "main" }),
        ),
        Duration::from_millis(100),
    );
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Next: Q");
}

#[test]
fn a_storage_event_alone_moves_the_lit_key_at_unchanged_points() {
    // overlay-skills.test.mjs, third step: no skill points spent, the same
    // `live` payload since the first frame, and a new recommendation that
    // only the store's `app-storage-changed` brings. The JS redraws on that
    // event without waiting for a tick; so does the frame that reads the store.
    let no_points = |live: &mut Value| {
        live["abilities"] = json!({ "Q": 0, "W": 0, "E": 0, "R": 0, "level": 1 });
    };
    let mut rig = shell_rig(play(
        "ingame-early",
        seeded_prefs(),
        no_points,
        Duration::ZERO,
    ));
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Next: Q");
    assert_eq!(key_state(&rig.harness, "Q"), (true, false));

    let reordered = json!({ "103": { "order": ["E", "W", "Q"], "context": rift() } }).to_string();
    rig.shared.lock().expect("state").apply(
        &event(
            EventName::AppStorageChanged,
            json!({ "key": "skillOrder_v1", "value": reordered, "sourceId": "main" }),
        ),
        Duration::from_millis(100),
    );
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Next: E");
    assert_eq!(key_state(&rig.harness, "E"), (true, false));
    assert_eq!(key_state(&rig.harness, "Q"), (false, false));
}

#[test]
fn the_shell_waits_for_the_champion_table() {
    // overlay.js:638 — the panel stays empty until the host has answered.
    let mut rig = shell_rig_with(scenario("ingame-early"), None);
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("Skill order").is_none());
    rig.catalog.set_champions(champion_table());
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Skill order");
}

/// The host as the loader sees it: one reply per command and locale ("" for
/// none), the way `get_item_db` and `get_static_meta` answer.
struct Host {
    items: Result<Value, String>,
    meta: BTreeMap<String, Result<Value, String>>,
}

impl Host {
    fn answering(items: Result<Value, String>, meta: Result<Value, String>) -> Arc<Self> {
        Arc::new(Self {
            items,
            meta: BTreeMap::from([(String::new(), meta)]),
        })
    }
}

impl WriteHost for Host {
    fn invoke(
        &self,
        command: &'static str,
        args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
        let locale = args["locale"].as_str().unwrap_or("");
        let reply = match command {
            "get_data_dragon_version" => manifest_like(&self.items),
            "get_item_db" => self.items.clone(),
            "get_static_meta" => self
                .meta
                .get(locale)
                .cloned()
                .unwrap_or_else(|| Err(format!("no meta for {locale:?}"))),
            other => Err(format!("unexpected command {other}")),
        };
        Box::pin(async move { reply })
    }
}

fn meta_reply(champions: Value) -> Value {
    json!({ "version": "16.18.1", "champions": champions, "runes": {}, "spells": {} })
}

/// What the host serves for the champions of `champion_table`.
fn ahri_meta() -> Value {
    meta_reply(json!({ "103": { "slug": "Ahri", "name": "Ahri" } }))
}

/// The catalog after the shell's first load against `host`.
async fn loaded_from(host: Arc<Host>) -> ItemCatalog {
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    let _ = sync.follow(None).await;
    sync.catalog().clone()
}

#[tokio::test]
async fn the_panel_does_not_wait_for_the_item_table() {
    // ui/shared.js:253-256 loads the items and the champion metadata on their
    // own, and overlay.js:638-640 needs only the metadata. A table that did not
    // load or came back empty keeps next buy waiting, not this panel.
    for items in [
        Err("host busy".to_owned()),
        Ok(json!({})),
        Ok(json!("not a table")),
    ] {
        let catalog = loaded_from(Host::answering(items.clone(), Ok(ahri_meta()))).await;
        assert!(catalog.get().is_none(), "{items:?}: no item table");
        assert_eq!(catalog.status(), CatalogStatus::Unavailable);

        let mut rig = shell_rig_on(scenario("ingame-early"), catalog);
        rig.harness.run_steps(2);
        rig.harness.get_by_label("Skill order");
        rig.harness.get_by_label("Next: Q");
    }
}

#[tokio::test]
async fn a_failing_champion_table_keeps_the_panel_empty_and_the_item_table_in_place() {
    let catalog = loaded_from(Host::answering(
        Ok(preview_items()),
        Err("meta unavailable".to_owned()),
    ))
    .await;
    assert!(catalog.get().is_some(), "the item table stands on its own");

    let mut rig = shell_rig_on(scenario("ingame-early"), catalog);
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("Skill order").is_none());
}

#[tokio::test]
async fn next_buy_still_takes_its_champion_slugs_from_the_meta() {
    // shared.js:706-708 — `requiredChampion` is compared with the slug of the
    // champion in the table `get_static_meta` filled.
    let mut items = preview_items();
    items["3089"]["requiredChampion"] = json!("Ahri");
    let catalog = loaded_from(Host::answering(Ok(items), Ok(ahri_meta()))).await;
    let db = catalog.get().expect("both parts answered");

    let live = |id: i64, champion: &str| {
        json!({
            "inGame": true, "mode": "RIFT", "gameMode": "CLASSIC", "queueId": 420, "mapId": 11,
            "championId": id, "champion": champion, "gold": 900, "items": [], "gameTime": 360,
        })
    };
    let builds = PrefStore::with_snapshot(
        "overlay",
        [(
            "builds_v2",
            json!({
                "default": { "builds": [{ "name": "x", "items": [3089], "off": [] }], "active": 0 },
                "perChamp": {},
            })
            .to_string(),
        )],
    );
    match NextBuyModel::build(Some(&live(103, "Ahri")), Some(&db), &builds).view {
        NextBuyView::Rows { target, .. } => assert_eq!(target.name, "Rabadon's Deathcap"),
        other => panic!("Ahri may buy her item, got {other:?}"),
    }
    assert!(matches!(
        NextBuyModel::build(Some(&live(222, "Jinx")), Some(&db), &builds).view,
        NextBuyView::Note(_)
    ));

    let mut rig = shell_rig_on(scenario("ingame-early"), catalog);
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Skill order");
}

/// A host whose `get_static_meta` names Ahri differently per locale, so the
/// table in use shows which answer installed.
fn host_with_two_locales() -> Arc<Host> {
    Arc::new(Host {
        items: Ok(preview_items()),
        meta: BTreeMap::from([
            (
                "de_DE".to_owned(),
                Ok(meta_reply(
                    json!({ "103": { "slug": "Ahri", "name": "Ahrie" } }),
                )),
            ),
            ("en_US".to_owned(), Ok(ahri_meta())),
        ]),
    })
}

#[tokio::test]
async fn an_outdated_answer_installs_no_champions() {
    // The slow answer for the old locale arrives after the answer of the newest
    // request. It must not put its champions back, whatever else it brought.
    let sync = CatalogSync::new(ItemCatalog::new(), host_with_two_locales());
    let old = sync.request(Some("de_DE".to_owned())).expect("loads");
    let new = sync.request(Some("en_US".to_owned())).expect("loads");
    assert!(sync.load(&new).await.is_ok());
    assert_eq!(sync.load(&old).await, Ok(Followed::Outdated));
    let champions = sync.catalog().champions().expect("the newest table");
    assert_eq!(champions.champion_id("Ahri"), Some(103));
    assert_eq!(champions.champion_id("Ahrie"), None, "not the German name");
}

#[tokio::test]
async fn the_newest_answer_replaces_the_champions() {
    let sync = CatalogSync::new(ItemCatalog::new(), host_with_two_locales());
    assert!(sync.follow(Some("en_US".to_owned())).await.is_ok());
    assert!(sync.follow(Some("de_DE".to_owned())).await.is_ok());
    let champions = sync.catalog().champions().expect("a table");
    assert_eq!(champions.champion_id("Ahrie"), Some(103));
}

#[tokio::test]
async fn a_failed_reload_keeps_the_champions_in_use() {
    // No meta answer for de_DE: the items install, the champions of the
    // earlier load stay, as `LolData.champs` does when a fetch fails.
    let host = Arc::new(Host {
        items: Ok(preview_items()),
        meta: BTreeMap::from([("en_US".to_owned(), Ok(ahri_meta()))]),
    });
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    assert!(sync.follow(Some("en_US".to_owned())).await.is_ok());
    assert!(matches!(
        sync.follow(Some("de_DE".to_owned())).await,
        Ok(Followed::Installed {
            meta_error: Some(_)
        })
    ));
    let champions = sync.catalog().champions().expect("the earlier table");
    assert_eq!(champions.champion_id("Ahri"), Some(103));
}

/// A host the test steers between loads: either reply can change, and either
/// can be held back until the test lets it go.
struct ScriptedHost {
    items: Mutex<Result<Value, String>>,
    meta: Mutex<Result<Value, String>>,
    items_gate: Mutex<Option<Arc<Notify>>>,
    meta_gate: Mutex<Option<Arc<Notify>>>,
    calls: Mutex<Vec<&'static str>>,
}

impl ScriptedHost {
    fn new(items: Result<Value, String>, meta: Result<Value, String>) -> Arc<Self> {
        Arc::new(Self {
            items: Mutex::new(items),
            meta: Mutex::new(meta),
            items_gate: Mutex::new(None),
            meta_gate: Mutex::new(None),
            calls: Mutex::new(Vec::new()),
        })
    }

    /// The next `get_item_db` answers once the returned gate opens.
    fn holds_items(&self) -> Arc<Notify> {
        let gate = Arc::new(Notify::new());
        *self.items_gate.lock().expect("gate") = Some(Arc::clone(&gate));
        gate
    }

    fn holds_meta(&self) -> Arc<Notify> {
        let gate = Arc::new(Notify::new());
        *self.meta_gate.lock().expect("gate") = Some(Arc::clone(&gate));
        gate
    }

    fn meta_answers(&self, meta: Result<Value, String>) {
        *self.meta.lock().expect("meta") = meta;
    }

    fn items_answer(&self, items: Result<Value, String>) {
        *self.items.lock().expect("items") = items;
    }

    fn asked(&self, command: &str) -> usize {
        self.calls
            .lock()
            .expect("calls")
            .iter()
            .filter(|asked| **asked == command)
            .count()
    }
}

impl WriteHost for ScriptedHost {
    fn invoke(
        &self,
        command: &'static str,
        _args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
        if command != "get_data_dragon_version" {
            self.calls.lock().expect("calls").push(command);
        }
        let (reply, gate) = match command {
            "get_data_dragon_version" => (manifest_like(&self.items.lock().expect("items")), None),
            "get_item_db" => (
                self.items.lock().expect("items").clone(),
                self.items_gate.lock().expect("gate").take(),
            ),
            "get_static_meta" => (
                self.meta.lock().expect("meta").clone(),
                self.meta_gate.lock().expect("gate").take(),
            ),
            other => (Err(format!("unexpected command {other}")), None),
        };
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.notified().await;
            }
            reply
        })
    }
}

struct TestClock(Mutex<Duration>);

impl TestClock {
    fn at(start: Duration) -> Arc<Self> {
        Arc::new(Self(Mutex::new(start)))
    }

    fn advance(&self, by: Duration) {
        *self.0.lock().expect("clock") += by;
    }
}

impl Clock for TestClock {
    fn now(&self) -> Duration {
        *self.0.lock().expect("clock")
    }
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{what}");
}

/// The item table with Rabadon's bound to Ahri, which only the slugs of the
/// champion table can tell from another champion's game.
fn items_bound_to_ahri() -> Value {
    let mut items = preview_items();
    items["3089"]["requiredChampion"] = json!("Ahri");
    items
}

/// Whether next buy names Rabadon's (the saved build) as the target in a game
/// of `champion`; it shows a note when the item is not legal for that champion.
fn ahri_item_is_the_target(db: &ItemDb, id: i64, champion: &str) -> bool {
    let live = json!({
        "inGame": true, "mode": "RIFT", "gameMode": "CLASSIC", "queueId": 420, "mapId": 11,
        "championId": id, "champion": champion, "gold": 900, "items": [], "gameTime": 360,
    });
    let builds = PrefStore::with_snapshot(
        "overlay",
        [(
            "builds_v2",
            json!({
                "default": { "builds": [{ "name": "x", "items": [3089], "off": [] }], "active": 0 },
                "perChamp": {},
            })
            .to_string(),
        )],
    );
    matches!(
        NextBuyModel::build(Some(&live), Some(db), &builds).view,
        NextBuyView::Rows { .. }
    )
}

#[tokio::test]
async fn the_champions_install_when_the_meta_answers_with_the_items_still_on_their_way() {
    // shared.js:255-256 starts both fetches on their own and installs
    // `this.champs` when the meta is there (shared.js:594); overlay.js:638
    // needs nothing else. Here the item answer is held back.
    let host = ScriptedHost::new(Ok(preview_items()), Ok(ahri_meta()));
    let items_gate = host.holds_items();
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    let ticket = sync.request(None).expect("loads");
    let load = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&ticket).await }
    });

    until("the champion table never installed", || {
        sync.catalog().champions().is_some()
    })
    .await;
    assert!(sync.catalog().get().is_none(), "the items are still held");
    assert!(!load.is_finished(), "the load is still waiting for them");

    let mut rig = shell_rig_on(scenario("ingame-early"), sync.catalog().clone());
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Skill order");
    rig.harness.get_by_label("Next: Q");

    items_gate.notify_one();
    assert_eq!(
        load.await.expect("task"),
        Ok(Followed::Installed { meta_error: None })
    );
    assert!(sync.catalog().get().is_some());
}

#[tokio::test]
async fn items_that_come_after_the_meta_know_the_champion_slugs() {
    // `LolData` reads the slugs from `this.champs` when an item is checked
    // (shared.js:706-708), so a table that installs after the champions sees
    // them.
    let host = ScriptedHost::new(Ok(items_bound_to_ahri()), Ok(ahri_meta()));
    let items_gate = host.holds_items();
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    let ticket = sync.request(None).expect("loads");
    let load = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&ticket).await }
    });
    until("the champion table never installed", || {
        sync.catalog().champions().is_some()
    })
    .await;
    items_gate.notify_one();
    load.await.expect("task").expect("loads");

    let db = sync.catalog().get().expect("the items installed");
    assert!(ahri_item_is_the_target(&db, 103, "Ahri"));
    assert!(!ahri_item_is_the_target(&db, 222, "Jinx"));
}

#[tokio::test]
async fn champions_that_come_after_the_items_reach_the_table_in_use() {
    // The other order: the items install without slugs and the meta follows.
    // The table stays the one next buy reads, now with the slugs.
    let host = ScriptedHost::new(Ok(items_bound_to_ahri()), Ok(ahri_meta()));
    let meta_gate = host.holds_meta();
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    let ticket = sync.request(None).expect("loads");
    let load = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&ticket).await }
    });
    until("the item table never installed", || {
        sync.catalog().get().is_some()
    })
    .await;
    assert!(sync.catalog().champions().is_none());
    let db = sync.catalog().get().expect("the items installed");
    assert!(
        !ahri_item_is_the_target(&db, 103, "Ahri"),
        "without the slugs the bound item is never legal"
    );

    meta_gate.notify_one();
    load.await.expect("task").expect("loads");
    let db = sync.catalog().get().expect("the table in use");
    assert!(ahri_item_is_the_target(&db, 103, "Ahri"));
    assert!(!ahri_item_is_the_target(&db, 222, "Jinx"));
}

/// A sync whose first load brought the items and no champions: the host's
/// meta failed. The clock stands an hour in.
async fn meta_failed_once() -> (CatalogSync, Arc<ScriptedHost>, Arc<TestClock>) {
    let host = ScriptedHost::new(Ok(items_bound_to_ahri()), Err("meta down".to_owned()));
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    assert_eq!(
        sync.follow(Some("en_US".to_owned())).await,
        Ok(Followed::Installed {
            meta_error: Some("meta down".to_owned())
        })
    );
    assert!(sync.catalog().champions().is_none());
    assert!(sync.catalog().get().is_some());
    (sync, host, clock)
}

#[tokio::test]
async fn a_failed_meta_is_asked_again_by_a_later_event_of_the_same_language() {
    // overlay.js:75 calls `setLocale` for every `locale` event, which calls
    // `loadMeta` (shared.js:256); its failure blocks only until
    // `_metaFailedUntil` (shared.js:493-496, 615-619).
    let (sync, host, clock) = meta_failed_once().await;
    host.meta_answers(Ok(ahri_meta()));

    clock.advance(REVALIDATE_BACKOFF - Duration::from_secs(1));
    assert_eq!(
        sync.follow(Some("en_US".to_owned())).await,
        Ok(Followed::Unchanged),
        "inside the backoff the event asks nobody"
    );
    assert_eq!(host.asked("get_static_meta"), 1);
    assert!(sync.catalog().champions().is_none());

    clock.advance(Duration::from_secs(1));
    let ticket = sync
        .request(Some("en_US".to_owned()))
        .expect("the backoff is over: the meta is asked again");
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(host.asked("get_static_meta"), 2);
    assert_eq!(
        host.asked("get_item_db"),
        1,
        "the items are not loaded again"
    );
    let champions = sync.catalog().champions().expect("the champions installed");
    assert_eq!(champions.champion_id("Ahri"), Some(103));
    let db = sync.catalog().get().expect("the items stand");
    assert!(
        ahri_item_is_the_target(&db, 103, "Ahri"),
        "the table in use takes the slugs of the late champions"
    );

    assert_eq!(
        sync.follow(Some("en_US".to_owned())).await,
        Ok(Followed::Unchanged),
        "with the meta there, the same language needs nothing"
    );
    assert_eq!(host.asked("get_static_meta"), 2);
}

#[tokio::test]
async fn a_failed_meta_retry_waits_a_whole_backoff_from_its_own_failure() {
    let (sync, host, clock) = meta_failed_once().await;
    clock.advance(REVALIDATE_BACKOFF);
    let ticket = sync.request(Some("en_US".to_owned())).expect("asks again");
    // The second attempt takes 30 s and fails too.
    clock.advance(Duration::from_secs(30));
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed {
            meta_error: Some("meta down".to_owned())
        })
    );
    assert_eq!(host.asked("get_static_meta"), 2);

    clock.advance(REVALIDATE_BACKOFF - Duration::from_secs(1));
    assert!(
        sync.request(Some("en_US".to_owned())).is_none(),
        "the backoff runs from the failure, not from the attempt"
    );
    clock.advance(Duration::from_secs(1));
    assert!(sync.request(Some("en_US".to_owned())).is_some());
}

#[tokio::test]
async fn a_live_tick_retries_missing_meta_without_reloading_complete_items() {
    let (sync, host, clock) = meta_failed_once().await;
    for step in [REVALIDATE_BACKOFF * 2, Duration::from_secs(7 * 3600)] {
        clock.advance(step);
        let ticket = sync.on_live(true).expect("missing meta is due");
        sync.load(&ticket).await.expect("items stay installed");
    }
    assert_eq!(host.asked("get_static_meta"), 3);
    assert_eq!(host.asked("get_item_db"), 1);
}

#[tokio::test]
async fn another_language_asks_for_the_meta_inside_the_backoff() {
    // The failure is kept per language (`_metaFailedKey` carries the locale).
    let (sync, host, _clock) = meta_failed_once().await;
    host.meta_answers(Ok(ahri_meta()));
    let ticket = sync
        .request(Some("de_DE".to_owned()))
        .expect("a new language loads");
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(host.asked("get_static_meta"), 2);
    assert_eq!(host.asked("get_item_db"), 2);
    assert!(sync.catalog().champions().is_some());
}

#[tokio::test]
async fn an_outdated_meta_retry_installs_no_champions() {
    let (sync, host, clock) = meta_failed_once().await;
    clock.advance(REVALIDATE_BACKOFF);
    let retry = sync.request(Some("en_US".to_owned())).expect("asks again");
    let newer = sync.request(Some("de_DE".to_owned())).expect("loads");

    host.meta_answers(Ok(ahri_meta()));
    assert!(sync.load(&newer).await.is_ok());
    host.meta_answers(Ok(meta_reply(
        json!({ "103": { "slug": "Ahrix", "name": "Ahrix" } }),
    )));
    assert_eq!(sync.load(&retry).await, Ok(Followed::Outdated));
    let champions = sync.catalog().champions().expect("the newest table");
    assert_eq!(champions.champion_id("Ahri"), Some(103));
    assert_eq!(champions.champion_id("Ahrix"), None, "not the old answer");
}

fn en() -> Option<String> {
    Some("en_US".to_owned())
}

fn de() -> Option<String> {
    Some("de_DE".to_owned())
}

/// A sync on a test clock an hour in, against a host that answers `items` and
/// `meta` until the test says otherwise.
fn scripted_sync(
    items: Result<Value, String>,
    meta: Result<Value, String>,
) -> (CatalogSync, Arc<ScriptedHost>, Arc<TestClock>) {
    let host = ScriptedHost::new(items, meta);
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    (sync, host, clock)
}

fn spawn_load(
    sync: &CatalogSync,
    ticket: companion_overlay::catalog::LoadTicket,
) -> tokio::task::JoinHandle<Result<Followed, String>> {
    let sync = sync.clone();
    tokio::spawn(async move { sync.load(&ticket).await })
}

#[tokio::test]
async fn an_item_failure_and_an_event_inside_the_meta_backoff_ask_for_the_items_only() {
    // `setLocale` starts `load` and `loadMeta` on their own (shared.js:253-256);
    // the meta keeps its `_metaFailedUntil` (shared.js:493-496) whatever the
    // items did, and an event may not clear it.
    let (sync, host, clock) = scripted_sync(Err("items down".into()), Err("meta down".into()));
    let meta_gate = host.holds_meta();
    let first = spawn_load(&sync, sync.request(en()).expect("loads"));
    until("the meta was never asked", || {
        host.asked("get_static_meta") == 1
    })
    .await;
    // The items failed at the first instant, the meta fails 50 s later.
    clock.advance(Duration::from_secs(50));
    meta_gate.notify_one();
    assert_eq!(first.await.expect("task"), Err("items down".to_owned()));

    host.items_answer(Ok(items_bound_to_ahri()));
    host.meta_answers(Ok(ahri_meta()));
    // 70 s in: the items backoff (60 s) is over, the meta backoff (until 110 s)
    // is not.
    clock.advance(Duration::from_secs(20));
    let ticket = sync
        .request(en())
        .expect("the items are due, so the event asks for them");
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(host.asked("get_item_db"), 2);
    assert_eq!(
        host.asked("get_static_meta"),
        1,
        "the event loaded the meta inside its backoff"
    );
    assert!(sync.catalog().champions().is_none());

    // Once the meta backoff is over, the next event asks for the meta alone.
    clock.advance(Duration::from_secs(40));
    let ticket = sync.request(en()).expect("the meta is due");
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(host.asked("get_static_meta"), 2);
    assert_eq!(host.asked("get_item_db"), 2, "the items stand");
    assert!(sync.catalog().champions().is_some());
}

#[tokio::test]
async fn a_running_item_retry_does_not_swallow_a_due_meta_event() {
    // `loadMeta` looks at the meta only (shared.js:488-496): an item fetch that
    // is on its way is no reason to skip a meta that is due.
    let (sync, host, clock) = scripted_sync(Err("items down".into()), Err("meta down".into()));
    assert_eq!(
        sync.follow(en()).await,
        Err("items down".to_owned()),
        "both parts fail at the same instant"
    );
    host.items_answer(Ok(items_bound_to_ahri()));
    host.meta_answers(Ok(ahri_meta()));
    let items_gate = host.holds_items();
    clock.advance(REVALIDATE_BACKOFF);
    let retry = spawn_load(&sync, sync.on_live(true).expect("a tick retries the items"));
    until("the retry never asked", || host.asked("get_item_db") == 2).await;

    assert!(
        sync.request(en()).is_none(),
        "the live retry already loaded the champions"
    );
    assert_eq!(
        host.asked("get_item_db"),
        2,
        "the item retry already running is not asked for a second time"
    );
    assert_eq!(host.asked("get_static_meta"), 2);
    assert!(sync.catalog().champions().is_some());
    assert!(sync.catalog().get().is_none(), "the retry is still held");

    items_gate.notify_one();
    assert!(retry.await.expect("task").is_ok());
    assert!(sync.catalog().get().is_some());
}

#[tokio::test]
async fn a_running_meta_load_is_not_asked_twice_when_the_items_are_due() {
    // The mirror image: `loadMeta` joins the load of the same language that is
    // running (shared.js:492) and does not start a second one.
    let (sync, host, clock) = scripted_sync(Err("items down".into()), Ok(ahri_meta()));
    let meta_gate = host.holds_meta();
    let first = spawn_load(&sync, sync.request(en()).expect("loads"));
    until("the meta was never asked", || {
        host.asked("get_static_meta") == 1
    })
    .await;

    host.items_answer(Ok(items_bound_to_ahri()));
    clock.advance(REVALIDATE_BACKOFF);
    let ticket = sync.request(en()).expect("the items are due");
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(host.asked("get_item_db"), 2);
    assert_eq!(
        host.asked("get_static_meta"),
        1,
        "a second meta load started while the first one runs"
    );

    meta_gate.notify_one();
    assert!(first.await.expect("task").is_err(), "its items had failed");
    assert!(
        sync.catalog().champions().is_some(),
        "the first meta answer installed"
    );
}

#[tokio::test]
async fn a_tick_retry_of_the_items_does_not_outdate_the_meta_load_running() {
    // Live ticks call `LolData.load` only (overlay.js:753-761); the meta fetch
    // in flight is not theirs to cancel.
    let (sync, host, clock) = scripted_sync(Err("items down".into()), Ok(ahri_meta()));
    let meta_gate = host.holds_meta();
    let first = spawn_load(&sync, sync.request(en()).expect("loads"));
    until("the meta was never asked", || {
        host.asked("get_static_meta") == 1
    })
    .await;

    host.items_answer(Ok(items_bound_to_ahri()));
    clock.advance(REVALIDATE_BACKOFF);
    let retry = sync.on_live(true).expect("a tick retries the items");
    assert_eq!(
        sync.load(&retry).await,
        Ok(Followed::Installed { meta_error: None })
    );

    meta_gate.notify_one();
    let _ = first.await.expect("task");
    let champions = sync
        .catalog()
        .champions()
        .expect("the meta answer was still the newest one of the meta");
    assert_eq!(champions.champion_id("Ahri"), Some(103));
}

#[tokio::test]
async fn both_parts_run_at_once_and_answer_in_any_order() {
    for items_first in [true, false] {
        let (sync, host, _clock) = scripted_sync(Ok(items_bound_to_ahri()), Ok(ahri_meta()));
        let items_gate = host.holds_items();
        let meta_gate = host.holds_meta();
        let load = spawn_load(&sync, sync.request(en()).expect("loads"));
        until("both were asked", || {
            host.asked("get_item_db") == 1 && host.asked("get_static_meta") == 1
        })
        .await;

        if items_first {
            items_gate.notify_one();
            until("the items installed", || sync.catalog().get().is_some()).await;
            assert!(sync.catalog().champions().is_none(), "the meta is held");
            meta_gate.notify_one();
        } else {
            meta_gate.notify_one();
            until("the champions installed", || {
                sync.catalog().champions().is_some()
            })
            .await;
            assert!(sync.catalog().get().is_none(), "the items are held");
            items_gate.notify_one();
        }
        assert_eq!(
            load.await.expect("task"),
            Ok(Followed::Installed { meta_error: None })
        );
        let db = sync.catalog().get().expect("the items installed");
        assert!(
            ahri_item_is_the_target(&db, 103, "Ahri"),
            "items first: {items_first}"
        );
        assert!(!ahri_item_is_the_target(&db, 222, "Jinx"));
    }
}

#[tokio::test]
async fn an_older_answer_of_either_part_installs_nothing_once_a_newer_event_came() {
    let (sync, host, _clock) = scripted_sync(
        Ok(items_bound_to_ahri()),
        Ok(meta_reply(
            json!({ "103": { "slug": "Ahri", "name": "Ahrix" } }),
        )),
    );
    let items_gate = host.holds_items();
    let meta_gate = host.holds_meta();
    let old = spawn_load(&sync, sync.request(en()).expect("loads"));
    until("both were asked", || {
        host.asked("get_item_db") == 1 && host.asked("get_static_meta") == 1
    })
    .await;

    host.meta_answers(Ok(ahri_meta()));
    let newer = sync.request(de()).expect("a new language loads");
    assert_eq!(
        sync.load(&newer).await,
        Ok(Followed::Installed { meta_error: None })
    );

    items_gate.notify_one();
    meta_gate.notify_one();
    assert_eq!(old.await.expect("task"), Ok(Followed::Outdated));
    let champions = sync.catalog().champions().expect("the newer table");
    assert_eq!(champions.champion_id("Ahri"), Some(103));
    assert_eq!(champions.champion_id("Ahrix"), None, "not the old answer");
}

#[tokio::test]
async fn an_event_of_the_same_language_inside_the_item_backoff_asks_nobody() {
    // `load` returns while `_itemFailedUntil` of the same key lasts
    // (shared.js:344-347), for an event as for a tick.
    let (sync, host, clock) = scripted_sync(Err("items down".into()), Ok(ahri_meta()));
    assert_eq!(sync.follow(en()).await, Err("items down".to_owned()));
    host.items_answer(Ok(items_bound_to_ahri()));

    clock.advance(REVALIDATE_BACKOFF - Duration::from_secs(1));
    assert_eq!(sync.follow(en()).await, Ok(Followed::Unchanged));
    assert_eq!(host.asked("get_item_db"), 1);

    clock.advance(Duration::from_secs(1));
    assert_eq!(
        sync.follow(en()).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(host.asked("get_item_db"), 2);
    assert_eq!(host.asked("get_static_meta"), 1, "the champions stand");
}

#[tokio::test]
async fn a_table_not_checked_for_six_hours_is_loaded_again_by_an_event_of_the_same_language() {
    // `load` serves the loaded table until `_itemNextCheck` (shared.js:339),
    // then asks again; `loadMeta` never does once the champions are there
    // (shared.js:488-491).
    let (sync, host, clock) = scripted_sync(Ok(items_bound_to_ahri()), Ok(ahri_meta()));
    assert!(sync.follow(en()).await.is_ok());

    clock.advance(Duration::from_secs(6 * 3600) - Duration::from_secs(1));
    assert_eq!(sync.follow(en()).await, Ok(Followed::Unchanged));
    clock.advance(Duration::from_secs(1));
    assert_eq!(
        sync.follow(en()).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(host.asked("get_item_db"), 2);
    assert_eq!(host.asked("get_static_meta"), 1, "the champions are kept");
}

#[tokio::test]
async fn an_event_back_to_the_loaded_language_outdates_the_running_load_of_another() {
    // `setLocale` sets the language the answers are checked against
    // (`_itemDesiredKey`, `_metaDesiredKey`), whether or not it starts a load.
    let (sync, host, _clock) = scripted_sync(Ok(items_bound_to_ahri()), Ok(ahri_meta()));
    assert!(sync.follow(en()).await.is_ok());

    host.meta_answers(Ok(meta_reply(
        json!({ "103": { "slug": "Ahri", "name": "Ahrie" } }),
    )));
    let items_gate = host.holds_items();
    let meta_gate = host.holds_meta();
    let german = spawn_load(&sync, sync.request(de()).expect("a new language loads"));
    until("German was asked", || host.asked("get_item_db") == 2).await;

    assert!(
        sync.request(en()).is_none(),
        "English is loaded and fresh: nothing to ask"
    );
    items_gate.notify_one();
    meta_gate.notify_one();
    assert_eq!(german.await.expect("task"), Ok(Followed::Outdated));
    let champions = sync.catalog().champions().expect("the English table");
    assert_eq!(champions.champion_id("Ahrie"), None, "German was dropped");
}

#[tokio::test]
async fn an_event_back_to_the_table_in_use_ends_its_stale_state() {
    // The English table is in use, the switch to German failed (`stale`). When
    // the client says English again, `load` serves the table as it is and
    // marks it current (shared.js:339-343): no tick has to ask for it.
    let (sync, host, clock) = scripted_sync(Ok(items_bound_to_ahri()), Ok(ahri_meta()));
    assert!(sync.follow(en()).await.is_ok());
    host.items_answer(Err("items down".into()));
    host.meta_answers(Err("meta down".into()));
    assert!(sync.follow(de()).await.is_err());
    assert_eq!(sync.catalog().status(), CatalogStatus::Stale);

    host.items_answer(Ok(items_bound_to_ahri()));
    assert_eq!(sync.follow(en()).await, Ok(Followed::Unchanged));
    assert_eq!(sync.catalog().status(), CatalogStatus::Ready);
    clock.advance(REVALIDATE_BACKOFF * 2);
    assert!(sync.on_live(true).is_none());
    assert_eq!(host.asked("get_item_db"), 2);
}

#[test]
fn the_panel_does_not_age_out_with_the_live_evidence() {
    // gate.rs — the skill panel carries no evidence TTL; the JS draws from the
    // last payload until the next one says otherwise.
    let mut rig = shell_rig(scenario("ingame-early"));
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Next: Q");
    rig.harness.run_steps(40);
    rig.harness.get_by_label("Next: Q");

    // The end of the game takes it away.
    let now = rig.harness.ctx.input(|input| input.time);
    rig.shared.lock().expect("state").apply(
        &event(EventName::Live, json!({ "inGame": false })),
        Duration::from_secs_f64(now),
    );
    rig.harness.run_steps(1);
    assert!(rig.harness.query_by_label("Skill order").is_none());
}

#[test]
fn a_level_up_moves_the_lit_key() {
    // overlay.js:658 — the points are part of what the panel is drawn from.
    let mut rig = shell_rig(scenario("ingame-early"));
    rig.harness.run_steps(2);
    assert_eq!(key_state(&rig.harness, "Q"), (true, false));
    let mut live = scenario("ingame-early")
        .live()
        .expect("a live event")
        .value
        .raw
        .as_ref()
        .clone();
    // Two Q ranks were still missing from the saved prefix; satisfying them names E.
    live["abilities"]["Q"] = json!(4);
    rig.shared
        .lock()
        .expect("state")
        .apply(&event(EventName::Live, live), Duration::from_millis(100));
    rig.harness.run_steps(1);
    assert_eq!(key_state(&rig.harness, "E"), (true, false));
    assert_eq!(key_state(&rig.harness, "Q"), (false, false));
}

#[test]
fn the_switch_and_the_hold_key_decide_before_the_panel_paints() {
    let off = with_pref(scenario("ingame-early"), "skills_v1", "0");
    let mut rig = shell_rig(off);
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("Skill order").is_none());

    let mut prefs = seeded_prefs();
    prefs.insert(
        "overlayHold_v1".to_owned(),
        json!({ "skills": { "mode": "hold", "key": "Tab" } }).to_string(),
    );
    let held = play("ingame-early", prefs, |_| {}, Duration::ZERO);
    let mut rig = shell_rig(held);
    rig.harness.run_steps(2);
    assert!(
        rig.harness.query_by_label("Skill order").is_none(),
        "hold mode hides the panel until Tab is down"
    );
    rig.shared.lock().expect("state").apply(
        &event(EventName::GlobalKey, json!({ "key": "Tab", "down": true })),
        Duration::from_millis(500),
    );
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Skill order");
}

#[test]
fn the_shell_reads_the_ui_language_from_the_store_only() {
    // A German client with no stored choice: English on the screen.
    let mut german_client = scenario("ingame-early");
    german_client.apply(
        &event(EventName::Locale, json!({ "locale": "de_DE" })),
        Duration::ZERO,
    );
    let mut rig = shell_rig(german_client);
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Skill order");

    // A stored `de` switches the title and the line together, and a later
    // switch needs no level-up.
    let mut rig = shell_rig(scenario("ingame-early"));
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Next: Q");
    rig.shared.lock().expect("state").apply(
        &event(
            EventName::AppStorageChanged,
            json!({ "key": "uiLang_v1", "value": "de", "sourceId": "main" }),
        ),
        Duration::from_millis(100),
    );
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Skill-Reihenfolge");
    rig.harness.get_by_label("Als Nächstes: Q");
}

/// The scenario with the panel's saved position, as the main window stores it.
fn saved_at(x: f64, y: f64) -> OverlayState {
    with_pref(
        scenario("ingame-early"),
        "overlayPanelPos_v1",
        &json!({ "skills": { "x": x, "y": y } }).to_string(),
    )
}

/// What the plate's right padding and border add behind the widest part.
const RIGHT_INSET: f32 = 10.0;

#[test]
fn the_default_position_is_the_anchor_above_the_skill_bar() {
    // overlay.js:123 — `skills: { fx: 640 / 1920, fy: 846 / 1080 }`.
    let mut rig = shell_rig(scenario("ingame-early"));
    rig.harness.run_steps(3);
    let title = rig.harness.get_by_label("Skill order").rect();
    assert!(
        (title.left() - (640.0 + 10.0)).abs() < 0.01,
        "{}",
        title.left()
    );
}

#[test]
fn a_panel_saved_near_the_right_edge_is_clamped_with_its_real_width() {
    // overlay.js:136-145 — `clampPanelPos` gets the measured width. The plate
    // is narrower than the 160 px placeholder, so a clamp with the placeholder
    // parks it 17 px short of the screen edge. The key row is the widest part,
    // so the last key ends at the plate's inner edge.
    let mut rig = shell_rig(saved_at(1850.0, 100.0));
    rig.harness.run_steps(3);
    let right = rig.harness.get_by_label("R").rect().right();
    assert!(
        right <= 1920.0 - RIGHT_INSET + 0.01,
        "the plate runs off the right edge: it ends at {right}"
    );
    assert!(
        right >= 1920.0 - RIGHT_INSET - 1.0,
        "the plate is clamped to the edge, not parked further left: it ends at {right}"
    );
}

#[test]
fn a_panel_saved_near_the_bottom_edge_is_clamped_with_its_real_height() {
    let mut rig = shell_rig(saved_at(300.0, 1075.0));
    rig.harness.run_steps(3);
    let line = rig.harness.get_by_label("Next: Q").rect();
    assert!(
        line.bottom() <= 1080.0 - 8.0,
        "the line runs off the bottom edge: it ends at {}",
        line.bottom()
    );
    assert!(
        line.bottom() >= 1080.0 - 20.0,
        "the plate is clamped to the edge, not parked higher: the line ends at {}",
        line.bottom()
    );
}

#[test]
fn a_panel_saved_beyond_the_top_left_corner_sits_at_the_origin() {
    let mut rig = shell_rig(saved_at(-50.0, -20.0));
    rig.harness.run_steps(3);
    let title = rig.harness.get_by_label("Skill order").rect();
    assert!(
        (title.left() - 10.0).abs() < 0.01,
        "left edge: {}",
        title.left()
    );
    assert!(
        title.top() >= 8.0 && title.top() < 12.0,
        "top: {}",
        title.top()
    );
}

#[test]
fn the_move_mode_shows_the_panel_name_for_the_empty_panel() {
    // overlay.js:243-259 — a panel with nothing in it still has a named
    // placeholder to grab; this one has no saved order.
    let mut prefs = seeded_prefs();
    prefs.remove("skillOrder_v1");
    let mut rig = shell_rig(play("overlay-hidden", prefs, |_| {}, Duration::ZERO));
    rig.shared.lock().expect("state").apply(
        &event(EventName::MoveMode, json!({ "on": true })),
        Duration::from_millis(100),
    );
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Skill order");
}

#[test]
fn a_dragged_panel_is_clamped_with_its_real_size() {
    // overlay.js:169-181 — the drag clamps with `el.offsetWidth/Height`. The
    // panel was painted in the game before move mode, so its measured size is
    // the one the outline and the clamp use.
    let mut rig = shell_rig(saved_at(1000.0, 100.0));
    rig.harness.run_steps(3);
    rig.shared.lock().expect("state").apply(
        &event(EventName::MoveMode, json!({ "on": true })),
        Duration::from_millis(100),
    );
    rig.harness.run_steps(3);

    rig.harness.hover_at(egui::pos2(1010.0, 110.0));
    rig.harness.run_steps(1);
    rig.harness.drag_at(egui::pos2(1010.0, 110.0));
    rig.harness.run_steps(2);
    rig.harness.hover_at(egui::pos2(1915.0, 1075.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(egui::pos2(1915.0, 1075.0));
    rig.harness.run_steps(2);

    let saved: Value = {
        let writes = rig.shell.writes.lock().expect("recording mutex");
        let write = writes
            .iter()
            .rev()
            .find_map(|mutation| match &mutation.write {
                companion_core::prefs::WriteCommand::Set { key, value }
                    if key == "overlayPanelPos_v1" =>
                {
                    Some(value.clone())
                }
                _ => None,
            })
            .expect("the drop saved a position");
        serde_json::from_str(&write).expect("the saved map is JSON")
    };
    let (x, y) = (
        saved["skills"]["x"].as_f64().expect("x"),
        saved["skills"]["y"].as_f64().expect("y"),
    );
    // The plate is at least 131 px wide and 80 px tall.
    assert!(x <= 1920.0 - 131.0, "the drop left x = {x}");
    assert!(x > 1700.0, "the drop is clamped, not thrown back: x = {x}");
    assert!(y <= 1080.0 - 80.0, "the drop left y = {y}");
    assert!(y > 950.0, "the drop is clamped, not thrown back: y = {y}");
}

/// The answer of `get_data_dragon_version` of a host whose item answer is
/// `items`: the manifest it names, else 16.18.1.
fn manifest_like(items: &Result<Value, String>) -> Result<Value, String> {
    let named = items
        .as_ref()
        .ok()
        .and_then(|reply| reply["manifestVersion"].as_str())
        .unwrap_or("16.18.1");
    Ok(serde_json::json!({
        "manifestVersion": named, "manifestStale": false, "manifestRecheckAfterMs": 21_600_000,
    }))
}
