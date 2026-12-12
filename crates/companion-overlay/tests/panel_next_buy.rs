//! Oracle for the next-buy panel (`#panel` in `ui/overlay.html`): target item,
//! open components with their remaining gold, and the progress bars.
//!
//! The numbers come from the scenario files the core crate records and from
//! the preview item catalog the Playwright overlay specs use
//! (`crates/companion-core/tests/fixtures/items-preview-16.18.1.json`). Each case names the JS
//! assertion or `render` branch it replaces (ui/overlay.js:356-439).

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

use common::{event, install_test_fonts, preview_item_db, repo_root};
use companion_core::i18n::Lang;
use companion_core::items::ItemDb;
use companion_core::overlay::next_buy::{
    item_db_from_replies, locale_int, NextBuyModel, Row, View,
};
use companion_core::prefs::{Mutation, WriteCommand};
use companion_ipc::events::EventName;
use companion_overlay::app::{apply_event, OverlayApp, Shell};
use companion_overlay::catalog::ItemCatalog;
use companion_overlay::icons::IconCache;
use companion_overlay::panels::next_buy;
use companion_overlay::panels::PanelCtx;
use companion_overlay::preview::Scenario;
use companion_overlay::store::{OverlayState, PageClock};
use companion_overlay::theme::Theme;
use companion_overlay::writes::{QueuedWrite, WriteChain};
use egui::accesskit::Role;
use egui_kittest::{
    kittest::{NodeT, Queryable},
    Harness,
};
use serde_json::{json, Value};

/// The preview catalog behind the Playwright overlay specs, pushed through the
/// same reply shape `get_item_db` answers with. Built once per test binary:
/// the fixture file does not change while the tests run, and no caller
/// mutates the table it gets.
fn item_db() -> ItemDb {
    static DB: LazyLock<ItemDb> = LazyLock::new(|| preview_item_db(None));
    (*DB).clone()
}

/// `seedStorage` of tools/preview/mock-bootstrap.js:222: the champion's
/// favourite build and the default build hold the same three items.
fn seeded_prefs() -> BTreeMap<String, String> {
    let build = |fav: bool| {
        let mut build = json!({ "name": "Preview Build", "items": [6653, 3020, 3089], "off": [] });
        if fav {
            build["fav"] = json!(true);
        }
        build
    };
    let mut prefs = BTreeMap::new();
    prefs.insert(
        "builds_v2".to_owned(),
        json!({
            "default": { "builds": [build(false)], "active": 0 },
            "perChamp": { "103": { "builds": [build(true)], "active": 0 } },
        })
        .to_string(),
    );
    prefs.insert(
        "currentChamp".to_owned(),
        json!({ "id": 103, "name": "Ahri" }).to_string(),
    );
    prefs.insert(
        "overlayHold_v1".to_owned(),
        json!({ "panel": { "mode": "always", "key": "Tab" } }).to_string(),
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

/// The model of the store as it is, the way the shell builds it.
fn model_in(state: &OverlayState) -> NextBuyModel {
    NextBuyModel::build(
        state.live().map(|live| live.value.raw.as_ref()),
        Some(&item_db()),
        state.prefs(),
    )
}

/// The model with `uiLang_v1` set to `lang`.
fn model_of(state: &OverlayState, lang: Lang) -> NextBuyModel {
    let mut state = state.clone();
    state.prefs_mut().set_item("uiLang_v1", lang.code());
    model_in(&state)
}

fn rows(model: &NextBuyModel) -> (&Row, &[Row]) {
    match &model.view {
        View::Rows { target, components } => (target, components),
        other => panic!("expected rows, got {other:?}"),
    }
}

fn texts(model: &NextBuyModel) -> Vec<(String, String, u8)> {
    let (target, components) = rows(model);
    std::iter::once(target)
        .chain(components)
        .map(|row| (row.name.clone(), row.gold_text.clone(), row.percent))
        .collect()
}

fn with_pref(mut state: OverlayState, key: &str, value: &str) -> OverlayState {
    state.prefs_mut().set_item(key, value);
    state
}

#[test]
fn a_build_in_game_lists_the_target_then_its_components_cheapest_first() {
    // preview.spec.js:456 — the first row is Liandry's and its gold text is a
    // wallet delta. gold 900 against 3000 leaves 2100; Fated Ashes (900) is
    // affordable, Haunting Guise (1300) then has an empty purse.
    let model = model_of(&scenario("ingame-early"), Lang::En);
    assert_eq!(
        texts(&model),
        vec![
            (
                "Liandry's Torment".to_owned(),
                "\u{2212}2,100 g".to_owned(),
                30
            ),
            ("Fated Ashes".to_owned(), "buy now!".to_owned(), 100),
            ("Haunting Guise".to_owned(), "\u{2212}1,300 g".to_owned(), 0),
        ]
    );
    let (target, components) = rows(&model);
    assert!(!target.ready && !target.done);
    assert!(components[0].ready && !components[0].done);
    assert!(!components[1].ready);
}

#[test]
fn the_missing_gold_rounds_up_to_a_whole_coin() {
    // overlay.js:300 — `Math.ceil(missing)`. The Live Client reports the purse
    // as a float; 899.5 gold leaves 2100.5 to pay, which reads 2,101.
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| live["gold"] = json!(899.5),
        Duration::ZERO,
    );
    let model = model_of(&state, Lang::En);
    let (target, components) = rows(&model);
    assert_eq!(target.gold_text, "\u{2212}2,101 g");
    // Half a coin short of Fated Ashes (900) reads one coin; nothing was spent,
    // so Haunting Guise (1300) is priced against the whole purse.
    assert_eq!(components[0].gold_text, "\u{2212}1 g");
    assert_eq!(components[1].gold_text, "\u{2212}401 g");
}

#[test]
fn a_fractional_purse_keeps_its_fraction_until_the_bar_is_rounded() {
    // 1309.6 gold against Liandry's: Fated Ashes (900) is bought out of it and
    // leaves 409.6 for Haunting Guise (1300). The JS rounds the bar from the
    // double, `Math.round(409.6 / 1300 * 100) = 32`; a purse cut to 409 gold
    // beforehand reads 31. The shortfall rounds up from 890.4.
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| live["gold"] = json!(1309.6),
        Duration::ZERO,
    );
    let model = model_of(&state, Lang::En);
    let (target, components) = rows(&model);
    assert_eq!(target.percent, 44, "1309.6 / 3000");
    assert_eq!(target.gold_text, "\u{2212}1,691 g");
    assert!(components[0].ready);
    assert_eq!(components[1].name, "Haunting Guise");
    assert_eq!(components[1].percent, 32);
    assert_eq!(components[1].gold_text, "\u{2212}891 g");
}

#[test]
fn the_panel_paints_the_bar_of_a_fractional_purse() {
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| live["gold"] = json!(1309.6),
        Duration::ZERO,
    );
    let harness = panel_harness(model_of(&state, Lang::En), IconCache::detached(), "en");
    harness.get_by_label("\u{2212}891 g");
    assert_eq!(bar_values(&harness), vec![44.0, 100.0, 32.0]);
}

#[test]
fn the_client_locale_is_not_the_ui_language() {
    // ui/i18n.js:22 — without a valid `uiLang_v1` the texts and the numbers
    // are English, whatever the game client reports. A German client with no
    // stored choice reads `−2,100 g`, not `−2.100 g`.
    let mut german_client = scenario("ingame-early");
    german_client.apply(
        &event(EventName::Locale, json!({ "locale": "de_DE" })),
        Duration::ZERO,
    );
    let model = model_in(&german_client);
    assert_eq!(
        texts(&model),
        texts(&model_of(&scenario("ingame-early"), Lang::En))
    );
    assert_eq!(rows(&model).0.gold_text, "\u{2212}2,100 g");
    assert_eq!(rows(&model).1[0].gold_text, "buy now!");
}

#[test]
fn an_invalid_stored_ui_language_reads_as_english() {
    for stored in ["xx", "de_DE", "DE", "", " de"] {
        let state = with_pref(scenario("ingame-early"), "uiLang_v1", stored);
        let model = model_in(&state);
        assert_eq!(
            rows(&model).0.gold_text,
            "\u{2212}2,100 g",
            "{stored:?} is no language code"
        );
        assert_eq!(rows(&model).1[0].gold_text, "buy now!", "{stored:?}");
    }
}

#[test]
fn the_texts_follow_the_ui_language() {
    // ui/overlay.js:296-300 — `I18N.t("live.buyable")` and
    // `toLocaleString(I18N.getLang())`.
    let model = model_of(&scenario("ingame-early"), Lang::De);
    assert_eq!(
        texts(&model),
        vec![
            (
                "Liandry's Torment".to_owned(),
                "\u{2212}2.100 g".to_owned(),
                30
            ),
            ("Fated Ashes".to_owned(), "kaufbar!".to_owned(), 100),
            ("Haunting Guise".to_owned(), "\u{2212}1.300 g".to_owned(), 0),
        ]
    );
}

