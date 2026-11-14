//! Oracle for `gate::PanelGate`: every combination `ui/overlay.js` distinguishes
//! when it decides whether a panel may paint.
//!
//! The gate is pure. Each case builds the inputs the matching JS check reads
//! (master switch, panel switch, freshness, hold, move mode, window hidden)
//! and asserts the decision.

use std::collections::BTreeSet;
use std::time::Duration;

use companion_core::prefs::{HoldMode, OverlayHold, OverlayHoldEntry};
use companion_overlay::gate::{Deadlines, GateInput, Panel, PanelGate, Stamp, WallObservation};
use serde_json::json;

const NOW: Duration = Duration::from_millis(10_000);
/// ui/overlay.js:18 — evidence older than this is not fresh.
const TTL: Duration = Duration::from_millis(1_200);

fn fresh_at() -> Duration {
    NOW - Duration::from_millis(100)
}

fn stale_at() -> Duration {
    NOW - TTL - Duration::from_millis(1)
}

/// A panel whose evidence both arrived and was observed a moment ago, next
/// to a live stream that did the same.
fn base() -> GateInput {
    GateInput {
        master_enabled: true,
        switch_on: true,
        received_at: Some(fresh_at()),
        observed: observed(100.0),
        live: Some(Stamp {
            received_at: fresh_at(),
            observed: observed(100.0),
        }),
        deadlines: Some(Deadlines {
            evidence: Duration::from_millis(1_000),
            visibility: Some(Duration::from_millis(1_000)),
        }),
        now: NOW,
        hold_mode: HoldMode::Always,
        hold_key: "Tab".to_owned(),
        down_keys: BTreeSet::new(),
        moving: false,
        window_hidden: false,
    }
}

fn decide(panel: Panel, input: GateInput) -> bool {
    PanelGate::new().visible(panel, &input)
}

/// Where ui/overlay.js asks for fresh evidence, per panel. `liveRemainingMs`
/// and `relicRemainingMs` (overlay.js:952-961) need the receipt and the
/// observation; the other panels are decided without the observation or
/// without any age at all.
///
/// Both halves of the stream the panel paints from: `inhibitorTimers` and the
/// inhibitor layer (`liveEvidenceAllowed`, :995-1004), the jungle route
/// (:1102), the heal relics (`relicRemainingMs`, :1084, which also need the
/// live stream), the minimap marker frame (`MinimapTimers.create().fresh`,
/// minimap-timers.js:116), and the live stream itself.
const BOTH: [Panel; 5] = [
    Panel::Inhibitors,
    Panel::JungleRoute,
    Panel::Minimap,
    Panel::Live,
    Panel::Relics,
];
/// The panels that compare with `<=`: an age of exactly the TTL is fresh.
const INCLUSIVE: [Panel; 4] = [
    Panel::Inhibitors,
    Panel::JungleRoute,
    Panel::Live,
    Panel::Relics,
];
/// The augment cards live on the lifetimes their snapshot leaves at its
/// arrival (augment-selection.js:237-254); no payload field is a wall clock.
const REMAINING: [Panel; 1] = [Panel::Augments];
/// No age check in the JS: `render` (overlay.js:356), `renderSkills`,
/// `renderItemValue`, `renderWards`, the legacy rows of `renderTimers`, and the
/// jungler panel, which has its own staleness window on the tracker snapshot.
const NO_AGE: [Panel; 6] = [
    Panel::Items,
    Panel::Skills,
    Panel::ItemDiff,
    Panel::Wards,
    Panel::Timers,
    Panel::Jungler,
];

#[test]
fn every_panel_stays_hidden_while_the_master_switch_is_off() {
    for panel in Panel::ALL {
        let mut input = base();
        input.master_enabled = false;
        assert!(
            !decide(panel, input),
            "{panel:?} must stay hidden with the master switch off"
        );
    }
}

