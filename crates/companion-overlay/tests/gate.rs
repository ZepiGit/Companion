//! Oracle for `gate::PanelGate`: every combination `ui/overlay.js` distinguishes
//! when it decides whether a panel may paint.
//!
//! The gate is pure. Each case builds the inputs the matching JS check reads
//! (master switch, panel switch, freshness, hold, move mode, window hidden)
//! and asserts the decision.

use std::collections::BTreeSet;
use std::time::Duration;

use companion_core::prefs::{HoldMode, OverlayHold, OverlayHoldEntry};
use companion_overlay::gate::{GateInput, Panel, PanelGate};

const NOW: Duration = Duration::from_millis(10_000);
/// ui/overlay.js:18 — evidence older than this is not fresh.
const TTL: Duration = Duration::from_millis(1_200);

fn fresh_at() -> Duration {
    NOW - Duration::from_millis(100)
}

fn stale_at() -> Duration {
    NOW - TTL - Duration::from_millis(1)
}

fn base() -> GateInput {
    GateInput {
        master_enabled: true,
        switch_on: true,
        received_at: Some(fresh_at()),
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
    for panel in [Panel::Live, Panel::Relics, Panel::JungleRoute] {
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

#[test]
fn panels_without_an_evidence_stream_ignore_the_ttl() {
    // Skills, wards and the jungler panel do not consult evidenceRemainingMs.
    for panel in [Panel::Skills, Panel::Wards, Panel::Jungler] {
        let mut input = base();
        input.received_at = Some(stale_at());
        assert!(
            decide(panel, input.clone()),
            "{panel:?} has no evidence TTL of its own"
        );
        input.received_at = None;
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

/// Panels whose visibility depends on the age of their evidence.
const AGING: [Panel; 8] = [
    Panel::Items,
    Panel::ItemDiff,
    Panel::Inhibitors,
    Panel::JungleRoute,
    Panel::Augments,
    Panel::Minimap,
    Panel::Live,
    Panel::Relics,
];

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
    for panel in [Panel::Timers, Panel::Skills, Panel::Wards, Panel::Jungler] {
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