#[test]
fn thousands_separators_follow_intl_for_the_five_languages() {
    // `Number.prototype.toLocaleString(lang)`: en/ko group with a comma, de
    // with a dot, es only groups from five digits, fr uses a narrow no-break
    // space.
    assert_eq!(locale_int(1234, Lang::En), "1,234");
    assert_eq!(locale_int(1234567, Lang::Ko), "1,234,567");
    assert_eq!(locale_int(1234, Lang::De), "1.234");
    assert_eq!(locale_int(1234567, Lang::De), "1.234.567");
    assert_eq!(locale_int(1234, Lang::Es), "1234");
    assert_eq!(locale_int(12345, Lang::Es), "12.345");
    assert_eq!(locale_int(1234, Lang::Fr), "1\u{202f}234");
    assert_eq!(locale_int(999, Lang::De), "999");
    assert_eq!(locale_int(0, Lang::En), "0");
}

#[test]
fn gold_short_leaves_only_the_target_open() {
    // preview.spec.js:461-464 — `#panel .gold` first matches `−N g`.
    let model = model_of(&scenario("ingame-gold-short"), Lang::En);
    assert_eq!(
        texts(&model),
        vec![
            (
                "Liandry's Torment".to_owned(),
                "\u{2212}200 g".to_owned(),
                93
            ),
            ("Fated Ashes".to_owned(), "buy now!".to_owned(), 100),
            ("Haunting Guise".to_owned(), "buy now!".to_owned(), 100),
        ]
    );
}

#[test]
fn a_finished_item_moves_the_target_to_the_next_build_entry() {
    // ingame-mid owns Liandry's (6653): the next whole item is the boots.
    let model = model_of(&scenario("ingame-mid"), Lang::En);
    assert_eq!(
        texts(&model),
        vec![
            ("Sorcerer's Shoes".to_owned(), "buy now!".to_owned(), 100),
            ("Boots".to_owned(), "buy now!".to_owned(), 100),
        ]
    );
}

#[test]
fn an_owned_component_is_checked_and_discounts_the_target() {
    // ui/overlay.js:406-415 — an owned component counts for the price and
    // reads "✓"; the target shows what is left to pay.
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| {
            live["items"] = json!([2508]);
            live["inventory"] = json!([{ "id": 2508, "count": 1 }]);
        },
        Duration::ZERO,
    );
    let model = model_of(&state, Lang::En);
    assert_eq!(
        texts(&model),
        vec![
            (
                "Liandry's Torment".to_owned(),
                "\u{2212}1,200 g".to_owned(),
                43
            ),
            ("Fated Ashes".to_owned(), "\u{2713}".to_owned(), 100),
            ("Haunting Guise".to_owned(), "\u{2212}400 g".to_owned(), 69),
        ]
    );
    let (_, components) = rows(&model);
    assert!(components[0].done && components[0].ready);
}

#[test]
fn the_third_item_is_priced_from_its_two_rods() {
    // ingame-late owns Liandry's and the shoes; Rabadon's is next and both
    // Needlessly Large Rods (1200) fit the 2400 purse.
    let model = model_of(&scenario("ingame-late"), Lang::En);
    assert_eq!(
        texts(&model),
        vec![
            (
                "Rabadon's Deathcap".to_owned(),
                "\u{2212}1,100 g".to_owned(),
                69
            ),
            (
                "Needlessly Large Rod".to_owned(),
                "buy now!".to_owned(),
                100
            ),
            (
                "Needlessly Large Rod".to_owned(),
                "buy now!".to_owned(),
                100
            ),
        ]
    );
}

#[test]
fn every_running_scenario_follows_the_visibility_rule_of_the_preview_loop() {
    // preview.spec.js:830 — `#panel` is hidden for ingame-full-build and
    // overlay-hidden and visible for every other overlay scenario.
    for name in [
        "overlay-visible",
        "ingame-early",
        "ingame-mid",
        "ingame-late",
        "ingame-gold-short",
    ] {
        let model = model_of(&scenario(name), Lang::En);
        assert!(
            matches!(model.view, View::Rows { .. }),
            "{name} shows rows, got {:?}",
            model.view
        );
    }
    for name in ["ingame-full-build", "overlay-hidden"] {
        let model = model_of(&scenario(name), Lang::En);
        assert!(matches!(model.view, View::Hidden), "{name} is hidden");
    }
}

#[test]
fn full_gold_makes_every_row_buyable() {
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| live["gold"] = json!(9999),
        Duration::ZERO,
    );
    let model = model_of(&state, Lang::En);
    for (name, gold, percent) in texts(&model) {
        assert_eq!(gold, "buy now!", "{name} is affordable");
        assert_eq!(percent, 100, "{name} is a full bar");
    }
}

#[test]
fn a_fully_bought_build_hides_the_panel() {
    // preview.spec.js:466 — `#panel` is hidden once the build is complete.
    let model = model_of(&scenario("ingame-full-build"), Lang::En);
    assert!(matches!(model.view, View::Hidden), "{:?}", model.view);
    // The one hiding that empties the panel (overlay.js:397-401).
    assert!(model.emptied);
}

#[test]
fn outside_a_game_the_panel_is_hidden() {
    // preview.spec.js:469 and overlay.js:358 — `!p.inGame`.
    let model = model_of(&scenario("overlay-hidden"), Lang::En);
    assert!(matches!(model.view, View::Hidden), "{:?}", model.view);
    // Only hidden: `panel.hidden = true` keeps the children (:358-361).
    assert!(!model.emptied);
    let early = scenario("ingame-early");
    let no_catalog = NextBuyModel::build(
        early.live().map(|live| live.value.raw.as_ref()),
        None,
        early.prefs(),
    );
    assert!(!no_catalog.emptied);
}

#[test]
fn without_a_live_event_or_item_data_the_panel_is_hidden() {
    // overlay.js:358 — `!p || !LolData.items`: the empty state.
    let nothing = model_in(&OverlayState::new());
    assert!(matches!(nothing.view, View::Hidden));
    let early = scenario("ingame-early");
    let no_catalog = NextBuyModel::build(
        early.live().map(|live| live.value.raw.as_ref()),
        None,
        early.prefs(),
    );
    assert!(matches!(no_catalog.view, View::Hidden));
}

#[test]
fn no_saved_build_names_the_reason_with_the_floored_gold() {
    // overlay.js:377-395 — `${Math.floor(p.gold)} G — ${reason}`.
    let mut prefs = seeded_prefs();
    prefs.remove("builds_v2");
    let state = play(
        "overlay-visible",
        prefs,
        |live| live["gold"] = json!(900.7),
        Duration::ZERO,
    );
    let model = model_of(&state, Lang::En);
    assert_eq!(
        model.view,
        View::Note("900 G \u{2014} no build imported".to_owned())
    );
    let german = model_of(&state, Lang::De);
    assert_eq!(
        german.view,
        View::Note("900 G \u{2014} kein Build importiert".to_owned())
    );
}

#[test]
fn an_unknown_game_mode_is_never_called_missing() {
    // preview.spec.js:473-486 — a saved build with an unverified mode reads
    // "game mode not verified", not "no build imported".
    let state = play(
        "overlay-visible",
        seeded_prefs(),
        |live| {
            live["queueId"] = json!(99999);
            live["gameMode"] = json!("UNKNOWN");
        },
        Duration::ZERO,
    );
    let model = model_of(&state, Lang::En);
    assert_eq!(
        model.view,
        View::Note("900 G \u{2014} game mode not verified".to_owned())
    );
}

#[test]
fn a_saved_build_without_verified_items_is_not_called_missing() {
    // overlay.js:379-383 — the list exists but no entry passes the target rule.
    let mut prefs = seeded_prefs();
    prefs.insert(
        "builds_v2".to_owned(),
        json!({
            "default": { "builds": [{ "name": "x", "items": [999999], "off": [] }], "active": 0 },
            "perChamp": {},
        })
        .to_string(),
    );
    let state = play("overlay-visible", prefs, |_| {}, Duration::ZERO);
    let model = model_of(&state, Lang::En);
    assert_eq!(
        model.view,
        View::Note("900 G \u{2014} saved build: item data not verified".to_owned())
    );
}

