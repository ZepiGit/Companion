//! What move mode shows of each movable panel: the content the panel has, its
//! name as the stand-in when it has none, and nothing while the master switch
//! is off or the window is hidden.
//!
//! The decision is `PanelGate::move_view`. Its cases are the facts of the real
//! overlay page: `tools/oracle/export-overlay-theme.mjs` drives `ui/overlay.js`
//! into move mode in several states and records, per panel, whether it is
//! displayed, whether it kept the content its renderer built or got the name
//! placeholder, and the box it measures.

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use common::move_mode_scenes;
use companion_core::overlay::next_buy::{NextBuyModel, View};
use companion_core::prefs::HoldMode;
use companion_overlay::gate::{GateInput, MoveView, Panel, PanelGate};
use companion_overlay::move_mode::{self, Render, Retained};

fn input() -> GateInput {
    GateInput {
        master_enabled: true,
        switch_on: true,
        received_at: None,
        observed: None,
        live: None,
        deadlines: None,
        now: Duration::from_millis(10_000),
        hold_mode: HoldMode::Always,
        hold_key: "Tab".to_owned(),
        down_keys: BTreeSet::new(),
        moving: true,
        window_hidden: false,
        profile_permits: true,
    }
}

fn names(scene: &serde_json::Value, key: &str) -> Vec<String> {
    scene[key]
        .as_array()
        .unwrap_or_else(|| panic!("the scene has no {key}"))
        .iter()
        .map(|name| name.as_str().expect("a panel id").to_owned())
        .collect()
}

#[test]
fn every_scene_of_the_page_is_decided_like_the_page() {
    let gate = PanelGate::new();
    for (name, scene) in move_mode_scenes() {
        let models = names(scene, "models");
        for panel in Panel::MOVABLE {
            let id = panel.hold_id();
            let mut gated = input();
            // The page's own hold state before the mode: a held-back panel has
            // `data-holdhidden` and no key is down.
            if scene["before"][id]["holdHidden"] == true {
                gated.hold_mode = HoldMode::Hold;
            }
            let has_model = models.iter().any(|model| model == id);

            let during = &scene["during"][id];
            let expected = if during["display"] == "none" {
                MoveView::Hidden
            } else if during["placeholder"] == true {
                MoveView::Placeholder
            } else {
                assert!(
                    during["content"].as_u64().is_some_and(|count| count > 0),
                    "{name}: {id} shows neither content nor placeholder"
                );
                MoveView::Content
            };
            assert_eq!(
                gate.move_view(panel, &gated, has_model),
                expected,
                "{name}: {id} in move mode (model: {has_model}, switch on: {}, hold: {:?})",
                gated.switch_on,
                gated.hold_mode
            );
        }
    }
}

#[test]
fn the_page_shows_every_movable_panel_in_move_mode() {
    // The golden's own claim, so the table above cannot shrink into one
    // outcome: in every scene all six movable panels are displayed with the
    // outline. The page outlines itemdiff too, though it is not movable.
    for (name, scene) in move_mode_scenes() {
        for panel in Panel::MOVABLE {
            let during = &scene["during"][panel.hold_id()];
            assert_eq!(during["display"], "block", "{name}: {panel:?}");
            assert_eq!(during["outline"], "2px dashed", "{name}: {panel:?}");
        }
        let itemdiff = &scene["during"]["itemdiff"];
        assert_eq!(itemdiff["display"], "block", "{name}: itemdiff");
        assert_eq!(itemdiff["outline"], "2px dashed", "{name}: itemdiff");
    }
}

#[test]
fn the_golden_has_both_outcomes_for_the_panels_that_can_have_both() {
    // A table of one outcome would prove nothing about the other.
    let outcome = |id: &str, placeholder: bool| {
        move_mode_scenes()
            .values()
            .any(|scene| scene["during"][id]["placeholder"] == placeholder)
    };
    for id in ["skills", "wards", "timers"] {
        assert!(outcome(id, false), "{id} never keeps content in the golden");
        assert!(outcome(id, true), "{id} never shows its name in the golden");
    }
    for id in ["jungler", "jungle-route"] {
        assert!(outcome(id, true), "{id} never shows its name in the golden");
    }
}

