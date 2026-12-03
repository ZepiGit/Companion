//! Oracle for the loadscreen window: the tracks `ui/loadscreen.html` paints.
//!
//! The geometry and the field text are pinned against the running JS in
//! `companion-core/tests/loadscreen.rs`; here the egui side is checked: what
//! the AccessKit tree shows for an active, an ended and a suppressed loading
//! screen, the hidden `lsField_*` fields, the master switch, a late snapshot
//! that must not replace a newer one, the fly-in clock, the always
//! click-through viewport, and a snapshot per scenario.

mod common;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use companion_ipc::events::{AppEvent, EventName};
use companion_ipc::protocol::message::{WindowRect, WindowTarget};
use companion_ipc::protocol::session::WindowMessage;
use companion_overlay::panels::loadscreen::{
    self, entry_of, Entry, LoadscreenWindow, DIM, EDGE, HOT, INK, INK2, INK3, RULE, RUN,
};
use companion_overlay::panels::PanelCtx;
use companion_overlay::preview::{FixturesDir, Scenario};
use companion_overlay::store::{OverlayState, PageClock};
use companion_overlay::theme::{install_fonts, Theme};
use companion_overlay::window::{loadscreen_message, LOADSCREEN_TITLE};
use egui::Color32;
use egui_kittest::{kittest::Queryable, Harness};
use serde_json::{json, value::RawValue, Value};

const SIZE_1080: (f32, f32) = (1920.0, 1080.0);

fn event(name: EventName, payload: &Value) -> AppEvent {
    AppEvent {
        name,
        payload: RawValue::from_string(payload.to_string()).expect("payload is valid JSON"),
    }
}

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scenario(name: &str) -> Scenario {
    let dir = FixturesDir::new(repo_root().join("crates/companion-core/tests/fixtures/scenarios"));
    Scenario::load(&dir, name).expect("the scenario fixture loads")
}

/// A store with the master switch on and `name` played into it.
fn state_of(name: &str) -> OverlayState {
    let mut state = OverlayState::new();
    state.apply(
        &event(
            EventName::OverlayControl,
            &json!({ "enabled": true, "revision": 1 }),
        ),
        at(0),
    );
    scenario(name).play_into(&mut state, at(0));
    state
}

fn set_prefs(state: &mut OverlayState, entries: &[(&str, &str)]) {
    state.apply_storage_snapshot(entries.iter().map(|(key, value)| (*key, *value)));
}

