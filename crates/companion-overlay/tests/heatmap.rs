//! The probability layer `#jungler-heatmap` over the minimap and its
//! cross-fade.
//!
//! First the production path of the shell against the real page in the oracle
//! (`tests/golden/overlay_jungler_panel.json`): the layer's elements and every
//! canvas command, with the display moment it ran at, after every op. Then the
//! canvas against the pixels Chromium's renderer draws
//! (`tests/golden/overlay_theme.json`), and the egui side: the shell paints the
//! layer where the page puts it, asks for no more than 30 frames a second while
//! it fades, and draws nothing but probability cells.

mod common;
mod jungler_replay;

use std::time::Duration;

use common::{jungler_golden, GAME};
use companion_core::overlay::jungler_page::{Layer, Rect};
use companion_overlay::panels::heatmap::{self, compose, HeatTexture, CANVAS_OPACITY};

use companion_overlay::theme::{css_color, Theme};
use egui_kittest::Harness;
use jungler_replay::{assert_close, assert_draws, case, cases, install_test_fonts, Rig, Run};
use serde_json::{json, Value};

#[test]
fn the_probability_canvas_reproduces_the_js_golden() {
    let mut checked = 0;
    let mut draws = 0;
    for case in cases() {
        let mut run = Run::new(&case.setup);
        for (index, (op, expected)) in case.ops.iter().zip(&case.snapshots).enumerate() {
            let place = format!("{} op {index} ({})", case.id, op["op"]);
            run.apply(op);
            // The original page could leave the layer open for a respawn chip.
            // Only its canvas is part of the native minimap now.
            let heat = &expected["heat"];
            let canvas = json!({
                "hidden": heat["hidden"] == true || heat["canvasHidden"] == true,
                "rect": heat["rect"],
                "backing": heat["backing"],
            });
            assert_close(&run.heat_json(), &canvas, &format!("{place} heat"));
            let commands = run.draws_json();
            assert_draws(&commands, &expected["draws"], &format!("{place} draws"));
            draws += commands.as_array().map_or(0, Vec::len);
            checked += 1;
        }
    }
    assert!(checked > 250, "the golden replays {checked} snapshots");
    assert!(draws > 100, "the golden replays {draws} canvas commands");
}