#[test]
fn skipped_steps_and_deselected_entries_leave_the_build() {
    // shared.js:853 effectiveBuild and :1156 getBuild — a skip consumes one
    // matching id, `off` holds positions.
    let skipped = with_pref(scenario("ingame-early"), "skips_v1", "[6653]");
    let (target, _) = {
        let model = model_of(&skipped, Lang::En);
        let (target, components) = rows(&model);
        (target.clone(), components.to_vec())
    };
    assert_eq!(target.name, "Sorcerer's Shoes");

    let mut prefs = seeded_prefs();
    prefs.insert(
        "builds_v2".to_owned(),
        json!({
            "default": { "builds": [{ "name": "x", "items": [6653, 3020, 3089], "off": [0, 1] }], "active": 0 },
            "perChamp": {},
        })
        .to_string(),
    );
    prefs.remove("currentChamp");
    let off = play("ingame-early", prefs, |_| {}, Duration::ZERO);
    let model = model_of(&off, Lang::En);
    assert_eq!(rows(&model).0.name, "Rabadon's Deathcap");
}

#[test]
fn the_champion_build_follows_the_live_champion() {
    // shared.js:1134 activeBuildSource — the champion's favourite wins while
    // the pick matches the live champion, otherwise the default build.
    let mut prefs = seeded_prefs();
    prefs.insert(
        "builds_v2".to_owned(),
        json!({
            "default": { "builds": [{ "name": "d", "items": [6653], "off": [] }], "active": 0 },
            "perChamp": { "103": { "builds": [{ "name": "c", "items": [3089], "off": [], "fav": true }], "active": 0 } },
        })
        .to_string(),
    );
    let champion = play("ingame-early", prefs.clone(), |_| {}, Duration::ZERO);
    assert_eq!(
        rows(&model_of(&champion, Lang::En)).0.name,
        "Rabadon's Deathcap"
    );

    prefs.insert(
        "currentChamp".to_owned(),
        json!({ "id": 222, "name": "Jinx" }).to_string(),
    );
    let other = play("ingame-early", prefs, |_| {}, Duration::ZERO);
    assert_eq!(
        rows(&model_of(&other, Lang::En)).0.name,
        "Liandry's Torment"
    );
}

#[test]
fn a_manual_target_wins_until_it_is_owned() {
    // shared.js:1074 resolveTarget.
    let manual = with_pref(
        with_pref(scenario("ingame-gold-short"), "targetMode_v1", "manual"),
        "flexTarget_v1",
        "3089",
    );
    let model = model_of(&manual, Lang::En);
    let (target, components) = rows(&model);
    assert_eq!(target.name, "Rabadon's Deathcap");
    assert_eq!(components.len(), 2, "two Needlessly Large Rods");

    let owned = play(
        "ingame-gold-short",
        {
            let mut prefs = seeded_prefs();
            prefs.insert("targetMode_v1".to_owned(), "manual".to_owned());
            prefs.insert("flexTarget_v1".to_owned(), "3089".to_owned());
            prefs
        },
        |live| live["items"] = json!([3089]),
        Duration::ZERO,
    );
    assert_eq!(
        rows(&model_of(&owned, Lang::En)).0.name,
        "Liandry's Torment",
        "an owned manual target falls back to the build order"
    );
}

#[test]
fn the_build_mode_ignores_a_stored_flex_target() {
    let state = with_pref(scenario("ingame-early"), "flexTarget_v1", "3089");
    assert_eq!(
        rows(&model_of(&state, Lang::En)).0.name,
        "Liandry's Torment"
    );
}

#[test]
fn the_icon_mode_names_the_data_dragon_url_of_each_row() {
    // overlay.js:309 — `iconUrl(id) || itemIconUrl(id)` only in icon mode.
    let name_mode = model_of(&scenario("ingame-early"), Lang::En);
    assert!(!name_mode.icon_mode);
    assert!(rows(&name_mode).0.icon_url.is_none());

    let icon_mode = model_of(
        &with_pref(scenario("ingame-early"), "overlayItemMode_v1", "icon"),
        Lang::En,
    );
    assert!(icon_mode.icon_mode);
    let (target, components) = rows(&icon_mode);
    assert_eq!(
        target.icon_url.as_deref(),
        Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/6653.png")
    );
    assert_eq!(
        components[1].icon_url.as_deref(),
        Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3147.png")
    );
}

#[test]
fn the_item_table_reply_becomes_a_priceable_database() {
    let db = item_db();
    let context =
        companion_core::items::ItemContext::from(&companion_core::context::normalize_context(
            &json!({ "queueId": 420, "gameMode": "CLASSIC", "mapId": 11, "championId": 103 }),
        ));
    assert!(db.can_price_item(6653, Some(&context)));
    assert_eq!(db.item(6653).map(|item| item.gold), Some(3000));
    assert!(item_db_from_replies(&json!("not a table"), None).is_none());
    assert!(item_db_from_replies(&json!({}), None).is_none());
}

fn panel_harness(
    model: NextBuyModel,
    icons: IconCache,
    language: &'static str,
) -> Harness<'static> {
    let theme = Theme::overlay();
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 140.0))
        .build_ui(move |ui| {
            if !fonts_ready {
                install_test_fonts(ui.ctx());
                fonts_ready = true;
            }
            theme.apply(ui.ctx());
            let ctx = PanelCtx {
                theme: &theme,
                language,
            };
            next_buy::paint_with(ui, &model, &ctx, &icons, next_buy::MIN_CONTENT_WIDTH);
        });
    harness.run();
    harness
}

fn bar_values(harness: &Harness<'_>) -> Vec<f64> {
    harness
        .query_all_by_role(Role::ProgressIndicator)
        .map(|node| node.accesskit_node().numeric_value().expect("a bar value"))
        .collect()
}

#[test]
fn the_panel_paints_names_gold_texts_and_one_bar_per_row() {
    let model = model_of(&scenario("ingame-early"), Lang::En);
    let harness = panel_harness(model, IconCache::detached(), "en");

    let target = harness.get_by_label("Liandry's Torment");
    let component = harness.get_by_label("Fated Ashes");
    assert!(
        target.rect().top() < component.rect().top(),
        "the target sits above its components"
    );
    harness.get_by_label("\u{2212}2,100 g");
    harness.get_by_label("\u{2212}1,300 g");
    harness.get_by_label("buy now!");
    harness.get_by_label("Haunting Guise");
    // The bar fills in proportion to the gold (overlay.js:292-294).
    assert_eq!(bar_values(&harness), vec![30.0, 100.0, 0.0]);
}

#[test]
fn the_panel_paints_its_korean_texts() {
    // The Hangul "buy now" and the note reach a face behind the plate's
    // monospace instead of a missing glyph.
    let is_hangul = |text: &str| text.chars().any(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c));
    let model = model_of(&scenario("ingame-early"), Lang::Ko);
    let shown = texts(&model);
    assert!(
        shown.iter().any(|(_, text, _)| is_hangul(text)),
        "{shown:?}"
    );
    let harness = panel_harness(model, IconCache::detached(), "ko");
    for (name, text, _) in &shown {
        harness.get_by_label(name);
        harness.get_by_label(text);
    }

    let mut prefs = seeded_prefs();
    prefs.remove("builds_v2");
    let state = play("overlay-visible", prefs, |_| {}, Duration::ZERO);
    let View::Note(note) = model_of(&state, Lang::Ko).view else {
        panic!("a missing build is a note");
    };
    assert!(is_hangul(&note), "{note}");
    let harness = panel_harness(model_of(&state, Lang::Ko), IconCache::detached(), "ko");
    harness.get_by_label(&note);
}

#[test]
fn a_nearly_funded_target_shows_a_nearly_full_bar() {
    let harness = panel_harness(
        model_of(&scenario("ingame-gold-short"), Lang::En),
        IconCache::detached(),
        "en",
    );
    harness.get_by_label("\u{2212}200 g");
    assert_eq!(bar_values(&harness), vec![93.0, 100.0, 100.0]);
}

#[test]
fn an_owned_component_paints_the_check_mark() {
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| live["items"] = json!([2508]),
        Duration::ZERO,
    );
    let harness = panel_harness(model_of(&state, Lang::En), IconCache::detached(), "en");
    harness.get_by_label("\u{2713}");
}

#[test]
fn the_note_paints_one_row_and_no_bar() {
    let mut prefs = seeded_prefs();
    prefs.remove("builds_v2");
    let state = play("overlay-visible", prefs, |_| {}, Duration::ZERO);
    let harness = panel_harness(model_of(&state, Lang::En), IconCache::detached(), "en");
    harness.get_by_label("900 G \u{2014} no build imported");
    assert!(bar_values(&harness).is_empty());
}

#[test]
fn a_hidden_panel_paints_nothing() {
    for name in ["ingame-full-build", "overlay-hidden"] {
        let harness = panel_harness(
            model_of(&scenario(name), Lang::En),
            IconCache::detached(),
            "en",
        );
        assert!(
            harness.query_by_label_contains("Liandry").is_none(),
            "{name}"
        );
        assert!(harness.query_by_label_contains(" g").is_none(), "{name}");
        assert!(bar_values(&harness).is_empty(), "{name}");
    }
}