#[test]
fn every_panel_stays_hidden_while_its_own_switch_is_off() {
    for panel in Panel::ALL {
        let mut input = base();
        input.switch_on = false;
        assert!(
            !decide(panel, input),
            "{panel:?} must stay hidden with its panel switch off"
        );
    }
}

#[test]
fn evidence_panels_hide_when_nothing_has_arrived() {
    for panel in BOTH.into_iter().chain(REMAINING) {
        let mut input = base();
        input.received_at = None;
        assert!(!decide(panel, input), "{panel:?} needs a receipt time");
    }
}

#[test]
fn evidence_is_fresh_at_the_ttl_boundary_and_stale_one_millisecond_past_it() {
    // ui/overlay.js:946 — `monotonic <= EVIDENCE_TTL_MS` is still fresh.
    let mut on_boundary = base();
    on_boundary.received_at = Some(NOW - TTL);
    assert!(
        decide(Panel::Live, on_boundary),
        "age == 1200 ms is still fresh"
    );

    let mut past = base();
    past.received_at = Some(stale_at());
    assert!(!decide(Panel::Live, past), "age == 1201 ms is stale");
}

#[test]
fn a_receipt_time_in_the_future_is_not_fresh() {
    // ui/overlay.js:946 — `monotonic >= 0` fails for a future receipt.
    let mut input = base();
    input.received_at = Some(NOW + Duration::from_millis(1));
    assert!(!decide(Panel::Live, input));
}

/// An observation `age_ms` before the wall clock's now.
fn observed(age_ms: f64) -> Option<WallObservation> {
    let now_ms = 1_800_000_000_000.0;
    Some(WallObservation {
        observed_ms: now_ms - age_ms,
        now_ms,
    })
}

#[test]
fn the_wall_clock_half_is_fresh_from_zero_up_to_the_ttl_inclusive() {
    // ui/overlay.js:954 — `unix >= 0 && unix <= EVIDENCE_TTL_MS`.
    for age_ms in [0.0, 100.0, 1_200.0] {
        let mut input = base();
        input.observed = observed(age_ms);
        assert!(decide(Panel::Live, input), "a wall age of {age_ms} ms");
    }
}

#[test]
fn a_stale_or_future_observation_is_not_fresh_whatever_the_receipt_says() {
    for age_ms in [1_201.0, 60_000.0, -1.0, f64::NAN] {
        let mut input = base();
        assert!(decide(Panel::Live, input.clone()), "the receipt is fresh");
        input.observed = observed(age_ms);
        assert!(!decide(Panel::Live, input), "a wall age of {age_ms} ms");
    }
}

#[test]
fn a_fresh_observation_does_not_rescue_a_stale_receipt() {
    let mut input = base();
    input.received_at = Some(stale_at());
    input.observed = observed(0.0);
    assert!(!decide(Panel::Live, input));
}

#[test]
fn a_both_panel_without_a_usable_observation_has_no_evidence() {
    // ui/overlay.js:953 — a payload without a finite `observedAtUnixMs` is no
    // evidence at all, however fresh its receipt: `evidenceRemainingMs` is null.
    let missing = None;
    let not_finite = Some(WallObservation {
        observed_ms: f64::NAN,
        now_ms: 1_800_000_000_000.0,
    });
    let infinite = Some(WallObservation {
        observed_ms: f64::INFINITY,
        now_ms: 1_800_000_000_000.0,
    });
    for panel in BOTH {
        for (why, observation) in [
            ("missing", missing),
            ("NaN", not_finite),
            ("infinite", infinite),
        ] {
            let mut input = base();
            assert!(decide(panel, input.clone()), "{panel:?} with a good one");
            input.observed = observation;
            assert!(
                !decide(panel, input),
                "{panel:?} with a {why} observation has no evidence"
            );
        }
    }
}