#[test]
fn move_mode_ends_with_the_content_and_the_hold_back_in_charge() {
    // The way out: placeholders are gone, and what a panel shows follows its
    // renderer and its hold again.
    for (name, scene) in move_mode_scenes() {
        for panel in Panel::MOVABLE {
            let id = panel.hold_id();
            let (before, after) = (&scene["before"][id], &scene["after"][id]);
            assert_eq!(
                after["placeholder"], false,
                "{name}: {id} keeps a placeholder"
            );
            // A scene that changes the data while the mode is on has the page
            // draw it at the mode's end: "after" is not "before" there.
            if scene["caughtUp"] == true {
                continue;
            }
            assert_eq!(after["display"], before["display"], "{name}: {id}");
            assert_eq!(after["content"], before["content"], "{name}: {id}");
        }
    }
}

/// JetBrains Mono advances 0.6 em, and the hint adds 0.04 em of letter
/// spacing after every character.
fn name_width(name: &str) -> f64 {
    name.chars().count() as f64
        * (0.6 * f64::from(move_mode::HINT_FONT) + f64::from(move_mode::HINT_SPACING))
}

#[test]
fn the_placeholder_has_the_box_the_page_measures() {
    // The page measures `⠿ <name>` in its own font (the oracle machine's
    // fallback monospace, 0.6 em plus the spacing within a hundredth), so the
    // widths agree to a pixel and the heights exactly.
    let mut checked = 0;
    for (name, scene) in move_mode_scenes() {
        for panel in Panel::MOVABLE {
            let during = &scene["during"][panel.hold_id()];
            if during["placeholder"] != true {
                continue;
            }
            let hint = during["hint"].as_str().expect("a placeholder has its hint");
            let name_of_panel = hint
                .strip_prefix("⠿ ")
                .expect("the hint starts with the grip");
            let (width, height) = move_mode::placeholder_size(panel, name_width(name_of_panel));
            let (page_width, page_height) = (
                during["width"].as_f64().expect("width"),
                during["height"].as_f64().expect("height"),
            );
            assert!(
                (width - page_width).abs() <= 1.0,
                "{name}: {panel:?} is {width} wide, the page measures {page_width}"
            );
            assert_eq!(height, page_height, "{name}: {panel:?}");
            checked += 1;
        }
    }
    assert!(checked >= 7, "the golden has few placeholders: {checked}");
}

#[test]
fn no_panel_is_smaller_than_its_minimum_in_move_mode() {
    // `min-width: 90px; min-height: 22px` on the content box.
    for (name, scene) in move_mode_scenes() {
        for panel in Panel::MOVABLE {
            let during = &scene["during"][panel.hold_id()];
            let (min_width, min_height) = move_mode::min_size(panel);
            let (width, height) = (
                during["width"].as_f64().expect("width"),
                during["height"].as_f64().expect("height"),
            );
            assert!(
                width >= min_width - 0.01,
                "{name}: {panel:?} is {width} wide"
            );
            assert!(
                height >= min_height - 0.01,
                "{name}: {panel:?} is {height} tall"
            );
        }
    }
    assert_eq!(move_mode::min_size(Panel::Timers), (90.0, 22.0));
    assert_eq!(move_mode::min_size(Panel::Skills), (110.0, 38.0));
}

#[test]
fn a_measured_panel_grows_to_the_minimum_and_never_shrinks() {
    assert_eq!(
        move_mode::content_size(Panel::Items, (340.0, 68.0)),
        (340.0, 68.0)
    );
    assert_eq!(
        move_mode::content_size(Panel::Wards, (40.0, 10.0)),
        (90.0, 22.0)
    );
    assert_eq!(
        move_mode::content_size(Panel::Skills, (40.0, 10.0)),
        (110.0, 38.0)
    );
}

