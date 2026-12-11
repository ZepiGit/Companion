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
const NO_AGE: [Panel; 5] = [
    Panel::Items,
    Panel::Skills,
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
fn the_scoreboard_ignores_evidence_age_once_its_key_is_down() {
    // ItemDiff has no age check of its own (Freshness::None), but the gate
    // special-cases its hold: with Tab down it stays visible on stale or
    // missing evidence and plans no expiry.
    let mut stale = base();
    stale.received_at = Some(stale_at());
    stale.observed = observed(60_000.0);
    stale.down_keys.insert("Tab".to_owned());
    let mut nothing = base();
    nothing.received_at = None;
    nothing.observed = None;
    nothing.down_keys.insert("Tab".to_owned());
    for input in [stale, nothing] {
        assert!(decide(Panel::ItemDiff, input.clone()));
        assert_eq!(expiry(Panel::ItemDiff, &input), None);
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
fn scoreboard_requires_the_key_even_in_always_mode_and_never_moves() {
    let mut input = base();
    input.hold_mode = HoldMode::Always;
    assert!(!decide(Panel::ItemDiff, input.clone()));
    input.down_keys.insert(input.hold_key.clone());
    assert!(decide(Panel::ItemDiff, input.clone()));
    input.moving = true;
    assert!(!decide(Panel::ItemDiff, input.clone()));
    assert_eq!(
        PanelGate::new().move_view(Panel::ItemDiff, &input, true),
        companion_overlay::gate::MoveView::Hidden
    );
    input.moving = false;
    input.down_keys.clear();
    assert!(!decide(Panel::ItemDiff, input));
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

/// Every panel that carries an age rule: one or more per `Freshness` variant
/// other than `None`.
const AGING: [Panel; 6] = [
    Panel::Inhibitors,
    Panel::JungleRoute,
    Panel::Augments,
    Panel::Minimap,
    Panel::Live,
    Panel::Relics,
];

/// `base()` with the receipt `age` before now.
fn received_ago(age: Duration) -> GateInput {
    let mut input = base();
    input.received_at = Some(NOW - age);
    input
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn expiry(panel: Panel, input: &GateInput) -> Option<Duration> {
    PanelGate::new().next_expiry(panel, input)
}

#[test]
fn a_visible_evidence_panel_expires_when_the_ttl_is_used_up() {
    // overlay.js:944-948 — `EVIDENCE_TTL_MS - monotonic` is what the page
    // plans its repaint with (overlay.js:966-976).
    for panel in AGING {
        // The augment cards live on the 1000 ms lifetimes of `base()`.
        let left = if panel == Panel::Augments { 900 } else { 1_100 };
        assert_eq!(
            expiry(panel, &base()),
            Some(ms(left)),
            "{panel:?} has {left} ms of its evidence left"
        );
    }
}

#[test]
fn an_inclusive_panel_is_visible_with_a_rest_of_zero_and_gone_one_millisecond_later() {
    // Freshness::Both(Inclusive) and LiveAndOwn: `monotonic <= TTL && unix <=
    // TTL` (overlay.js:955) keeps an age of exactly 1200 ms on screen, so the
    // expiry is zero there and nothing follows it.
    for panel in INCLUSIVE {
        let on_boundary = received_ago(TTL);
        assert!(decide(panel, on_boundary.clone()), "{panel:?} monotonic");
        assert_eq!(expiry(panel, &on_boundary), Some(Duration::ZERO));

        let mut unix = base();
        unix.observed = observed(1_200.0);
        assert!(decide(panel, unix.clone()), "{panel:?} unix");
        assert_eq!(expiry(panel, &unix), Some(Duration::ZERO));

        let past = received_ago(TTL + ms(1));
        assert!(!decide(panel, past.clone()), "{panel:?} monotonic past");
        assert_eq!(expiry(panel, &past), None);

        let mut unix_past = base();
        unix_past.observed = observed(1_201.0);
        assert!(!decide(panel, unix_past.clone()), "{panel:?} unix past");
        assert_eq!(expiry(panel, &unix_past), None);
    }
}

#[test]
fn the_minimap_frame_is_gone_at_a_rest_of_zero() {
    // Freshness::Both(Exclusive): `< TTL` on both halves (minimap-timers.js:116),
    // so a rest of zero is already expired and one millisecond more is the
    // last the marker frame shows.
    let boundary = received_ago(TTL);
    assert!(!decide(Panel::Minimap, boundary.clone()));
    assert_eq!(expiry(Panel::Minimap, &boundary), None);
    let last = received_ago(TTL - ms(1));
    assert!(decide(Panel::Minimap, last.clone()));
    assert_eq!(expiry(Panel::Minimap, &last), Some(ms(1)));

    let mut unix_boundary = base();
    unix_boundary.observed = observed(1_200.0);
    assert!(!decide(Panel::Minimap, unix_boundary.clone()));
    assert_eq!(expiry(Panel::Minimap, &unix_boundary), None);
    let mut unix_last = base();
    unix_last.observed = observed(1_199.0);
    assert!(decide(Panel::Minimap, unix_last.clone()));
    assert_eq!(expiry(Panel::Minimap, &unix_last), Some(ms(1)));
}

#[test]
fn the_augment_cards_are_gone_at_a_rest_of_zero_of_the_smaller_lifetime() {
    // Freshness::Remaining: augment-selection.js:209 compares both deadlines
    // with `<`, so the smaller lifetime minus the age leaves nothing at zero.
    let at = |age: u64, evidence: u64, visibility: Option<u64>| {
        let mut input = received_ago(ms(age));
        input.deadlines = Some(Deadlines {
            evidence: ms(evidence),
            visibility: visibility.map(ms),
        });
        input
    };
    let cases = [
        // (age, evidence, visibility, left): the evidence lifetime is the smaller.
        (199, 200, Some(1_000), Some(ms(1))),
        (200, 200, Some(1_000), None),
        // The visibility lifetime is the smaller.
        (199, 1_000, Some(200), Some(ms(1))),
        (200, 1_000, Some(200), None),
        // Nothing is left from the start, or there is no visibility lifetime.
        (0, 0, Some(1_000), None),
        (0, 1_000, None, None),
        // The smaller of the two counts, not the evidence one.
        (0, 1_000, Some(200), Some(ms(200))),
        (0, 200, Some(1_000), Some(ms(200))),
        // Both lifetimes alike: what the age leaves of either.
        (100, 1_000, Some(1_000), Some(ms(900))),
    ];
    for (age, evidence, visibility, left) in cases {
        let input = at(age, evidence, visibility);
        assert_eq!(
            expiry(Panel::Augments, &input),
            left,
            "age {age}, evidence {evidence}, visibility {visibility:?}"
        );
        assert_eq!(
            decide(Panel::Augments, input),
            left.is_some(),
            "age {age}, evidence {evidence}, visibility {visibility:?}"
        );
    }
}

#[test]
fn a_panel_with_both_halves_expires_with_the_nearer_one() {
    for panel in [
        Panel::Inhibitors,
        Panel::JungleRoute,
        Panel::Minimap,
        Panel::Live,
    ] {
        // Receipt 300 ms from the end, observation 700 ms from it ...
        let mut monotonic_first = received_ago(ms(900));
        monotonic_first.observed = observed(500.0);
        assert_eq!(expiry(panel, &monotonic_first), Some(ms(300)), "{panel:?}");
        // ... and the other way round.
        let mut unix_first = received_ago(ms(500));
        unix_first.observed = observed(900.0);
        assert_eq!(expiry(panel, &unix_first), Some(ms(300)), "{panel:?}");
    }
}

#[test]
fn the_unix_half_keeps_the_fraction_of_a_millisecond() {
    let mut input = received_ago(ms(100));
    input.observed = observed(1_199.5);
    let left = expiry(Panel::Live, &input).expect("0.5 ms are left");
    assert!((left.as_secs_f64() - 0.0005).abs() < 1e-9, "left: {left:?}");
}

#[test]
fn the_heal_relics_expire_with_the_nearer_of_their_two_streams() {
    // Freshness::LiveAndOwn: the live stream and the relic stream each keep
    // their own stamps, and the layer ends with whichever runs out first.
    let live_after = |age: Duration, observed_ms: f64| Stamp {
        received_at: NOW - age,
        observed: observed(observed_ms),
    };
    let mut live_first = received_ago(ms(500));
    live_first.live = Some(live_after(ms(900), 100.0));
    assert_eq!(expiry(Panel::Relics, &live_first), Some(ms(300)));

    let mut own_first = received_ago(ms(900));
    own_first.live = Some(live_after(ms(500), 100.0));
    assert_eq!(expiry(Panel::Relics, &own_first), Some(ms(300)));

    let mut live_unix_first = base();
    live_unix_first.live = Some(live_after(ms(100), 900.0));
    assert_eq!(expiry(Panel::Relics, &live_unix_first), Some(ms(300)));

    // The live stream on its boundary holds the relics there as well, and
    // one millisecond later takes them away.
    let mut live_on_boundary = base();
    live_on_boundary.live = Some(live_after(TTL, 100.0));
    assert!(decide(Panel::Relics, live_on_boundary.clone()));
    assert_eq!(
        expiry(Panel::Relics, &live_on_boundary),
        Some(Duration::ZERO)
    );
    let mut live_past = base();
    live_past.live = Some(live_after(TTL + ms(1), 100.0));
    assert!(!decide(Panel::Relics, live_past.clone()));
    assert_eq!(expiry(Panel::Relics, &live_past), None);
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
fn a_panel_without_an_age_check_stays_visible_on_evidence_that_hides_the_others() {
    // Freshness::None is fresh by definition: the old, the missing and the
    // never observed evidence all leave the panel up, and none of them plans
    // an expiry for it.
    let mut stale = received_ago(TTL + ms(1));
    stale.observed = observed(60_000.0);
    stale.live = None;
    stale.deadlines = None;
    let mut nothing = base();
    nothing.received_at = None;
    nothing.observed = None;
    nothing.live = None;
    nothing.deadlines = None;
    for panel in NO_AGE {
        for input in [&stale, &nothing] {
            assert!(decide(panel, input.clone()), "{panel:?} stays visible");
            assert_eq!(expiry(panel, input), None, "{panel:?} plans no expiry");
        }
    }
    for panel in AGING {
        assert!(!decide(panel, stale.clone()), "{panel:?} is hidden by it");
        assert!(!decide(panel, nothing.clone()), "{panel:?} is hidden by it");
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
    // The jungle route is the movable panel that carries an age rule.
    let mut input = base();
    input.moving = true;
    assert!(Panel::MOVABLE.contains(&Panel::JungleRoute));
    assert_eq!(expiry(Panel::JungleRoute, &input), None);
    assert_eq!(expiry(Panel::Items, &input), None);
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

    // Default on: anything but the literal "0" enables the panel.
    for panel in [
        Panel::Items,
        Panel::Skills,
        Panel::ItemDiff,
        Panel::Timers,
        Panel::Inhibitors,
        Panel::Minimap,
        Panel::Live,
    ] {
        assert!(gate.switch_on(panel, None), "{panel:?} defaults on");
        assert!(gate.switch_on(panel, Some("1")));
        assert!(
            !gate.switch_on(panel, Some("0")),
            "{panel:?} is off at \"0\""
        );
    }
    // Opt-in: only the literal "1" enables the panel.
    for panel in [
        Panel::Wards,
        Panel::JungleRoute,
        Panel::Augments,
        Panel::Jungler,
        Panel::Relics,
    ] {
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

#[test]
fn a_hold_config_lets_a_panel_show_when_it_is_always_on_or_its_key_is_down() {
    use companion_core::prefs::HoldConfig;
    let held = BTreeSet::from(["Tab".to_owned()]);
    let none = BTreeSet::new();
    let hold = |mode, key: &str| HoldConfig {
        mode,
        key: key.to_owned(),
    };
    assert!(PanelGate::hold_allows(
        &hold(HoldMode::Always, "Tab"),
        &none
    ));
    assert!(PanelGate::hold_allows(&hold(HoldMode::Hold, "Tab"), &held));
    assert!(!PanelGate::hold_allows(&hold(HoldMode::Hold, "Tab"), &none));
    assert!(!PanelGate::hold_allows(&hold(HoldMode::Hold, "Alt"), &held));
}

#[test]
fn the_heal_relics_follow_only_the_timers_hold() {
    // ui/shared.js's hold registry: `#heal-relics` rides the `timers` entry, so
    // Tab shows it by default, a custom timer key replaces Tab, and the
    // inhibitors key on its own never opens the layer.
    let default = PanelGate::hold_for(&OverlayHold::new(), Panel::Relics);
    assert_eq!(default.mode, HoldMode::Hold);
    assert_eq!(default.key, "Tab");
    assert_eq!(Panel::Relics.hold_id(), "timers");

    let mut tab = base();
    tab.hold_mode = default.mode;
    tab.hold_key = default.key.clone();
    tab.down_keys = BTreeSet::from(["Tab".to_owned()]);
    assert!(
        decide(Panel::Relics, tab),
        "the default Tab opens the relics"
    );

    let mut hold = OverlayHold::new();
    for (id, key) in [("timers", "F7"), ("inhibitors", "F9")] {
        hold.insert(
            id.to_owned(),
            OverlayHoldEntry {
                mode: Some("hold".to_owned()),
                key: Some(key.to_owned()),
            },
        );
    }
    let timers = PanelGate::hold_for(&hold, Panel::Relics);
    assert_eq!(timers.mode, HoldMode::Hold);
    assert_eq!(timers.key, "F7", "the timers key replaces Tab");

    let mut timers_key = base();
    timers_key.hold_mode = timers.mode;
    timers_key.hold_key = timers.key.clone();
    timers_key.down_keys = BTreeSet::from(["F7".to_owned()]);
    assert!(
        decide(Panel::Relics, timers_key),
        "the timers key opens the heal layer"
    );

    let mut inhibitors_key = base();
    inhibitors_key.hold_mode = timers.mode;
    inhibitors_key.hold_key = timers.key;
    inhibitors_key.down_keys = BTreeSet::from(["F9".to_owned()]);
    assert!(
        !decide(Panel::Relics, inhibitors_key),
        "the inhibitors key alone never opens the heal relics"
    );
}
