//! The enemy jungler's page on its own: the rules of the controller, the
//! timers and the fade that the page golden
//! (`tests/golden/overlay_jungler_panel.json`, replayed through the shell by
//! the overlay crate) reaches only by way of the store.

use companion_core::i18n::Lang;
use companion_core::overlay::jungler_page::{
    glow_opacity, strip_glow, Body, Clocks, Env, IconLookup, Level, Page, Speech,
    CLOCK_RESOLUTION_MS, FADE_MS, STRIP_PULSE_MS,
};
use companion_core::overlay::minimap_layer::Origin;
use serde_json::{json, Value};

fn env() -> Env {
    Env {
        lang: Lang::En,
        allowed: true,
        hold_open: true,
        moving: false,
        origin: Some(Origin {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
        }),
        animates: true,
        speech: Speech::Ready,
        icon: IconLookup::default(),
    }
}

fn at(mono_ms: f64) -> Clocks {
    Clocks {
        wall_ms: 1_800_000_000_000.0 + mono_ms,
        mono_ms,
    }
}

fn cells(positions: &[(f64, f64, f64)]) -> Value {
    json!(positions
        .iter()
        .map(|(x, y, p)| json!({ "x": x, "y": y, "p": p }))
        .collect::<Vec<_>>())
}

/// A tracking snapshot observed at the wall clock of `mono_ms`.
fn snapshot(revision: u64, mono_ms: f64, frame_cells: Value) -> Value {
    json!({
        "schemaVersion": 1, "revision": revision, "sessionKey": "g1", "gameTime": 600, "status": "tracking",
        "reason": null,
        "config": { "enabled": true, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
        "observedAtUnixMs": 1_800_000_000_000.0 + mono_ms,
        "geometry": {
            "gameClientRectPx": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
            "minimapRectPx": { "x": 1520, "y": 680, "width": 380, "height": 380 },
        },
        "jungler": {
            "champion": "Hecarim", "championId": 120, "isDead": false, "respawnSeconds": null, "location": null,
            "region": null, "lastKnownLocation": "Red Krugs", "miaDuration": 62, "isMia": true, "lastSeenAtGameTime": 538,
        },
        "probability": {
            "type": "jungler_probability", "champion": "Hecarim", "cells": frame_cells, "spread": 0.1, "unseen_s": 5,
            "is_dead": false, "respawn_in_s": null, "game_time": 600, "timestamp": 1_700_000_000.0 + revision as f64,
        },
        "sighting": null,
    })
}

const A: &[(f64, f64, f64)] = &[(0.5, 0.5, 0.4), (0.25, 0.75, 0.1)];
const B: &[(f64, f64, f64)] = &[(0.1, 0.1, 0.9), (0.6, 0.4, 0.3)];

#[test]
fn a_snapshot_of_an_older_or_equal_revision_is_dropped() {
    let mut page = Page::new();
    assert_eq!(
        page.enabled(),
        None,
        "nothing is known before the first snapshot"
    );
    assert!(page.accept(&snapshot(5, 1000.0, cells(A)), &env(), at(1000.0)));
    assert!(!page.accept(&snapshot(5, 1001.0, cells(B)), &env(), at(1001.0)));
    assert!(!page.accept(&snapshot(4, 1002.0, cells(B)), &env(), at(1002.0)));
    assert!(page.accept(&snapshot(6, 1003.0, cells(B)), &env(), at(1003.0)));
    assert_eq!(page.enabled(), Some(true));
    // A snapshot of the wrong shape is no snapshot.
    let mut broken = snapshot(7, 1004.0, cells(A));
    broken["schemaVersion"] = json!(2);
    assert!(!page.accept(&broken, &env(), at(1004.0)));
}

#[test]
fn the_card_says_what_the_tracker_knows_and_the_layer_where_it_estimates() {
    let mut page = Page::new();
    page.accept(&snapshot(1, 1000.0, cells(A)), &env(), at(1000.0));
    let content = page.node().content.clone().expect("a card");
    let Body::Tracking(tracking) = content.body else {
        panic!("a tracking card");
    };
    assert_eq!(tracking.card.level, Level::Danger);
    assert_eq!(
        tracking.card.head.unwrap().chip.as_deref(),
        Some("MIA 1:02")
    );
    assert!(tracking.estimate.is_some());
    assert!(page.layer().is_some());
    assert_eq!(page.canvas().unwrap().blobs.len(), 2);
}

#[test]
fn reaching_the_minute_limit_clears_the_card_heat_and_callouts_immediately() {
    let mut page = Page::new();
    page.accept(&snapshot(1, 1000.0, cells(A)), &env(), at(1000.0));
    assert!(page.layer().is_some());
    let mut stopped = snapshot(2, 1001.0, cells(B));
    stopped["status"] = json!("time_limit");
    stopped["gameTime"] = json!(900);
    stopped["config"]["activeUntilMinute"] = json!(15);
    assert!(page.accept(&stopped, &env(), at(1001.0)));
    assert!(page.node().hidden);
    assert!(page.node().content.is_none());
    assert!(page.layer().is_none());
    assert!(!page.animating());
    assert!(page.canvas().is_none());
    page.accept(&snapshot(3, 1002.0, cells(A)), &env(), at(1002.0));
    assert!(!page.node().hidden);
    assert!(page.layer().is_some());
}

#[test]
fn a_timer_a_clock_tick_short_of_its_moment_has_fired() {
    // The shell reads its clock in nanoseconds: a timer due half a nanosecond
    // after the clock's moment has reached it.
    let mut page = Page::new();
    page.accept(&snapshot(1, 1000.0, cells(A)), &env(), at(1000.0));
    let due = page.next_timer_ms().expect("the page waits for a deadline");
    assert_eq!(
        due,
        1000.0 + 3500.0 + 5.0,
        "the layer's frame ends 3.5 s after it arrived"
    );
    assert!(page.layer().is_some());
    page.run_timers(&env(), at(due - CLOCK_RESOLUTION_MS / 2.0));
    assert!(
        page.layer().is_none(),
        "the timer ran and the frame expired"
    );
    assert!(page.next_timer_ms().is_none_or(|next| next > due));
}

#[test]
fn a_timer_runs_at_its_own_moment_however_late_the_frame_is() {
    // The wait for the end of the game: 15 s after the clock was last seen
    // moving. A frame that comes much later still renders as of that moment,
    // so the card goes at once and the layer's frame (3.5 s) went before.
    let mut page = Page::new();
    page.accept(&snapshot(1, 1000.0, cells(A)), &env(), at(1000.0));
    page.run_timers(&env(), at(60_000.0));
    assert!(page.node().hidden, "the game is over");
    assert!(page.node().content.is_none());
    assert!(page.layer().is_none());
    // The card was last built when its timer fired, not when the frame came.
    assert!(
        page.node().built_at_ms < 17_000.0,
        "{}",
        page.node().built_at_ms
    );
}

#[test]
fn the_fade_draws_its_first_image_and_its_last_whatever_the_refreshes_do() {
    let mut page = Page::new();
    page.record(true);
    page.accept(&snapshot(1, 1000.0, cells(A)), &env(), at(1000.0));
    page.take_draws();
    page.accept(&snapshot(2, 2001.0, cells(B)), &env(), at(2001.0));
    assert!(page.animating());
    // The first refresh draws, even a hair after the start.
    assert_eq!(page.next_frame_ms(2001.0), Some(2001.0));
    page.frame(2001.5);
    assert_eq!(page.take_draws().len(), 1);
    // The next one waits for the 30 Hz target; a refresh before it draws nothing.
    let wake = page.next_frame_ms(2002.0).unwrap();
    assert!((wake - (2001.0 + 1000.0 / 30.0)).abs() < 1e-9, "{wake}");
    page.frame(2010.0);
    assert!(page.take_draws().is_empty());
    // A refresh that comes long after the end draws the final image and ends the fade.
    page.frame(2001.0 + FADE_MS + 400.0);
    let draws = page.take_draws();
    assert_eq!(draws.len(), 1);
    assert!(!page.animating());
    let canvas = page.canvas().unwrap();
    assert_eq!(canvas.blobs.len(), 2, "only the new cells are left");
    assert_eq!(draws[0].blobs, canvas.blobs);
}

#[test]
fn a_fade_stands_still_without_animations_and_in_move_mode() {
    for (animates, moving) in [(false, false), (true, true)] {
        let mut page = Page::new();
        let mut state = env();
        page.accept(&snapshot(1, 1000.0, cells(A)), &state, at(1000.0));
        state.animates = animates;
        state.moving = moving;
        page.accept(&snapshot(2, 2001.0, cells(B)), &state, at(2001.0));
        assert!(!page.animating(), "animates {animates}, moving {moving}");
    }
}

#[test]
fn the_glow_runs_forth_and_back() {
    assert_eq!(glow_opacity(0.0), 0.0);
    assert!((glow_opacity(500.0) - 0.5).abs() < 1e-9);
    // The second second runs backwards and meets the first where it ended.
    assert!((glow_opacity(1000.0) - 1.0).abs() < 1e-9);
    assert!((glow_opacity(1500.0) - 0.5).abs() < 1e-9);
    assert!(glow_opacity(2000.0) < 1e-9);
    assert!((glow_opacity(3500.0) - 0.5).abs() < 1e-9);
    // A time before the animation began is its first keyframe.
    assert_eq!(glow_opacity(-50.0), 0.0);
}

#[test]
fn the_strip_pulse_runs_twice_and_is_gone() {
    assert_eq!(strip_glow(0.0), 0.0);
    assert!(
        (strip_glow(600.0) - 1.0).abs() < 1e-9,
        "the middle of an iteration"
    );
    assert!(strip_glow(1200.0) < 1e-9, "its end is nothing");
    assert!((strip_glow(1800.0) - 1.0).abs() < 1e-9, "and again");
    assert_eq!(strip_glow(STRIP_PULSE_MS), 0.0);
    assert_eq!(strip_glow(STRIP_PULSE_MS + 500.0), 0.0);
}