#[test]
fn both_halves_have_to_hold_on_the_panels_that_ask_for_both() {
    for panel in BOTH {
        let mut stale_receipt = base();
        stale_receipt.received_at = Some(stale_at());
        assert!(!decide(panel, stale_receipt), "{panel:?}: stale receipt");

        let mut stale_observation = base();
        stale_observation.observed = observed(1_201.0);
        assert!(
            !decide(panel, stale_observation),
            "{panel:?}: stale observation"
        );
    }
}

#[test]
fn the_exact_ttl_is_fresh_on_every_panel_that_compares_inclusively() {
    // ui/overlay.js:955 — `monotonic <= EVIDENCE_TTL_MS && unix <= EVIDENCE_TTL_MS`.
    for panel in INCLUSIVE {
        let mut input = base();
        input.received_at = Some(NOW - TTL);
        input.observed = observed(1_200.0);
        assert!(decide(panel, input), "{panel:?} at exactly the TTL");
    }
}

#[test]
fn the_minimap_marker_frame_is_stale_at_exactly_the_ttl() {
    // minimap-timers.js:116-117 — `now() - observed < TTL` and
    // `wallNow() - observedAtUnixMs < TTL`: both halves compare strictly.
    let one = Duration::from_millis(1);

    let mut input = base();
    input.received_at = Some(NOW - TTL + one);
    input.observed = observed(1_199.0);
    assert!(decide(Panel::Minimap, input), "1199 ms on both halves");

    let mut receipt = base();
    receipt.received_at = Some(NOW - TTL);
    assert!(
        !decide(Panel::Minimap, receipt),
        "a receipt of exactly the TTL is stale"
    );

    let mut unix = base();
    unix.observed = observed(1_200.0);
    assert!(
        !decide(Panel::Minimap, unix),
        "an observation of exactly the TTL is stale"
    );
}

#[test]
fn the_heal_relics_need_the_live_evidence_next_to_their_own() {
    // overlay.js:1074 `liveEvidenceAllowed(p)` and :1084 `relicRemainingMs()`:
    // the live stream and the relic stream each keep their own stamps, and
    // the layer needs both fresh.
    let stale_live = Stamp {
        received_at: stale_at(),
        observed: observed(100.0),
    };
    let stale_live_observation = Stamp {
        received_at: fresh_at(),
        observed: observed(1_201.0),
    };
    let unobserved_live = Stamp {
        received_at: fresh_at(),
        observed: None,
    };
    for (why, live) in [
        ("never arrived", None),
        ("a stale receipt", Some(stale_live)),
        ("a stale observation", Some(stale_live_observation)),
        ("no observation", Some(unobserved_live)),
    ] {
        let mut input = base();
        assert!(decide(Panel::Relics, input.clone()), "both streams fresh");
        input.live = live;
        assert!(
            !decide(Panel::Relics, input),
            "a fresh relic stream does not carry live evidence that is {why}"
        );
    }
}

#[test]
fn only_the_heal_relics_read_the_live_stamps_next_to_their_own() {
    // The other panels paint from the live stream itself or from no stream:
    // their own stamps are the whole story.
    for panel in BOTH {
        if panel == Panel::Relics {
            continue;
        }
        let mut input = base();
        input.live = None;
        assert!(decide(panel, input), "{panel:?} reads its own stamps");
    }
}