#[test]
fn a_panel_with_content_is_shown_whatever_gates_it_outside_move_mode() {
    let gate = PanelGate::new();
    for panel in [Panel::Items, Panel::Skills, Panel::Wards] {
        let mut gated = input();
        gated.hold_mode = HoldMode::Hold;
        assert_eq!(
            gate.move_view(panel, &gated, true),
            MoveView::Content,
            "{panel:?} held back by its hold keeps its content"
        );
    }
}

#[test]
fn a_panel_stands_on_what_its_node_holds_not_on_its_gates() {
    // The gates act on the renderer, which is not running in move mode: a
    // switch, an evidence age or a hold now changes nothing of what the node
    // holds.
    let gate = PanelGate::new();
    for panel in [Panel::Items, Panel::Skills, Panel::Wards] {
        let mut gated = input();
        gated.switch_on = false;
        gated.hold_mode = HoldMode::Hold;
        assert_eq!(gate.move_view(panel, &gated, true), MoveView::Content);
        assert_eq!(gate.move_view(panel, &gated, false), MoveView::Placeholder);
    }
}

#[test]
fn a_renderer_builds_for_a_shown_window_and_an_open_switch_whatever_the_hold() {
    // What the node holds is decided where the renderer runs: not in move
    // mode, not in a hidden window, not without master or switch; the hold
    // only hides.
    let gate = PanelGate::new();
    for panel in [Panel::Skills, Panel::Wards] {
        assert!(gate.renders(panel, &input()));
        let mut held = input();
        held.hold_mode = HoldMode::Hold;
        assert!(gate.renders(panel, &held), "{panel:?}: a hold only hides");
        let mut hidden = input();
        hidden.window_hidden = true;
        assert!(
            gate.renders(panel, &hidden),
            "{panel:?}: asked for a shown window"
        );
        let mut off = input();
        off.switch_on = false;
        assert!(!gate.renders(panel, &off), "{panel:?}: the switch is off");
        let mut master = input();
        master.master_enabled = false;
        assert!(!gate.renders(panel, &master), "{panel:?}: no master switch");
    }
}

#[test]
fn a_node_is_emptied_unless_the_panel_is_allowed_and_has_something_to_draw() {
    assert_eq!(move_mode::panel_render(true, true), Render::Show);
    assert_eq!(move_mode::panel_render(true, false), Render::Clear);
    assert_eq!(move_mode::panel_render(false, true), Render::Clear);
}

#[test]
fn the_item_plate_stands_on_what_it_kept_not_on_its_switch() {
    // `render` only hides `#panel` when its switch is off (overlay.js:366-369):
    // what the shell says it kept decides, whatever the switch says.
    let gate = PanelGate::new();
    let mut gated = input();
    gated.switch_on = false;
    assert_eq!(
        gate.move_view(Panel::Items, &gated, true),
        MoveView::Content
    );
    gated.switch_on = true;
    assert_eq!(
        gate.move_view(Panel::Items, &gated, false),
        MoveView::Placeholder
    );
}

#[test]
fn the_timeline_model_has_passed_its_own_gates() {
    // `Panel::Timers` stands for two row groups with their own switches and
    // holds; a model that has rows already passed both. The timers switch
    // alone says nothing about the inhibitor rows.
    let gate = PanelGate::new();
    let mut gated = input();
    gated.switch_on = false;
    gated.hold_mode = HoldMode::Hold;
    assert_eq!(
        gate.move_view(Panel::Timers, &gated, true),
        MoveView::Content
    );
    assert_eq!(
        gate.move_view(Panel::Timers, &gated, false),
        MoveView::Placeholder
    );
}

#[test]
fn the_route_gives_way_to_its_placeholder() {
    // overlay.js:248-250 — move mode clears the real route before the
    // placeholder is added, whatever it was showing.
    let gate = PanelGate::new();
    assert_eq!(
        gate.move_view(Panel::JungleRoute, &input(), true),
        MoveView::Placeholder
    );
}

#[test]
fn a_panel_without_a_model_shows_its_name() {
    let gate = PanelGate::new();
    for panel in Panel::MOVABLE {
        assert_eq!(
            gate.move_view(panel, &input(), false),
            MoveView::Placeholder,
            "{panel:?}"
        );
    }
}

