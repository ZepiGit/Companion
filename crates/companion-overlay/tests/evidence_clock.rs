//! The age of gated evidence is judged on one clock: the event is stamped the
//! way the pipe loop stamps it (`receive_event`) and the frame reads `now`
//! the way `OverlayApp::ui` does, with the clocks moved by hand. Before the
//! stamp and the frame shared a clock, no gated panel was ever fresh in the
//! real process, and no test saw it, because each injected both times itself.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::prefs::Mutation;
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::app::{receive_event, OverlayApp, Shell};
use companion_overlay::preview::Scenario;
use companion_overlay::store::{OverlayState, PageClock, WallClock};
use companion_overlay::theme::install_fonts;
use egui_kittest::{kittest::Queryable, Harness};
use serde_json::{json, Value};

/// A layer that asks for both halves of the evidence check (the inhibitor
/// layer follows `liveEvidenceAllowed`): the label of the inhibitor that
/// [`live_tick`] reports, three minutes and 59 seconds from its return.
const INHIBITORS: &str = "3:59";
/// The scoreboard totals tab for [`duel`]: without a price catalog, each
/// incomplete team has a known lower bound of zero.
const ITEM_DIFF: &str = "≥0";
/// The heal relic countdown of [`relic_snapshot`] against [`relic_live`]:
/// 31.5 s left, shown as "32". The relics share the `timers` hold with the
/// timeline and have no storage switch of their own.
const RELICS: &str = "32";
/// The augment plates, which live on the lifetimes their snapshot leaves: the
/// scope line of the one plate that is not a champion rating of the offer.
const AUGMENTS: &str = "General";
const TTL: Duration = Duration::from_millis(1_200);

/// Both clocks of a test, moved by hand and independently of each other. The
/// monotonic one starts at a few seconds so an age never hides behind a zero.
#[derive(Clone)]
struct HandClock {
    monotonic_ms: Arc<AtomicU64>,
    unix_ms: Arc<AtomicU64>,
}

impl HandClock {
    fn new() -> Self {
        Self {
            monotonic_ms: Arc::new(AtomicU64::new(5_000)),
            unix_ms: Arc::new(AtomicU64::new(1_800_000_000_000)),
        }
    }

    fn advance(&self, by: Duration) {
        self.advance_monotonic(by);
        self.advance_unix(by);
    }

    fn advance_monotonic(&self, by: Duration) {
        self.monotonic_ms
            .fetch_add(by.as_millis() as u64, Ordering::SeqCst);
    }

    fn advance_unix(&self, by: Duration) {
        self.unix_ms
            .fetch_add(by.as_millis() as u64, Ordering::SeqCst);
    }

    fn unix_now(&self) -> u64 {
        self.unix_ms.load(Ordering::SeqCst)
    }

    fn page_clock(&self) -> PageClock {
        let ms = Arc::clone(&self.monotonic_ms);
        PageClock::from_fn(move || ms.load(Ordering::SeqCst) as f64 / 1000.0)
    }

    fn wall_clock(&self) -> WallClock {
        let ms = Arc::clone(&self.unix_ms);
        WallClock::from_fn(move || ms.load(Ordering::SeqCst) as f64)
    }
}

struct NoShell;

impl Shell for NoShell {
    fn save_panel_pos(&self, _mutation: Mutation) {}

    fn finish_move_mode(&self) {}
}

fn event(name: EventName, payload: Value) -> AppEvent {
    AppEvent {
        name,
        payload: serde_json::value::to_raw_value(&payload).expect("payload serializes"),
    }
}

/// A rig whose panels are switched on, held open and allowed by the master
/// switch: only the age of their evidence decides whether they paint.
struct Rig {
    harness: Harness<'static, OverlayApp>,
    shared: Arc<Mutex<OverlayState>>,
    clock: HandClock,
}

impl Rig {
    fn new() -> Self {
        let clock = HandClock::new();
        let state = Self::state(&clock);
        Self::with_state(state, clock)
    }