#[test]
fn the_icon_mode_keeps_a_placeholder_until_the_image_arrives() {
    // overlay.js:308-335 — an `img` with alt text; it holds its box before
    // the source loads.
    let state = with_pref(scenario("ingame-early"), "overlayItemMode_v1", "icon");
    let model = model_of(&state, Lang::En);
    let (cache, mut requests) = IconCache::new();
    let mut harness = panel_harness(model, cache.clone(), "en");

    let mut asked = Vec::new();
    while let Ok(url) = requests.try_recv() {
        asked.push(url);
    }
    asked.sort();
    assert_eq!(
        asked,
        vec![
            "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/2508.png",
            "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/3147.png",
            "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/6653.png",
        ]
    );
    // The alt text names every placeholder and the row has no name span.
    let placeholder = harness.get_by_label("Liandry's Torment");
    let before = placeholder.rect().size();
    assert_eq!(
        before,
        egui::vec2(24.0, 24.0),
        "a 22 px image plus its 1 px border on every side"
    );
    harness.get_by_label("Fated Ashes");

    for url in &asked {
        cache.deliver(url, Ok(common_png()));
    }
    harness.run();
    // The image takes over the same box, and no further request goes out.
    let image = harness.get_by_label("Liandry's Torment");
    assert_eq!(image.rect().size(), before);
    assert!(requests.try_recv().is_err());
}

#[test]
fn a_failed_icon_falls_back_to_the_name() {
    // overlay.js:317-329 — after the retry the img is replaced by the name.
    let state = with_pref(scenario("ingame-early"), "overlayItemMode_v1", "icon");
    let (cache, _requests) = IconCache::new();
    let model = model_of(&state, Lang::En);
    let mut harness = panel_harness(model, cache.clone(), "en");
    cache.deliver(
        "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/6653.png",
        Err("host refused".to_owned()),
    );
    harness.run();
    let name = harness.get_by_label("Liandry's Torment");
    assert!(
        name.rect().width() > 24.0,
        "the name text replaced the 24 px icon box"
    );
}

/// A 22x22 PNG, base64, the way `get_image` answers.
fn common_png() -> String {
    use base64::Engine;
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 22, 22);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        let pixels: Vec<u8> = (0..22 * 22)
            .flat_map(|index| {
                let (x, y) = (index % 22, index / 22);
                if x < 2 || y < 2 || x > 19 || y > 19 {
                    [0x2a, 0x2a, 0x2a, 0xff]
                } else {
                    [0xc8, 0x96, 0x3c, 0xff]
                }
            })
            .collect();
        writer.write_image_data(&pixels).expect("png data");
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn snapshot(name: &str, model: NextBuyModel, icons: IconCache) {
    let mut harness = panel_harness(model, icons, "en");
    harness.fit_contents();
    harness.snapshot(name);
}

#[test]
fn snapshot_ingame_early() {
    snapshot(
        "next_buy_ingame-early",
        model_of(&scenario("ingame-early"), Lang::En),
        IconCache::detached(),
    );
}

#[test]
fn snapshot_ingame_gold_short() {
    snapshot(
        "next_buy_ingame-gold-short",
        model_of(&scenario("ingame-gold-short"), Lang::En),
        IconCache::detached(),
    );
}

#[test]
fn snapshot_ingame_mid() {
    snapshot(
        "next_buy_ingame-mid",
        model_of(&scenario("ingame-mid"), Lang::En),
        IconCache::detached(),
    );
}

#[test]
fn snapshot_ingame_full_build() {
    snapshot(
        "next_buy_ingame-full-build",
        model_of(&scenario("ingame-full-build"), Lang::En),
        IconCache::detached(),
    );
}

#[test]
fn snapshot_full_gold() {
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| live["gold"] = json!(9999),
        Duration::ZERO,
    );
    snapshot(
        "next_buy_full-gold",
        model_of(&state, Lang::En),
        IconCache::detached(),
    );
}

#[test]
fn snapshot_owned_component() {
    let state = play(
        "ingame-early",
        seeded_prefs(),
        |live| live["items"] = json!([2508]),
        Duration::ZERO,
    );
    snapshot(
        "next_buy_owned-component",
        model_of(&state, Lang::En),
        IconCache::detached(),
    );
}

#[test]
fn snapshot_no_build() {
    let mut prefs = seeded_prefs();
    prefs.remove("builds_v2");
    let state = play("overlay-visible", prefs, |_| {}, Duration::ZERO);
    snapshot(
        "next_buy_no-build",
        model_of(&state, Lang::En),
        IconCache::detached(),
    );
}

#[test]
fn snapshot_icon_mode() {
    let state = with_pref(scenario("ingame-early"), "overlayItemMode_v1", "icon");
    let (cache, mut requests) = IconCache::new();
    let model = model_of(&state, Lang::En);
    // The first frame asks for the images; the shot is taken with them loaded.
    let mut harness = panel_harness(model, cache.clone(), "en");
    while let Ok(url) = requests.try_recv() {
        cache.deliver(&url, Ok(common_png()));
    }
    harness.run();
    harness.fit_contents();
    harness.snapshot("next_buy_icon-mode");
}

/// A model with one situational alternative under a plain target row,
/// built through the core conversion so the reason and cost texts are
/// the model's own.
fn alternative_model(lang: Lang, icon_mode: bool) -> NextBuyModel {
    use companion_core::overlay::next_buy::AlternativeRow as OverlayAlternativeRow;
    use companion_core::overlay::situational_buy::{AlternativeBuy, SituationalSignal};

    let alt = AlternativeBuy {
        item_id: 3033,
        name: "Mortal Reminder".to_owned(),
        icon_url: Some(
            "https://ddragon.leagueoflegends.com/cdn/16.24.1/img/item/3033.png".to_owned(),
        ),
        signal: SituationalSignal::EnemyLifesteal,
        reason_key: "live.buy.enemyLifesteal",
        enemy_count: 2,
        net_cost: 3000,
    };
    let mut row: OverlayAlternativeRow = (alt, lang).into();
    if !icon_mode {
        row.icon_url = None;
    }
    NextBuyModel {
        view: View::Rows {
            target: Row {
                id: 3031,
                name: "Infinity Edge".to_owned(),
                icon_url: icon_mode.then_some(
                    "https://ddragon.leagueoflegends.com/cdn/16.24.1/img/item/3031.png".to_owned(),
                ),
                percent: 40,
                ready: false,
                done: false,
                gold_text: "\u{2212}2,100 g".to_owned(),
            },
            components: vec![],
        },
        icon_mode,
        opacity_percent: 55.0,
        emptied: false,
        alternatives: vec![row],
    }
}

#[test]
fn the_alternative_row_wraps_at_the_panel_width_and_shows_its_cost() {
    // The long German reason plus the German-grouped net cost: one
    // wrapped text at the panel width, under the target.
    let harness = panel_harness(
        alternative_model(Lang::De, false),
        IconCache::detached(),
        "de",
    );
    let text = "Mortal Reminder \u{2014} 2 Gegner mit Lebensraub-Items \u{2014} 3.000 g";
    let alternative = harness.get_by_label(text);
    assert!(
        alternative.rect().width() <= next_buy::MIN_CONTENT_WIDTH,
        "the alternative wraps at the panel width: {:?}",
        alternative.rect()
    );
    assert!(
        alternative.rect().height() > 20.0,
        "the alternative takes more than one line: {:?}",
        alternative.rect()
    );
    let target = harness.get_by_label("Infinity Edge");
    assert!(target.rect().top() < alternative.rect().top());
}

#[test]
fn the_alternative_row_honours_icon_mode() {
    let (cache, mut requests) = IconCache::new();
    let harness = panel_harness(alternative_model(Lang::En, true), cache.clone(), "en");
    let mut asked = Vec::new();
    while let Ok(url) = requests.try_recv() {
        asked.push(url);
    }
    assert!(
        asked.iter().any(|url| url.ends_with("/3033.png")),
        "the alternative's icon is asked for: {asked:?}"
    );
    let icon = harness.get_by_label("Mortal Reminder");
    assert_eq!(
        icon.rect().size(),
        egui::vec2(20.0, 20.0),
        "an 18 px component icon plus its 1 px border on every side"
    );
}

#[test]
fn snapshot_alternative_german() {
    snapshot(
        "next_buy_alternative-german",
        alternative_model(Lang::De, false),
        IconCache::detached(),
    );
}