#[test]
fn a_remaining_panel_is_visible_only_below_both_lifetimes_of_the_payload() {
    // augment-selection.js:209 — `now() < deadline && now() < visibilityDeadline`.
    let ms = Duration::from_millis;
    for panel in REMAINING {
        let at_age = |age: Duration, deadlines: Option<Deadlines>| {
            let mut input = base();
            input.received_at = Some(NOW - age);
            input.deadlines = deadlines;
            decide(panel, input)
        };
        let both = Some(Deadlines {
            evidence: ms(1_000),
            visibility: Some(ms(200)),
        });
        assert!(at_age(ms(199), both), "{panel:?} below both");
        assert!(
            !at_age(ms(200), both),
            "{panel:?} at the visibility deadline"
        );

        let evidence_first = Some(Deadlines {
            evidence: ms(200),
            visibility: Some(ms(1_000)),
        });
        assert!(at_age(ms(199), evidence_first));
        assert!(
            !at_age(ms(200), evidence_first),
            "{panel:?} at the evidence deadline"
        );

        let none_left = Some(Deadlines {
            evidence: ms(0),
            visibility: Some(ms(1_000)),
        });
        assert!(!at_age(ms(0), none_left), "{panel:?} with nothing left");

        let no_visibility = Some(Deadlines {
            evidence: ms(1_000),
            visibility: None,
        });
        assert!(
            !at_age(ms(0), no_visibility),
            "{panel:?} without a visibility lifetime is never shown"
        );
        assert!(
            !at_age(ms(0), None),
            "{panel:?} with unusable timing is never shown"
        );
    }
}

#[test]
fn a_remaining_panel_ignores_the_observation_and_the_live_stream() {
    for panel in REMAINING {
        for observation in [None, observed(60_000.0), observed(-5.0)] {
            let mut input = base();
            input.observed = observation;
            input.live = None;
            assert!(decide(panel, input), "{panel:?} has no wall-clock half");
        }
        let mut future = base();
        future.received_at = Some(NOW + Duration::from_millis(1));
        assert!(!decide(panel, future), "{panel:?}: a receipt in the future");
    }
}

fn lifetimes(payload: serde_json::Value, transport_ms: u64) -> Option<(u64, Option<u64>)> {
    Deadlines::from_payload(&payload, Duration::from_millis(transport_ms)).map(|deadlines| {
        (
            deadlines.evidence.as_millis() as u64,
            deadlines.visibility.map(|d| d.as_millis() as u64),
        )
    })
}

#[test]
fn the_lifetimes_are_the_ttl_less_the_ages_the_payload_reports() {
    // augment-selection.js:253-254.
    let ages = |fresh: u64, visibility: u64, identity: u64| {
        json!({
            "evidenceTtlMs": 1200,
            "freshnessAgeMs": fresh,
            "visibilityAgeMs": visibility,
            "identityAgeMs": identity,
        })
    };
    assert_eq!(lifetimes(ages(0, 0, 0), 0), Some((1_200, Some(1_200))));
    assert_eq!(
        lifetimes(ages(1_000, 1_000, 1_000), 0),
        Some((200, Some(200)))
    );
    // The visibility lifetime follows the older of the two ages.
    assert_eq!(lifetimes(ages(0, 100, 1_000), 0), Some((1_200, Some(200))));
    assert_eq!(lifetimes(ages(0, 1_000, 100), 0), Some((1_200, Some(200))));
    // A lifetime never goes below zero.
    assert_eq!(lifetimes(ages(5_000, 5_000, 0), 0), Some((0, Some(0))));
    // The time spent in transit counts against both.
    assert_eq!(lifetimes(ages(100, 100, 100), 300), Some((800, Some(800))));
}

#[test]
fn the_payload_ttl_is_capped_at_the_shells_own() {
    // augment-selection.js:237 — `min(evidenceTtlMs ?? 1200, 1200)`.
    let with_ttl = |ttl: serde_json::Value| {
        json!({
            "evidenceTtlMs": ttl,
            "freshnessAgeMs": 0,
            "visibilityAgeMs": 0,
            "identityAgeMs": 0,
        })
    };
    assert_eq!(
        lifetimes(with_ttl(json!(5_000)), 0),
        Some((1_200, Some(1_200)))
    );
    assert_eq!(lifetimes(with_ttl(json!(500)), 0), Some((500, Some(500))));
    assert_eq!(
        lifetimes(with_ttl(json!(null)), 0),
        Some((1_200, Some(1_200)))
    );
    let mut absent = with_ttl(json!(null));
    absent
        .as_object_mut()
        .expect("object")
        .remove("evidenceTtlMs");
    assert_eq!(lifetimes(absent, 0), Some((1_200, Some(1_200))));
    for unusable in [json!(0), json!(-5), json!("1200"), json!(true), json!([])] {
        assert_eq!(
            lifetimes(with_ttl(unusable.clone()), 0),
            None,
            "a TTL of {unusable}"
        );
    }
}

