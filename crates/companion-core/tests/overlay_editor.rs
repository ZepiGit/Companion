//! The shared movable-panel registry, normalized placements and the pure
//! editor draft (feature 04 slice): one list, one placement arithmetic, one
//! draft state machine for the web editor and the native overlay.

use companion_core::overlay::editor::EditorDraft;
use companion_core::overlay::panels::{
    clamp_panel_scale, is_movable_panel, movable_anchor, placement_from_position,
    placement_position, resolve_panel_position, sanitize_panel_order, PanelPlacement, PanelPos,
    PanelStack, DEFAULT_PANEL_SCALE, MAX_PANEL_SCALE, MIN_PANEL_SCALE, MOVABLE_PANELS,
    MOVABLE_PANEL_IDS,
};
use companion_core::overlay_cards::registry::OVERLAY_PANELS;
use std::collections::BTreeMap;

const VIEW: (f64, f64) = (1920.0, 1080.0);
const SIZE: (f64, f64) = (200.0, 100.0);

fn pos(x: f64, y: f64) -> PanelPos {
    PanelPos { x, y }
}

#[test]
fn the_movable_list_is_exactly_the_six_free_panels() {
    assert_eq!(
        MOVABLE_PANEL_IDS,
        [
            "panel",
            "skills",
            "wards",
            "timers",
            "jungler",
            "jungle-route"
        ]
    );
    assert_eq!(
        MOVABLE_PANELS
            .iter()
            .map(|panel| panel.id)
            .collect::<Vec<_>>(),
        MOVABLE_PANEL_IDS.to_vec()
    );
    // itemdiff is bound to the scoreboard geometry: never movable, and the
    // card registry must agree with core's list on every panel.
    assert!(!is_movable_panel("itemdiff"));
    assert!(!is_movable_panel("loadscreen"));
    assert!(!is_movable_panel(""));
    let movable_in_registry = OVERLAY_PANELS
        .iter()
        .filter(|panel| panel.movable)
        .map(|panel| panel.id)
        .collect::<Vec<_>>();
    assert_eq!(movable_in_registry.len(), 6);
    for panel in &OVERLAY_PANELS {
        assert_eq!(
            panel.movable,
            is_movable_panel(panel.id),
            "{} movable flag must match the core list",
            panel.id
        );
    }
}

#[test]
fn default_anchors_match_the_hud_table() {
    assert_eq!(
        movable_anchor("panel"),
        Some((1054.0 / 1920.0, 766.0 / 1080.0))
    );
    assert_eq!(
        movable_anchor("skills"),
        Some((640.0 / 1920.0, 846.0 / 1080.0))
    );
    assert_eq!(
        movable_anchor("wards"),
        Some((220.0 / 1920.0, 684.0 / 1080.0))
    );
    assert_eq!(
        movable_anchor("timers"),
        Some((40.0 / 1920.0, 240.0 / 1080.0))
    );
    assert_eq!(movable_anchor("jungler"), Some((0.37, 0.2)));
    // The route has no anchor and takes the stack; fixed ids have none either.
    assert_eq!(movable_anchor("jungle-route"), None);
    assert_eq!(movable_anchor("itemdiff"), None);
}

#[test]
fn scales_snap_to_the_grid_and_clamp_to_the_bounds() {
    assert_eq!(clamp_panel_scale(1.0), 1.0);
    assert_eq!(clamp_panel_scale(1.13), 1.15);
    assert_eq!(clamp_panel_scale(1.12), 1.1);
    assert_eq!(clamp_panel_scale(0.1), MIN_PANEL_SCALE);
    assert_eq!(clamp_panel_scale(4.0), MAX_PANEL_SCALE);
    assert_eq!(clamp_panel_scale(f64::NAN), DEFAULT_PANEL_SCALE);
    assert_eq!(clamp_panel_scale(f64::INFINITY), DEFAULT_PANEL_SCALE);
}

#[test]
fn a_placement_rejects_invalid_numbers_and_clamps_its_scale() {
    assert!(PanelPlacement::new(f64::NAN, 0.5, 1.0).is_none());
    assert!(PanelPlacement::new(0.5, 1.01, 1.0).is_none());
    assert!(PanelPlacement::new(-0.01, 0.5, 1.0).is_none());
    assert!(PanelPlacement::new(0.5, 0.5, f64::NAN).is_none());
    let placement = PanelPlacement::new(0.0, 1.0, 2.0).expect("corner shares are valid");
    assert_eq!(placement.scale, MAX_PANEL_SCALE);
}

#[test]
fn placement_positions_hit_corners_and_center() {
    // At scale 1.5 the 200x100 panel occupies 300x150; the free space is
    // 1620x930 at 1080p.
    let at = |u: f64, v: f64| {
        placement_position(
            PanelPlacement {
                u,
                v,
                scale: 1.5,
                extra: Default::default(),
            },
            SIZE,
            VIEW,
        )
    };
    assert_eq!(at(0.0, 0.0), pos(0.0, 0.0));
    assert_eq!(at(1.0, 1.0), pos(1620.0, 930.0));
    assert_eq!(at(0.5, 0.5), pos(810.0, 465.0));

    // A 21:9 viewport: the same shares, wider free space.
    let wide = placement_position(
        PanelPlacement {
            u: 0.25,
            v: 1.0,
            scale: 1.0,
            extra: Default::default(),
        },
        SIZE,
        (2560.0, 1080.0),
    );
    assert_eq!(wide, pos(590.0, 980.0));
}