#[test]
fn snapshot_alternative_icon_mode() {
    let (cache, mut requests) = IconCache::new();
    let mut harness = panel_harness(alternative_model(Lang::En, true), cache.clone(), "en");
    while let Ok(url) = requests.try_recv() {
        cache.deliver(&url, Ok(common_png()));
    }
    harness.run();
    harness.fit_contents();
    harness.snapshot("next_buy_alternative-icon-mode");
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

#[test]
fn the_panel_colours_are_the_computed_styles_of_the_overlay_document() {
    let colors = next_buy::Colors::css();
    let checks = [
        ("next_buy.name", colors.name),
        ("next_buy.component_name", colors.component_name),
        ("next_buy.icon_border", colors.icon_border),
        ("next_buy.component_icon_border", colors.icon_border),
        ("next_buy.ready_icon_border", colors.ready_icon_border),
        ("next_buy.bar_fill", colors.bar_fill),
        ("next_buy.gold", colors.gold),
        ("next_buy.border", colors.border),
    ];
    for (key, expected) in checks {
        assert_eq!(
            expected,
            common::overlay_element(key),
            "{key} differs from the computed overlay document"
        );
    }
}

#[test]
fn the_panel_measures_match_overlay_html() {
    // The rules of the deleted `ui/overlay.html`, frozen by Ticket 63.
    let html = std::fs::read_to_string(
        repo_root().join("crates/companion-overlay/tests/fixtures/legacy-overlay.css"),
    )
    .expect("the frozen overlay rules");
    let plate = rule(&html, "#panel, #timers, .opanel");
    assert!(plate.contains("padding: 7px 9px"));
    assert_eq!(next_buy::PLATE_PADDING, egui::vec2(9.0, 7.0));
    assert!(html.contains("min-width: calc(var(--s-6) * 10)"));
    assert_eq!(next_buy::MIN_CONTENT_WIDTH, 320.0, "--s-6 is 32px");
}

/// A scenario with the build hotkeys bound the way a saved storage has them
/// (`F7` back, `F8` forward): confirmed values, so a later change from the main
/// window is not held back by a write of the overlay's own that is still out.
fn hotkey_scenario(name: &str) -> OverlayState {
    let mut prefs = seeded_prefs();
    prefs.insert(
        "buildHotkeys_v1".to_owned(),
        r#"{"previous":"F7","next":"F8"}"#.to_owned(),
    );
    play(name, prefs, |_| {}, Duration::ZERO)
}

fn hotkey_state() -> OverlayState {
    hotkey_scenario("ingame-early")
}

/// The `live` payload of a scenario, as the backend would send it next.
fn live_of(name: &str) -> Value {
    scenario(name)
        .live()
        .expect("the scenario has a live event")
        .value
        .raw
        .as_ref()
        .clone()
}

fn tick(state: &mut OverlayState, live: Value) {
    state.apply(&event(EventName::Live, live), Duration::ZERO);
}

/// A `global-key` edge as the pipe loop applies it: the store judges the press
/// at once, with the item table of this moment (`items`), and returns the
/// writes the press made.
fn press(state: &mut OverlayState, items: Option<&ItemDb>, key: &str, down: bool) -> Vec<Mutation> {
    state.apply_with(
        &event(EventName::GlobalKey, json!({ "key": key, "down": down })),
        Duration::ZERO,
        items,
    )
}

/// `app-storage-changed` of the main window: `value` null removes the key.
fn storage_changed(state: &mut OverlayState, key: &str, value: Option<&str>) {
    state.apply(
        &event(
            EventName::AppStorageChanged,
            json!({ "key": key, "value": value, "sourceId": "main" }),
        ),
        Duration::ZERO,
    );
}

fn written(mutations: &[Mutation]) -> Vec<(String, String)> {
    mutations
        .iter()
        .map(|mutation| match &mutation.write {
            WriteCommand::Set { key, value } => (key.clone(), value.clone()),
            WriteCommand::Remove { key } => (key.clone(), "<removed>".to_owned()),
        })
        .collect()
}

fn target_pair(id: &str) -> Vec<(String, String)> {
    vec![
        ("flexTarget_v1".to_owned(), id.to_owned()),
        ("targetMode_v1".to_owned(), "manual".to_owned()),
    ]
}

#[test]
fn the_next_key_moves_the_target_one_step_and_saves_it_like_the_js() {
    // main.js:5886 listen("global-key") + setManualTarget(id, "hotkey"):
    // setFlexTarget(id) = JSON.stringify(id), then setTargetMode("manual").
    let db = item_db();
    let mut state = hotkey_state();
    let writes = press(&mut state, Some(&db), "F8", true);
    assert_eq!(written(&writes), target_pair("3020"));

    // The store carries the manual target the moment the press is applied, so
    // the panel and the next press start from it.
    let model = model_in(&state);
    assert_eq!(rows(&model).0.name, "Sorcerer's Shoes");
    let writes = press(&mut state, Some(&db), "F8", true);
    assert_eq!(
        written(&writes),
        vec![("flexTarget_v1".to_owned(), "3089".to_owned())],
        "the mode is already manual, so only the target is written"
    );
}

#[test]
fn the_cycle_wraps_in_both_directions() {
    let db = item_db();
    let mut state = hotkey_state();
    let writes = press(&mut state, Some(&db), "F7", true);
    assert_eq!(
        written(&writes),
        target_pair("3089"),
        "previous from the first entry wraps to the last"
    );
    let writes = press(&mut state, Some(&db), "F8", true);
    assert_eq!(
        written(&writes),
        vec![("flexTarget_v1".to_owned(), "6653".to_owned())]
    );
}

#[test]
fn only_the_bound_key_edges_in_a_game_count() {
    let db = item_db();
    let mut state = hotkey_state();
    assert!(press(&mut state, Some(&db), "F9", true).is_empty());
    assert!(press(&mut state, Some(&db), "F8", false).is_empty());
    assert_eq!(
        state.prefs().get("flexTarget_v1"),
        None,
        "an unbound key and a release edge do nothing"
    );

    // Outside a match the key is ignored (main.js:5889 `!wasInGame`).
    let mut lobby = hotkey_scenario("overlay-hidden");
    assert!(press(&mut lobby, Some(&db), "F8", true).is_empty());
}

#[test]
fn a_press_acts_when_it_arrives_and_its_release_adds_nothing() {
    let db = item_db();
    let mut state = hotkey_state();
    let writes = press(&mut state, Some(&db), "F8", true);
    assert_eq!(written(&writes), target_pair("3020"));
    assert!(
        press(&mut state, Some(&db), "F8", false).is_empty(),
        "an edge is handled once"
    );
}

#[test]
fn two_presses_step_twice() {
    let db = item_db();
    let mut state = hotkey_state();
    let mut writes = press(&mut state, Some(&db), "F8", true);
    writes.extend(press(&mut state, Some(&db), "F8", false));
    writes.extend(press(&mut state, Some(&db), "F8", true));
    assert_eq!(
        written(&writes),
        vec![
            ("flexTarget_v1".to_owned(), "3020".to_owned()),
            ("targetMode_v1".to_owned(), "manual".to_owned()),
            ("flexTarget_v1".to_owned(), "3089".to_owned()),
        ]
    );
}

#[test]
fn a_press_before_the_catalog_loaded_is_dropped() {
    // main.js:5889 `!LolData.items`: the edge is gone, not queued.
    let db = item_db();
    let mut state = hotkey_state();
    assert!(press(&mut state, None, "F8", true).is_empty());
    assert_eq!(state.prefs().get("flexTarget_v1"), None);

    // The table arriving later does not bring the press back.
    tick(&mut state, live_of("ingame-early"));
    assert_eq!(state.prefs().get("flexTarget_v1"), None);
    assert_eq!(
        written(&press(&mut state, Some(&db), "F8", true)),
        target_pair("3020"),
        "a press made once the table is there works"
    );
}

#[test]
fn a_press_in_the_lobby_is_not_judged_by_the_game_that_starts_after_it() {
    // Lobby payload, F8, first in-game payload: the JS dropped the press
    // (`!wasInGame` at the time of the press), and nothing may bring it back
    // when the game starts.
    let db = item_db();
    let mut state = hotkey_scenario("overlay-hidden");
    assert!(press(&mut state, Some(&db), "F8", true).is_empty());
    tick(&mut state, live_of("ingame-early"));
    assert_eq!(state.prefs().get("flexTarget_v1"), None);
    assert_eq!(state.prefs().get("targetMode_v1"), None);

    // The next press, in the game, counts.
    assert_eq!(
        written(&press(&mut state, Some(&db), "F8", true)),
        target_pair("3020")
    );
}

#[test]
fn a_press_in_a_game_that_ends_afterwards_still_counts() {
    // The JS handled the press while `wasInGame` was true; the end of the game
    // a moment later does not take it back.
    let db = item_db();
    let mut state = hotkey_state();
    let writes = press(&mut state, Some(&db), "F8", true);
    tick(&mut state, json!({ "inGame": false }));
    assert_eq!(written(&writes), target_pair("3020"));
    assert_eq!(state.prefs().get("flexTarget_v1"), Some("3020"));
}

#[test]
fn each_press_sees_the_purchases_of_its_own_moment() {
    // F8 at the start (owned: nothing), a purchase, F8 again. The first press
    // steps from Liandry's to the boots; the second one starts from them with
    // Liandry's owned and steps to Rabadon's.
    let db = item_db();
    let mut state = hotkey_state();
    let mut writes = press(&mut state, Some(&db), "F8", true);
    tick(&mut state, live_of("ingame-mid"));
    writes.extend(press(&mut state, Some(&db), "F8", true));
    assert_eq!(
        written(&writes),
        vec![
            ("flexTarget_v1".to_owned(), "3020".to_owned()),
            ("targetMode_v1".to_owned(), "manual".to_owned()),
            ("flexTarget_v1".to_owned(), "3089".to_owned()),
        ]
    );
}

#[test]
fn presses_build_on_each_other_like_the_js_handler_runs() {
    // `setManualTarget` stores the target before the next event is handled, so
    // every press steps from the target the one before it chose.
    let db = item_db();
    let mut state = hotkey_state();
    let mut writes = Vec::new();
    for (key, down) in [
        ("F8", true),
        ("F8", false),
        ("F8", true),
        ("F7", true),
        ("F7", true),
    ] {
        writes.extend(press(&mut state, Some(&db), key, down));
    }
    assert_eq!(
        written(&writes),
        vec![
            ("flexTarget_v1".to_owned(), "3020".to_owned()),
            ("targetMode_v1".to_owned(), "manual".to_owned()),
            ("flexTarget_v1".to_owned(), "3089".to_owned()),
            ("flexTarget_v1".to_owned(), "3020".to_owned()),
            ("flexTarget_v1".to_owned(), "6653".to_owned()),
        ]
    );
    assert_eq!(state.prefs().get("flexTarget_v1"), Some("6653"));
}

#[test]
fn a_press_is_judged_by_the_bindings_of_its_arrival() {
    // F8 is bound, F8 goes down, the main window then unbinds it, F8 comes
    // up. The JS handler ran at the press and saved the target; a binding
    // that disappears afterwards does not take that back.
    let db = item_db();
    let mut state = hotkey_state();
    let writes = press(&mut state, Some(&db), "F8", true);
    storage_changed(&mut state, "buildHotkeys_v1", None);
    press(&mut state, Some(&db), "F8", false);
    assert_eq!(written(&writes), target_pair("3020"));
    assert_eq!(state.prefs().get("flexTarget_v1"), Some("3020"));
}

#[test]
fn a_press_after_the_unbinding_does_nothing() {
    let db = item_db();
    let mut state = hotkey_state();
    storage_changed(&mut state, "buildHotkeys_v1", None);
    assert!(press(&mut state, Some(&db), "F8", true).is_empty());
    assert_eq!(state.prefs().get("flexTarget_v1"), None);
    assert_eq!(state.prefs().get("targetMode_v1"), None);

    // The same holds for a rebinding: the press follows the newest binding.
    storage_changed(
        &mut state,
        "buildHotkeys_v1",
        Some(r#"{"previous":"F6","next":"F9"}"#),
    );
    assert!(press(&mut state, Some(&db), "F8", true).is_empty());
    assert_eq!(
        written(&press(&mut state, Some(&db), "F9", true)),
        target_pair("3020")
    );
}

#[test]
fn a_bought_out_build_has_no_target_to_move_to() {
    let db = item_db();
    let mut state = hotkey_scenario("ingame-full-build");
    assert!(press(&mut state, Some(&db), "F8", true).is_empty());
}

#[test]
fn equal_keys_leave_only_the_previous_binding() {
    // shared.js:875 getBuildHotkeys — `next === previous` is unbound on purpose.
    let db = item_db();
    let mut state = with_pref(
        scenario("ingame-early"),
        "buildHotkeys_v1",
        r#"{"previous":"F7","next":"F7"}"#,
    );
    let writes = press(&mut state, Some(&db), "F7", true);
    assert_eq!(written(&writes), target_pair("3089"), "F7 goes backwards");
}

/// Records the storage writes the shell hands to its host, in order.
#[derive(Default)]
struct RecordingShell {
    writes: Mutex<Vec<(String, String)>>,
}

impl Shell for RecordingShell {
    fn save_panel_pos(&self, mutation: Mutation) {
        self.writes
            .lock()
            .expect("recording mutex")
            .extend(written(&[mutation]));
    }

    fn finish_move_mode(&self) {}
}

struct ShellRig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    shell: Arc<RecordingShell>,
    catalog: ItemCatalog,
}

impl ShellRig {
    /// One event of the pipe loop: applied to the shared store under its lock,
    /// with the item table of this moment and the shell the writes leave by.
    fn feed(&self, name: EventName, payload: Value, received: Duration) {
        let mut state = self.shared.lock().expect("state");
        apply_event(
            &mut state,
            &event(name, payload),
            received,
            self.catalog.get().as_deref(),
            &*self.shell,
        );
    }
}

fn shell_rig(state: OverlayState) -> ShellRig {
    let catalog = ItemCatalog::new();
    catalog.set(item_db());
    shell_rig_with(state, catalog)
}

fn shell_rig_with(state: OverlayState, catalog: ItemCatalog) -> ShellRig {
    // The store's clock is the harness's frame time, so a test moves it with
    // `run_steps`, and the receipts it stamps by hand (`Duration::ZERO`, the
    // frame time) sit on the line the frame judges them on.
    let egui_ctx = Arc::new(OnceLock::<egui::Context>::new());
    let frame_clock = {
        let egui_ctx = Arc::clone(&egui_ctx);
        PageClock::from_fn(move || {
            egui_ctx
                .get()
                .map_or(0.0, |ctx| ctx.input(|input| input.time))
        })
    };
    let mut state = state.with_page_clock(frame_clock);
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    let shared = Arc::new(Mutex::new(state.clone()));
    let shell = Arc::new(RecordingShell::default());
    let app = OverlayApp::new(state, true)
        .with_shared(Arc::clone(&shared))
        .with_shell(Arc::clone(&shell) as Arc<dyn Shell>)
        .with_catalog(catalog.clone());
    // The eframe variant hands the app the whole window as its Ui, like the
    // real shell gets it (the plain Ui variant adds an 8 px margin, which
    // would move every edge of the 1920x1080 view). 50 ms frames, so a test
    // can let more than the 1200 ms evidence life pass in a few dozen steps.
    let harness = Harness::builder()
        .with_size(egui::vec2(1920.0, 1080.0))
        .with_step_dt(0.05)
        .build_eframe(move |cc| {
            install_test_fonts(&cc.egui_ctx);
            let _ = egui_ctx.set(cc.egui_ctx.clone());
            app
        });
    ShellRig {
        harness,
        shared,
        shell,
        catalog,
    }
}

#[test]
fn the_shell_paints_the_panel() {
    let mut rig = shell_rig(scenario("ingame-early"));
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Liandry's Torment");
    rig.harness.get_by_label("\u{2212}2,100 g");
}

#[test]
fn the_age_of_the_evidence_does_not_take_the_panel_off_the_screen() {
    // `render` (overlay.js:356-439) paints from the last `live` payload and
    // asks for no evidence age: neither a receipt older than the 1200 ms TTL
    // nor an observation long past hides the plate. `evidenceRemainingMs`
    // gates the inhibitor and relic layers and the jungle route, not this.
    let mut rig = shell_rig(scenario("ingame-early"));
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("Liandry's Torment").is_some());
    rig.harness.run_steps(30);
    assert!(
        rig.harness.query_by_label("Liandry's Torment").is_some(),
        "over a second without a live event"
    );

    // A tick whose observation is a minute old, received just now.
    let now = rig.harness.ctx.input(|input| input.time);
    let wall_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_millis() as u64;
    rig.shared.lock().expect("state").apply(
        &event(
            EventName::Live,
            json!({
                "inGame": true, "mode": "RIFT", "gameMode": "CLASSIC", "queueId": 420,
                "mapId": 11, "championId": 103, "champion": "Ahri", "gold": 2800,
                "items": [], "gameTime": 961, "observedAtUnixMs": wall_ms - 60_000,
            }),
        ),
        Duration::from_secs_f64(now),
    );
    rig.harness.run_steps(1);
    rig.harness.get_by_label("Liandry's Torment");
    rig.harness.get_by_label("\u{2212}200 g");
}