fn install_bundled_fonts(ctx: &egui::Context) {
    let dir = repo_root().join("crates/companion-app/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    install_fonts(ctx, regular, bold);
}

/// One frame of the viewport's content, the way `LoadscreenWindow::show`
/// draws it, at rest, in a window of `size` points.
fn harness(state: OverlayState, size: (f32, f32), language: &'static str) -> Harness<'static> {
    let theme = Theme::overlay();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .with_context_setup(install_bundled_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            let view = ui.ctx().content_rect();
            let env = loadscreen::env(&state, f64::from(view.width()), f64::from(view.height()));
            let render = state.loadscreen().render(&env);
            // League's loading screen behind the tracks: the page's bar fades
            // out into whatever the client draws there.
            ui.painter()
                .rect_filled(view, 0.0, Color32::from_rgb(0x2a, 0x34, 0x46));
            let ctx = PanelCtx {
                theme: &theme,
                language,
                scale: 1.0,
            };
            loadscreen::paint(ui, &render, &ctx);
        });
    harness.run();
    harness
}

fn tracks(harness: &Harness<'_>) -> usize {
    harness.query_all_by_label_contains("loadscreen:").count()
}

fn count(harness: &Harness<'_>, label: &str) -> usize {
    harness.query_all_by_label(label).count()
}

// Test 1 (ui/tests/loadscreen.test.mjs): ten tracks, own team on top, one lane.

#[test]
fn an_active_loading_screen_paints_ten_tracks_with_their_fields() {
    let harness = harness(state_of("loading-live"), SIZE_1080, "en");

    assert_eq!(tracks(&harness), 10, "one track per player");
    // Top laner of the own team: Platinum I, 22 of 40 games, 3 of the last
    // 5 won, (4.5 + 6) / 3 KDA.
    harness.get_by_label("P1");
    harness.get_by_label("55%");
    harness.get_by_label("3.5");
    // The lane opponent of the own mid laner: Diamond IV, 43 of 75, 15.5 / 4.
    harness.get_by_label("D4");
    harness.get_by_label("3.9");
    // 34/60, 37/65, 40/70 and 43/75 round to 57, and so does 46/80: JS and Rust
    // both compute 0.575 * 100 as 57.49999999999999.
    assert_eq!(count(&harness, "57%"), 5);
    // Five roles on both teams: one letter each, twice.
    for letter in ["T", "J", "M", "B", "S"] {
        assert_eq!(count(&harness, letter), 2, "role {letter}");
    }
}

#[test]
fn the_form_glyphs_carry_an_accessible_label_in_the_ui_language() {
    let en = harness(state_of("loading-live"), SIZE_1080, "en");
    assert!(
        en.query_all_by_label("Recent matches, newest first: Win, Loss, Win, Loss, Win")
            .count()
            >= 1,
        "the results of the first track, newest first"
    );
    let de = harness(state_of("loading-live"), SIZE_1080, "de");
    assert!(
        de.query_all_by_label(
            "Letzte Partien, neueste zuerst: Sieg, Niederlage, Sieg, Niederlage, Sieg"
        )
        .count()
            >= 1,
        "the label follows the UI language"
    );
}

// The `loadscreen` preview scenario (tests/preview/preview.spec.js "loadscreen
// fixture renders both teams") and the viewport fit (responsive.spec.js).

#[test]
fn the_loadscreen_scenario_paints_both_teams_with_one_lane_opponent() {
    let state = state_of("loadscreen");
    let render = state
        .loadscreen()
        .render(&loadscreen::env(&state, 1920.0, 1080.0));
    assert_eq!(render.tracks.iter().filter(|t| t.lane).count(), 1);

    let harness = harness(state, SIZE_1080, "en");
    assert_eq!(tracks(&harness), 10);
    let team = |n: u8| {
        harness
            .query_all_by_label_contains(&format!("loadscreen:{n}-"))
            .count()
    };
    assert_eq!((team(1), team(2)), (5, 5));
}

#[test]
fn every_track_fits_inside_a_game_sized_window() {
    for (width, height) in [(1920.0, 1080.0), (2560.0, 1440.0)] {
        let state = state_of("loadscreen");
        let render = state
            .loadscreen()
            .render(&loadscreen::env(&state, width, height));
        assert_eq!(render.tracks.len(), 10);
        for track in &render.tracks {
            let scale = render.scale.expect("placed tracks carry their scale");
            assert!(track.left >= 0.0 && track.top >= 0.0);
            assert!(
                track.left + 52.0 * scale <= width && track.top + track.height <= height,
                "track {}-{} overflows {width}x{height}",
                track.team,
                track.slot
            );
        }
    }
}

// Inactive: ended session (`players: []`) and the suppression reasons.

#[test]
fn an_inactive_loading_screen_paints_nothing() {
    let ended = harness(state_of("loading-ended"), SIZE_1080, "en");
    assert_eq!(
        tracks(&ended),
        0,
        "an ended session has no players to place"
    );

    // No snapshot at all (the window before the first event) is the same.
    let mut empty = OverlayState::new();
    empty.apply(
        &event(
            EventName::OverlayControl,
            &json!({ "enabled": true, "revision": 1 }),
        ),
        at(0),
    );
    assert_eq!(tracks(&harness(empty, SIZE_1080, "en")), 0);
}

#[test]
fn a_suppressed_presentation_paints_nothing_until_it_is_visible_again() {
    let mut state = state_of("loading-live");
    let mut suppressed = load_payload("loading-live");
    suppressed["revision"] = json!(3);
    suppressed["presentation"] = json!("loadingSuppressed");
    suppressed["reason"] = json!("notForeground");
    state.apply(&event(EventName::LoadingScreen, &suppressed), at(1));
    assert_eq!(tracks(&harness(state.clone(), SIZE_1080, "en")), 0);

    let mut visible = load_payload("loading-live");
    visible["revision"] = json!(4);
    state.apply(&event(EventName::LoadingScreen, &visible), at(2));
    assert_eq!(tracks(&harness(state, SIZE_1080, "en")), 10);
}

fn load_payload(name: &str) -> Value {
    let loaded = scenario(name);
    let raw = loaded
        .events()
        .iter()
        .find(|event| event.name == EventName::LoadingScreen)
        .expect("the scenario records a loading-screen event");
    serde_json::from_str(raw.payload.get()).expect("the payload is JSON")
}

#[test]
fn a_window_that_is_not_16_by_9_paints_nothing_without_calibration() {
    let harness = harness(state_of("loading-live"), (2560.0, 1080.0), "en");
    assert_eq!(tracks(&harness), 0, "no guessed grid on 21:9");
}

// Hidden fields (`lsField_*`).

#[test]
fn a_field_switched_off_is_not_painted() {
    let mut state = state_of("loading-live");
    set_prefs(&mut state, &[("lsField_rank", "0")]);
    let harness = harness(state, SIZE_1080, "en");
    assert_eq!(tracks(&harness), 10, "the other fields keep the tracks");
    assert_eq!(count(&harness, "P1"), 0, "rank is off");
    harness.get_by_label("3.5");
}

#[test]
fn the_form_field_off_drops_its_text_and_its_glyphs() {
    let mut state = state_of("loading-live");
    set_prefs(&mut state, &[("lsField_form", "0")]);
    let harness = harness(state, SIZE_1080, "en");
    assert_eq!(count(&harness, "3/5"), 0);
    assert_eq!(
        harness
            .query_all_by_label_contains("Recent matches")
            .count(),
        0,
        "the glyph run follows the form field"
    );
}

#[test]
fn every_field_off_leaves_no_track() {
    let mut state = state_of("loading-live");
    set_prefs(
        &mut state,
        &[
            ("lsField_role", "0"),
            ("lsField_rank", "0"),
            ("lsField_champwr", "0"),
            ("lsField_form", "0"),
            ("lsField_kda", "0"),
        ],
    );
    assert_eq!(tracks(&harness(state, SIZE_1080, "en")), 0);
}

// Master switch and overlay-control.

#[test]
fn the_master_switch_hides_the_tracks_and_brings_them_back() {
    let mut state = state_of("loading-live");
    state.apply(
        &event(
            EventName::OverlayControl,
            &json!({ "enabled": false, "revision": 2 }),
        ),
        at(5),
    );
    assert_eq!(tracks(&harness(state.clone(), SIZE_1080, "en")), 0);
    state.apply(
        &event(
            EventName::OverlayControl,
            &json!({ "enabled": true, "revision": 3 }),
        ),
        at(6),
    );
    assert_eq!(tracks(&harness(state, SIZE_1080, "en")), 10);
}

#[test]
fn an_unknown_master_switch_paints_nothing() {
    let mut state = OverlayState::new();
    scenario("loading-live").play_into(&mut state, at(0));
    assert_eq!(
        tracks(&harness(state, SIZE_1080, "en")),
        0,
        "overlayControl.isEnabled() is not true before the first snapshot"
    );
}

// Revision rule through the store: an older snapshot never replaces a newer one.

#[test]
fn a_late_older_snapshot_does_not_replace_a_newer_one() {
    let mut state = state_of("loading-live");
    // The roster-only snapshot of the same generation is older (revision 1).
    let older = load_payload("loading-roster");
    assert_eq!(older["revision"], json!(1));
    state.apply(&event(EventName::LoadingScreen, &older), at(9));

    let harness = harness(state, SIZE_1080, "en");
    harness.get_by_label("P1");
    assert_eq!(
        count(&harness, "P1"),
        1,
        "the stats of revision 2 are still on screen"
    );
}

#[test]
fn an_ended_generation_stays_dead_through_the_store() {
    let mut state = state_of("loading-live");
    state.apply(
        &event(EventName::LoadingScreen, &load_payload("loading-ended")),
        at(3),
    );
    assert_eq!(tracks(&harness(state.clone(), SIZE_1080, "en")), 0);
    // A late active snapshot of the ended generation must not reactivate it.
    let mut late = load_payload("loading-live");
    late["revision"] = json!(9);
    state.apply(&event(EventName::LoadingScreen, &late), at(4));
    assert_eq!(tracks(&harness(state.clone(), SIZE_1080, "en")), 0);
    // Only the next generation shows again.
    late["generation"] = json!(2);
    late["revision"] = json!(1);
    state.apply(&event(EventName::LoadingScreen, &late), at(5));
    assert_eq!(tracks(&harness(state, SIZE_1080, "en")), 10);
}

// Entrance clock (`trk-in`).

#[test]
fn the_fly_in_follows_the_card_stagger_and_settles() {
    let state = state_of("loading-live");
    let render = state
        .loadscreen()
        .render(&loadscreen::env(&state, 1920.0, 1080.0));
    let fly_in = state
        .loadscreen()
        .fly_in()
        .expect("the render at the snapshot started the fly-in");
    let t0 = fly_in.started();
    let first = &render.tracks[0];
    let second = &render.tracks[1];
    assert!(fly_in.running(t0));

    // Slot 0 starts at once, slot 1 waits its 45 ms.
    assert!(entry_of(Some(fly_in), first, t0).alpha <= 0.0);
    let mid = entry_of(Some(fly_in), first, t0 + 0.2);
    assert!(mid.alpha > 0.0 && mid.alpha < 1.0, "{mid:?}");
    assert!(mid.shift < 0.0);
    assert_eq!(entry_of(Some(fly_in), second, t0 + 0.04).alpha, 0.0);
    assert!(entry_of(Some(fly_in), second, t0 + 0.1).alpha > 0.0);

    // After the last delay (9 * 45 ms) and 0.42 s everything is at rest.
    assert_eq!(entry_of(Some(fly_in), first, t0 + 1.0), Entry::SETTLED);
    assert!(!fly_in.running(t0 + 1.0));

    // No fly-in, or a track that was not among its nodes: at rest.
    assert_eq!(entry_of(None, first, t0), Entry::SETTLED);
    let mut stranger = first.clone();
    stranger.team = 3;
    assert_eq!(entry_of(Some(fly_in), &stranger, t0), Entry::SETTLED);
}

#[test]
fn reduced_motion_draws_every_track_at_rest_at_once() {
    // ui/loadscreen.html:125-126 — `prefers-reduced-motion: reduce` sets
    // `animation: none; opacity: 1; transform: none`.
    let first_frame = |source: fn() -> bool| {
        let mut frames = Frames::new(LoadscreenWindow::new().with_motion_source(source));
        frames.play("loading-live");
        frames.frame()
    };
    assert_eq!(
        first_frame(|| false),
        0,
        "motion allowed: no track has started yet"
    );
    assert_eq!(
        first_frame(|| true),
        10,
        "reduced motion: every track is at rest on its very first frame"
    );
}

// The production viewport frame by frame: `LoadscreenWindow::show` over a
// store whose page clock the test moves by hand.

struct Frames {
    harness: Harness<'static>,
    state: Rc<RefCell<OverlayState>>,
    /// The page clock, in microseconds.
    clock: Arc<AtomicU64>,
}

impl Frames {
    /// A window over a store that knows the master switch and nothing else.
    /// The page clock starts at 0 and advances 100 ms after each frame.
    fn new(window: LoadscreenWindow) -> Self {
        let clock = Arc::new(AtomicU64::new(0));
        let page_clock = {
            let clock = Arc::clone(&clock);
            PageClock::from_fn(move || clock.load(Ordering::SeqCst) as f64 / 1e6)
        };
        let state = Rc::new(RefCell::new(
            OverlayState::new().with_page_clock(page_clock),
        ));
        state.borrow_mut().apply(
            &event(
                EventName::OverlayControl,
                &json!({ "enabled": true, "revision": 1 }),
            ),
            at(0),
        );
        // The host shows the window over the loading screen.
        state.borrow_mut().set_loadscreen_shown(true);
        let shared = Rc::clone(&state);
        let mut window = window;
        let theme = Theme::overlay();
        let harness = Harness::builder()
            .with_size(egui::vec2(SIZE_1080.0, SIZE_1080.1))
            .with_step_dt(0.1)
            .with_context_setup(install_bundled_fonts)
            .build_ui(move |ui| {
                theme.apply(ui.ctx());
                window.show(ui.ctx(), &mut shared.borrow_mut(), &theme, "en");
            });
        Self {
            harness,
            state,
            clock,
        }
    }

    /// Runs one frame and returns how many tracks it painted; the next frame
    /// is 100 ms later.
    fn frame(&mut self) -> usize {
        self.harness.step();
        let painted = tracks(&self.harness);
        self.advance(0.1);
        painted
    }

    /// Moves the page clock on without a frame, as a window that is not
    /// painting (hidden) lets time pass.
    fn advance(&self, seconds: f64) {
        self.clock
            .fetch_add((seconds * 1e6) as u64, Ordering::SeqCst);
    }

    /// The painted tracks' rectangles, in tree order.
    fn track_rects(&self) -> Vec<egui::Rect> {
        self.harness
            .query_all_by_label_contains("loadscreen:")
            .map(|node| node.rect())
            .collect()
    }

    fn play(&self, name: &str) {
        scenario(name).play_into(&mut self.state.borrow_mut(), at(0));
    }

    fn receive(&self, name: EventName, payload: &Value) {
        self.state.borrow_mut().apply(&event(name, payload), at(1));
    }

    /// A change of `key` made by the main window, like `app-storage-changed`.
    fn storage(&self, key: &str, value: Option<&str>) {
        self.receive(
            EventName::AppStorageChanged,
            &json!({ "key": key, "value": value, "sourceId": "main" }),
        );
    }

    fn master(&self, enabled: bool, revision: u32) {
        self.receive(
            EventName::OverlayControl,
            &json!({ "enabled": enabled, "revision": revision }),
        );
    }
}

static MOTION_REDUCED: AtomicBool = AtomicBool::new(false);

fn motion_source() -> bool {
    MOTION_REDUCED.load(Ordering::SeqCst)
}

#[test]
fn the_motion_preference_follows_the_source_each_frame() {
    // The preference can change while the process runs (Windows lets the user
    // flip "show animations" at any time), so the window polls its source on
    // every frame; this is the only test that touches `MOTION_REDUCED`.
    MOTION_REDUCED.store(false, Ordering::SeqCst);
    let mut frames = Frames::new(LoadscreenWindow::new().with_motion_source(motion_source));
    frames.play("loading-live");

    assert_eq!(
        frames.frame(),
        0,
        "motion allowed: every track still waits for its delay"
    );
    MOTION_REDUCED.store(true, Ordering::SeqCst);
    assert_eq!(frames.frame(), 10, "reduced motion: all tracks at rest");
    assert_eq!(frames.frame(), 10);

    // The next generation flies in again as soon as the source allows motion.
    MOTION_REDUCED.store(false, Ordering::SeqCst);
    let mut next = load_payload("loading-live");
    next["generation"] = json!(2);
    next["revision"] = json!(1);
    frames.receive(EventName::LoadingScreen, &next);
    assert_eq!(frames.frame(), 0, "motion allowed again: the fly-in starts");
    MOTION_REDUCED.store(true, Ordering::SeqCst);
    assert_eq!(frames.frame(), 10, "and stops when the source says so");
}

// The fly-in ends for good with the first re-render of its generation
// (ui/loadscreen.js:145-150), whatever the new render looks like.

/// A window whose generation 1 has just had its first paint: every track is
/// still before its delay, and the clock advances 100 ms a frame.
fn first_paint_frames() -> Frames {
    let mut frames = Frames::new(LoadscreenWindow::new().with_motion_source(|| false));
    frames.play("loading-live");
    assert_eq!(frames.frame(), 0, "first frame of the fly-in");
    frames
}

/// `trigger` makes the page render again; from then on all ten tracks sit at
/// rest, and no later frame brings the fly-in back.
fn assert_ends_the_fly_in(what: &str, trigger: impl FnOnce(&mut Frames)) {
    let mut frames = first_paint_frames();
    trigger(&mut frames);
    for frame in 0..3 {
        assert_eq!(
            frames.frame(),
            10,
            "{what}: frame {frame} after the re-render"
        );
    }
}

#[test]
fn frames_without_a_render_keep_the_fly_in_running() {
    let mut frames = first_paint_frames();
    let second = frames.frame();
    assert!(
        second > 0 && second < 10,
        "100 ms in, only the first cards have started: {second}"
    );
}

#[test]
fn events_that_do_not_render_the_page_keep_the_fly_in_running() {
    let mut frames = Frames::new(LoadscreenWindow::new().with_motion_source(|| false));
    // The switch is already "1": the same value again is no storage change.
    frames
        .state
        .borrow_mut()
        .apply_storage_snapshot([("lsField_rank", "1")]);
    frames.play("loading-live");
    assert_eq!(frames.frame(), 0);

    frames.storage("lsField_rank", Some("1"));
    frames.storage("overlayOpacity_v1", Some("40"));
    // The older roster snapshot of the same generation is dropped.
    frames.receive(EventName::LoadingScreen, &load_payload("loading-roster"));
    // A locale event does not render the loadscreen page; only `uiLang_v1` does.
    frames.receive(EventName::Locale, &json!({ "locale": "de_DE" }));
    // An overlay-control snapshot that is not newer is dropped.
    frames.master(true, 1);

    let second = frames.frame();
    assert!(second > 0 && second < 10, "still flying in: {second}");
}

#[test]
fn a_storage_change_without_a_new_effective_switch_ends_the_fly_in() {
    // The switch is on whether `lsField_rank` is missing or "1", so the
    // effective environment is the same; the page renders anyway.
    assert_ends_the_fly_in("lsField_rank missing to 1", |frames| {
        frames.storage("lsField_rank", Some("1"));
    });
    assert_ends_the_fly_in("a field key the page does not know", |frames| {
        frames.storage("lsField_other", Some("0"));
    });
    assert_ends_the_fly_in("the calibration rewritten", |frames| {
        frames.storage("loadingCalibration_v1", Some("{}"));
    });
    assert_ends_the_fly_in("the UI language", |frames| {
        frames.storage("uiLang_v1", Some("en"));
    });
}

#[test]
fn a_change_that_is_taken_back_still_ends_the_fly_in() {
    // The nodes were replaced when the switch flipped; flipping it back does
    // not bring the first ones back.
    assert_ends_the_fly_in("a field switch flipped and restored at once", |frames| {
        frames.storage("lsField_rank", Some("0"));
        frames.storage("lsField_rank", None);
    });
    assert_ends_the_fly_in("a field switch flipped, painted, restored", |frames| {
        frames.storage("lsField_rank", Some("0"));
        assert_eq!(frames.frame(), 10);
        frames.storage("lsField_rank", None);
    });
    assert_ends_the_fly_in("the master switch off and on at once", |frames| {
        frames.master(false, 2);
        frames.master(true, 3);
    });
    assert_ends_the_fly_in("the master switch off, painted, on", |frames| {
        frames.master(false, 2);
        assert_eq!(frames.frame(), 0);
        frames.master(true, 3);
    });
}

#[test]
fn an_overlay_control_notification_ends_the_fly_in() {
    assert_ends_the_fly_in("the same master state at a newer revision", |frames| {
        frames.master(true, 2);
    });
}

#[test]
fn a_resize_ends_the_fly_in_even_when_the_window_returns_to_its_size() {
    assert_ends_the_fly_in("a smaller window", |frames| {
        frames.harness.set_size(egui::vec2(1280.0, 720.0));
    });
    assert_ends_the_fly_in("a resize and back", |frames| {
        frames.harness.set_size(egui::vec2(1280.0, 720.0));
        assert_eq!(frames.frame(), 10);
        frames
            .harness
            .set_size(egui::vec2(SIZE_1080.0, SIZE_1080.1));
    });
}

#[test]
fn a_new_generation_flies_in_again_after_the_old_one_was_ended() {
    let mut frames = first_paint_frames();
    frames.storage("lsField_rank", Some("1"));
    assert_eq!(frames.frame(), 10);

    let mut next = load_payload("loading-live");
    next["generation"] = json!(2);
    next["revision"] = json!(1);
    frames.receive(EventName::LoadingScreen, &next);
    assert_eq!(frames.frame(), 0, "the new generation's first frame");
    let later = frames.frame();
    assert!(later > 0 && later < 10, "and it is in flight: {later}");
}

// The page renders when an event arrives, not when the window first paints
// (ui/loadscreen.js:168): the fly-in belongs to the first render that placed
// tracks, however many renders happen before the first frame.

/// A window over a store that already holds the first snapshot, before any
/// frame has run.
fn unpainted_frames() -> Frames {
    let frames = Frames::new(LoadscreenWindow::new().with_motion_source(|| false));
    frames.play("loading-live");
    frames
}

#[test]
fn two_visible_snapshots_before_the_first_frame_show_the_tracks_without_a_fly_in() {
    let mut frames = unpainted_frames();
    let mut newer = load_payload("loading-live");
    let revision = newer["revision"].as_i64().expect("a revision");
    newer["revision"] = json!(revision + 1);
    frames.receive(EventName::LoadingScreen, &newer);

    for frame in 0..3 {
        assert_eq!(
            frames.frame(),
            10,
            "frame {frame}: the second snapshot replaced the first nodes"
        );
    }
}

#[test]
fn a_render_event_between_the_first_snapshot_and_the_first_frame_ends_the_fly_in() {
    for (what, trigger) in [
        (
            "a field switch",
            Box::new(|frames: &Frames| frames.storage("lsField_rank", Some("1")))
                as Box<dyn Fn(&Frames)>,
        ),
        (
            "the calibration",
            Box::new(|frames: &Frames| frames.storage("loadingCalibration_v1", Some("{}"))),
        ),
        (
            "the UI language",
            Box::new(|frames: &Frames| frames.storage("uiLang_v1", Some("en"))),
        ),
        (
            "an overlay-control notification",
            Box::new(|frames: &Frames| frames.master(true, 2)),
        ),
    ] {
        let mut frames = unpainted_frames();
        trigger(&frames);
        for frame in 0..3 {
            assert_eq!(frames.frame(), 10, "{what}: frame {frame}");
        }
    }
}

#[test]
fn a_single_snapshot_before_the_first_frame_still_flies_in() {
    let mut frames = unpainted_frames();
    assert_eq!(frames.frame(), 0, "first frame of the fly-in");
    let second = frames.frame();
    assert!(second > 0 && second < 10, "in flight: {second}");
    // Nine card delays of 45 ms and 0.42 s later every track is at rest.
    for _ in 0..8 {
        frames.frame();
    }
    assert_eq!(frames.frame(), 10);
}

#[test]
fn a_window_shown_after_the_fly_in_is_over_paints_the_tracks_at_rest() {
    // The page's animation runs from the render that inserted the nodes, not
    // from the moment a window shows them: time that passed while the window
    // did not paint counts.
    let mut resting = Frames::new(LoadscreenWindow::new().with_motion_source(|| true));
    resting.play("loading-live");
    assert_eq!(resting.frame(), 10);
    let at_rest = resting.track_rects();

    let mut late = Frames::new(LoadscreenWindow::new().with_motion_source(|| false));
    late.play("loading-live");
    // 9 * 45 ms of delay and 0.42 s of flight, with room to spare.
    late.advance(1.0);
    assert_eq!(late.frame(), 10, "no track waits for a delay of its own");
    assert_eq!(
        late.track_rects(),
        at_rest,
        "and none is still on its way in"
    );
}

#[test]
fn a_window_shown_mid_flight_joins_the_running_fly_in() {
    let mut resting = Frames::new(LoadscreenWindow::new().with_motion_source(|| true));
    resting.play("loading-live");
    resting.frame();
    let at_rest = resting.track_rects();

    let mut late = Frames::new(LoadscreenWindow::new().with_motion_source(|| false));
    late.play("loading-live");
    // The first cards are in, the last one (405 ms delay) has 95 ms of flight.
    late.advance(0.5);
    assert_eq!(late.frame(), 10);
    assert_ne!(
        late.track_rects(),
        at_rest,
        "the last card is still shifted"
    );
    // The fly-in then ends on its own, 0.8 s after the render.
    late.advance(0.5);
    assert_eq!(late.frame(), 10);
    assert_eq!(late.track_rects(), at_rest);
}

#[test]
fn a_window_the_host_hides_is_not_painted_and_reports_no_size() {
    // The host hides the window for the whole game. Its frames paint nothing
    // and measure nothing, so a size it had does not render the page again.
    let mut frames = Frames::new(LoadscreenWindow::new().with_motion_source(|| true));
    frames.play("loading-live");
    assert_eq!(frames.frame(), 10);
    let shown_at = frames.state.borrow().loadscreen_view();
    assert!(shown_at.is_some());

    frames.state.borrow_mut().set_loadscreen_shown(false);
    frames.harness.set_size(egui::vec2(1280.0, 720.0));
    assert_eq!(frames.frame(), 0, "nothing is painted while hidden");
    assert_eq!(frames.state.borrow().loadscreen_view(), shown_at);

    // Shown again, the window paints and reports the size it has now.
    frames.state.borrow_mut().set_loadscreen_shown(true);
    assert_eq!(frames.frame(), 10);
    assert_eq!(
        frames.state.borrow().loadscreen_view(),
        Some((1280.0, 720.0))
    );
}

// The frame reports the window's size into the shared store.

#[test]
fn the_window_size_reaches_the_shared_store_through_the_app() {
    use companion_overlay::app::OverlayApp;
    use std::sync::Mutex;

    let shared = Arc::new(Mutex::new(state_of("loading-live")));
    let mut app =
        OverlayApp::new(shared.lock().unwrap().clone(), false).with_shared(shared.clone());
    assert_eq!(shared.lock().unwrap().loadscreen_view(), None);

    // The first size is the window as it always was: the first render stays.
    app.report_loadscreen_view(1920.0, 1080.0);
    assert_eq!(
        shared.lock().unwrap().loadscreen_view(),
        Some((1920.0, 1080.0))
    );
    assert!(shared.lock().unwrap().loadscreen().fly_in().is_some());

    // The same size again is no event; a different one is the page's `resize`
    // and replaces the nodes of the first render.
    app.report_loadscreen_view(1920.0, 1080.0);
    assert!(shared.lock().unwrap().loadscreen().fly_in().is_some());
    app.report_loadscreen_view(1280.0, 720.0);
    assert!(shared.lock().unwrap().loadscreen().fly_in().is_none());
}

// The window: always click-through, follows the `loadscreen` target.

#[test]
fn the_viewport_is_transparent_topmost_hidden_and_click_through() {
    let builder = LoadscreenWindow::viewport_builder();
    assert_eq!(builder.title.as_deref(), Some(LOADSCREEN_TITLE));
    assert_eq!(
        builder.mouse_passthrough,
        Some(true),
        "always click-through"
    );
    assert_eq!(builder.transparent, Some(true));
    assert_eq!(builder.decorations, Some(false));
    assert_eq!(builder.taskbar, Some(false));
    assert_eq!(builder.active, Some(false), "never takes the game's focus");
    assert_eq!(
        builder.visible,
        Some(false),
        "the host's first Window message shows it"
    );
    assert_eq!(builder.window_level, Some(egui::WindowLevel::AlwaysOnTop));
}

#[test]
fn the_loadscreen_message_is_never_interactive() {
    let host = WindowMessage {
        target: WindowTarget::Loadscreen,
        visible: true,
        rect: WindowRect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        },
        interactive: true,
    };
    let applied = loadscreen_message(&host);
    assert!(!applied.interactive, "move mode never reaches this window");
    assert_eq!(
        (applied.target, applied.visible, applied.rect),
        (host.target, host.visible, host.rect),
        "the rect and visibility follow the host"
    );
    assert_ne!(
        LOADSCREEN_TITLE, "LoL Companion Overlay",
        "the applier finds the two windows by different titles"
    );
}