#[test]
fn nothing_shows_with_the_master_switch_off_or_the_window_hidden() {
    let gate = PanelGate::new();
    for panel in Panel::MOVABLE {
        let mut off = input();
        off.master_enabled = false;
        assert_eq!(gate.move_view(panel, &off, true), MoveView::Hidden);
        let mut hidden = input();
        hidden.window_hidden = true;
        assert_eq!(gate.move_view(panel, &hidden, true), MoveView::Hidden);
    }
}

#[test]
fn the_layers_have_no_move_view() {
    let gate = PanelGate::new();
    for panel in Panel::ALL {
        if Panel::MOVABLE.contains(&panel) {
            continue;
        }
        assert_eq!(
            gate.move_view(panel, &input(), true),
            MoveView::Hidden,
            "{panel:?} is not grabbable"
        );
    }
}

#[test]
fn move_mode_shows_exactly_what_the_gate_forces_visible() {
    // `visible` and `move_view` are one decision, told two ways.
    let gate = PanelGate::new();
    for panel in Panel::MOVABLE {
        for master in [false, true] {
            for hidden in [false, true] {
                let mut gated = input();
                gated.master_enabled = master;
                gated.window_hidden = hidden;
                for has_model in [false, true] {
                    assert_eq!(
                        gate.visible(panel, &gated),
                        gate.move_view(panel, &gated, has_model) != MoveView::Hidden,
                        "{panel:?} master {master} hidden {hidden}"
                    );
                }
            }
        }
    }
}

fn plate(view: View, emptied: bool) -> NextBuyModel {
    NextBuyModel {
        view,
        icon_mode: false,
        opacity_percent: 55.0,
        emptied,
        alternatives: Vec::new(),
    }
}

#[test]
fn only_a_fully_bought_build_empties_the_item_plate() {
    // overlay.js:356-401, in the order of the JS: master and game and table,
    // then the switch, then the build.
    let note = plate(View::Note("0 G".to_owned()), false);
    let hidden = plate(View::Hidden, false);
    let bought = plate(View::Hidden, true);
    assert_eq!(move_mode::next_buy_render(true, true, &note), Render::Show);
    assert_eq!(
        move_mode::next_buy_render(true, true, &hidden),
        Render::Keep
    );
    assert_eq!(
        move_mode::next_buy_render(true, true, &bought),
        Render::Clear
    );
    // A switch or the master switch hides first; the bought build behind
    // them is never looked at.
    assert_eq!(
        move_mode::next_buy_render(true, false, &bought),
        Render::Keep
    );
    assert_eq!(
        move_mode::next_buy_render(false, true, &bought),
        Render::Keep
    );
    assert_eq!(move_mode::next_buy_render(true, false, &note), Render::Keep);
}

#[test]
fn the_node_keeps_the_last_content_through_every_hiding_but_the_emptying() {
    let shown = plate(View::Note("1 G".to_owned()), false);
    let mut node = Retained::default();
    assert_eq!(node.get(), None);
    node.apply(Render::Show, &shown);
    assert_eq!(node.get(), Some(&shown));
    node.apply(Render::Keep, &plate(View::Hidden, false));
    assert_eq!(node.get(), Some(&shown), "hiding leaves the children");
    let newer = plate(View::Note("2 G".to_owned()), false);
    node.apply(Render::Show, &newer);
    assert_eq!(node.get(), Some(&newer));
    node.apply(Render::Clear, &plate(View::Hidden, true));
    assert_eq!(node.get(), None);
}

#[test]
fn a_run_with_nothing_to_build_from_leaves_nothing() {
    let mut node = Retained::default();
    node.update(Render::Show, Some(&1));
    assert_eq!(node.get(), Some(&1));
    node.update(Render::Keep, None);
    assert_eq!(node.get(), Some(&1));
    node.update(Render::Show, None);
    assert_eq!(node.get(), None, "a run that shows needs something to show");
}