    /// The store of the rig on the hand clocks, panels switched on.
    fn state(clock: &HandClock) -> OverlayState {
        let mut state = OverlayState::new()
            .with_page_clock(clock.page_clock())
            .with_wall_clock(clock.wall_clock());
        state.apply_control_snapshot(&json!({ "enabled": true, "revision": 1 }));
        let always = |key: &str| json!({ "mode": "always", "key": key });
        state.apply_storage_snapshot([
            (
                "overlayHold_v1",
                json!({
                    "timers": always("Tab"),
                    "inhibitors": always("Tab"),
                    "itemdiff": always("Tab"),
                    "augment-badges": always("Tab"),
                })
                .to_string(),
            ),
            ("timers_v1", "0".to_owned()),
            ("mayhemTier_v1", "1".to_owned()),
            ("relicTracker_v1", json!({ "enabled": true }).to_string()),
            // A frame for the bridge map in this window, with the relic's
            // point, so the heal layer has a geometry on screen.
            (
                "minimapCalibration_v1",
                json!({ "12:Default:1280:720:1000:1000:0": {
                    "rect": { "x": 1000, "y": 440, "width": 260, "height": 260 },
                    "anchors": { "heal:1": { "x": 0.5, "y": 0.5 } },
                } })
                .to_string(),
            ),
        ]);
        state
    }

    fn with_state(state: OverlayState, clock: HandClock) -> Self {
        let shared = Arc::new(Mutex::new(state.clone()));
        let app = OverlayApp::new(state, true).with_shared(Arc::clone(&shared));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 720.0))
            .build_eframe(move |cc| {
                install_test_fonts(&cc.egui_ctx);
                app
            });
        // The window sits at the desktop origin, where the game client is: the
        // minimap layers and the augment plates place themselves from it.
        harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .expect("the root viewport")
            .inner_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 720.0),
        ));
        Self {
            harness,
            shared,
            clock,
        }
    }

    /// An event of the pipe loop, through the entry the loop uses.
    fn receive(&self, name: EventName, payload: Value) {
        let mut state = self.shared.lock().expect("state");
        receive_event(&mut state, &event(name, payload), None, &NoShell);
    }

    /// A `live` tick observed at `observed_at` Unix milliseconds.
    fn receive_live_observed_at(&self, observed_at: u64) {
        self.receive(EventName::Live, live_tick(json!(observed_at)));
    }

    /// A `live` tick observed just now.
    fn receive_live(&self) {
        self.receive_live_observed_at(self.clock.unix_now());
    }

    /// A `live` tick of the bridge map observed just now.
    fn receive_relic_live(&self) {
        self.receive(EventName::Live, relic_live(self.clock.unix_now()));
    }

    fn painted(&mut self, label: &str) -> bool {
        self.harness.run_steps(2);
        self.harness.query_all_by_label(label).next().is_some()
    }

    fn painted_item_diff(&mut self) -> bool {
        self.harness.run_steps(2);
        self.harness.state().painted().contains("itemdiff")
            && self.harness.output().shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == ITEM_DIFF)
            })
    }
}

fn install_test_fonts(ctx: &egui::Context) {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/companion-app/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    install_fonts(ctx, regular, bold);
}

/// The HUD of a game client that fills the test window.
fn hud() -> Value {
    json!({
        "gameClientRectPx": { "x": 0, "y": 0, "width": 1280, "height": 720 },
        "gameForeground": true, "flipMinimap": false,
        "minimapScaleMilli": 1000, "globalScaleMilli": 1000,
    })
}

/// A ranked Rift tick whose top inhibitor of the blue side returns in
/// 3:59; the observation time is the given JSON value.
fn live_tick(observed_at: Value) -> Value {
    json!({
        "inGame": true, "gameTime": 961, "gameId": 1, "sessionKey": "match-1",
        "gameMode": "CLASSIC", "queueId": 420, "mapId": 11, "mapNumber": 11,
        "mapTerrain": "Default", "hud": hud(),
        "events": [{ "name": "InhibKilled", "time": 900, "inhibTeam": "ORDER", "inhibLane": "top" }],
        "observedAtUnixMs": observed_at,
    })
}

/// A bridge-map tick of the session [`relic_snapshot`] belongs to.
fn relic_live(observed_at: u64) -> Value {
    json!({
        "inGame": true, "gameTime": 961, "gameId": 2, "sessionKey": "match-1",
        "gameMode": "ARAM", "queueId": 450, "mapId": 12, "mapNumber": 12,
        "mapTerrain": "Default", "hud": hud(), "events": [],
        "observedAtUnixMs": observed_at,
    })
}

