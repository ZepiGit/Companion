//! Golden test for the `live_board` module: every case of
//! `tests/golden/live_board.json` (recorded from the running ui/main.js and
//! ui/tab-router.js in jsdom, see `tools/oracle/cases/live_board.mjs`) is
//! replayed step by step through the board and the draft session, and after
//! each step the page must be the one the old UI left: the storage writes,
//! the log lines and the commands of the step, the card order of both
//! columns, the hidden attribute of every card, the board, the no-game hint,
//! the drawer and the toast, the runtime hosts, the focused element, the
//! active tab, and how often each DOM rebuild boundary ran. The DOM itself is
//! compared line by line by the app's SSR test over the same script.

mod common;

use common::{load_golden, GoldenCase};
use companion_core::live_board::script::{oracle_catalog, run, ScriptStep};
use companion_core::live_board::CARDS;
use serde_json::{json, Value};

fn cases() -> Vec<GoldenCase> {
    load_golden("live_board")
}

fn catalog(
    cases: &[GoldenCase],
) -> (
    companion_core::assets_url::Assets,
    companion_core::items::ItemDb,
) {
    let recorded = &cases
        .iter()
        .find(|case| case.id == "catalog")
        .expect("the golden file records the catalog")
        .result;
    let fixture: Value = serde_json::from_str(include_str!("fixtures/items-preview-16.18.1.json"))
        .expect("the item fixture parses");
    oracle_catalog(recorded, &fixture)
}

fn state(step: &ScriptStep) -> Value {
    let dashboard = &step.board.dashboard;
    let hidden: serde_json::Map<String, Value> = CARDS
        .iter()
        .map(|id| ((*id).to_owned(), Value::Bool(dashboard.is_hidden(id))))
        .collect();
    json!({
        "editMode": dashboard.editing,
        "left": dashboard.left,
        "right": dashboard.right,
        "hidden": hidden,
        "board": dashboard.board_hidden,
        "empty": step.board.empty_hidden,
        "drawer": !dashboard.drawer_open,
        "toast": dashboard.toast.hidden,
        "hosts": {
            "live-champ": step.board.hosts.champ,
            "live-time": step.board.hosts.time,
            "live-gold": step.board.hosts.gold,
        },
        "focus": step.focus,
        "tab": step.tab,
    })
}

fn epochs(step: &ScriptStep, boot: &ScriptStep) -> Value {
    let (now, then) = (&step.board, &boot.board);
    json!({
        "panel": now.panel_calls - then.panel_calls,
        "matchups": now.matchups.renders - then.matchups.renders,
        "gold": now.next.renders - then.next.renders,
        "mayhem": now.mayhem_calls - then.mayhem_calls,
        "drawer": now.dashboard.drawer_epoch - then.dashboard.drawer_epoch,
        "order": now.dashboard.order_epoch - then.dashboard.order_epoch,
    })
}

fn writes(step: &ScriptStep) -> Value {
    Value::Array(
        step.writes
            .iter()
            .map(|(key, value)| json!({ "key": key, "value": value }))
            .collect(),
    )
}

fn invokes(step: &ScriptStep) -> Value {
    Value::Array(
        step.invokes
            .iter()
            .map(|(command, args)| json!({ "command": command, "args": args }))
            .collect(),
    )
}

