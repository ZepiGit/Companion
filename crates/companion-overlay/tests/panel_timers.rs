//! Oracle for the timeline panel (`#timers` in `ui/overlay.html`): the
//! objective, death and inhibitor timers on one axis, two row groups with
//! their own switch and hold key.
//!
//! The rows and positions are pinned by the golden file of the core crate
//! (`overlay_timeline.json`), the gates of the two groups by
//! `overlay_timeline_gates.json`; both were recorded from the running JS. The
//! cases here put those decisions behind the real store, gate and shell, and
//! check what reaches the screen. Each case names the JS assertion or branch
//! it replaces (ui/overlay.js:441-626, ui/tests/overlay-w2-integration.test.mjs,
//! ui/tests/minimap-timers.test.mjs, ui/tests/inhibitor-timers.test.mjs).

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{edited_scenario, event, install_test_fonts, repo_root};
use companion_core::i18n::{t as tr, Lang};
use companion_core::overlay::timeline::{Axis, Timeline, Tone};
use companion_ipc::events::EventName;
use companion_overlay::app::OverlayApp;
use companion_overlay::panels::timers;
use companion_overlay::store::{OverlayState, PageClock, WallClock};
use companion_overlay::theme::Theme;
use egui_kittest::{kittest::Queryable, Harness};
use serde_json::{json, Value};

/// The wall clock of every store in this file. It stands still: the Unix half
/// of the inhibitor gate (`liveEvidenceAllowed`) then never runs out on the
/// real time a slow test machine takes, and the monotonic half, which the
/// tests move by hand, alone decides.
const WALL_MS: u64 = 1_800_000_000_000;

fn new_state() -> OverlayState {
    OverlayState::new().with_wall_clock(WallClock::from_fn(|| WALL_MS as f64))
}

/// Both row groups always visible, the way `overlay-w2.spec.js:59` sets them.
fn holds(timers: Value, inhibitors: Value) -> String {
    json!({ "timers": timers, "inhibitors": inhibitors }).to_string()
}

fn always() -> Value {
    json!({ "mode": "always", "key": "Tab" })
}

fn hold_on(key: &str) -> Value {
    json!({ "mode": "hold", "key": key })
}

fn base_prefs() -> BTreeMap<String, String> {
    BTreeMap::from([("overlayHold_v1".to_owned(), holds(always(), always()))])
}

/// Timers on Tab, inhibitors on X: each group behind its own hold key.
fn hold_prefs() -> BTreeMap<String, String> {
    BTreeMap::from([(
        "overlayHold_v1".to_owned(),
        holds(hold_on("Tab"), hold_on("X")),
    )])
}

fn with_prefs(extra: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut prefs = base_prefs();
    for (key, value) in extra {
        prefs.insert((*key).to_owned(), (*value).to_owned());
    }
    prefs
}

/// A scenario's events with the `live` payload edited, played at `received`.
fn play(
    scenario: &str,
    prefs: BTreeMap<String, String>,
    edit: impl FnOnce(&mut Value),
    received: Duration,
) -> OverlayState {
    let edited = edited_scenario(scenario, edit);
    let mut state = new_state();
    state.apply_storage_snapshot(prefs);
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    edited.play_into(&mut state, received);
    state
}

fn scenario(name: &str) -> OverlayState {
    play(name, base_prefs(), |_| {}, Duration::ZERO)
}

/// What the minimap layer and the timeline need besides the events: a game id,
/// the default terrain and the game in the foreground (the fields the w2
/// fixture of tools/preview/fixtures.js carries), and the observation time the
/// Unix half of the evidence check asks for.
fn with_evidence(live: &mut Value) {
    live["gameId"] = json!(42);
    live["mapTerrain"] = json!("Default");
    live["hud"] = json!({ "gameForeground": true });
    live["observedAtUnixMs"] = json!(WALL_MS);
}

fn inhibitor_event(name: &str, team: &str, lane: &str, time: f64) -> Value {
    json!({
        "id": 3, "name": name, "time": time, "dragon": "", "inhib": "Barracks",
        "killerTeam": null, "inhibTeam": team, "inhibLane": lane,
    })
}

fn kill(team: &str, lane: &str, time: f64) -> Value {
    inhibitor_event("InhibKilled", team, lane, time)
}

fn drake(time: f64) -> Value {
    json!({
        "id": 1, "name": "DragonKill", "time": time, "dragon": "Infernal", "inhib": "",
        "killerTeam": "ORDER", "inhibTeam": null, "inhibLane": null,
    })
}

fn set_respawn(live: &mut Value, champion: &str, seconds: f64) {
    for player in live["players"].as_array_mut().expect("players") {
        if player["champion"] == champion {
            player["respawn"] = json!(seconds);
        }
    }
}

/// The timeline of the frame the shell would draw 100 ms after the events
/// arrived at 0.
fn timeline_of(state: OverlayState) -> Timeline {
    OverlayApp::new(state, true).timeline(Duration::from_millis(100), 1080.0)
}

fn axis_of(timeline: &Timeline) -> &Axis {
    timeline.axis.as_ref().expect("the axis is shown")
}

fn quiets(timeline: &Timeline) -> Vec<String> {
    timeline
        .axis
        .iter()
        .flat_map(|axis| axis.quiets.iter().map(|quiet| quiet.text.clone()))
        .collect()
}

fn events(timeline: &Timeline) -> Vec<(String, String)> {
    timeline
        .axis
        .iter()
        .flat_map(|axis| {
            axis.events
                .iter()
                .map(|row| (row.label.clone(), row.value.clone()))
        })
        .collect()
}