/// A `live` tick of a one-against-one roster, which the item value panel
/// draws; the observation time is left out when `observed_at` is `None`.
fn duel(observed_at: Option<u64>) -> Value {
    let player = |team: &str| {
        json!({
            "key": format!("{team}:0"), "isMe": false, "champion": format!("Champ {team}"),
            "championKey": null, "team": team, "kills": 0, "deaths": 0, "assists": 0,
            "items": [{ "id": 1001, "count": 1, "slot": 0 }],
        })
    };
    let mut live = json!({
        "inGame": true, "gameTime": 961, "sessionKey": "s", "gameMode": "CLASSIC",
        "team": "ORDER", "players": [player("ORDER"), player("CHAOS")],
    });
    if let Some(observed_at) = observed_at {
        live["observedAtUnixMs"] = json!(observed_at);
    }
    live
}

/// A `relic-timers` snapshot of the shape ui/overlay.js accepts: the first
/// relic was observed taken at 900, so it is back at 992.5.
fn relic_snapshot(revision: u64, observed_at: u64) -> Value {
    json!({
        "schemaVersion": 1,
        "sessionKey": "match-1",
        "revision": revision,
        "status": "tracking",
        "reason": null,
        "relics": (1..=4).map(|slot| if slot == 1 {
            json!({
                "id": "heal:1", "state": "absent", "pickupGameTime": 900,
                "nextSpawnGameTime": 992.5, "assumption": "wiki-beam-2.5s",
            })
        } else {
            json!({
                "id": format!("heal:{slot}"), "state": "unknown", "pickupGameTime": null,
                "nextSpawnGameTime": null, "assumption": null,
            })
        }).collect::<Vec<_>>(),
        "observedAtUnixMs": observed_at,
    })
}

#[test]
fn a_gated_panel_is_fresh_for_an_event_the_loop_just_stamped() {
    let mut rig = Rig::new();
    assert!(!rig.painted(INHIBITORS), "nothing arrived yet");

    rig.receive_live();
    assert!(
        rig.painted(INHIBITORS),
        "an event stamped by the loop must count as fresh in the next frame"
    );
}

#[test]
fn the_panel_leaves_the_screen_when_the_ttl_has_run_out() {
    let mut rig = Rig::new();
    rig.receive_live();

    rig.clock.advance(TTL);
    assert!(
        rig.painted(INHIBITORS),
        "an age of exactly the TTL is still fresh"
    );

    rig.clock.advance(Duration::from_millis(1));
    assert!(
        !rig.painted(INHIBITORS),
        "one millisecond later it is stale"
    );

    rig.receive_live();
    assert!(rig.painted(INHIBITORS), "a new event brings it back");
}

#[test]
fn a_payload_observed_too_long_ago_is_stale_although_it_just_arrived() {
    // ui/overlay.js:952 — the monotonic and the Unix age both have to be in
    // [0, TTL]; a snapshot the host sends again does not renew the old
    // observation.
    let mut rig = Rig::new();
    let observed = rig.clock.unix_now();

    rig.receive_live_observed_at(observed);
    assert!(rig.painted(INHIBITORS), "observed just now");

    rig.clock.advance(TTL);
    rig.receive_live_observed_at(observed);
    assert!(
        rig.painted(INHIBITORS),
        "observed exactly the TTL ago is still fresh on the Unix half"
    );

    rig.clock.advance(Duration::from_millis(1));
    rig.receive_live_observed_at(observed);
    assert!(
        !rig.painted(INHIBITORS),
        "received now, but observed longer ago than the TTL"
    );

    rig.receive_live();
    assert!(
        rig.painted(INHIBITORS),
        "a new observation brings the panel back"
    );
}

#[test]
fn an_observation_from_the_future_is_no_evidence() {
    let mut rig = Rig::new();
    rig.receive_live_observed_at(rig.clock.unix_now() + 1);
    assert!(!rig.painted(INHIBITORS));
}

#[test]
fn a_payload_without_a_usable_observation_time_is_no_evidence() {
    // ui/overlay.js:953 — only a finite number counts. A fresh receipt does
    // not stand in for the missing observation. (NaN cannot be written in
    // JSON; the gate's own oracle covers it.)
    let mut rig = Rig::new();
    let mut absent = live_tick(Value::Null);
    absent
        .as_object_mut()
        .expect("an object")
        .remove("observedAtUnixMs");
    let unusable = [
        ("absent", absent),
        ("null", live_tick(Value::Null)),
        ("a string", live_tick(json!("1800000000000"))),
        ("a boolean", live_tick(json!(true))),
        ("an array", live_tick(json!([1_800_000_000_000_u64]))),
    ];
    for (why, payload) in unusable {
        rig.receive(EventName::Live, payload);
        assert!(
            !rig.painted(INHIBITORS),
            "an observation time that is {why} is no evidence"
        );
    }

    rig.receive_live();
    assert!(
        rig.painted(INHIBITORS),
        "the same stream with a real observation time is"
    );
}

