//! Move mode in the shell: a panel that has content keeps it with the dashed
//! outline on top, an empty one shows its name, and the way in and out of the
//! mode changes nothing else (`ui/overlay.html:74-80`, the move-mode listener
//! of `ui/overlay.js:243-285`). The decisions themselves are
//! `tests/move_mode.rs`; these cases drive the whole frame.

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{event, install_test_fonts, preview_item_db, repo_root};
use companion_core::i18n::{t as tr, Lang};
use companion_core::overlay::skills::ChampionTable;
use companion_core::prefs::Mutation;
use companion_ipc::events::EventName;
use companion_overlay::app::{OverlayApp, Shell};
use companion_overlay::catalog::ItemCatalog;
use companion_overlay::gate::Panel;
use companion_overlay::preview::Scenario;
use companion_overlay::store::{OverlayState, PageClock, WallClock};
use egui_kittest::{kittest::Queryable, Harness};
use serde_json::{json, Value};

fn champion_table() -> ChampionTable {
    ChampionTable::from_meta(&json!({ "champions": {
        "103": { "slug": "Ahri", "name": "Ahri" },
        "145": { "slug": "Kaisa", "name": "Kai'Sa" },
        "222": { "slug": "Jinx", "name": "Jinx" },
    } }))
    .expect("the reply has a champion object")
}

const AHRI_ORDER: [&str; 18] = [
    "Q", "W", "E", "Q", "Q", "R", "Q", "E", "Q", "E", "R", "E", "E", "W", "W", "R", "W", "W",
];

/// The saved build, the saved skill order and the holds of a player who has
/// set everything up. `hold` is the hold mode every panel has.
fn prefs(hold: &str) -> BTreeMap<String, String> {
    let rift = json!({
        "championId": 103, "mode": "RIFT", "queueId": 420, "gameMode": "CLASSIC",
        "modeVariant": null, "mapId": 11, "role": null, "region": null, "tier": null,
        "sourcePatch": null, "assetVersion": null,
        "runesApplicable": true, "augmentsApplicable": false,
    });
    let build = json!({ "name": "Preview Build", "items": [6653, 3020, 3089], "off": [] });
    let every_hold = [
        "panel",
        "skills",
        "itemdiff",
        "wards",
        "timers",
        "inhibitors",
        "jungler",
    ]
    .into_iter()
    .map(|id| (id.to_owned(), json!({ "mode": hold, "key": "Tab" })))
    .collect::<serde_json::Map<_, _>>();
    let mut prefs = BTreeMap::new();
    prefs.insert(
        "builds_v2".to_owned(),
        json!({ "default": { "builds": [build], "active": 0 } }).to_string(),
    );
    prefs.insert(
        "currentChamp".to_owned(),
        json!({ "id": 103, "name": "Ahri" }).to_string(),
    );
    prefs.insert(
        "skillOrder_v1".to_owned(),
        json!({ "103": { "order": AHRI_ORDER, "priority": ["Q", "E", "W"], "context": rift } })
            .to_string(),
    );
    prefs.insert(
        "overlayHold_v1".to_owned(),
        Value::Object(every_hold).to_string(),
    );
    prefs
}

/// The text of a recorded scenario fixture.
fn scenario_text(scenario: &str) -> String {
    let path = repo_root()
        .join("crates/companion-core/tests/fixtures/scenarios")
        .join(format!("{scenario}.json"));
    std::fs::read_to_string(&path).expect("scenario exists")
}

fn play(scenario: &str, prefs: BTreeMap<String, String>) -> OverlayState {
    let text = scenario_text(scenario);
    let scenario = Scenario::parse(scenario, &text).expect("the scenario parses");
    // Both clocks stand still. Live evidence is fresh for 1.2 s from its
    // receipt, and the real clocks go on while a test builds its window and
    // installs its fonts, so a slow setup would age the fixture past that and
    // change what the frame and the snapshot show.
    let mut state = OverlayState::new()
        .with_page_clock(PageClock::from_fn(|| RECEIVED.as_secs_f64()))
        .with_wall_clock(WallClock::from_fn(|| WALL_MS));
    state.apply_storage_snapshot(prefs);
    scenario.play_into(&mut state, RECEIVED);
    state
}

/// The moment of the stopped page clock: every event is received at it.
const RECEIVED: Duration = Duration::from_secs(1);

/// The stopped wall clock of the store, in Unix milliseconds.
const WALL_MS: f64 = 1_800_000_000_000.0;