/// Everything the axis shows as text, in the order of the DOM.
fn texts(timeline: &Timeline) -> Vec<String> {
    let mut all = quiets(timeline);
    all.extend(
        events(timeline)
            .into_iter()
            .map(|(label, value)| format!("{label} {value}")),
    );
    all
}

#[test]
fn the_dragon_baron_and_inhibitor_of_a_running_game_stand_on_the_axis() {
    // overlay-w2.spec.js:66 and overlay-w2-integration.test.mjs:226 — a kill
    // of each, at 2400 / 1500 s of game time. The dragon has 160 s left, the
    // baron and the inhibitor 240 s.
    let state = play("ingame-mid", base_prefs(), with_evidence, Duration::ZERO);
    let timeline = timeline_of(state);
    assert_eq!(
        quiets(&timeline),
        vec!["2:40 DRAGON", "4:00 BARON", "4:00 INHIBITOR BLUE MID"]
    );
    assert!(events(&timeline).is_empty());
}

#[test]
fn without_the_evidence_of_a_live_game_only_the_timer_rows_show() {
    // The scenario carries no game id, terrain or hud: the inhibitor model is
    // never asked (overlay.js:988-1006), the dragon and the baron stay
    // (overlay-w2-integration.test.mjs:291-298).
    let timeline = timeline_of(scenario("ingame-mid"));
    assert_eq!(quiets(&timeline), vec!["2:40 DRAGON", "4:00 BARON"]);
}

#[test]
fn a_dead_player_opens_a_row_with_the_respawn_countdown() {
    // minimap-timers.test.mjs: death rows are events, tinted by team.
    let state = play(
        "ingame-mid",
        base_prefs(),
        |live| {
            set_respawn(live, "Jax", 18.0);
            set_respawn(live, "Garen", 9.2);
        },
        Duration::ZERO,
    );
    let timeline = timeline_of(state);
    assert_eq!(
        events(&timeline),
        vec![
            ("Garen".to_owned(), "0:10".to_owned()),
            ("Jax".to_owned(), "0:18".to_owned()),
        ],
        "soonest first, the countdown rounds up"
    );
    let tones: Vec<Tone> = axis_of(&timeline)
        .events
        .iter()
        .map(|row| row.tone)
        .collect();
    assert_eq!(tones, vec![Tone::Ally, Tone::Enemy]);
}

#[test]
fn an_objective_at_thirty_seconds_opens_into_a_row() {
    // overlay.js:502 — an event needs a decision now: a dragon with 30 s left
    // is a row, with 31 s a quiet marker.
    let at = |killed: f64| {
        let state = play(
            "ingame-mid",
            base_prefs(),
            |live| live["events"] = json!([drake(killed)]),
            Duration::ZERO,
        );
        timeline_of(state)
    };
    let soon = at(1230.0);
    assert_eq!(
        events(&soon),
        vec![("Dragon".to_owned(), "0:30".to_owned())]
    );
    assert_eq!(axis_of(&soon).events[0].tone, Tone::Soon);
    assert!(quiets(&soon).is_empty());

    let later = at(1231.0);
    assert_eq!(quiets(&later), vec!["0:31 DRAGON"]);
    assert!(events(&later).is_empty());
}

#[test]
fn a_destroyed_inhibitor_counts_down_from_three_hundred_seconds() {
    // inhibitor-timers.test.mjs:60,118 — EventTime + 300 s on both maps; the
    // label rounds up and never shows 0:00.
    let at = |killed: f64| {
        let state = play(
            "ingame-mid",
            base_prefs(),
            |live| {
                with_evidence(live);
                live["events"] = json!([kill("CHAOS", "top", killed)]);
            },
            Duration::ZERO,
        );
        texts(&timeline_of(state))
    };
    assert_eq!(at(1500.0), vec!["5:00 INHIBITOR RED TOP"]);
    // Below 30 s the marker has opened into a row: label first, then the time.
    assert_eq!(at(1201.0), vec!["Inhibitor Red Top 0:01"]);
    assert!(at(1200.0).is_empty(), "300 s after the kill it is back");
    assert!(at(1199.0).is_empty());
}

#[test]
fn a_returned_inhibitor_leaves_the_axis() {
    // inhibitor-timers.test.mjs:97,109 — a respawn ends the timer, and at the
    // same time the respawn wins.
    let respawned = |at: f64| {
        let state = play(
            "ingame-mid",
            base_prefs(),
            |live| {
                with_evidence(live);
                live["events"] = json!([
                    kill("ORDER", "bot", 1400.0),
                    inhibitor_event("InhibRespawned", "ORDER", "bot", at),
                ]);
            },
            Duration::ZERO,
        );
        texts(&timeline_of(state))
    };
    assert!(respawned(1450.0).is_empty());
    assert!(respawned(1400.0).is_empty());
    assert_eq!(respawned(1501.0), vec!["3:20 INHIBITOR BLUE BOT"]);
}