#[test]
fn panels_without_an_age_check_stay_while_the_gated_ones_leave() {
    // Item values require scoreboard geometry and the held key, not fresh evidence.
    let mut rig = Rig::new();
    rig.receive(EventName::GlobalKey, json!({ "key": "Tab", "down": true }));
    rig.receive(
        EventName::ScoreboardGeometry,
        json!({
            "clientWidth": 1280, "clientHeight": 720,
            "panel": { "x": 254, "y": 158, "width": 770, "height": 307 },
            "headerSeparatorY": 203, "seamX": 639,
            "rows": (0..5).map(|i| json!({ "y": 207 + i * 50, "height": 50 }))
                .collect::<Vec<_>>(),
            "gameClientRectPx": { "x": 0, "y": 0, "width": 1280, "height": 720 },
            "globalScaleMilli": 1000,
        }),
    );
    rig.receive(EventName::Live, duel(Some(rig.clock.unix_now() - 60_000)));
    assert!(rig.painted_item_diff(), "old observation");
    assert!(!rig.painted(INHIBITORS), "the gated panel is gone");

    rig.receive(EventName::Live, duel(None));
    rig.clock.advance(Duration::from_secs(60));
    assert!(rig.painted_item_diff(), "no observation, an old receipt");
    assert!(!rig.painted(INHIBITORS));

    rig.receive(EventName::GlobalKey, json!({ "key": "Tab", "down": false }));
    assert!(
        !rig.painted_item_diff(),
        "the released key hides the values"
    );
}

/// An `augment-selection` snapshot with the timing fields the plates live on:
/// the Arena offer of the preview scenario on a 1280 x 720 client, one
/// revision above the one before it.
fn augment_payload(ttl: u64, fresh: u64, visibility: u64, identity: u64) -> Value {
    static REVISION: AtomicU64 = AtomicU64::new(1);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../companion-core/tests/fixtures/scenarios/ingame-augment-choice.json");
    let scenario: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(path).expect("scenario exists"))
            .expect("scenario is JSON");
    let mut snapshot = scenario
        .into_iter()
        .find(|pair| pair[0] == "augment-selection")
        .map(|pair| pair[1].clone())
        .expect("the scenario carries an offer");
    snapshot["revision"] = json!(REVISION.fetch_add(1, Ordering::SeqCst));
    snapshot["geometry"]["gameClientRectPx"] =
        json!({ "x": 0, "y": 0, "width": 1280, "height": 720 });
    // The ratings were recorded on another day; they are rated on the wall
    // clock of the rig (1_800_000_000 s).
    for choice in snapshot["choices"].as_array_mut().expect("cards") {
        choice["rating"]["sourceGeneratedAtUnixSeconds"] = json!(1_799_999_700u64);
        choice["rating"]["retrievedAtUnixSeconds"] = json!(1_800_000_000u64);
        choice["rating"]["evaluatedAtUnixSeconds"] = json!(1_800_000_000u64);
    }
    snapshot["evidenceTtlMs"] = json!(ttl);
    snapshot["freshnessAgeMs"] = json!(fresh);
    snapshot["visibilityAgeMs"] = json!(visibility);
    snapshot["identityAgeMs"] = json!(identity);
    snapshot
}

/// [`augment_payload`] without one of its timing fields, or with it replaced.
fn augment_payload_with(field: &str, value: Option<Value>) -> Value {
    let mut snapshot = augment_payload(1_200, 0, 0, 0);
    match value {
        Some(value) => snapshot[field] = value,
        None => {
            snapshot.as_object_mut().expect("object").remove(field);
        }
    }
    snapshot
}