#[test]
fn a_payload_with_an_unusable_age_has_no_lifetimes() {
    // augment-selection.js:242 — `integer(freshnessAgeMs)` or the snapshot is
    // invalid; :254 — without both visibility ages there is no visibility
    // deadline.
    let payload = |fresh: serde_json::Value, visibility: serde_json::Value, identity| {
        json!({
            "evidenceTtlMs": 1200,
            "freshnessAgeMs": fresh,
            "visibilityAgeMs": visibility,
            "identityAgeMs": identity,
        })
    };
    for bad in [json!(null), json!(-1), json!(1.5), json!("0"), json!(true)] {
        assert_eq!(
            lifetimes(payload(bad.clone(), json!(0), json!(0)), 0),
            None,
            "freshnessAgeMs {bad}"
        );
        assert_eq!(
            lifetimes(payload(json!(0), bad.clone(), json!(0)), 0),
            Some((1_200, None)),
            "visibilityAgeMs {bad}"
        );
        assert_eq!(
            lifetimes(payload(json!(0), json!(0), bad.clone()), 0),
            Some((1_200, None)),
            "identityAgeMs {bad}"
        );
    }
    assert_eq!(lifetimes(json!({}), 0), None, "no timing at all");
    // JSON does not tell 1000 from 1000.0, and neither does the JS.
    assert_eq!(
        lifetimes(payload(json!(1000.0), json!(0), json!(0)), 0),
        Some((200, Some(1_200)))
    );
}

#[test]
fn panels_the_js_paints_without_an_age_check_ignore_the_evidence_entirely() {
    // render (next buy), renderSkills, renderItemValue, renderWards, the
    // legacy rows of renderTimers and the jungler panel do not consult
    // evidenceRemainingMs, so neither half of it may hide them.
    for panel in NO_AGE {
        let mut input = base();
        input.received_at = Some(stale_at());
        input.observed = observed(60_000.0);
        assert!(
            decide(panel, input.clone()),
            "{panel:?} has no evidence age of its own"
        );
        input.received_at = None;
        input.observed = None;
        assert!(decide(panel, input), "{panel:?} paints without a receipt");
    }
}

#[test]
fn hold_mode_hides_a_panel_until_its_key_is_down() {
    let mut input = base();
    input.hold_mode = HoldMode::Hold;
    input.hold_key = "Tab".to_owned();
    assert!(!decide(Panel::Items, input.clone()));

    input.down_keys.insert("F8".to_owned());
    assert!(
        !decide(Panel::Items, input.clone()),
        "a different held key does not open the panel"
    );

    input.down_keys.insert("Tab".to_owned());
    assert!(decide(Panel::Items, input));
}

#[test]
fn always_mode_shows_the_panel_with_no_key_held() {
    let mut input = base();
    input.hold_mode = HoldMode::Always;
    assert!(decide(Panel::Items, input));
}

#[test]
fn move_mode_shows_a_movable_panel_past_hold_and_evidence_gates() {
    // ui/overlay.html:71-76 — body.moving forces the grabbable panels visible.
    let mut input = base();
    input.moving = true;
    input.hold_mode = HoldMode::Hold;
    input.received_at = Some(stale_at());
    input.switch_on = false;
    for panel in Panel::MOVABLE {
        assert!(
            decide(panel, input.clone()),
            "{panel:?} is grabbable in move mode"
        );
    }
}

#[test]
fn move_mode_does_not_reveal_a_panel_while_the_master_switch_is_off() {
    // overlay.js:236 — moving is `overlaysAllowed() && payload.on`, so the
    // master switch still wins.
    let mut input = base();
    input.moving = true;
    input.master_enabled = false;
    assert!(!decide(Panel::Items, input));
}