#[test]
fn the_live_board_reproduces_the_old_page_after_every_step() {
    let cases = cases();
    let (assets, db) = catalog(&cases);
    let mut checked = 0;
    for case in cases.iter().filter(|case| case.id != "catalog") {
        let steps = run(&case.args[0], &assets, &db);
        let recorded = case.result.as_array().expect("steps");
        assert_eq!(steps.len(), recorded.len(), "{}: number of steps", case.id);
        let boot = steps[0].clone();
        for (step, record) in steps.iter().zip(recorded) {
            let label = record["step"].as_str().expect("a label");
            assert_eq!(step.label, label, "{}: step label", case.id);
            let at = format!("{} {label}", case.id);
            assert_eq!(writes(step), record["writes"], "{at}: storage writes");
            assert_eq!(json!(step.logs), record["logs"], "{at}: log lines");
            assert_eq!(invokes(step), record["invokes"], "{at}: commands");
            assert_eq!(state(step), record["state"], "{at}: page state");
            assert_eq!(epochs(step, &boot), record["epochs"], "{at}: rebuilds");
            assert_eq!(
                json!({ "meta": step.waits.0, "items": step.waits.1 }),
                record["waits"],
                "{at}: catalog waits"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 217, "the golden file has its steps");
}

#[test]
fn unavailable_live_source_clears_variants_and_rows() {
    use companion_core::draft_board::DraftSession;
    use companion_core::live_board::{Env, LiveBoard};
    use companion_core::prefs::PrefStore;
    let assets = companion_core::assets_url::Assets::default();
    let mut store = PrefStore::new("live");
    let mut board = LiveBoard::default();
    let session = DraftSession::default();
    let env = Env {
        assets: &assets,
        db: None,
        lang: companion_core::i18n::Lang::En,
        mode: companion_core::shell::Mode::Rift,
        rec_pos: "",
        region: "",
        tier: "",
        live_tab_visible: false,
        live_tab_active: false,
        browse_rec: None,
        browse_champion: None,
        browse_syn: None,
        builds_champion: None,
        perf_ms: 0.0,
        wall_s: 0.0,
    };
    board.panel.rec = Some(serde_json::json!({"core": [{"ids": [1052]}]}));
    board.panel.augments_hidden = false;
    board
        .panel
        .augments
        .push(companion_core::live_board::LiveAugment {
            name: "Dual Wield".into(),
            tier: "S".into(),
            scope_key: "overlay.augments.championTierShort",
        });
    board.panel.variants_hidden = false;
    board
        .panel
        .variants
        .push(companion_core::live_board::panel::LiveVariant {
            primary: true,
            name: "old".to_owned(),
            stat: None,
            icons: Vec::new(),
        });
    let mut out = companion_core::live_board::Outcome::default();
    board.apply_signals(
        &[companion_core::draft_board::LiveSignal::Unavailable],
        &mut store,
        &session,
        &env,
        &mut out,
    );
    assert!(board.panel.variants_hidden);
    assert!(board.panel.rec.is_none());
    assert!(board.panel.variants.is_empty());
    assert!(!board.panel.augments_hidden);
    assert_eq!(board.panel.augments[0].name, "Dual Wield");
    board.apply_signals(
        &[companion_core::draft_board::LiveSignal::Clear],
        &mut store,
        &session,
        &env,
        &mut out,
    );
    assert!(board.panel.augments_hidden);
    assert!(board.panel.augments.is_empty());
}

/// One deliberate deviation from the recorded JS: its `onI18nApply` did not
/// retitle the drawer's widget list (the golden shows the build language
/// "Next buy" after a switch to de). Ticket 79 fixes exactly that; the golden
/// step `customize-closes-when-the-tab-changes` carries the German title now.
/// Ticket 79 (dashboard gap): the customize drawer lists hidden widgets by
/// their per-language title. A live switch must retitle them without a layout
/// rebuild; before the fix the labels kept the build language until the tab
/// was reopened.
#[test]
fn a_language_switch_retitles_the_hidden_widgets() {
    use companion_core::i18n::Lang;
    use companion_core::live_board::dashboard::{card_title, Dashboard};
    use companion_core::prefs::PrefStore;

    let mut store = PrefStore::new("live");
    // Two widgets are hidden, the rest keeps the default layout.
    store.set_item(
        companion_core::prefs::keys::LIVE_HIDDEN_V1,
        r#"["live-runes-card","live-skills-card"]"#,
    );
    let mut dashboard = Dashboard::default();
    dashboard.setup(&mut store, Lang::En);
    let english: Vec<String> = dashboard.widgets.iter().map(|w| w.label.clone()).collect();
    assert!(
        english.iter().any(|label| !label.is_empty()),
        "the hidden widgets carry titles"
    );
    // The switch goes through the board path the app calls, so a missing
    // `relabel` in `language_changed` fails this test too.
    let mut board = companion_core::live_board::LiveBoard::default();
    board.dashboard = dashboard;
    let assets = companion_core::assets_url::Assets::default();
    let env = companion_core::live_board::Env {
        assets: &assets,
        db: None,
        lang: Lang::De,
        mode: companion_core::shell::Mode::Rift,
        rec_pos: "",
        region: "",
        tier: "",
        live_tab_visible: false,
        live_tab_active: false,
        browse_rec: None,
        browse_champion: None,
        browse_syn: None,
        builds_champion: None,
        perf_ms: 0.0,
        wall_s: 0.0,
    };
    let session = companion_core::draft_board::DraftSession::default();
    board.language_changed(&mut store, &session, &env);
    for widget in &board.dashboard.widgets {
        assert_eq!(
            widget.label,
            card_title(&widget.id, Lang::De),
            "{} keeps the switch language",
            widget.id
        );
    }
    assert_ne!(
        english,
        board
            .dashboard
            .widgets
            .iter()
            .map(|w| w.label.clone())
            .collect::<Vec<_>>(),
        "the German titles differ from the English ones"
    );
}