#[test]
fn the_augment_cards_live_on_the_full_ttl_from_their_arrival() {
    // augment-selection.js:253 — a snapshot of age zero is shown for the
    // whole TTL, and `now() < deadline` is strict.
    let mut rig = Rig::new();
    rig.receive(EventName::AugmentSelection, augment_payload(1_200, 0, 0, 0));
    assert!(rig.painted(AUGMENTS), "just arrived");

    rig.clock.advance(Duration::from_millis(1_199));
    assert!(rig.painted(AUGMENTS), "one millisecond before the TTL");

    rig.clock.advance(Duration::from_millis(1));
    assert!(!rig.painted(AUGMENTS), "at the TTL");
}

#[test]
fn the_augment_cards_leave_when_the_age_the_payload_reports_is_used_up() {
    // A snapshot that was already 1000 ms old when it arrived has 200 ms
    // left, not a fresh 1200 ms from its arrival.
    let mut rig = Rig::new();
    rig.receive(EventName::AugmentSelection, augment_payload(1_200, 0, 0, 0));
    rig.clock.advance(Duration::from_millis(1_000));
    rig.receive(
        EventName::AugmentSelection,
        augment_payload(1_200, 1_000, 1_000, 1_000),
    );
    assert!(rig.painted(AUGMENTS), "just arrived");

    rig.clock.advance(Duration::from_millis(199));
    assert!(rig.painted(AUGMENTS), "199 ms of the remaining 200");

    rig.clock.advance(Duration::from_millis(2));
    assert!(
        !rig.painted(AUGMENTS),
        "201 ms after the arrival, though 1201 ms would not have passed on a fresh TTL"
    );
}

#[test]
fn the_older_of_the_visibility_and_identity_ages_sets_a_second_deadline() {
    // augment-selection.js:254. The evidence deadline has 1200 ms left; the
    // visibility deadline only 200.
    for (visibility, identity) in [(100, 1_000), (1_000, 100)] {
        let mut rig = Rig::new();
        rig.receive(
            EventName::AugmentSelection,
            augment_payload(1_200, 0, visibility, identity),
        );
        rig.clock.advance(Duration::from_millis(199));
        assert!(rig.painted(AUGMENTS), "{visibility}/{identity}: 199 ms");

        rig.clock.advance(Duration::from_millis(1));
        assert!(
            !rig.painted(AUGMENTS),
            "{visibility}/{identity}: the visibility deadline passed"
        );
    }
}

#[test]
fn the_payload_ttl_counts_up_to_the_shells_own() {
    // augment-selection.js:237 — `min(evidenceTtlMs ?? 1200, 1200)`.
    for (ttl, lives_ms) in [(5_000, 1_200), (500, 500)] {
        let mut rig = Rig::new();
        rig.receive(EventName::AugmentSelection, augment_payload(ttl, 0, 0, 0));
        rig.clock.advance(Duration::from_millis(lives_ms - 1));
        assert!(
            rig.painted(AUGMENTS),
            "ttl {ttl}: just before {lives_ms} ms"
        );

        rig.clock.advance(Duration::from_millis(1));
        assert!(!rig.painted(AUGMENTS), "ttl {ttl}: at {lives_ms} ms");
    }
}

#[test]
fn an_augment_snapshot_without_usable_timing_is_never_shown() {
    let mut rig = Rig::new();
    for (why, payload) in [
        (
            "no freshness age",
            augment_payload_with("freshnessAgeMs", None),
        ),
        (
            "no visibility age",
            augment_payload_with("visibilityAgeMs", None),
        ),
        (
            "no identity age",
            augment_payload_with("identityAgeMs", None),
        ),
        (
            "a negative age",
            augment_payload_with("freshnessAgeMs", Some(json!(-1))),
        ),
        (
            "a fractional age",
            augment_payload_with("visibilityAgeMs", Some(json!(1.5))),
        ),
        (
            "a ttl of zero",
            augment_payload_with("evidenceTtlMs", Some(json!(0))),
        ),
    ] {
        rig.receive(EventName::AugmentSelection, payload);
        assert!(!rig.painted(AUGMENTS), "{why}");
    }

    rig.receive(EventName::AugmentSelection, augment_payload(1_200, 0, 0, 0));
    assert!(rig.painted(AUGMENTS), "the same stream with usable timing");
}