// Colours of the page's own style scope.

#[test]
fn the_colours_are_the_computed_inks_of_loadscreen_html() {
    // The page has its own style scope and no app tokens, so the ink variables
    // of its `:root` are the whole palette; the golden holds what Chromium
    // computes for them.
    assert_eq!(INK, common::loadscreen_ink("--ink"));
    assert_eq!(INK2, common::loadscreen_ink("--ink2"));
    assert_eq!(INK3, common::loadscreen_ink("--ink3"));
    assert_eq!(RUN, common::loadscreen_ink("--run"));
    assert_eq!(DIM, common::loadscreen_ink("--dim"));
    assert_eq!(RULE, common::loadscreen_ink("--rule"));
    assert_eq!(EDGE, common::loadscreen_ink("--edge"));
    assert_eq!(HOT, common::loadscreen_ink("--hot"));
}

#[test]
fn each_field_is_drawn_in_the_computed_colour_of_its_element() {
    let checks = [
        ("role", DIM),
        ("role_lane", HOT),
        ("rule", RULE),
        ("rank", INK),
        ("winrate", INK2),
        ("form", INK2),
        ("kda", INK3),
        ("run", RUN),
        ("tick", HOT),
    ];
    for (key, expected) in checks {
        assert_eq!(
            expected,
            common::loadscreen_element(key),
            "{key} differs from the computed loadscreen document"
        );
    }
}

// Snapshots.

#[test]
fn snapshot_loadscreen_loading_live() {
    harness(state_of("loading-live"), SIZE_1080, "en").snapshot("loadscreen_loading_live");
}

#[test]
fn snapshot_loadscreen_loading_live_2560x1440() {
    harness(state_of("loading-live"), (2560.0, 1440.0), "en")
        .snapshot("loadscreen_loading_live_2560x1440");
}

#[test]
fn a_roster_without_stats_shows_no_track() {
    // The roster-only snapshot has no role, rank or stats yet: the JS prints
    // no invented values, so nothing is placed.
    let harness = harness(state_of("loading-roster"), SIZE_1080, "en");
    assert_eq!(tracks(&harness), 0);
}