/// Keeps the storage writes the shell hands to its host.
#[derive(Default)]
struct RecordingShell {
    writes: Mutex<Vec<Mutation>>,
    /// Guarded profile-document writes with the `expected` guard they
    /// carried (mutation, expected).
    guarded: Mutex<Vec<(Mutation, Option<String>)>>,
}

impl Shell for RecordingShell {
    fn save_pref(&self, mutation: Mutation) {
        self.writes.lock().expect("recording mutex").push(mutation);
    }

    fn save_pref_with_expected(&self, mutation: Mutation, expected: Option<String>) {
        self.guarded
            .lock()
            .expect("recording mutex")
            .push((mutation, expected));
    }
}

struct Rig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    shell: Arc<RecordingShell>,
}

impl Rig {
    fn new(state: OverlayState, size: egui::Vec2) -> Self {
        let mut state = state;
        state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
        let shared = Arc::new(Mutex::new(state.clone()));
        let shell = Arc::new(RecordingShell::default());
        let catalog = ItemCatalog::new();
        catalog.set(preview_item_db(None));
        catalog.set_champions(champion_table());
        let app = OverlayApp::new(state, true)
            .with_shared(Arc::clone(&shared))
            .with_shell(Arc::clone(&shell) as Arc<dyn Shell>)
            .with_catalog(catalog);
        let harness = Harness::builder()
            .with_size(size)
            .with_step_dt(0.05)
            .build_eframe(move |cc| {
                install_test_fonts(&cc.egui_ctx);
                app
            });
        Self {
            harness,
            shared,
            shell,
        }
    }

    /// The position the last drop saved for `panel`.
    fn saved(&self, panel: &str) -> (f64, f64) {
        let writes = self.shell.writes.lock().expect("recording mutex");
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
            .expect("a position was saved");
        let map: Value = serde_json::from_str(&write).expect("the saved map is JSON");
        (
            map[panel]["x"].as_f64().expect("x"),
            map[panel]["y"].as_f64().expect("y"),
        )
    }

    /// The pipe loop's event, applied to the store the next frame reads.
    fn feed(&self, name: EventName, payload: Value) {
        self.shared
            .lock()
            .expect("state")
            .apply(&event(name, payload), RECEIVED);
    }

    fn move_mode(&mut self, on: bool) {
        self.feed(EventName::MoveMode, json!({ "on": on }));
        self.harness.run_steps(3);
    }
}

const WINDOW: egui::Vec2 = egui::vec2(1280.0, 720.0);