#[test]
fn an_oversized_panel_has_no_free_space_and_no_division() {
    // Panel wider than the viewport at its scale: every share lands at 0 and
    // the inverse share is 0, never NaN from a zero division.
    let placement = PanelPlacement {
        u: 0.75,
        v: 0.75,
        scale: 1.5,
        extra: Default::default(),
    };
    assert_eq!(placement_position(placement, SIZE, (200.0, 1080.0)).x, 0.0);
    let back = placement_from_position(pos(50.0, 100.0), SIZE, (200.0, 1080.0), 1.5);
    assert_eq!(back.u, 0.0);
    assert!(back.v.is_finite());
}

#[test]
fn placement_and_position_are_inverses() {
    for (u, v, scale) in [
        (0.0, 0.0, 1.0),
        (1.0, 1.0, 0.75),
        (0.3, 0.7, 1.25),
        (0.5, 0.5, 1.5),
    ] {
        let placement = PanelPlacement::new(u, v, scale).expect("valid shares");
        let standing = placement_position(placement, SIZE, VIEW);
        let back = placement_from_position(standing, SIZE, VIEW, scale);
        // Positions round to whole pixels, so the share roundtrip is exact
        // only within one pixel of free space per axis.
        let free_x = VIEW.0 - SIZE.0 * scale;
        let free_y = VIEW.1 - SIZE.1 * scale;
        assert!(
            (back.u - u).abs() <= 1.0 / free_x,
            "u roundtrip: {u} -> {}",
            back.u
        );
        assert!(
            (back.v - v).abs() <= 1.0 / free_y,
            "v roundtrip: {v} -> {}",
            back.v
        );
        assert_eq!(back.scale, scale);
    }
    // A drop past the edge parks at the far share.
    let parked = placement_from_position(pos(99_000.0, -50.0), SIZE, VIEW, 1.0);
    assert_eq!((parked.u, parked.v), (1.0, 0.0));
}

#[test]
fn resolving_prefers_a_placement_but_never_for_a_fixed_panel() {
    let placement = PanelPlacement {
        u: 1.0,
        v: 0.0,
        scale: 1.5,
        extra: Default::default(),
    };
    let mut stack = PanelStack::new(VIEW.0);
    let (standing, scale) = resolve_panel_position(
        "skills",
        Some(placement.clone()),
        Some(pos(10.0, 10.0)),
        SIZE,
        VIEW,
        &mut stack,
    );
    assert_eq!(standing, pos(1620.0, 0.0));
    assert_eq!(scale, 1.5);

    // itemdiff with a (stray) placement still resolves legacy: no anchor, so
    // the stack, at scale 1.
    let mut stack = PanelStack::new(VIEW.0);
    let (standing, scale) =
        resolve_panel_position("itemdiff", Some(placement), None, SIZE, VIEW, &mut stack);
    assert_eq!(standing, pos(1190.0, 8.0)); // round(1920 * 0.62), stack top
    assert_eq!(scale, DEFAULT_PANEL_SCALE);
}

#[test]
fn order_sanitizing_drops_unknowns_dedupes_and_completes() {
    assert_eq!(
        sanitize_panel_order(&["timers", "bogus", "panel", "timers", "itemdiff"]),
        vec![
            "timers",
            "panel",
            "skills",
            "wards",
            "jungler",
            "jungle-route"
        ]
    );
    assert_eq!(sanitize_panel_order(&[]), MOVABLE_PANEL_IDS.to_vec());
}

#[test]
fn a_seeded_draft_drops_fixed_panels_and_clamps_scales() {
    let mut placements = BTreeMap::new();
    placements.insert(
        "itemdiff",
        PanelPlacement {
            u: 0.5,
            v: 0.5,
            scale: 1.0,
            extra: Default::default(),
        },
    );
    placements.insert(
        "wards",
        PanelPlacement {
            u: 0.5,
            v: 0.5,
            scale: 9.0,
            extra: Default::default(),
        },
    );
    let draft = EditorDraft::seeded(placements, &["wards", "panel", "wards"]);
    assert!(draft.placement("itemdiff").is_none());
    assert_eq!(
        draft.placement("wards").expect("kept").scale,
        MAX_PANEL_SCALE
    );
    assert_eq!(draft.order()[..2], ["wards", "panel"]);
    assert_eq!(draft.order().len(), 6);
}

