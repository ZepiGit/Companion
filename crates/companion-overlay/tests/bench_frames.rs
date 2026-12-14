//! Timing harness, not a test of behaviour: CPU per frame of the whole shell
//! (`step` = `ui()` plus the harness's AccessKit update, then tessellation)
//! for a few in-game preview scenarios, the clock advancing 30 Hz per frame.
//! Run with `cargo test --release -p companion-overlay --test bench_frames --
//! --ignored --nocapture`; the GPU and DWM cost of a presented frame is not
//! part of it.
mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{install_test_fonts, preview_runtime, repo_root};
use companion_overlay::preview::{self, FixturesDir};
use companion_overlay::store::OverlayState;
use egui_kittest::Harness;

#[test]
#[ignore]
fn bench_overlay_frames() {
    let fixtures =
        FixturesDir::new(repo_root().join("crates/companion-core/tests/fixtures/scenarios"));
    for name in [
        "ingame-jungler",
        "ingame-jungle-route",
        "ingame-late",
        "overlay-w2-items",
    ] {
        for size in [(1920.0f32, 1080.0f32), (2560.0, 1440.0)] {
            let elapsed = Arc::new(Mutex::new(Duration::ZERO));
            let origin = Instant::now();
            let read = elapsed.clone();
            let app = preview::preview_app_at(
                &fixtures,
                Some(preview_runtime()),
                name,
                OverlayState::new(),
                move || origin + *read.lock().unwrap(),
            )
            .expect("scenario")
            .with_reduced_motion(false);
            *elapsed.lock().unwrap() += Duration::from_secs(2);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(size.0, size.1))
                .with_step_dt(1.0 / 30.0)
                .build_eframe(move |cc| {
                    install_test_fonts(&cc.egui_ctx);
                    app
                });
            harness.run_steps(5);
            let frames = 200;
            let (mut step_s, mut tess_s, mut prims) = (0f64, 0f64, 0usize);
            let mut best_step = f64::MAX;
            for _ in 0..frames {
                *elapsed.lock().unwrap() += Duration::from_micros(33_334);
                let t0 = Instant::now();
                harness.step();
                let t1 = Instant::now();
                let shapes = harness.output().shapes.clone();
                let ppp = harness.output().pixels_per_point;
                let t2 = Instant::now();
                let clipped = harness.ctx.tessellate(shapes, ppp);
                let t3 = Instant::now();
                prims = clipped.len();
                let s = (t1 - t0).as_secs_f64();
                best_step = best_step.min(s);
                step_s += s;
                tess_s += (t3 - t2).as_secs_f64();
            }
            let k = 1e6 / frames as f64;
            println!(
                "FRAME {name:22} {}x{}  step {:8.1} us (min {:8.1})  tessellate {:8.1} us  prims {prims}",
                size.0, size.1, step_s * k, best_step * 1e6, tess_s * k
            );
        }
    }
}