#[test]
fn a_filled_panel_keeps_its_content_in_move_mode() {
    let mut rig = Rig::new(play("ingame-early", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Next: Q");
    rig.harness.get_by_label("\u{2212}2,100 g");

    rig.move_mode(true);
    // The content is still there and the title is the panel's own: with the
    // name placeholder on top of it the label would be found twice.
    rig.harness.get_by_label("Next: Q");
    rig.harness.get_by_label("\u{2212}2,100 g");
    rig.harness.get_by_label("Skill order");
    rig.harness.snapshot("move_mode_filled");
}

/// The name of a movable panel in English, as its placeholder shows it.
fn name(key: &str) -> String {
    tr(key, Lang::En).into_owned()
}

/// The keys of the movable panels' placeholder names.
const PLACEHOLDER_KEYS: [&str; 6] = [
    "overlay.panel.items",
    "overlay.panel.skills",
    "overlay.panel.wards",
    "overlay.panel.timers",
    "jungle.panel.title",
    "jungleRoute.title",
];

fn has_label(rig: &Rig, label: &str) -> bool {
    rig.harness.query_by_label(label).is_some()
}

#[test]
fn an_empty_panel_shows_its_name_in_move_mode() {
    // Nothing is in the game: every panel is empty, and each one has its
    // name to grab, like the JS placeholders.
    let mut rig = Rig::new(play("overlay-hidden", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    assert!(!has_label(&rig, &name("overlay.panel.skills")));

    rig.move_mode(true);
    for key in PLACEHOLDER_KEYS {
        rig.harness.get_by_label(&name(key));
    }
    rig.harness.snapshot("move_mode_empty");
}

#[test]
fn the_placeholders_paint_their_names_in_korean() {
    // The Hangul names reach a face behind the plate's monospace instead of
    // a missing glyph.
    let mut prefs = prefs("always");
    prefs.insert("uiLang_v1".to_owned(), "ko".to_owned());
    let mut rig = Rig::new(play("overlay-hidden", prefs), WINDOW);
    rig.move_mode(true);
    for key in PLACEHOLDER_KEYS {
        let korean = tr(key, Lang::Ko).into_owned();
        assert_ne!(korean, name(key), "{key} has a Korean name");
        rig.harness.get_by_label(&korean);
    }
}

#[test]
fn a_panel_behind_its_hold_still_shows_its_content_in_move_mode() {
    // The key is not held: outside move mode the panel is hidden, and the
    // page forces it on screen with what its renderer built.
    let mut rig = Rig::new(play("ingame-early", prefs("hold")), WINDOW);
    rig.harness.run_steps(3);
    assert!(!has_label(&rig, "Next: Q"), "the hold hides the panel");

    rig.move_mode(true);
    rig.harness.get_by_label("Next: Q");
    rig.harness.get_by_label("\u{2212}2,100 g");

    rig.move_mode(false);
    assert!(!has_label(&rig, "Next: Q"), "the hold is back in charge");
    assert!(!has_label(&rig, "\u{2212}2,100 g"));
}

#[test]
fn a_switched_off_panel_shows_its_name_in_move_mode() {
    // The page clears the content of a panel its switch turned off.
    let mut state = play("ingame-early", prefs("always"));
    state.prefs_mut().set_item("skills_v1", "0");
    let mut rig = Rig::new(state, WINDOW);
    rig.harness.run_steps(3);
    assert!(!has_label(&rig, "Next: Q"));

    rig.move_mode(true);
    assert!(!has_label(&rig, "Next: Q"), "the switch is off");
    rig.harness.get_by_label(&name("overlay.panel.skills"));
    // The others carry on.
    rig.harness.get_by_label("\u{2212}2,100 g");
}

#[test]
fn the_way_in_and_out_of_move_mode_swaps_only_the_stand_ins() {
    let mut state = play("ingame-early", prefs("always"));
    state.prefs_mut().remove_item("skillOrder_v1");
    let mut rig = Rig::new(state, WINDOW);
    rig.harness.run_steps(3);
    assert!(!has_label(&rig, &name("overlay.panel.skills")));
    rig.harness.get_by_label("\u{2212}2,100 g");

    rig.move_mode(true);
    rig.harness.get_by_label(&name("overlay.panel.skills"));
    rig.harness.get_by_label("\u{2212}2,100 g");

    rig.move_mode(false);
    assert!(
        !has_label(&rig, &name("overlay.panel.skills")),
        "the placeholder leaves with the mode"
    );
    rig.harness.get_by_label("\u{2212}2,100 g");
}

#[test]
fn a_hidden_window_shows_no_panel_in_move_mode() {
    let mut rig = Rig::new(play("ingame-early", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.shared.lock().expect("state").set_window_visible(false);
    rig.move_mode(true);
    assert!(!has_label(&rig, "Next: Q"));
    assert!(!has_label(&rig, &name("overlay.panel.wards")));
}

#[test]
fn a_dropped_placeholder_is_clamped_with_its_own_box() {
    // overlay.js:174-175 — the clamp uses `offsetWidth`, which for the
    // placeholder is the box of the hint: the `⠿ ` and the name (142.6 px
    // for the wards, which have no plate around it).
    let mut rig = Rig::new(play("overlay-hidden", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.move_mode(true);
    let hint = rig
        .harness
        .get_by_label(&name("overlay.panel.wards"))
        .rect();
    let grab = egui::pos2(hint.left() + 4.0, hint.top() + 4.0);

    rig.harness.hover_at(grab);
    rig.harness.run_steps(1);
    rig.harness.drag_at(grab);
    rig.harness.run_steps(2);
    rig.harness.hover_at(egui::pos2(1275.0, 715.0));
    rig.harness.run_steps(2);
    rig.harness.drop_at(egui::pos2(1275.0, 715.0));
    rig.harness.run_steps(2);

    let (x, y) = rig.saved("wards");
    assert!(
        (x - (1280.0 - 142.64)).abs() <= 3.0,
        "the box is about 143 px wide, the drop left x = {x}"
    );
    assert!(
        (y - (720.0 - 22.0)).abs() <= 0.01,
        "the box is 22 px tall, the drop left y = {y}"
    );
}

/// The profile document the drop tests start from: a default layer with
/// one wards placement, so a drop has a frozen target to write into. The
/// placement sits mid-screen, clear of the minimap tool layer that owns
/// presses in the top-left corner.
const PROFILES_DOC: &str = r#"{"version":1,"automatic":false,"defaultLayout":{"placements":{"wards":{"u":0.5,"v":0.5,"scale":1.0}}}}"#;

/// The same document after a foreign writer moved the wards placement.
const FOREIGN_PROFILES_DOC: &str = r#"{"version":1,"automatic":false,"defaultLayout":{"placements":{"wards":{"u":0.9,"v":0.8,"scale":1.0}}}}"#;

/// A valid document whose only layer does not apply to this RIFT context.
const UNMATCHED_CONTEXT_PROFILES_DOC: &str =
    r#"{"version":1,"automatic":false,"byContext":{"RIFT:ADC":{}}}"#;

fn profiles_rig() -> Rig {
    let mut stored = prefs("always");
    stored.insert("overlayProfiles_v1".to_owned(), PROFILES_DOC.to_owned());
    // The hidden-window scenario: every panel is a placeholder there, so
    // the wards name plate is the reliable grab target (as in
    // `a_dropped_placeholder_is_clamped_with_its_own_box`).
    Rig::new(play("overlay-hidden", stored), WINDOW)
}

/// Drags the wards placeholder to the far corner and drops it there —
/// the corner, as in `a_dropped_placeholder_is_clamped_with_its_own_box`,
/// where the dragged panel itself owns the release point.
fn drag_wards(rig: &mut Rig) {
    let target = pull_wards(rig);
    rig.harness.drop_at(target);
    rig.harness.run_steps(2);
}

fn wards_box(rig: &Rig) -> egui::Rect {
    rig.harness
        .state()
        .panel_boxes()
        .iter()
        .find(|(panel, _)| *panel == Panel::Wards)
        .expect("wards placeholder")
        .1
}

fn pull_wards(rig: &mut Rig) -> egui::Pos2 {
    let hint = rig
        .harness
        .get_by_label(&name("overlay.panel.wards"))
        .rect();
    let grab = egui::pos2(hint.left() + 4.0, hint.top() + 4.0);
    let target = egui::pos2(1275.0, 715.0);

    rig.harness.hover_at(grab);
    rig.harness.run_steps(1);
    rig.harness.drag_at(grab);
    rig.harness.run_steps(2);
    rig.harness.hover_at(target);
    rig.harness.run_steps(2);
    target
}

fn assert_no_writes(rig: &Rig) {
    assert!(
        rig.shell.writes.lock().expect("recording mutex").is_empty(),
        "no legacy position write leaves the shell"
    );
    assert!(
        rig.shell
            .guarded
            .lock()
            .expect("recording mutex")
            .is_empty(),
        "no profile-document write leaves the shell"
    );
}

#[test]
fn a_malformed_profile_never_starts_a_drag() {
    let mut stored = prefs("always");
    stored.insert("overlayProfiles_v1".to_owned(), "{".to_owned());
    let mut rig = Rig::new(play("overlay-hidden", stored), WINDOW);
    rig.move_mode(true);
    let before = wards_box(&rig);
    let target = pull_wards(&mut rig);
    assert_eq!(
        wards_box(&rig),
        before,
        "a rejected press must not move the panel"
    );
    rig.harness.drop_at(target);
    rig.harness.run_steps(2);
    assert_no_writes(&rig);
}

#[test]
fn a_valid_unmatched_profile_drop_creates_the_default_layer() {
    let mut stored = prefs("always");
    stored.insert(
        "overlayProfiles_v1".to_owned(),
        UNMATCHED_CONTEXT_PROFILES_DOC.to_owned(),
    );
    let mut rig = Rig::new(play("overlay-hidden", stored), WINDOW);
    rig.move_mode(true);
    drag_wards(&mut rig);

    let guarded = rig.shell.guarded.lock().expect("recording mutex");
    assert_eq!(guarded.len(), 1, "the valid document gets a default layer");
    assert_eq!(
        guarded[0].1.as_deref(),
        Some(UNMATCHED_CONTEXT_PROFILES_DOC)
    );
    let value = match &guarded[0].0.write {
        companion_core::prefs::WriteCommand::Set { value, .. } => value,
        other => panic!("expected a profile write, got {other:?}"),
    };
    let document: Value = serde_json::from_str(value).expect("profile write is JSON");
    assert!(document.get("defaultLayout").is_some());
    assert!(document["defaultLayout"]["placements"]["wards"].is_object());
    assert!(rig.shell.writes.lock().expect("recording mutex").is_empty());
}

#[test]
fn a_drop_guards_with_the_document_frozen_at_move_mode_start() {
    let mut rig = profiles_rig();
    rig.harness.run_steps(3);
    rig.move_mode(true);

    drag_wards(&mut rig);

    let guarded = rig.shell.guarded.lock().expect("recording mutex");
    assert_eq!(guarded.len(), 1, "one guarded profile write");
    let (mutation, expected) = &guarded[0];
    assert_eq!(
        expected.as_deref(),
        Some(PROFILES_DOC),
        "the guard is the revision frozen when move mode began"
    );
    match &mutation.write {
        companion_core::prefs::WriteCommand::Set { key, .. } => {
            assert_eq!(key, "overlayProfiles_v1");
        }
        other => panic!("expected a storage_set, got {other:?}"),
    }
    assert!(
        rig.shell.writes.lock().expect("recording mutex").is_empty(),
        "the legacy position write never runs under a profile placement"
    );
}

#[test]
fn a_rejected_drop_and_a_second_press_never_move_the_committed_panel() {
    let mut rig = profiles_rig();
    rig.move_mode(true);
    let before = wards_box(&rig);
    let target = pull_wards(&mut rig);
    assert_ne!(
        wards_box(&rig),
        before,
        "the first drag followed the pointer"
    );
    rig.harness.drop_at(target);
    rig.harness.run_steps(2);
    assert_eq!(wards_box(&rig), before, "the first ticket is not settled");
    let second = pull_wards(&mut rig);
    assert_eq!(
        wards_box(&rig),
        before,
        "second drag blocked during the write"
    );
    rig.move_mode(false);
    rig.harness.drop_at(second);
    rig.harness.run_steps(2);
    {
        let guarded = rig.shell.guarded.lock().expect("writes");
        assert_eq!(guarded.len(), 1);
        let mut state = rig.shared.lock().expect("state");
        assert_ne!(state.prefs().get("overlayProfiles_v1"), Some(PROFILES_DOC));
        assert_eq!(state.effective_layout().placements["wards"].u, 0.5);
        state.finish_write(&guarded[0].0.ticket, &Err("storage unavailable".to_owned()));
        assert_eq!(state.prefs().get("overlayProfiles_v1"), Some(PROFILES_DOC));
        assert_eq!(state.prefs().get("overlayPanelPos_v1"), None);
    }
    rig.harness.run_steps(2);
    assert_eq!(
        rig.harness.state().state().effective_layout().placements["wards"].u,
        0.5
    );
    rig.move_mode(true);
    assert_eq!(wards_box(&rig), before, "rejected drop remained visible");
    assert!(rig.shell.writes.lock().expect("writes").is_empty());
}

#[test]
fn a_committed_drop_moves_the_panel_and_advances_the_next_guard() {
    let mut rig = profiles_rig();
    rig.move_mode(true);
    let before = wards_box(&rig);
    drag_wards(&mut rig);
    let first = rig.shell.guarded.lock().expect("writes")[0].0.clone();
    rig.shared
        .lock()
        .expect("state")
        .finish_write(&first.ticket, &Ok(Value::Null));
    rig.harness.run_steps(2);
    assert_ne!(wards_box(&rig), before);
    let grab = wards_box(&rig).center();
    rig.harness.hover_at(grab);
    rig.harness.run_steps(1);
    rig.harness.drag_at(grab);
    rig.harness.run_steps(2);
    rig.harness.drop_at(before.center());
    rig.harness.run_steps(2);
    let guarded = rig.shell.guarded.lock().expect("writes");
    assert_eq!(guarded.len(), 2);
    assert_eq!(guarded[1].1, first.change.new_value);
    assert!(rig.shell.writes.lock().expect("writes").is_empty());
}

#[test]
fn leaving_move_mode_during_a_press_saves_to_the_frozen_target() {
    let mut rig = profiles_rig();
    rig.move_mode(true);
    let before = wards_box(&rig);
    let target = pull_wards(&mut rig);
    let dragged = wards_box(&rig);
    assert_ne!(dragged, before);
    rig.move_mode(false);
    rig.harness.drop_at(target);
    {
        let guarded = rig.shell.guarded.lock().expect("writes");
        assert_eq!(guarded.len(), 1);
        assert_eq!(guarded[0].1.as_deref(), Some(PROFILES_DOC));
        let mut state = rig.shared.lock().expect("state");
        state.finish_write(&guarded[0].0.ticket, &Ok(Value::Null));
        assert_eq!(
            state.prefs().get("overlayProfiles_v1"),
            guarded[0].0.change.new_value.as_deref()
        );
        assert_eq!(state.prefs().get("overlayPanelPos_v1"), None);
    }
    rig.harness.run_steps(2);
    assert_eq!(
        rig.harness.state().state().effective_layout().placements["wards"].u,
        1.0
    );
    rig.move_mode(true);
    // Placement shares resolve to whole CSS pixels, unlike a live pointer.
    assert_eq!(
        wards_box(&rig).min,
        egui::pos2(dragged.min.x.round(), dragged.min.y.round())
    );
    assert!(rig.shell.writes.lock().expect("writes").is_empty());
}

#[test]
fn a_foreign_revision_during_move_mode_discards_the_drop() {
    let mut rig = profiles_rig();
    rig.harness.run_steps(3);
    rig.move_mode(true);

    // Another writer commits a new document revision while the drag —
    // frozen against the old one — is still running.
    storage_changed(&rig, "overlayProfiles_v1", FOREIGN_PROFILES_DOC);

    drag_wards(&mut rig);
    assert_no_writes(&rig);
    rig.move_mode(false);
    assert_eq!(
        rig.harness.state().state().effective_layout().placements["wards"].u,
        0.9
    );
}

#[test]
fn the_game_ending_during_move_mode_discards_the_drop() {
    let mut rig = profiles_rig();
    rig.harness.run_steps(3);
    rig.move_mode(true);

    let hint = rig
        .harness
        .get_by_label(&name("overlay.panel.wards"))
        .rect();
    let grab = egui::pos2(hint.left() + 4.0, hint.top() + 4.0);
    rig.harness.hover_at(grab);
    rig.harness.run_steps(1);
    rig.harness.drag_at(grab);
    rig.harness.run_steps(1);

    // The game ends mid-drag: the session break discards the drag, so
    // the release that follows saves nothing anywhere.
    rig.feed(
        EventName::Live,
        live_of("ingame-early", |live| live["inGame"] = json!(false)),
    );
    rig.harness.run_steps(2);
    rig.harness.hover_at(egui::pos2(1275.0, 715.0));
    rig.harness.run_steps(1);
    rig.harness.drop_at(egui::pos2(1275.0, 715.0));
    rig.harness.run_steps(2);

    assert_no_writes(&rig);
}

/// The `live` payload of a scenario, edited.
fn live_of(scenario: &str, edit: impl FnOnce(&mut Value)) -> Value {
    let pairs: Vec<Value> =
        serde_json::from_str(&scenario_text(scenario)).expect("scenario is JSON");
    let mut live = pairs
        .into_iter()
        .find(|pair| pair[0] == "live")
        .map(|pair| pair[1].clone())
        .expect("every scenario has a live event");
    edit(&mut live);
    live
}

fn storage_changed(rig: &Rig, key: &str, value: &str) {
    rig.feed(
        EventName::AppStorageChanged,
        json!({ "key": key, "value": value, "sourceId": "main" }),
    );
}

/// The gold line of the target row at the start of the scenario.
const TARGET_GOLD: &str = "\u{2212}2,100 g";

#[test]
fn the_item_plate_keeps_what_it_showed_when_its_switch_goes_off() {
    // overlay.js:366-369 — a disabled panel is only hidden, its children
    // stay, and move mode forces it on screen with them.
    let mut rig = Rig::new(play("ingame-early", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.harness.get_by_label(TARGET_GOLD);
    storage_changed(&rig, "itemProgress_v1", "0");
    rig.harness.run_steps(3);
    assert!(!has_label(&rig, TARGET_GOLD), "the switch hides the plate");

    rig.move_mode(true);
    rig.harness.get_by_label(TARGET_GOLD);
    assert!(
        !has_label(&rig, &name("overlay.panel.items")),
        "a plate with content has no placeholder"
    );

    rig.move_mode(false);
    assert!(
        !has_label(&rig, TARGET_GOLD),
        "the switch is back in charge"
    );
}

#[test]
fn the_item_plate_keeps_what_it_showed_when_the_game_ends() {
    // overlay.js:358-361 — not in a game: hidden, children kept.
    let mut rig = Rig::new(play("ingame-early", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.feed(
        EventName::Live,
        live_of("ingame-early", |live| live["inGame"] = json!(false)),
    );
    rig.harness.run_steps(3);
    assert!(!has_label(&rig, TARGET_GOLD));

    rig.move_mode(true);
    rig.harness.get_by_label(TARGET_GOLD);
}

#[test]
fn a_fully_bought_build_clears_the_plate_and_move_mode_shows_the_name() {
    // overlay.js:397-401 — the one hiding that empties the panel.
    let mut rig = Rig::new(play("ingame-full-build", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.move_mode(true);
    rig.harness.get_by_label(&name("overlay.panel.items"));
}

#[test]
fn the_plate_a_bought_build_emptied_stays_empty_behind_a_switch() {
    // Rendered, then emptied by the last purchase, then switched off: the
    // switch only hides, so nothing comes back.
    let mut rig = Rig::new(play("ingame-early", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.feed(EventName::Live, live_of("ingame-full-build", |_| {}));
    rig.harness.run_steps(3);
    storage_changed(&rig, "itemProgress_v1", "0");
    rig.harness.run_steps(3);
    rig.move_mode(true);
    assert!(!has_label(&rig, TARGET_GOLD));
    rig.harness.get_by_label(&name("overlay.panel.items"));
}

#[test]
fn what_arrives_after_move_mode_began_waits_for_its_end() {
    // The renderers return at once while the mode is on (overlay.js:357,
    // 534, 636, 698, 716): the plate is what it was at the start. The
    // observation goes on underneath, and the end of the mode draws it.
    let mut rig = Rig::new(play("ingame-early", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.move_mode(true);
    rig.harness.get_by_label(TARGET_GOLD);

    rig.feed(
        EventName::Live,
        live_of("ingame-early", |live| live["gold"] = json!(3000)),
    );
    rig.harness.run_steps(3);
    rig.harness.get_by_label(TARGET_GOLD);
    assert_eq!(
        rig.harness.query_all_by_label("buy now!").count(),
        1,
        "the new gold is not drawn: only the component that was affordable shows it"
    );

    rig.move_mode(false);
    assert!(!has_label(&rig, TARGET_GOLD), "the current state is back");
}

#[test]
fn a_switch_changed_in_move_mode_changes_nothing_until_the_end() {
    let mut rig = Rig::new(play("ingame-early", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    rig.move_mode(true);
    rig.harness.get_by_label("Next: Q");

    storage_changed(&rig, "skills_v1", "0");
    rig.harness.run_steps(3);
    rig.harness.get_by_label("Next: Q");

    rig.move_mode(false);
    assert!(!has_label(&rig, "Next: Q"), "the switch counts again");
}

#[test]
fn a_panel_that_was_empty_at_the_start_keeps_its_name_when_data_arrives() {
    let mut stored = prefs("always");
    let saved_orders = stored.remove("skillOrder_v1");
    let mut rig = Rig::new(play("ingame-early", stored), WINDOW);
    rig.harness.run_steps(3);
    rig.move_mode(true);
    rig.harness.get_by_label(&name("overlay.panel.skills"));

    storage_changed(&rig, "skillOrder_v1", &saved_orders.expect("saved orders"));
    rig.harness.run_steps(3);
    rig.harness.get_by_label(&name("overlay.panel.skills"));
    assert!(!has_label(&rig, "Next: Q"));

    rig.move_mode(false);
    rig.harness.get_by_label("Next: Q");
}

#[test]
fn move_mode_fits_the_item_rows_and_the_compact_skill_group() {
    let mut rig = Rig::new(
        play("ingame-early", prefs("always")),
        egui::vec2(1920.0, 1080.0),
    );
    rig.harness.run_steps(3);
    rig.move_mode(true);
    let bounds = |panel| {
        rig.harness
            .state()
            .panel_boxes()
            .iter()
            .find(|(shown, _)| *shown == panel)
            .map(|(_, rect)| *rect)
            .unwrap_or_else(|| panic!("{panel:?} is not shown"))
    };
    let skills = bounds(Panel::Skills);
    let key = rig.harness.get_by_label("Q").rect();
    let line = rig.harness.get_by_label("Next: Q").rect();
    assert!(skills.contains_rect(key) && skills.contains_rect(line));
    assert_eq!(skills, rig.harness.get_by_label("Skill order").rect());
    assert!((key.top() - skills.top() - (skills.bottom() - line.bottom())).abs() <= 1.0);

    // Three item rows can differ by up to 2 px per font line from the browser.
    let items = bounds(Panel::Items);
    let scene = &common::move_mode_scenes()["filled panels"]["during"]["panel"];
    let width = scene["width"].as_f64().expect("width");
    let height = scene["height"].as_f64().expect("height");
    assert!((f64::from(items.width()) - width).abs() <= 1.0);
    assert!((f64::from(items.height()) - height).abs() <= 7.0);
}

/// The pixel of the plate of `panel`, a little inside its corner: past the
/// outline, inside the padding, where nothing but the plate is painted.
fn plate_pixel(rig: &mut Rig, panel: companion_overlay::gate::Panel) -> [u8; 4] {
    let rect = rig
        .harness
        .state()
        .panel_boxes()
        .iter()
        .find(|(shown, _)| *shown == panel)
        .map(|(_, rect)| *rect)
        .expect("the panel is shown");
    let image = rig.harness.render().expect("the frame renders");
    image
        .get_pixel(rect.left() as u32 + 5, rect.top() as u32 + 5)
        .0
}

fn with_opacity(mut stored: BTreeMap<String, String>, percent: &str) -> BTreeMap<String, String> {
    stored.insert("overlayOpacity_v1".to_owned(), percent.to_owned());
    stored
}

/// A slider moved in the main window while move mode is on reaches the plate
/// the way it reaches every plate: `applyOpacity` has no move-mode guard
/// (overlay.js:78-87), and the data, language and geometry stay as they were.
fn assert_opacity_follows(scenario: &str, stored: BTreeMap<String, String>, plates: &[Panel]) {
    let mut moved = Rig::new(play(scenario, stored.clone()), WINDOW);
    moved.harness.run_steps(3);
    moved.move_mode(true);
    let before: Vec<_> = plates
        .iter()
        .copied()
        .map(|panel| plate_pixel(&mut moved, panel))
        .collect();
    storage_changed(&moved, "overlayOpacity_v1", "100");
    moved.harness.run_steps(3);

    let mut fresh = Rig::new(play(scenario, with_opacity(stored, "100")), WINDOW);
    fresh.harness.run_steps(3);
    fresh.move_mode(true);
    for (panel, before) in plates.iter().copied().zip(before) {
        let after = plate_pixel(&mut moved, panel);
        assert_ne!(after, before, "{panel:?} did not follow the slider");
        assert_eq!(
            after,
            plate_pixel(&mut fresh, panel),
            "{panel:?} is not the plate of the current opacity"
        );
    }
}

#[test]
fn the_opacity_slider_reaches_filled_plates_in_move_mode() {
    assert_opacity_follows(
        "ingame-early",
        prefs("always"),
        &[Panel::Items, Panel::Skills],
    );
}

#[test]
fn the_opacity_slider_reaches_empty_plates_in_move_mode() {
    assert_opacity_follows(
        "overlay-hidden",
        prefs("always"),
        &[Panel::Items, Panel::Skills],
    );
}

/// The panels a game fills, as labels the content has and a placeholder has
/// not.
const POPULATED: [&str; 2] = [TARGET_GOLD, "Next: Q"];

fn populated(rig: &Rig) -> [bool; 2] {
    POPULATED.map(|label| has_label(rig, label))
}

/// The window hidden, the game ended there, then move mode on and the
/// window shown again: what the page kept is what the mode shows.
fn hidden_window_round(rig: &mut Rig, scenario: &str) {
    rig.shared.lock().expect("state").set_window_visible(false);
    rig.harness.run_steps(2);
    rig.feed(
        EventName::Live,
        live_of(scenario, |live| live["inGame"] = json!(false)),
    );
    rig.harness.run_steps(2);
    rig.move_mode(true);
    rig.shared.lock().expect("state").set_window_visible(true);
    rig.harness.run_steps(3);
}

#[test]
fn a_window_hidden_through_the_update_keeps_the_content_the_page_kept() {
    // overlay.js:763-767 — a hidden window skips the render, the page keeps
    // the children it had, and the renderers still return while the mode is
    // on, whether or not the window is visible again.
    let mut rig = Rig::new(play("ingame-early", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    assert_eq!(populated(&rig), [true; 2]);

    hidden_window_round(&mut rig, "ingame-early");
    assert_eq!(populated(&rig), [true; 2], "what the page kept stays");

    rig.move_mode(false);
    assert_eq!(populated(&rig), [false; 2], "the game is over");
}

#[test]
fn a_populated_timeline_stays_through_a_hidden_window_in_move_mode() {
    let mut rig = Rig::new(play("ingame-mid", prefs("always")), WINDOW);
    rig.harness.run_steps(3);
    assert!(has_label(&rig, "NOW"));

    hidden_window_round(&mut rig, "ingame-mid");
    assert!(has_label(&rig, "NOW"), "the axis the page kept stays");

    rig.move_mode(false);
    assert!(!has_label(&rig, "NOW"));
}