#[test]
fn the_switch_and_the_hold_key_decide_before_the_panel_paints() {
    let off = with_pref(scenario("ingame-early"), "itemProgress_v1", "0");
    let mut rig = shell_rig(off);
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("Liandry's Torment").is_none());

    let mut prefs = seeded_prefs();
    prefs.insert(
        "overlayHold_v1".to_owned(),
        json!({ "panel": { "mode": "hold", "key": "Tab" } }).to_string(),
    );
    let held = play("ingame-early", prefs, |_| {}, Duration::ZERO);
    let mut rig = shell_rig(held);
    rig.harness.run_steps(2);
    assert!(
        rig.harness.query_by_label("Liandry's Torment").is_none(),
        "hold mode hides the panel until Tab is down"
    );
    rig.shared.lock().expect("state").apply(
        &event(EventName::GlobalKey, json!({ "key": "Tab", "down": true })),
        Duration::from_millis(500),
    );
    rig.harness.run_steps(1);
    // Tab opens every hold panel that keeps its default, the item value panel
    // too, whose roster names the same item as an image.
    rig.harness
        .get_by_role_and_label(Role::Label, "Liandry's Torment");
}

#[test]
fn a_build_hotkey_changes_the_painted_target_and_leaves_through_the_shell() {
    let mut rig = shell_rig(hotkey_state());
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Liandry's Torment");

    rig.feed(
        EventName::GlobalKey,
        json!({ "key": "F8", "down": true }),
        Duration::from_millis(500),
    );
    rig.feed(
        EventName::GlobalKey,
        json!({ "key": "F8", "down": false }),
        Duration::from_millis(520),
    );
    // The press left through the shell when it arrived, before any frame.
    assert_eq!(
        rig.shell.writes.lock().expect("recording mutex").clone(),
        target_pair("3020")
    );
    rig.harness.run_steps(1);

    rig.harness.get_by_label("Sorcerer's Shoes");
    assert!(rig.harness.query_by_label("Liandry's Torment").is_none());
    let writes = rig.shell.writes.lock().expect("recording mutex").clone();
    assert_eq!(writes, target_pair("3020"), "the frame writes nothing");
    // The shared store holds the optimistic value, so the next frame does not
    // start from the old target again.
    let stored = rig
        .shared
        .lock()
        .expect("state")
        .prefs()
        .get("flexTarget_v1")
        .map(str::to_owned);
    assert_eq!(stored.as_deref(), Some("3020"));
}