#[test]
fn a_drag_commits_on_finish_and_restores_on_cancel() {
    let mut draft = EditorDraft::new();
    assert!(draft.begin_drag("skills", pos(100.0, 100.0), (150.0, 120.0)));
    assert_eq!(draft.selected(), Some("skills"));
    let placement = draft
        .finish_drag((350.0, 220.0), SIZE, VIEW)
        .expect("a drag is running");
    // Grab offset 50/20: the panel stands at 300/200 of 1720x980 free.
    assert!((placement.u - 300.0 / 1720.0).abs() < 1e-9);
    assert!((placement.v - 200.0 / 980.0).abs() < 1e-9);
    assert_eq!(draft.placement("skills"), Some(placement));
    assert!(!draft.is_dragging());

    // Cancel returns a panel without a prior entry to inheriting...
    let mut draft = EditorDraft::new();
    assert!(draft.begin_drag("skills", pos(100.0, 100.0), (150.0, 120.0)));
    let _ = draft.finish_drag((350.0, 220.0), SIZE, VIEW);
    let before = draft.placement("skills");
    assert!(draft.begin_drag("skills", pos(300.0, 200.0), (350.0, 220.0)));
    draft.cancel_drag();
    assert_eq!(draft.placement("skills"), before);

    // ...and a panel that had an entry gets exactly that entry back.
    let mut draft = EditorDraft::new();
    assert!(draft.begin_drag("wards", pos(0.0, 0.0), (0.0, 0.0)));
    draft.cancel_drag();
    assert!(draft.placement("wards").is_none());
}

#[test]
fn a_drag_never_starts_for_a_fixed_panel() {
    let mut draft = EditorDraft::new();
    assert!(!draft.begin_drag("itemdiff", pos(0.0, 0.0), (0.0, 0.0)));
    assert!(!draft.is_dragging());
    assert_eq!(draft.finish_drag((10.0, 10.0), SIZE, VIEW), None);
    assert!(!draft.select("itemdiff"));
    assert!(!draft.set_scale("itemdiff", 1.5, pos(0.0, 0.0), SIZE, VIEW, 1.0));
    assert!(!draft.reset_panel("itemdiff"));
}

#[test]
fn scaling_a_panel_keeps_its_shares() {
    let mut placements = BTreeMap::new();
    placements.insert(
        "panel",
        PanelPlacement {
            u: 0.5,
            v: 0.25,
            scale: 1.0,
            extra: Default::default(),
        },
    );
    let mut draft = EditorDraft::seeded(placements, &[]);
    assert!(draft.set_scale("panel", 1.73, pos(0.0, 0.0), SIZE, VIEW, 1.0));
    let placement = draft.placement("panel").expect("entry");
    assert_eq!((placement.u, placement.v), (0.5, 0.25));
    assert_eq!(placement.scale, MAX_PANEL_SCALE);

    // Without an entry the panel first gets one from where it stands
    // (860/490 is the center of 1720x980 free at scale 1).
    let mut draft = EditorDraft::new();
    assert!(draft.set_scale("panel", 0.8, pos(860.0, 490.0), SIZE, VIEW, 1.0));
    let placement = draft.placement("panel").expect("entry");
    assert_eq!(
        placement,
        PanelPlacement {
            u: 0.5,
            v: 0.5,
            scale: 0.8,
            extra: Default::default(),
        }
    );
}

#[test]
fn nudging_clamps_at_the_edge() {
    let mut draft = EditorDraft::new();
    assert!(draft.nudge("timers", (50.0, 50.0), pos(1720.0, 980.0), SIZE, VIEW, 1.0));
    assert_eq!(
        draft.placement("timers"),
        Some(PanelPlacement {
            u: 1.0,
            v: 1.0,
            scale: 1.0,
            extra: Default::default(),
        })
    );
}

#[test]
fn reordering_stops_at_both_ends() {
    let mut draft = EditorDraft::new();
    assert!(!draft.send_backward("panel"), "already at the back");
    assert!(draft.bring_forward("panel"));
    assert_eq!(draft.order()[..2], ["skills", "panel"]);
    assert!(draft.send_backward("panel"));
    assert_eq!(draft.order(), MOVABLE_PANEL_IDS.as_slice());
    assert!(!draft.bring_forward("jungle-route"), "already at the front");
    assert!(!draft.bring_forward("itemdiff"));
}

#[test]
fn dirty_means_placements_or_order_changed() {
    let mut draft = EditorDraft::new();
    assert!(!draft.is_dirty(), "a fresh draft inherits everything");
    assert!(draft.select("wards"));
    assert!(!draft.is_dirty(), "selecting alone changes nothing stored");

    assert!(draft.set_scale("wards", 1.25, pos(860.0, 490.0), SIZE, VIEW, 1.0));
    assert!(draft.is_dirty());
    assert!(draft.reset_panel("wards"));
    assert!(!draft.is_dirty(), "dropping the only entry inherits again");
    assert!(!draft.reset_panel("wards"), "nothing left to drop");

    assert!(draft.bring_forward("panel"));
    assert!(draft.is_dirty());
    draft.reset();
    assert!(!draft.is_dirty());
    assert_eq!(draft.selected(), None);
}