#[test]
fn a_duplicate_relic_snapshot_renews_nothing() {
    // ui/overlay.js:1023 — only a higher revision replaces the snapshot and
    // the arrival stamp. The clocks move independently: the monotonic one
    // runs out while the observation is still young on the wall clock, which
    // is exactly where a renewed stamp would show. The live stream is kept
    // fresh, so that only the relic stamp decides.
    let mut rig = Rig::new();
    rig.receive_relic_live();
    let snapshot = relic_snapshot(5, rig.clock.unix_now());
    rig.receive(EventName::RelicTimers, snapshot.clone());
    assert!(rig.painted(RELICS), "a new revision is evidence");

    rig.clock.advance_monotonic(TTL + Duration::from_millis(1));
    rig.receive_relic_live();
    assert!(!rig.painted(RELICS), "the receipt ran out");

    rig.receive(EventName::RelicTimers, snapshot);
    assert!(
        !rig.painted(RELICS),
        "the same revision again renews nothing"
    );

    rig.receive(
        EventName::RelicTimers,
        relic_snapshot(6, rig.clock.unix_now()),
    );
    assert!(rig.painted(RELICS), "a higher revision does");
}

#[test]
fn an_older_relic_revision_is_dropped() {
    let mut rig = Rig::new();
    rig.receive_relic_live();
    rig.receive(
        EventName::RelicTimers,
        relic_snapshot(8, rig.clock.unix_now()),
    );
    assert!(rig.painted(RELICS));

    rig.clock.advance_monotonic(TTL + Duration::from_millis(1));
    rig.receive_relic_live();
    rig.receive(
        EventName::RelicTimers,
        relic_snapshot(7, rig.clock.unix_now()),
    );
    assert!(
        !rig.painted(RELICS),
        "revision 7 after revision 8 replaces nothing"
    );
}

#[test]
fn the_heal_relics_need_fresh_live_evidence_next_to_their_own() {
    // ui/overlay.js:1074 and :1084 — the heal layer needs `liveEvidenceAllowed`
    // and `relicRemainingMs`; the two streams renew independently.
    let mut rig = Rig::new();
    rig.receive(
        EventName::RelicTimers,
        relic_snapshot(1, rig.clock.unix_now()),
    );
    assert!(
        !rig.painted(RELICS),
        "a fresh relic snapshot with no live evidence at all"
    );

    rig.receive_relic_live();
    assert!(rig.painted(RELICS), "both streams are fresh");

    // The relic stream renews, the live stream runs out.
    rig.clock.advance(Duration::from_millis(1_000));
    rig.receive(
        EventName::RelicTimers,
        relic_snapshot(2, rig.clock.unix_now()),
    );
    rig.clock.advance(Duration::from_millis(201));
    assert!(
        !rig.painted(RELICS),
        "stale live removes the relics although the relic snapshot is fresh"
    );

    rig.receive_relic_live();
    assert!(rig.painted(RELICS), "live evidence is back");

    // The live stream renews, the relic stream runs out.
    rig.clock.advance(Duration::from_millis(1_201));
    rig.receive_relic_live();
    assert!(
        !rig.painted(RELICS),
        "stale relics stay gone although live evidence is fresh"
    );
}

#[test]
fn a_relic_snapshot_of_the_wrong_shape_neither_renews_nor_raises_the_highwater() {
    let mut rig = Rig::new();
    rig.receive_relic_live();
    rig.receive(
        EventName::RelicTimers,
        relic_snapshot(5, rig.clock.unix_now()),
    );
    rig.clock.advance_monotonic(TTL + Duration::from_millis(1));
    rig.receive_relic_live();
    assert!(!rig.painted(RELICS));

    let mut wrong = relic_snapshot(6, rig.clock.unix_now());
    wrong["extra"] = json!(true);
    rig.receive(EventName::RelicTimers, wrong);
    assert!(!rig.painted(RELICS), "an extra key rejects the snapshot");

    rig.receive(
        EventName::RelicTimers,
        relic_snapshot(6, rig.clock.unix_now()),
    );
    assert!(
        rig.painted(RELICS),
        "the rejected revision 6 did not raise the highwater"
    );
}