#[test]
fn a_binding_removed_before_the_frame_does_not_take_the_press_back() {
    // F8 down, then the main window unbinds F8, then the frame. The JS handler
    // had saved the target when the press arrived; judging the press at the
    // frame, against the bindings of that moment, would drop it.
    let mut rig = shell_rig(hotkey_state());
    rig.harness.run_steps(2);
    rig.feed(
        EventName::GlobalKey,
        json!({ "key": "F8", "down": true }),
        Duration::from_millis(500),
    );
    rig.feed(
        EventName::AppStorageChanged,
        json!({ "key": "buildHotkeys_v1", "value": null, "sourceId": "main" }),
        Duration::from_millis(510),
    );
    rig.harness.run_steps(1);

    assert_eq!(
        rig.shell.writes.lock().expect("recording mutex").clone(),
        target_pair("3020"),
        "the press was saved"
    );
    rig.harness.get_by_label("Sorcerer's Shoes");
    assert_eq!(
        rig.shared
            .lock()
            .expect("state")
            .prefs()
            .get("flexTarget_v1"),
        Some("3020")
    );
}

#[test]
fn a_press_after_the_binding_was_removed_saves_nothing() {
    let mut rig = shell_rig(hotkey_state());
    rig.harness.run_steps(2);
    rig.feed(
        EventName::AppStorageChanged,
        json!({ "key": "buildHotkeys_v1", "value": null, "sourceId": "main" }),
        Duration::from_millis(500),
    );
    rig.feed(
        EventName::GlobalKey,
        json!({ "key": "F8", "down": true }),
        Duration::from_millis(510),
    );
    rig.harness.run_steps(1);

    assert!(rig.shell.writes.lock().expect("recording mutex").is_empty());
    rig.harness.get_by_label("Liandry's Torment");
    assert_eq!(
        rig.shared
            .lock()
            .expect("state")
            .prefs()
            .get("flexTarget_v1"),
        None
    );
}

#[test]
fn the_hotkey_writes_ride_the_fifo_chain_in_issue_order() {
    // The host's chain (writes.rs) sends one write at a time in the order the
    // shell issued them; the target must land before the mode.
    struct ChainShell {
        chain: WriteChain,
    }
    impl Shell for ChainShell {
        fn save_panel_pos(&self, mutation: Mutation) {
            let (key, value) = written(std::slice::from_ref(&mutation)).remove(0);
            assert!(
                self.chain
                    .push(QueuedWrite {
                        command: mutation.write.command(),
                        args: json!({ "key": key, "value": value }),
                        ticket: mutation.ticket,
                    })
                    .is_ok(),
                "the chain is live"
            );
        }
    }
    let (chain, mut receiver) = WriteChain::new();
    let shell: Arc<dyn Shell> = Arc::new(ChainShell { chain });
    let db = item_db();
    let mut state = hotkey_state();
    apply_event(
        &mut state,
        &event(EventName::GlobalKey, json!({ "key": "F8", "down": true })),
        Duration::ZERO,
        Some(&db),
        &*shell,
    );
    let first = receiver.try_recv().expect("the target write is queued");
    let second = receiver.try_recv().expect("the mode write is queued");
    assert_eq!(first.command, "storage_set");
    assert_eq!(
        first.args,
        json!({ "key": "flexTarget_v1", "value": "3020" })
    );
    assert_eq!(
        second.args,
        json!({ "key": "targetMode_v1", "value": "manual" })
    );
    assert!(receiver.try_recv().is_err());

    // A second press queues behind them, in the order the presses arrived.
    apply_event(
        &mut state,
        &event(EventName::GlobalKey, json!({ "key": "F8", "down": true })),
        Duration::ZERO,
        Some(&db),
        &*shell,
    );
    assert_eq!(
        receiver.try_recv().expect("the next target is queued").args,
        json!({ "key": "flexTarget_v1", "value": "3089" })
    );
    assert!(receiver.try_recv().is_err());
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
    rig.harness.get_by_label("\u{2212}2,100 g");
    rig.harness.get_by_label("buy now!");

    // A stored `de` switches texts and separators together.
    let stored = with_pref(scenario("ingame-early"), "uiLang_v1", "de");
    let mut rig = shell_rig(stored);
    rig.harness.run_steps(2);
    rig.harness.get_by_label("\u{2212}2.100 g");
    rig.harness.get_by_label("kaufbar!");
}

/// The scenario with the panel's saved position, as the main window stores it.
fn saved_at(x: f64, y: f64) -> OverlayState {
    with_pref(
        scenario("ingame-early"),
        "overlayPanelPos_v1",
        &json!({ "panel": { "x": x, "y": y } }).to_string(),
    )
}

/// What the plate's right padding and border add behind the gold cell.
const RIGHT_INSET: f32 = 10.0;

#[test]
fn a_panel_saved_near_the_right_edge_is_clamped_with_its_real_width() {
    // overlay.js:136-145 — `clampPanelPos` gets the measured width. At 1920 px
    // and x = 1760 the 160 px placeholder would fit; the plate is at least
    // 340 px wide, so it sits at 1580 at most and ends flush with the screen.
    let mut rig = shell_rig(saved_at(1760.0, 100.0));
    rig.harness.run_steps(3);
    let gold = rig.harness.get_by_label("\u{2212}2,100 g").rect();
    assert!(
        gold.right() <= 1920.0 - RIGHT_INSET + 0.01,
        "the plate runs off the right edge: gold ends at {}",
        gold.right()
    );
    assert!(
        gold.right() >= 1920.0 - RIGHT_INSET - 1.0,
        "the plate is clamped to the edge, not parked further left: gold ends at {}",
        gold.right()
    );
}

#[test]
fn a_panel_saved_near_the_bottom_edge_is_clamped_with_its_real_height() {
    let mut rig = shell_rig(saved_at(300.0, 1070.0));
    rig.harness.run_steps(3);
    let last = rig.harness.get_by_label("Haunting Guise").rect();
    assert!(
        last.bottom() <= 1080.0 - 8.0,
        "the last row runs off the bottom edge: it ends at {}",
        last.bottom()
    );
    assert!(
        last.bottom() >= 1080.0 - 20.0,
        "the plate is clamped to the edge, not parked higher: the last row ends at {}",
        last.bottom()
    );
}