/// A tracker snapshot of the preview page's minimap and the frame the
/// renderer drew in Chromium.
fn chromium_snapshot(frame: &Value) -> Value {
    json!({
        "op": "snapshot", "stamp": true,
        "payload": {
            "schemaVersion": 1, "revision": 1, "sessionKey": "g1", "gameTime": 900, "status": "tracking",
            "reason": null,
            "config": { "enabled": true, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
            "observedAtUnixMs": 0,
            "geometry": {
                "gameClientRectPx": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
                "minimapRectPx": { "x": 1520, "y": 680, "width": 380, "height": 380 },
            },
            "jungler": null, "probability": frame, "sighting": null,
        },
    })
}

#[test]
fn the_canvas_is_what_chromium_draws() {
    let golden = jungler_golden("canvas");
    assert!(
        (golden["opacity"].as_f64().unwrap() - f64::from(CANVAS_OPACITY)).abs() < 1e-6,
        "the element's opacity"
    );
    let mut run = Run::new(&json!({}));
    run.apply(&chromium_snapshot(&golden["frame"]));
    let canvas = run
        .state
        .jungler()
        .canvas()
        .expect("the frame is drawn")
        .clone();
    let ([width, height], pixels) = compose(&canvas, 1.0);
    assert_eq!(
        [width as f64, height as f64],
        [
            golden["width"].as_f64().unwrap(),
            golden["height"].as_f64().unwrap()
        ]
    );
    let samples = golden["samples"].as_array().unwrap();
    assert!(samples.len() >= 15);
    for sample in samples {
        let (x, y) = (
            sample["x"].as_u64().unwrap() as usize,
            sample["y"].as_u64().unwrap() as usize,
        );
        let expected: Vec<f64> = sample["rgba"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_f64().unwrap())
            .collect();
        let [r, g, b, a] = pixels[y * width + x];
        let alpha = f64::from(a) * 255.0;
        assert!(
            (alpha - expected[3]).abs() <= 2.0,
            "alpha at {x},{y}: {alpha} vs Chromium's {}",
            expected[3]
        );
        // A canvas keeps premultiplied bytes, so a faint pixel's colour is
        // only as exact as one byte of its alpha allows.
        if expected[3] >= 24.0 && a > 0.0 {
            let slack = 2.0 + 255.0 / expected[3];
            for (channel, (found, want)) in [r, g, b].into_iter().zip(&expected).enumerate() {
                let found = f64::from(found / a) * 255.0;
                assert!(
                    (found - want).abs() <= slack,
                    "channel {channel} at {x},{y}: {found} vs Chromium's {want}"
                );
            }
        }
    }
}

#[test]
fn only_probability_cells_are_drawn_never_a_position() {
    let golden = case("blob-colours-and-alphas-follow-the-cells");
    let mut run = Run::new(&golden.setup);
    run.play(&golden, 1);
    let page = run.state.jungler();
    let canvas = page.canvas().expect("cells are drawn");
    // Every blob is a soft estimate around a cell: as wide as 7 % of the
    // minimap and never opaque, so nothing on the layer pins down a point.
    assert!(!canvas.blobs.is_empty());
    let width = canvas.size.0;
    for blob in &canvas.blobs {
        assert!((blob.radius - 0.07 * width).abs() < 1e-9, "{blob:?}");
        assert!(
            blob.alpha > 0.0 && blob.alpha <= 0.45 / 0.55 + 1e-12,
            "{blob:?}"
        );
    }
    let layer = page.layer().expect("the layer shows");
    assert_eq!((layer.rect.width, layer.rect.height), canvas.size);
    // Cells whose probability is zero or below draw nothing at all.
    let cells = 6;
    assert_eq!(canvas.blobs.len(), cells - 2);
}

#[test]
fn animations_switched_off_paint_a_changed_frame_at_once() {
    let golden = case("reduced-motion-paints-a-changed-frame-at-once");
    // The same ops with `uiAnim_v1 = "0"` instead of the system preference.
    let mut setup = golden.setup.clone();
    setup["reducedMotion"] = json!(false);
    setup["storage"]["uiAnim_v1"] = json!("0");
    let mut run = Run::new(&setup);
    for (index, (op, expected)) in golden.ops.iter().zip(&golden.snapshots).enumerate() {
        run.apply(op);
        assert_draws(
            &run.draws_json(),
            &expected["draws"],
            &format!("op {index}"),
        );
        assert!(!run.state.jungler().animating(), "op {index}");
    }
}

// -- The fade's frames ---------------------------------------------------

/// The most frames in any stretch of `window` ms.
fn most_in(frames: &[f64], window: f64) -> usize {
    frames
        .iter()
        .map(|start| {
            frames
                .iter()
                .filter(|at| **at >= *start && **at < start + window)
                .count()
        })
        .max()
        .unwrap_or(0)
}

fn draws_of(rig: &Rig) -> u64 {
    rig.shared.lock().unwrap().jungler().canvas_generation()
}

#[test]
fn profile_hides_the_heatmap_without_stopping_the_tracker() {
    let golden = case("blob-colours-and-alphas-follow-the-cells");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    assert!(rig.harness.state().painted().contains("jungler-heatmap"));
    rig.play(&json!({"op":"storage", "key":"overlayProfiles_v1",
        "value":r#"{"defaultLayout":{"hidden":["jungler"]}}"#}));
    let hidden = rig.harness.state().painted();
    assert!(!hidden.contains("jungler-heatmap") && !hidden.contains("jungler"));
    assert!(rig.harness.state().state().jungler().layer().is_some());
    rig.play(&json!({"op":"storage", "key":"overlayProfiles_v1", "value":null}));
    assert!(rig.harness.state().painted().contains("jungler-heatmap"));
}

#[test]
fn a_fade_asks_for_at_most_30_frames_a_second_and_none_after_it() {
    let golden = case("a-changed-frame-fades-over-350-ms-on-30-hz-targets");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    rig.play(&golden.ops[1]);
    let before = draws_of(&rig);
    let start = rig.clock.mono();
    rig.play(&golden.ops[2]);
    // The window's loop for the next two seconds: a frame, then the clock moves
    // as far as the frame asked for.
    let frames = rig.advance(2000.0);
    let fade: Vec<f64> = frames
        .iter()
        .copied()
        .filter(|at| *at - start <= 350.5)
        .collect();
    let after: Vec<f64> = frames
        .iter()
        .copied()
        .filter(|at| *at - start > 350.5)
        .collect();
    // 12 images and no frame between them.
    let draws = draws_of(&rig) - before;
    assert!((11..=13).contains(&draws), "{draws} images in one fade");
    assert!(
        fade.len() <= 14,
        "{} frames asked for during one fade: {:?}",
        fade.len(),
        fade.iter().map(|at| at - start).collect::<Vec<_>>()
    );
    // Between the first and the last frame, two are at least a 30 Hz target apart.
    for pair in fade[1..fade.len() - 1].windows(2) {
        assert!(
            pair[1] - pair[0] >= 1000.0 / 30.0 - 0.01,
            "frames {} ms apart",
            pair[1] - pair[0]
        );
    }
    // The last frame is the end of the fade, and after it the window idles.
    assert!(
        fade.last()
            .is_some_and(|last| (last - start - 350.0).abs() < 20.0),
        "{fade:?}"
    );
    for pair in after.windows(2) {
        assert!(pair[1] - pair[0] >= 100.0, "{after:?}");
    }
    assert!(
        most_in(&frames, 1000.0) <= 30,
        "{} frames in a second",
        most_in(&frames, 1000.0)
    );
}

#[test]
fn fades_one_after_the_other_still_stay_within_30_frames_a_second() {
    // A new frame every 400 ms, each a different image: every one is a fade.
    let golden = case("a-changed-frame-fades-over-350-ms-on-30-hz-targets");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    rig.play(&golden.ops[1]);
    let mut frames = Vec::new();
    for round in 0..6 {
        let mut op = golden.ops[2].clone();
        op["payload"]["revision"] = json!(10 + round);
        op["payload"]["probability"]["timestamp"] = json!(1_700_000_100 + round);
        let cells = if round % 2 == 0 {
            json!([{ "x": 0.2, "y": 0.2, "p": 0.9 }, { "x": 0.7, "y": 0.6, "p": 0.3 }])
        } else {
            json!([{ "x": 0.8, "y": 0.1, "p": 0.5 }])
        };
        op["payload"]["probability"]["cells"] = cells;
        rig.play(&op);
        frames.extend(rig.advance(400.0));
    }
    assert!(
        most_in(&frames, 1000.0) <= 30,
        "{} frames in a second of back to back fades",
        most_in(&frames, 1000.0)
    );
}

#[test]
fn a_layer_that_does_not_fade_needs_no_frames() {
    let golden = case("cells-draw-at-once-and-fade-out-3-5-seconds-after-arrival");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    rig.harness.run_steps(3);
    // Its next moment is the end of the frame's lifetime, 3.5 s after arrival.
    assert!(
        rig.repaint_delay() > Duration::from_millis(200),
        "{:?}",
        rig.repaint_delay()
    );
}

// -- On the screen -------------------------------------------------------

/// The window's pixel at a point of the minimap layer (`x`, `y` in the layer).
fn pixel(rig: &mut Rig, x: usize, y: usize) -> [u8; 4] {
    let image = rig.harness.render().expect("the frame renders");
    image.get_pixel((1520 + x) as u32, (680 + y) as u32).0
}

#[test]
fn the_shell_paints_the_canvas_over_the_minimap_and_nothing_elsewhere() {
    let golden = case("cells-draw-at-once-and-fade-out-3-5-seconds-after-arrival");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    // The cells' centre: heat colour at the canvas' opacity.
    let on_a_cell = pixel(&mut rig, 190, 190);
    assert!(on_a_cell[3] > 20, "{on_a_cell:?}");
    // The window's pixels are premultiplied: the heat colour is mostly red.
    assert!(
        f32::from(on_a_cell[0]) >= 0.9 * f32::from(on_a_cell[3]),
        "the heat colour is red-orange: {on_a_cell:?}"
    );
    // Far from every cell the layer is clear; the window is transparent.
    assert_eq!(pixel(&mut rig, 4, 4)[3], 0);
    assert_eq!(pixel(&mut rig, 370, 4)[3], 0);
    // The estimate explanation stays on the independent status card.
    assert_eq!(pixel(&mut rig, 6, 372)[3], 0);
    // Outside the minimap nothing is painted (the window is click-through and
    // transparent): next to the layer.
    let image = rig.harness.render().expect("the frame renders");
    assert_eq!(image.get_pixel(1500, 700).0[3], 0);
}

#[test]
fn the_layer_leaves_the_screen_in_move_mode_and_comes_back() {
    let golden = case("the-layer-needs-the-master-switch-and-not-move-mode");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    assert!(pixel(&mut rig, 190, 190)[3] > 20);
    // The master switch off and on again, and a new snapshot: the layer is back.
    for index in 1..4 {
        rig.play(&golden.ops[index]);
    }
    assert!(pixel(&mut rig, 190, 190)[3] > 20, "the layer is back");
    rig.play(&golden.ops[4]);
    assert_eq!(pixel(&mut rig, 190, 190)[3], 0, "move mode hides the layer");
    rig.play(&golden.ops[5]);
    assert!(pixel(&mut rig, 190, 190)[3] > 20);
}

#[test]
fn death_clears_previous_cells_without_covering_the_map_and_reviving_restores_them() {
    let golden = case("cells-draw-at-once-and-fade-out-3-5-seconds-after-arrival");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    let mut op = golden.ops[0].clone();
    rig.play(&op);
    assert!(pixel(&mut rig, 190, 190)[3] > 20);
    for (revision, seconds) in [(2, Some(12)), (3, None)] {
        let payload = &mut op["payload"];
        payload["revision"] = json!(revision);
        payload["jungler"]["isDead"] = json!(true);
        payload["jungler"]["respawnSeconds"] = json!(seconds);
        payload["probability"]["is_dead"] = json!(true);
        payload["probability"]["respawn_in_s"] = json!(seconds);
        rig.play(&op);
        let painted = rig.harness.state().painted();
        assert!(painted.contains("jungler"));
        assert!(!painted.contains("jungler-heatmap"));
        assert_eq!(pixel(&mut rig, 190, 190)[3], 0);
        assert_eq!(pixel(&mut rig, 6, 372)[3], 0);
    }
    let mut revived = golden.ops[0].clone();
    revived["payload"]["revision"] = json!(4);
    rig.play(&revived);
    assert!(pixel(&mut rig, 190, 190)[3] > 20);
}

#[test]
fn a_hidden_window_paints_no_layer() {
    let golden = case("a-hidden-window-skips-the-live-render-and-comes-back-with-one");
    let mut rig = Rig::new(&golden.setup, egui::vec2(1920.0, 1080.0));
    rig.play(&golden.ops[0]);
    assert!(pixel(&mut rig, 190, 190)[3] > 20);
    rig.play(&golden.ops[1]);
    assert_eq!(pixel(&mut rig, 190, 190)[3], 0);
}

// -- Pictures --------------------------------------------------------------

/// The layer of a golden case after `ops` ops (`advance` ops step the page
/// display by display), at the top left of a picture.
fn layer_snapshot(name: &str, id: &str, ops: usize, steps: usize) {
    let golden = case(id);
    let mut run = Run::new(&golden.setup);
    run.play(&golden, ops);
    for _ in 0..steps {
        run.apply(&json!({ "op": "advance", "ms": 17 }));
    }
    let page = run.state.jungler();
    let rect = page.heat().rect.expect("the minimap is calibrated");
    let layer = page.layer().map(|_| Layer {
        rect: Rect {
            left: 20.0,
            top: 20.0,
            ..rect
        },
    });
    let canvas = page.canvas().cloned();
    let generation = page.canvas_generation();
    let size = egui::vec2((rect.width + 40.0) as f32, (rect.height + 40.0) as f32);
    let theme = Theme::overlay();
    let mut texture = HeatTexture::default();
    let mut harness = Harness::builder()
        .with_size(size)
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, css_color(GAME));
            if let Some(layer) = &layer {
                let handle = texture.get(ui.ctx(), canvas.as_ref(), generation);
                heatmap::paint(ui, layer, handle);
            }
        });
    harness.run();
    harness.snapshot(name);
}

#[test]
fn the_layer_with_only_cells() {
    layer_snapshot(
        "heatmap_cells",
        "cells-draw-at-once-and-fade-out-3-5-seconds-after-arrival",
        1,
        0,
    );
}

#[test]
fn the_layer_half_way_through_a_fade() {
    layer_snapshot(
        "heatmap_fade",
        "a-fade-runs-through-the-whole-350-ms-frame-by-frame",
        3,
        11,
    );
}

#[test]
fn the_map_is_clear_during_respawn() {
    layer_snapshot("heatmap_respawn", "a-respawn-chip-replaces-the-cells", 1, 0);
}

#[test]
fn the_layer_with_overlapping_blobs() {
    layer_snapshot(
        "heatmap_overlap",
        "blob-colours-and-alphas-follow-the-cells",
        1,
        0,
    );
}