#[test]
fn mayhem_keeps_observed_countdowns_on_the_map_across_tab_edges() {
    use companion_overlay::minimap::{layer_view, Origin};

    let origin = Origin {
        x: 100.0,
        y: 50.0,
        scale: 2.0,
    };
    for (queue, mode) in [(2400, "KIWI"), (3270, "ARAM")] {
        let mut state = new_state();
        state.apply_storage_snapshot([("relicTracker_v1", r#"{"enabled":true}"#)]);
        state.apply_control_snapshot(&json!({"enabled":true, "revision":1}));
        state.start_consumers();
        let live = json!({
            "inGame":true, "gameId":42, "sessionKey":"bridge", "gameTime":360,
            "gameMode":mode, "queueId":queue, "mapId":12, "mapNumber":12,
            "mapTerrain":"Default", "observedAtUnixMs":WALL_MS,
            "events":[kill("CHAOS", "mid", 320.0)],
            "team":"ORDER", "players":[{"champion":"Ahri","team":"ORDER","respawn":12}],
            "hud":{"gameForeground":true, "flipMinimap":false,
                "minimapScaleMilli":1470, "globalScaleMilli":550,
                "gameClientRectPx":{"x":100, "y":50, "width":2560, "height":1440}}
        });
        state.apply(&event(EventName::Live, live), Duration::ZERO);
        let mut relics: Vec<_> = (1..=4)
            .map(|id| {
                json!({
                    "id":format!("heal:{id}"), "state":"unknown", "pickupGameTime":null,
                    "nextSpawnGameTime":null, "assumption":null
                })
            })
            .collect();
        relics[0] = json!({
            "id":"heal:1", "state":"absent", "pickupGameTime":300,
            "nextSpawnGameTime":392.5, "assumption":"wiki-beam-2.5s"
        });
        let snapshot = json!({
            "schemaVersion":1, "sessionKey":"bridge", "revision":1, "status":"tracking",
            "reason":null, "observedAtUnixMs":WALL_MS, "relics":relics
        });
        state.apply(&event(EventName::RelicTimers, snapshot), Duration::ZERO);
        let view = layer_view(&state, Duration::ZERO, Some(origin));
        assert_eq!(view.respawns.len(), 1);
        assert_eq!(view.respawns[0].text, "Ahri 0:12");
        assert_eq!(view.respawns[0].tone, Tone::Ally);
        let host = view.minimap.expect("measured map");
        assert!((host.left..host.left + host.width).contains(&view.respawns[0].left));
        assert!((host.top..host.top + host.height).contains(&view.respawns[0].top));
        let inhibitors = &view.inhibitors.as_ref().expect("observed inhibitor").spans;
        let heals = &view.heals.as_ref().expect("observed pickup").spans;
        assert_eq!((inhibitors.len(), heals.len()), (1, 1));
        assert_eq!(inhibitors[0].label, "4:20");
        assert_eq!((inhibitors[0].left, inhibitors[0].top), (1225.0, 569.0));
        assert_eq!(heals[0].label, "33");
        assert_eq!((heals[0].left, heals[0].top), (1153.0, 652.0));
        for down in [true, false] {
            state.apply(
                &event(EventName::GlobalKey, json!({"key":"Tab", "down":down})),
                Duration::ZERO,
            );
            assert_eq!(layer_view(&state, Duration::ZERO, Some(origin)), view);
            assert!(timeline_of(state.clone()).axis.is_none());
        }
        let expired = layer_view(&state, Duration::from_millis(1201), Some(origin));
        assert!(expired.inhibitors.is_none() && expired.heals.is_none());
        assert!(expired.respawns.is_empty());
    }
}

#[test]
fn mayhem_without_geometry_never_falls_back_to_tab_for_inhibitors() {
    let mut state = play(
        "ingame-aram-mayhem",
        BTreeMap::new(),
        |live| {
            with_evidence(live);
            live["events"] = json!([kill("CHAOS", "mid", 320.0)]);
            live["players"] = json!([{"champion":"Ahri", "team":"ORDER", "respawn":12}]);
        },
        Duration::ZERO,
    );
    assert!(timeline_of(state.clone()).axis.is_none());
    state.apply(
        &event(EventName::GlobalKey, json!({"key":"Tab", "down":true})),
        Duration::ZERO,
    );
    assert!(timeline_of(state).axis.is_none());
}

#[test]
fn regular_aram_shows_the_middle_inhibitor_only() {
    // inhibitor-timers.test.mjs:135 — Map12 has one inhibitor per team.
    let state = play(
        "ingame-aram-mayhem",
        base_prefs(),
        |live| {
            live["mode"] = json!("ARAM");
            live["gameMode"] = json!("ARAM");
            live["queueId"] = json!(450);
            live["mapTerrain"] = json!("Default");
            live["hud"] = json!({ "gameForeground": true });
            live["events"] = json!([
                kill("CHAOS", "mid", 320.0),
                kill("CHAOS", "top", 320.0),
                kill("ORDER", "mid", 100.0),
            ]);
        },
        Duration::ZERO,
    );
    assert_eq!(
        quiets(&timeline_of(state)),
        vec!["0:40 INHIBITOR BLUE MID", "4:20 INHIBITOR RED MID"]
    );
}

#[test]
fn arena_has_no_timeline() {
    // overlay.js:445-448 — a mode without a two-team objective model is off.
    let state = play(
        "ingame-augment-choice",
        base_prefs(),
        |live| {
            live["events"] = json!([drake(300.0)]);
            set_respawn(live, "Jax", 12.0);
        },
        Duration::ZERO,
    );
    assert!(timeline_of(state).axis.is_none());
}

#[test]
fn the_labels_follow_the_ui_language() {
    // overlay-w2-integration.test.mjs:243 — `ROT MITTE` after the switch.
    let prefs = with_prefs(&[("uiLang_v1", "de")]);
    let state = play(
        "ingame-mid",
        prefs,
        |live| {
            with_evidence(live);
            live["events"] = json!([kill("CHAOS", "mid", 1400.0)]);
        },
        Duration::ZERO,
    );
    let timeline = timeline_of(state);
    assert_eq!(quiets(&timeline), vec!["3:20 INHIBITOR ROT MITTE"]);
    assert_eq!(
        axis_of(&timeline).now_label,
        tr("overlay.timers.now", Lang::De)
    );
    assert_eq!(axis_of(&timeline).now_label, "JETZT");
}

#[test]
fn move_mode_does_not_open_a_row_group() {
    // overlay.js:534 — `renderTimers` returns in move mode and leaves the
    // panel as it was; the gate's "movable panels are visible" rule belongs to
    // the placeholder frame, not to the rows.
    let prefs = hold_prefs();
    let mut state = play("ingame-mid", prefs, with_evidence, Duration::ZERO);
    state.apply(
        &event(EventName::MoveMode, json!({ "on": true })),
        Duration::ZERO,
    );
    assert!(state.moving());
    assert!(timeline_of(state).axis.is_none());
}

#[test]
fn the_master_switch_hides_the_axis() {
    // overlay.js:542 — `!overlaysAllowed()` clears the panel.
    let mut state = scenario("ingame-mid");
    state.apply_control_snapshot(&json!({ "enabled": false, "revision": 2 }));
    assert!(timeline_of(state).axis.is_none());
}

#[test]
fn stale_evidence_drops_the_inhibitors_and_keeps_the_timer_rows() {
    // overlay.js:1000 — only the inhibitor rows consult the age of the
    // evidence; the dragon and baron rows render off the last payload until a
    // payload says the game is over (overlay-w2.spec.js:81).
    let state = play("ingame-mid", base_prefs(), with_evidence, Duration::ZERO);
    let app = OverlayApp::new(state, true);
    let fresh = app.timeline(Duration::from_millis(1200), 1080.0);
    assert_eq!(texts(&fresh).len(), 3, "1200 ms is still fresh");
    let stale = app.timeline(Duration::from_millis(1201), 1080.0);
    assert_eq!(texts(&stale), vec!["2:40 DRAGON", "4:00 BARON"]);
}

#[test]
fn a_payload_that_says_the_game_is_over_clears_the_axis() {
    let mut state = scenario("ingame-mid");
    state.apply(
        &event(EventName::Live, json!({ "inGame": false })),
        Duration::from_millis(50),
    );
    assert!(timeline_of(state).axis.is_none());
}

#[test]
fn the_clock_direction_is_judged_between_consecutive_events() {
    // overlay.js:746 — the `live` listener compares each payload with the one
    // before it, at the event. A frame that sees only the last of three
    // events would compare 900 with 940 and miss the step back.
    let live = |time: f64| {
        let mut payload = json!({
            "inGame": true, "gameMode": "CLASSIC", "queueId": 420, "mapId": 11, "mapNumber": 11,
            "sessionKey": "lcd:42:1", "gameTime": time,
            "events": [kill("ORDER", "bot", 900.0)],
        });
        with_evidence(&mut payload);
        event(EventName::Live, payload)
    };
    let mut state = new_state();
    state.apply_storage_snapshot(base_prefs());
    state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
    for time in [900.0, 950.0, 940.0] {
        state.apply(&live(time), Duration::ZERO);
    }
    assert!(state.live_clock_backwards(), "940 after 950 is backwards");
    assert!(
        timeline_of(state.clone()).axis.is_none(),
        "the inhibitor is no evidence while the clock runs backwards"
    );

    state.apply(&live(960.0), Duration::ZERO);
    assert!(!state.live_clock_backwards(), "the next tick recovers");
    assert_eq!(
        texts(&timeline_of(state)),
        vec!["4:00 INHIBITOR BLUE BOT".to_owned()]
    );
}

#[test]
fn a_session_change_is_not_a_backwards_clock() {
    // overlay.js:746 — `previous.sessionKey === lastLive.sessionKey`.
    let live = |session: &str, time: f64| {
        event(
            EventName::Live,
            json!({ "inGame": true, "sessionKey": session, "gameTime": time }),
        )
    };
    let mut state = new_state();
    state.apply(&live("a", 900.0), Duration::ZERO);
    state.apply(&live("b", 100.0), Duration::ZERO);
    assert!(!state.live_clock_backwards());
    state.apply(&live("b", 99.0), Duration::ZERO);
    assert!(state.live_clock_backwards());
}

#[test]
fn the_gates_open_exactly_the_rows_the_js_shows() {
    // The real getters of shared.js and the real `renderTimers` recorded what
    // each combination of switch, hold key, master switch and evidence age
    // shows (overlay_timeline_gates.json). The shell must show the same texts
    // in the same order.
    let path = repo_root().join("crates/companion-core/tests/golden/overlay_timeline_gates.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("golden file")).expect("JSON");
    let cases = golden["cases"].as_array().expect("cases");
    assert!(cases.len() >= 30, "the golden records at least 30 cases");
    let mut diverging = Vec::new();
    for case in cases {
        let spec = &case["args"][0];
        let store: BTreeMap<String, String> = spec["store"]
            .as_object()
            .map(|store| {
                store
                    .iter()
                    .map(|(key, value)| (key.clone(), value.as_str().expect("raw").to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        let mut state = new_state();
        state.apply_storage_snapshot(store);
        state.apply_control_snapshot(
            &json!({ "enabled": spec["master"].as_bool().unwrap_or(true), "revision": 1 }),
        );
        for key in spec["downKeys"].as_array().into_iter().flatten() {
            state.apply(
                &event(EventName::GlobalKey, json!({ "key": key, "down": true })),
                Duration::ZERO,
            );
        }
        // The recorded payloads predate the observation field; the JS case
        // tested the monotonic age (`fresh`) alone.
        let mut live = spec["lives"][0].clone();
        live["observedAtUnixMs"] = json!(WALL_MS);
        state.apply(&event(EventName::Live, live), Duration::ZERO);
        let age = if spec["fresh"].as_bool().unwrap_or(true) {
            100
        } else {
            1_300
        };
        let shown = OverlayApp::new(state, true).timeline(Duration::from_millis(age), 1080.0);

        let result = &case["result"];
        let expected: Vec<String> = if result["hidden"] == json!(true) {
            Vec::new()
        } else {
            let quiet = result["quiets"]
                .as_array()
                .expect("quiets")
                .iter()
                .map(|quiet| quiet["text"].as_str().expect("text").to_owned());
            let rows = result["events"]
                .as_array()
                .expect("events")
                .iter()
                .map(|row| {
                    format!(
                        "{} {}",
                        row["lbl"].as_str().expect("lbl"),
                        row["val"].as_str().expect("val")
                    )
                });
            quiet.chain(rows).collect()
        };
        if texts(&shown) != expected {
            diverging.push(case["id"].as_str().expect("id").to_owned());
        }
    }
    assert!(
        diverging.is_empty(),
        "cases diverge from the golden: {diverging:?}"
    );
}

/// The 8 px margin the plain Ui harness puts around its content.
const HARNESS_INSET: f32 = 8.0;

fn panel_harness(axis: Axis) -> Harness<'static> {
    let theme = Theme::overlay();
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 660.0))
        .build_ui(move |ui| {
            if !fonts_ready {
                install_test_fonts(ui.ctx());
                fonts_ready = true;
            }
            theme.apply(ui.ctx());
            timers::paint(ui, &axis);
        });
    harness.run();
    harness
}

fn axis_for(state: OverlayState) -> Axis {
    timeline_of(state).axis.expect("the axis is shown")
}

fn busy_state() -> OverlayState {
    play(
        "ingame-mid",
        base_prefs(),
        |live| {
            with_evidence(live);
            live["events"] = json!([
                drake(1230.0),
                kill("ORDER", "mid", 1400.0),
                kill("CHAOS", "top", 1300.0)
            ]);
            set_respawn(live, "Jax", 24.0);
            set_respawn(live, "Garen", 9.0);
        },
        Duration::ZERO,
    )
}

#[test]
fn the_panel_paints_every_text_of_the_axis() {
    let axis = axis_for(busy_state());
    let harness = panel_harness(axis.clone());
    harness.get_by_label("NOW");
    for quiet in &axis.quiets {
        harness.get_by_label(&quiet.text);
    }
    for row in &axis.events {
        harness.get_by_label(&row.label);
        harness.get_by_label(&row.value);
    }
    assert_eq!(axis.quiets.len(), 2, "the two inhibitors stay quiet");
    assert_eq!(axis.events.len(), 3, "the dragon and both deaths are rows");
}

#[test]
fn the_panel_paints_its_korean_texts() {
    // The Hangul labels of the axis reach a face behind the plate's
    // monospace instead of a missing glyph.
    let state = play(
        "ingame-mid",
        with_prefs(&[("uiLang_v1", "ko")]),
        |live| {
            with_evidence(live);
            live["events"] = json!([drake(1230.0), kill("CHAOS", "mid", 1400.0)]);
            set_respawn(live, "Jax", 24.0);
        },
        Duration::ZERO,
    );
    let axis = axis_for(state);
    let is_hangul = |text: &str| text.chars().any(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c));
    assert!(is_hangul(&axis.now_label), "{}", axis.now_label);
    let harness = panel_harness(axis.clone());
    harness.get_by_label(&axis.now_label);
    for quiet in &axis.quiets {
        harness.get_by_label(&quiet.text);
    }
    for row in &axis.events {
        harness.get_by_label(&row.label);
        harness.get_by_label(&row.value);
    }
    assert!(!axis.quiets.is_empty() && !axis.events.is_empty());
}

#[test]
fn the_texts_sit_where_the_model_puts_them() {
    let axis = axis_for(busy_state());
    let harness = panel_harness(axis.clone());
    let origin = egui::pos2(HARNESS_INSET, HARNESS_INSET);
    for quiet in &axis.quiets {
        let rect = harness.get_by_label(&quiet.text).rect();
        assert!(
            (rect.center().y - (origin.y + quiet.y as f32)).abs() <= 1.0,
            "{} is centred on its marker: {} vs {}",
            quiet.text,
            rect.center().y,
            origin.y as f64 + quiet.y
        );
        assert!(
            (rect.left() - (origin.x + 18.0)).abs() <= 0.5,
            "{} starts 18 px right of the line: {}",
            quiet.text,
            rect.left()
        );
    }
    for row in &axis.events {
        let label = harness.get_by_label(&row.label).rect();
        let value = harness.get_by_label(&row.value).rect();
        let middle = origin.y + row.y as f32 + row.height as f32 / 2.0;
        assert!((label.center().y - middle).abs() <= 1.0, "{}", row.label);
        assert!((value.center().y - middle).abs() <= 1.0, "{}", row.value);
        assert!(
            (label.left() - (origin.x + 12.0 + 1.0 + 9.0)).abs() <= 0.5,
            "{} sits inside the 12 px offset, border and padding: {}",
            row.label,
            label.left()
        );
        assert!(
            value.left() >= label.right() + 9.0 - 0.5,
            "{} follows its label after the 9 px gap",
            row.value
        );
    }
}

#[test]
fn the_now_label_hangs_below_the_axis() {
    // `.tmx-nowlbl { bottom: -19px }` — the lower edge is 19 px under the axis.
    let axis = axis_for(busy_state());
    let height = axis.height as f32;
    let harness = panel_harness(axis);
    let now = harness.get_by_label("NOW").rect();
    assert!(
        (now.bottom() - (HARNESS_INSET + height + 19.0)).abs() <= 2.0,
        "NOW ends at {}, the axis at {}",
        now.bottom(),
        HARNESS_INSET + height
    );
    assert!((now.left() - HARNESS_INSET).abs() <= 0.5, "{}", now.left());
}

#[test]
fn the_panel_colours_are_the_computed_styles_of_the_overlay_document() {
    let colors = timers::Colors::css();
    assert!(colors.row_fill.a() < common::overlay_element("timers.row_fill").a());
    let checks = [
        ("timers.line", colors.line),
        ("timers.grid", colors.grid),
        ("timers.now", colors.now),
        ("timers.now_label", colors.now_label),
        ("timers.mark", colors.mark),
        ("timers.mark_ally", colors.mark_ally),
        ("timers.mark_soon", colors.urgent),
        ("timers.mark_enemy", colors.urgent),
        ("timers.quiet", colors.quiet),
        ("timers.label", colors.label),
        ("timers.value", colors.value),
        ("timers.value_soon", colors.urgent),
        ("timers.value_enemy", colors.urgent),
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
fn a_tone_picks_the_marker_and_value_colour_of_the_css() {
    let colors = timers::Colors::css();
    assert_eq!(colors.mark_of(Tone::Plain), colors.mark);
    assert_eq!(colors.mark_of(Tone::Ally), colors.mark_ally);
    assert_eq!(colors.mark_of(Tone::Soon), colors.urgent);
    assert_eq!(colors.mark_of(Tone::Enemy), colors.urgent);
    assert_eq!(colors.value_of(Tone::Ally), colors.value);
    assert_eq!(colors.value_of(Tone::Soon), colors.urgent);
}

fn snapshot(name: &str, state: OverlayState) {
    let mut harness = panel_harness(axis_for(state));
    harness.run();
    harness.snapshot(name);
}

#[test]
fn snapshot_timer_rows() {
    // The scenario as it is: dragon and baron as markers, no inhibitor
    // evidence (preview.spec.js overlay scenarios).
    snapshot("timers_ingame-mid", scenario("ingame-mid"));
}

#[test]
fn snapshot_inhibitor_rows() {
    let state = play(
        "ingame-mid",
        with_prefs(&[("timers_v1", "0")]),
        |live| {
            with_evidence(live);
            live["events"] = json!([
                kill("ORDER", "bot", 1250.0),
                kill("CHAOS", "top", 1200.0),
                kill("CHAOS", "mid", 1440.0),
            ]);
        },
        Duration::ZERO,
    );
    snapshot("timers_inhibitors-only", state);
}

#[test]
fn snapshot_dead_players_and_a_dragon_about_to_return() {
    snapshot("timers_deaths-and-dragon-soon", busy_state());
}

#[test]
fn snapshot_german() {
    let state = play(
        "ingame-mid",
        with_prefs(&[("uiLang_v1", "de")]),
        |live| {
            with_evidence(live);
            // Distinct remaining times: two markers at the same time would
            // print on top of each other, exactly as the page does.
            live["events"] = json!([drake(1340.0), kill("CHAOS", "bot", 1410.0)]);
            set_respawn(live, "Yasuo", 31.0);
        },
        Duration::ZERO,
    );
    snapshot("timers_ingame-mid-de", state);
}

struct ShellRig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    /// The monotonic clock of the store, in milliseconds as the bits of an
    /// `f64` (a frame can land between two whole milliseconds): the frame
    /// reads its age on it (`OverlayState::evidence_now`), so a test moves it
    /// by hand.
    clock_ms: Arc<AtomicU64>,
}

fn shell_rig_sized(state: OverlayState, size: egui::Vec2) -> ShellRig {
    let clock_ms = Arc::new(AtomicU64::new(0.0_f64.to_bits()));
    let clock = Arc::clone(&clock_ms);
    let state = state.with_page_clock(PageClock::from_fn(move || {
        f64::from_bits(clock.load(Ordering::SeqCst)) / 1000.0
    }));
    let shared = Arc::new(Mutex::new(state.clone()));
    let app = OverlayApp::new(state, true).with_shared(Arc::clone(&shared));
    let harness = Harness::builder()
        .with_size(size)
        .with_step_dt(0.05)
        .build_eframe(move |cc| {
            install_test_fonts(&cc.egui_ctx);
            app
        });
    ShellRig {
        harness,
        shared,
        clock_ms,
    }
}

fn shell_rig(state: OverlayState) -> ShellRig {
    shell_rig_sized(state, egui::vec2(1920.0, 1080.0))
}

fn mid_with_evidence() -> OverlayState {
    play("ingame-mid", base_prefs(), with_evidence, Duration::ZERO)
}

#[test]
fn the_shell_paints_the_axis_at_its_anchor() {
    // overlay.js:118 — the timeline hangs at (40, 240) of the 1920x1080
    // reference. The dragon has 160 s left: 561 * (1 - 160 / 360) = 311.7.
    let mut rig = shell_rig(mid_with_evidence());
    rig.harness.run_steps(2);
    let dragon = rig.harness.get_by_label("2:40 DRAGON").rect();
    assert!(
        (dragon.left() - (40.0 + 18.0)).abs() <= 0.5,
        "left: {}",
        dragon.left()
    );
    assert!(
        (dragon.center().y - (240.0 + 312.0)).abs() <= 1.0,
        "centre: {}",
        dragon.center().y
    );
    rig.harness.get_by_label("4:00 BARON");
    rig.harness.get_by_label("4:00 INHIBITOR BLUE MID");
    rig.harness.get_by_label("NOW");
}

#[test]
fn the_axis_scales_with_the_window_height() {
    // overlay.js:488 — `axisGeom`: 561 * 720 / 1080 = 374 px at 720 p, and the
    // anchor follows the height: y = 240 * 720 / 1080 = 160.
    let mut rig = shell_rig_sized(mid_with_evidence(), egui::vec2(1280.0, 720.0));
    rig.harness.run_steps(2);
    let dragon = rig.harness.get_by_label("2:40 DRAGON").rect();
    let y = (374.0_f32 * (1.0 - 160.0 / 360.0)).round();
    assert!(
        (dragon.center().y - (160.0 + y)).abs() <= 1.0,
        "centre: {} vs {}",
        dragon.center().y,
        160.0 + y
    );
}

#[test]
fn the_inhibitor_rows_leave_with_their_evidence_and_the_timer_rows_stay() {
    let mut rig = shell_rig(mid_with_evidence());
    rig.harness.run_steps(2);
    assert!(rig
        .harness
        .query_by_label("4:00 INHIBITOR BLUE MID")
        .is_some());
    // 1.3 s without a live event.
    frame_at(&mut rig, 1.3);
    assert!(rig
        .harness
        .query_by_label("4:00 INHIBITOR BLUE MID")
        .is_none());
    rig.harness.get_by_label("2:40 DRAGON");
    rig.harness.get_by_label("4:00 BARON");
}

/// One frame at the store clock `ms`. No frame moves the clock on its own.
fn frame_at_ms(rig: &mut ShellRig, ms: f64) {
    rig.clock_ms.store(ms.to_bits(), Ordering::SeqCst);
    rig.harness.step();
}

/// [`frame_at_ms`] for a whole number of milliseconds given in seconds.
fn frame_at(rig: &mut ShellRig, secs: f64) {
    frame_at_ms(rig, (secs * 1000.0).round());
}

/// When the last frame asked to be drawn again, with no other event.
fn repaint_delay(rig: &ShellRig) -> Duration {
    rig.harness
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .expect("the root viewport")
        .repaint_delay
}

const IDLE: Duration = Duration::from_millis(250);

fn inhibitor_row(rig: &ShellRig) -> bool {
    rig.harness
        .query_by_label("4:00 INHIBITOR BLUE MID")
        .is_some()
}

#[test]
fn the_shell_draws_again_one_millisecond_after_the_evidence_expires() {
    // overlay.js:966-976 — the page re-renders at `floor(remaining) + 1` after
    // the freshness limit; without a following event the 250 ms idle tick is
    // all the shell would have, and the inhibitor rows stayed up to 250 ms
    // too long. The evidence came in at 0, so it is fresh through 1.2 s.
    let mut rig = shell_rig(mid_with_evidence());
    frame_at(&mut rig, 0.1);
    frame_at(&mut rig, 0.1);
    assert!(inhibitor_row(&rig));
    assert_eq!(repaint_delay(&rig), IDLE, "1.1 s left: the idle tick");

    frame_at(&mut rig, 1.0);
    assert!(inhibitor_row(&rig));
    assert_eq!(
        repaint_delay(&rig),
        Duration::from_millis(201),
        "200 ms left: draw 1 ms after the end"
    );

    // On the boundary the evidence is still fresh and the rows are up.
    frame_at(&mut rig, 1.2);
    assert!(inhibitor_row(&rig));
    assert_eq!(repaint_delay(&rig), Duration::from_millis(1));

    // The frame that request brings: the rows are gone, the timer rows stay.
    frame_at(&mut rig, 1.201);
    assert!(!inhibitor_row(&rig));
    rig.harness.get_by_label("2:40 DRAGON");
    assert_eq!(repaint_delay(&rig), IDLE, "nothing is left to expire");
}

#[test]
fn a_fraction_of_a_millisecond_left_is_rounded_down_before_the_margin() {
    // overlay.js:976 — `Math.floor(Math.min(...pending)) + 1`. 199.5 ms left
    // is 199 ms and a margin of 1 ms: 200 ms. Rounding the rest up first would
    // ask for 201 ms, and not rounding it for 200.5 ms.
    let mut rig = shell_rig(mid_with_evidence());
    frame_at_ms(&mut rig, 1_000.5);
    frame_at_ms(&mut rig, 1_000.5);
    assert!(inhibitor_row(&rig));
    assert_eq!(repaint_delay(&rig), Duration::from_millis(200));

    // Less than a millisecond left: the margin alone.
    frame_at_ms(&mut rig, 1_199.5);
    assert!(inhibitor_row(&rig));
    assert_eq!(repaint_delay(&rig), Duration::from_millis(1));
}

#[test]
fn the_expiry_of_any_gated_panel_brings_the_next_frame() {
    // Not the timeline alone: with the inhibitor rows off, the live evidence
    // panel (itemProgress_v1) still ages out with the same evidence.
    let mut rig = shell_rig(play(
        "ingame-mid",
        with_prefs(&[("inhibitors_v1", "0")]),
        with_evidence,
        Duration::ZERO,
    ));
    frame_at(&mut rig, 1.0);
    frame_at(&mut rig, 1.0);
    assert!(!inhibitor_row(&rig));
    assert_eq!(repaint_delay(&rig), Duration::from_millis(201));
}

#[test]
fn nothing_visible_by_evidence_leaves_the_idle_tick() {
    // Every group that ages is off, so the end of the evidence changes no
    // frame and asks for nothing earlier.
    let mut rig = shell_rig(play(
        "ingame-mid",
        with_prefs(&[
            ("inhibitors_v1", "0"),
            ("itemProgress_v1", "0"),
            ("itemdiff_v1", "0"),
            // The minimap layer follows the timer switch.
            ("timers_v1", "0"),
        ]),
        with_evidence,
        Duration::ZERO,
    ));
    frame_at(&mut rig, 1.0);
    frame_at(&mut rig, 1.0);
    assert_eq!(repaint_delay(&rig), IDLE);
}

#[test]
fn the_shell_paints_no_axis_without_a_row_to_show() {
    // overlay.js:545 — no payload yet, a game with nothing on the clock and
    // a finished game all leave `#timers` hidden, not an empty line.
    let fresh = || {
        let mut state = new_state();
        state.apply_storage_snapshot(base_prefs());
        state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
        state
    };
    let mut rig = shell_rig(fresh());
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("NOW").is_none(), "no payload");

    let mut quiet_game = fresh();
    quiet_game.apply(
        &event(
            EventName::Live,
            json!({ "inGame": true, "gameMode": "CLASSIC", "gameTime": 600, "events": [], "players": [] }),
        ),
        Duration::ZERO,
    );
    let mut rig = shell_rig(quiet_game);
    rig.harness.run_steps(2);
    assert!(
        rig.harness.query_by_label("NOW").is_none(),
        "no event, no death"
    );
}

#[test]
fn a_hold_key_released_takes_its_group_away_at_once() {
    // overlay-w2-integration.test.mjs:344 — "X released: empty at once".
    let prefs = hold_prefs();
    let mut rig = shell_rig(play("ingame-mid", prefs, with_evidence, Duration::ZERO));
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("NOW").is_none());
    let press = |rig: &ShellRig, key: &str, down: bool| {
        let now = Duration::from_secs_f64(rig.harness.ctx.input(|input| input.time));
        rig.shared.lock().expect("state").apply(
            &event(EventName::GlobalKey, json!({ "key": key, "down": down })),
            now,
        );
    };
    press(&rig, "X", true);
    rig.harness.run_steps(1);
    rig.harness.get_by_label("4:00 INHIBITOR BLUE MID");
    assert!(rig.harness.query_by_label("2:40 DRAGON").is_none());
    press(&rig, "X", false);
    rig.harness.run_steps(1);
    assert!(rig.harness.query_by_label("NOW").is_none());
}

fn move_mode(rig: &mut ShellRig, on: bool) {
    let now = Duration::from_secs_f64(rig.harness.ctx.input(|input| input.time));
    rig.shared
        .lock()
        .expect("state")
        .apply(&event(EventName::MoveMode, json!({ "on": on })), now);
    rig.harness.run_steps(3);
}

#[test]
fn move_mode_keeps_the_axis_and_puts_the_outline_over_it() {
    // The rows and markers the renderer built stay (overlay.js stops
    // rendering at the start of the mode, it does not clear), the name
    // placeholder is for a panel with nothing in it.
    let mut rig = shell_rig(mid_with_evidence());
    rig.harness.run_steps(2);
    move_mode(&mut rig, true);
    rig.harness.get_by_label("2:40 DRAGON");
    rig.harness.get_by_label("NOW");
    assert!(
        rig.harness
            .query_by_label(&tr("overlay.panel.timers", Lang::En))
            .is_none(),
        "a panel with content has no placeholder"
    );

    move_mode(&mut rig, false);
    rig.harness.get_by_label("2:40 DRAGON");
}

#[test]
fn move_mode_shows_the_name_for_an_axis_with_no_row() {
    // Both row groups switched off: the model has no axis, and the panel is
    // still there to be grabbed.
    let state = play(
        "ingame-mid",
        with_prefs(&[("timers_v1", "0"), ("inhibitors_v1", "0")]),
        with_evidence,
        Duration::ZERO,
    );
    let mut rig = shell_rig(state);
    rig.harness.run_steps(2);
    assert!(rig.harness.query_by_label("NOW").is_none());
    move_mode(&mut rig, true);
    rig.harness
        .get_by_label(&tr("overlay.panel.timers", Lang::En));
    assert!(rig.harness.query_by_label("NOW").is_none());

    move_mode(&mut rig, false);
    assert!(
        rig.harness
            .query_by_label(&tr("overlay.panel.timers", Lang::En))
            .is_none(),
        "the placeholder leaves with the mode"
    );
}

#[test]
fn a_panel_saved_near_the_right_edge_is_clamped_with_its_real_width() {
    // overlay.js:136-145 — the axis is 250 px wide, so x = 1900 sits at 1670.
    let state = play(
        "ingame-mid",
        with_prefs(&[("overlayPanelPos_v1", r#"{"timers":{"x":1900,"y":100}}"#)]),
        with_evidence,
        Duration::ZERO,
    );
    let mut rig = shell_rig(state);
    rig.harness.run_steps(3);
    let dragon = rig.harness.get_by_label("2:40 DRAGON").rect();
    assert!(
        (dragon.left() - (1670.0 + 18.0)).abs() <= 0.5,
        "left: {}",
        dragon.left()
    );
}

#[test]
fn a_panel_saved_near_the_bottom_edge_is_clamped_with_its_real_height() {
    // 1080 - 561 = 519.
    let state = play(
        "ingame-mid",
        with_prefs(&[("overlayPanelPos_v1", r#"{"timers":{"x":300,"y":1000}}"#)]),
        with_evidence,
        Duration::ZERO,
    );
    let mut rig = shell_rig(state);
    rig.harness.run_steps(3);
    let dragon = rig.harness.get_by_label("2:40 DRAGON").rect();
    assert!(
        (dragon.center().y - (519.0 + 312.0)).abs() <= 1.0,
        "centre: {}",
        dragon.center().y
    );
}