#[test]
fn a_panel_saved_beyond_the_top_left_corner_sits_at_the_origin() {
    let mut rig = shell_rig(saved_at(-50.0, -20.0));
    rig.harness.run_steps(3);
    let name = rig.harness.get_by_label("Liandry's Torment").rect();
    // Border 1 px and padding 9 px to the left, border, padding and row
    // padding above.
    assert!(
        (name.left() - 10.0).abs() < 0.01,
        "left edge: {}",
        name.left()
    );
    assert!(
        name.top() >= 10.0 && name.top() < 14.0,
        "top: {}",
        name.top()
    );
}

#[test]
fn the_default_position_keeps_its_anchor_when_it_fits() {
    // The anchor (1054, 766) leaves room for the 340 px plate, so the real
    // size changes nothing there.
    let mut rig = shell_rig(scenario("ingame-early"));
    rig.harness.run_steps(3);
    let name = rig.harness.get_by_label("Liandry's Torment").rect();
    assert!(
        (name.left() - (1054.0 + 10.0)).abs() < 0.01,
        "{}",
        name.left()
    );
}

fn move_mode(rig: &mut ShellRig, on: bool, at: u64) {
    rig.shared.lock().expect("state").apply(
        &event(EventName::MoveMode, json!({ "on": on })),
        Duration::from_millis(at),
    );
    rig.harness.run_steps(3);
}

fn saved_position(rig: &ShellRig) -> Value {
    let writes = rig.shell.writes.lock().expect("recording mutex").clone();
    let (_, map) = writes
        .iter()
        .rev()
        .find(|(key, _)| key == "overlayPanelPos_v1")
        .expect("the drop saved a position");
    let map: Value = serde_json::from_str(map).expect("the saved map is JSON");
    map["panel"].clone()
}

#[test]
fn a_dragged_panel_is_clamped_with_its_real_size_and_stays_on_screen() {
    // overlay.js:169-181 — the drag clamps with `el.offsetWidth/Height`. The
    // panel was painted in the game before move mode, so its measured size is
    // the one the outline and the clamp use.
    let mut rig = shell_rig(saved_at(1000.0, 100.0));
    rig.harness.run_steps(3);
    move_mode(&mut rig, true, 100);

    rig.harness.hover_at(egui::pos2(1010.0, 110.0));
    rig.harness.run_steps(1);
    rig.harness.drag_at(egui::pos2(1010.0, 110.0));
    rig.harness.run_steps(2);
    // Far past the bottom right corner of the screen.
    rig.harness.hover_at(egui::pos2(1915.0, 1075.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(egui::pos2(1915.0, 1075.0));
    rig.harness.run_steps(2);

    let saved = saved_position(&rig);
    let (x, y) = (
        saved["x"].as_f64().expect("x"),
        saved["y"].as_f64().expect("y"),
    );
    // In move mode `min-width: 90px` replaces the plate's 320 px content
    // minimum (ui/overlay.html:74-80): the box is as wide as its rows, 223 px
    // in the page's measurement, and the clamp parks it flush with the edge.
    assert!(
        (1920.0 - 224.0..=1920.0 - 222.0).contains(&x),
        "the plate is about 223 px wide in move mode, but the drop left x = {x}"
    );
    assert!(x > 1500.0, "the drop is clamped, not thrown back: x = {x}");
    assert!(
        y <= 1080.0 - 70.0,
        "three rows are taller than 70 px, but the drop left y = {y}"
    );
    assert!(y > 950.0, "the drop is clamped, not thrown back: y = {y}");

    // Back in the game the dropped panel is entirely on screen.
    move_mode(&mut rig, false, 200);
    rig.shared.lock().expect("state").apply(
        &event(
            EventName::Live,
            json!({
                "inGame": true, "mode": "RIFT", "gameMode": "CLASSIC", "queueId": 420,
                "mapId": 11, "championId": 103, "champion": "Ahri", "gold": 900,
                "items": [], "gameTime": 400,
            }),
        ),
        Duration::from_secs_f64(rig.harness.ctx.input(|input| input.time)),
    );
    rig.harness.run_steps(1);
    let gold = rig.harness.get_by_label("\u{2212}2,100 g").rect();
    let last = rig.harness.get_by_label("Haunting Guise").rect();
    assert!(
        gold.right() <= 1920.0 - RIGHT_INSET + 0.01,
        "{}",
        gold.right()
    );
    assert!(last.bottom() <= 1080.0 - 8.0, "{}", last.bottom());
}

#[test]
fn the_move_mode_texts_follow_the_stored_ui_language_only() {
    // The placeholder name and the finish button are shell texts; they take
    // the same validated language as the panel rows.
    let english = companion_core::i18n::t("overlay.panel.items", Lang::En).into_owned();
    let german = companion_core::i18n::t("overlay.panel.items", Lang::De).into_owned();
    assert_ne!(english, german, "the probe needs two different titles");

    let mut german_client = scenario("overlay-hidden");
    german_client.apply(
        &event(EventName::Locale, json!({ "locale": "de_DE" })),
        Duration::ZERO,
    );
    let mut rig = shell_rig(german_client);
    move_mode(&mut rig, true, 100);
    rig.harness.get_by_label(english.as_str());
    rig.harness.get_by_label("Save position");

    let stored = with_pref(scenario("overlay-hidden"), "uiLang_v1", "de");
    let mut rig = shell_rig(stored);
    move_mode(&mut rig, true, 100);
    rig.harness.get_by_label(german.as_str());
}

/// A host that answers `get_item_db` with what the test set last, and has no
/// champion table.
struct SwitchingHost {
    items: Mutex<Value>,
}

impl companion_overlay::writes::WriteHost for SwitchingHost {
    fn invoke(
        &self,
        command: &'static str,
        _args: Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send>> {
        let reply = match command {
            "get_data_dragon_version" => {
                manifest_like(&Ok(self.items.lock().expect("items").clone()))
            }
            "get_item_db" => Ok(self.items.lock().expect("items").clone()),
            _ => Err("no champions here".to_owned()),
        };
        Box::pin(async move { reply })
    }
}

/// The clock of the catalog's backoff, moved by the test.
struct StepClock(Mutex<Duration>);

impl companion_overlay::catalog::Clock for StepClock {
    fn now(&self) -> Duration {
        *self.0.lock().expect("clock")
    }
}

/// The preview table of `patch`, the target named `target`, in the envelope of
/// a host that names `manifest` as the newest patch.
fn table_envelope(patch: &str, manifest: &str, target: &str) -> Value {
    let mut items = serde_json::to_value(item_db().items()).expect("items serialize");
    for item in items.as_object_mut().expect("a table").values_mut() {
        item["assetVersion"] = json!(patch);
    }
    items["6653"]["name"] = json!(target);
    json!({
        "items": items,
        "version": patch,
        "manifestVersion": manifest,
        "manifestStale": false,
        "manifestRecheckAfterMs": 21_600_000,
        "evidenceComplete": true,
    })
}

#[test]
fn after_the_recovery_the_panel_names_the_newest_patch_without_a_restart() {
    // The host served the predecessor's table during a rollout: the panel
    // prices with it, the catalog is `stale`, and the first live tick after the
    // backoff installs the newest table in the running shell.
    use companion_core::overlay::next_buy::CatalogStatus;
    use companion_overlay::catalog::CatalogSync;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let host = Arc::new(SwitchingHost {
        items: Mutex::new(table_envelope(
            "16.18.1",
            "16.19.1",
            "Liandry's Torment (16.18)",
        )),
    });
    let clock = Arc::new(StepClock(Mutex::new(Duration::from_secs(3600))));
    let mut rig = shell_rig_with(scenario("ingame-early"), ItemCatalog::new());
    let sync = CatalogSync::with_clock(rig.catalog.clone(), host.clone(), clock.clone());
    runtime
        .block_on(sync.follow(None))
        .expect("the predecessor's table installs");
    assert_eq!(rig.catalog.status(), CatalogStatus::Stale);
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Liandry's Torment (16.18)");

    *host.items.lock().expect("items") = table_envelope("16.19.1", "16.19.1", "Liandry's Torment");
    *clock.0.lock().expect("clock") += Duration::from_secs(59);
    assert!(sync.on_live(true).is_none(), "not before the backoff");
    *clock.0.lock().expect("clock") += Duration::from_secs(1);
    let ticket = sync
        .on_live(true)
        .expect("the tick after the backoff asks again");
    runtime
        .block_on(sync.load(&ticket))
        .expect("the newest table installs");
    assert_eq!(rig.catalog.status(), CatalogStatus::Ready);
    rig.harness.run_steps(2);
    rig.harness.get_by_label("Liandry's Torment");
    assert!(
        rig.harness
            .query_by_label("Liandry's Torment (16.18)")
            .is_none(),
        "the predecessor's table is gone from the panel"
    );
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