#[test]
fn a_hidden_window_hides_every_panel() {
    // overlay.js:757 — `if (document.hidden) return` before renderAllPanels.
    let mut input = base();
    input.window_hidden = true;
    for panel in Panel::ALL {
        assert!(
            !decide(panel, input.clone()),
            "{panel:?} hides with the window"
        );
    }
}

#[test]
fn the_timers_panel_opens_when_either_row_group_is_allowed() {
    // overlay.js:201-204 — #timers shows when the timer hold OR the inhibitor
    // hold is open. overlay.js:533 hides it only when both switches are off.
    let gate = PanelGate::new();
    let timers = base();
    let mut inhibitors = base();
    inhibitors.switch_on = false;
    inhibitors.hold_mode = HoldMode::Hold;
    assert!(
        gate.timers_visible(&timers, &inhibitors),
        "the timer group alone opens the panel"
    );

    let mut timers_off = base();
    timers_off.switch_on = false;
    let inhibitors_on = base();
    assert!(
        gate.timers_visible(&timers_off, &inhibitors_on),
        "the inhibitor group alone opens the panel"
    );

    assert!(
        !gate.timers_visible(&timers_off, &inhibitors),
        "both groups off hides the panel"
    );
}

#[test]
fn only_the_inhibitor_group_of_the_timeline_ages_out() {
    // overlay.js:459-479 — the dragon, baron and death rows come from the last
    // payload with no age check; `liveEvidenceAllowed` (overlay.js:995) is
    // asked for the inhibitor rows alone.
    let mut stale = base();
    stale.received_at = Some(stale_at());
    assert!(decide(Panel::Timers, stale.clone()));
    assert!(!decide(Panel::Inhibitors, stale));

    let mut nothing = base();
    nothing.received_at = None;
    assert!(decide(Panel::Timers, nothing.clone()));
    assert!(!decide(Panel::Inhibitors, nothing));
}

/// Panels whose visibility depends on the age of their evidence and that keep
/// the boundary at exactly the TTL.
const AGING: [Panel; 4] = INCLUSIVE;

fn expiry(panel: Panel, input: &GateInput) -> Option<Duration> {
    PanelGate::new().next_expiry(panel, input)
}

#[test]
fn a_visible_evidence_panel_expires_when_the_ttl_is_used_up() {
    // overlay.js:944-948 — `EVIDENCE_TTL_MS - monotonic` is what the page
    // plans its repaint with (overlay.js:966-976).
    for panel in AGING {
        assert_eq!(
            expiry(panel, &base()),
            Some(TTL - Duration::from_millis(100)),
            "{panel:?} has 1100 ms of its evidence left"
        );
    }
}

#[test]
fn the_expiry_is_zero_on_the_boundary_where_the_panel_is_still_visible() {
    // An age of exactly 1200 ms is still fresh, so the panel is on screen and
    // the very next instant takes it away.
    let mut input = base();
    input.received_at = Some(NOW - TTL);
    for panel in AGING {
        assert!(decide(panel, input.clone()));
        assert_eq!(expiry(panel, &input), Some(Duration::ZERO), "{panel:?}");
    }
}

#[test]
fn no_expiry_is_pending_once_the_evidence_is_stale_missing_or_from_the_future() {
    for received_at in [Some(stale_at()), None, Some(NOW + Duration::from_millis(1))] {
        let mut input = base();
        input.received_at = received_at;
        for panel in AGING {
            assert_eq!(
                expiry(panel, &input),
                None,
                "{panel:?} is already hidden at {received_at:?}"
            );
        }
    }
}

#[test]
fn panels_without_an_evidence_ttl_never_expire() {
    for panel in NO_AGE {
        assert_eq!(expiry(panel, &base()), None, "{panel:?}");
    }
}