#[test]
fn a_scenario_is_stamped_with_the_wall_clock_of_the_moment_it_plays() {
    // The recorded scenarios carry `observedAtUnixMs` as null; the JS preview
    // builds them at send time with a fresh wall clock. Played into the store
    // the same way they have to count as fresh, or no preview panel that asks
    // for both halves would ever show.
    let clock = HandClock::new();
    let mut state = Rig::state(&clock);
    let scenario = Scenario::parse(
        "stamped",
        &json!([
            ["live", live_tick(Value::Null)],
            ["relic-timers", relic_snapshot(1, 0)],
            ["augment-selection", { "schemaVersion": 1, "generation": 1, "revision": 1, "observedAtUnixMs": null }],
        ])
        .to_string(),
    )
    .expect("scenario parses");
    let now = state.evidence_now();
    scenario.play_into(&mut state, now);

    let observed = |raw: &Value| raw["observedAtUnixMs"].as_u64();
    let live = state.live().expect("live played");
    assert_eq!(observed(&live.value.raw), Some(clock.unix_now()));
    let relic = state.relic_timers().expect("relic played");
    assert_eq!(observed(&relic.value.raw), Some(clock.unix_now()));
    let augments = state.augment_selection().expect("augments played");
    assert_eq!(
        augments.value.raw["observedAtUnixMs"],
        Value::Null,
        "only the two streams with a wall-clock half are stamped"
    );

    let mut rig = Rig::with_state(state, clock);
    assert!(
        rig.painted(INHIBITORS),
        "the played scenario is fresh evidence in the next frame"
    );
}

#[test]
fn a_scenario_payload_that_is_no_object_is_left_alone() {
    let clock = HandClock::new();
    let mut state = Rig::state(&clock);
    let scenario = Scenario::parse("stamped", r#"[["live", null]]"#).expect("scenario parses");
    let now = state.evidence_now();
    scenario.play_into(&mut state, now);
    assert_eq!(
        state.live().expect("live played").value.raw.as_ref(),
        &Value::Null
    );
}

/// The rig's storage with the timers hold as given; the rest is what
/// [`Rig::state`] seeds.
fn storage_of(timers_key: Option<&str>) -> Vec<(&'static str, String)> {
    let always = |key: &str| json!({ "mode": "always", "key": key });
    let timers = match timers_key {
        Some(key) => json!({ "mode": "hold", "key": key }),
        None => always("Tab"),
    };
    vec![
        (
            "overlayHold_v1",
            json!({
                "timers": timers,
                "inhibitors": always("Tab"),
                "itemdiff": always("Tab"),
                "augment-badges": always("Tab"),
            })
            .to_string(),
        ),
        ("timers_v1", "0".to_owned()),
        ("mayhemTier_v1", "1".to_owned()),
        ("relicTracker_v1", json!({ "enabled": true }).to_string()),
        (
            "minimapCalibration_v1",
            json!({ "12:Default:1280:720:1000:1000:0": {
                "rect": { "x": 1000, "y": 440, "width": 260, "height": 260 },
                "anchors": { "heal:1": { "x": 0.5, "y": 0.5 } },
            } })
            .to_string(),
        ),
    ]
}

#[test]
fn the_heal_numbers_ride_the_timers_hold_and_not_the_timelines_switch() {
    // ui/overlay.js:1084 (`relicRemainingMs`) with the hold registry of
    // shared.js:938: the heal layer rides the `timers` entry of
    // `overlayHold_v1`. `timers_v1` is the timeline's own switch and never
    // closes the layer; the tracker's own opt-in travels in its snapshot.
    let mut rig = Rig::new();
    rig.receive_relic_live();
    rig.receive(
        EventName::RelicTimers,
        relic_snapshot(1, rig.clock.unix_now()),
    );
    let timeline_switch = rig
        .shared
        .lock()
        .expect("state")
        .prefs()
        .get("timers_v1")
        .map(str::to_owned);
    assert_eq!(
        timeline_switch.as_deref(),
        Some("0"),
        "the timeline switch is off in this store"
    );
    assert!(
        rig.painted(RELICS),
        "a tracking snapshot of this session paints past the timeline switch"
    );

    // On the timers hold the numbers wait for the timer key; the inhibitors
    // key does not open them, and releasing the timer key closes them again.
    rig.shared
        .lock()
        .expect("state")
        .apply_storage_snapshot(storage_of(Some("F7")));
    assert!(!rig.painted(RELICS), "the hold is closed");
    rig.receive(EventName::GlobalKey, json!({ "key": "F9", "down": true }));
    assert!(
        !rig.painted(RELICS),
        "the inhibitors key alone never opens the heal relics"
    );
    rig.receive(EventName::GlobalKey, json!({ "key": "F7", "down": true }));
    assert!(rig.painted(RELICS), "the timer key opens them");
    rig.receive(EventName::GlobalKey, json!({ "key": "F7", "down": false }));
    assert!(!rig.painted(RELICS), "releasing it takes them away");
}