#[test]
fn a_panel_the_other_gates_hide_has_nothing_to_expire() {
    let closed: [fn(&mut GateInput); 4] = [
        |input| input.master_enabled = false,
        |input| input.switch_on = false,
        |input| input.hold_mode = HoldMode::Hold,
        |input| input.window_hidden = true,
    ];
    for close in closed {
        let mut input = base();
        close(&mut input);
        for panel in AGING {
            assert_eq!(expiry(panel, &input), None, "{panel:?}");
        }
    }
}

#[test]
fn move_mode_takes_the_evidence_out_of_the_movable_panels_only() {
    // `body.moving` shows the movable panels whatever their evidence says, so
    // their age is no reason to draw again; the inhibitor rows are not movable.
    let mut input = base();
    input.moving = true;
    assert_eq!(expiry(Panel::Items, &input), None);
    assert_eq!(expiry(Panel::ItemDiff, &input), None);
    assert_eq!(
        expiry(Panel::Inhibitors, &input),
        Some(Duration::from_millis(1_100))
    );
}

#[test]
fn switch_keys_match_the_storage_contract() {
    assert_eq!(Panel::Items.switch_key(), "itemProgress_v1");
    assert_eq!(Panel::Skills.switch_key(), "skills_v1");
    assert_eq!(Panel::ItemDiff.switch_key(), "itemdiff_v1");
    assert_eq!(Panel::Wards.switch_key(), "wards_v1");
    assert_eq!(Panel::Timers.switch_key(), "timers_v1");
    assert_eq!(Panel::Inhibitors.switch_key(), "inhibitors_v1");
    assert_eq!(Panel::Jungler.switch_key(), "jungleTracker_v1");
    assert_eq!(Panel::JungleRoute.switch_key(), "jungleRoute_v1");
    assert_eq!(Panel::Augments.switch_key(), "mayhemTier_v1");
    assert_eq!(Panel::Minimap.switch_key(), "timers_v1");
    assert_eq!(Panel::Live.switch_key(), "itemProgress_v1");
    assert_eq!(Panel::Relics.switch_key(), "relicTracker_v1");
}

#[test]
fn default_on_switches_read_absent_as_on_and_opt_in_switches_read_absent_as_off() {
    let gate = PanelGate::new();
    let empty = OverlayHold::new();
    let _ = empty;

    // Default on: anything but the literal "0" enables the panel.
    for panel in [
        Panel::Items,
        Panel::Skills,
        Panel::ItemDiff,
        Panel::Timers,
        Panel::Inhibitors,
    ] {
        assert!(gate.switch_on(panel, None), "{panel:?} defaults on");
        assert!(gate.switch_on(panel, Some("1")));
        assert!(
            !gate.switch_on(panel, Some("0")),
            "{panel:?} is off at \"0\""
        );
    }
    // Opt-in: only the literal "1" enables the panel.
    for panel in [Panel::Wards, Panel::JungleRoute, Panel::Augments] {
        assert!(!gate.switch_on(panel, None), "{panel:?} defaults off");
        assert!(!gate.switch_on(panel, Some("0")));
        assert!(gate.switch_on(panel, Some("1")), "{panel:?} is on at \"1\"");
    }
}

#[test]
fn hold_config_comes_from_the_overlay_hold_map() {
    let mut hold = OverlayHold::new();
    hold.insert(
        "wards".to_owned(),
        OverlayHoldEntry {
            mode: Some("always".to_owned()),
            key: Some("F8".to_owned()),
        },
    );
    let resolved = PanelGate::hold_for(&hold, Panel::Wards);
    assert_eq!(resolved.mode, HoldMode::Always);
    assert_eq!(resolved.key, "F8");

    // A missing entry keeps the shared default: hold on Tab.
    let missing = PanelGate::hold_for(&hold, Panel::Items);
    assert_eq!(missing.mode, HoldMode::Hold);
    assert_eq!(missing.key, "Tab");
}
