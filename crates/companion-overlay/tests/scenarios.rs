//! Every overlay scenario of the browser preview, painted by the whole shell.
//!
//! A scenario whose name starts with `overlay-`, `ingame-` or `loading-`, and
//! the exact name `loadscreen`, is played the way `companion-overlay
//! --preview <scenario>` plays it: the
//! storage and the master switch the browser preview boots the page with, the
//! first round of events its mock emits, the routes it answers and the item
//! catalog of the preview (`tests/fixtures/preview-runtime.json`, recorded by
//! `tools/oracle/export-preview-runtime.mjs`). The whole frame is drawn at
//! 1920×1080 and 2560×1440 on clocks that stand still at the moment of the
//! round, so the evidence is exactly as fresh as on the page.
//!
//! Each case checks three things: the frame paints without a panic, the
//! surfaces it painted are the ones the real page shows after the same round
//! (recorded from `ui/overlay.html` in jsdom), and the picture is the reviewed
//! snapshot.

#[path = "common/hangul_font.rs"]
mod hangul_font;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use companion_overlay::app::OverlayApp;
use companion_overlay::preview::{self, FixturesDir, PreviewRuntime};
use companion_overlay::store::OverlayState;
use egui_kittest::{kittest::Queryable, Harness};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixtures() -> FixturesDir {
    FixturesDir::new(repo_root().join("crates/companion-core/tests/fixtures/scenarios"))
}

fn runtime() -> PreviewRuntime {
    PreviewRuntime::load(&fixtures()).expect("the preview runtime is recorded")
}

/// The production build clock, moved by hand. `now()` is an origin plus the
/// elapsed time under the lock, so advancing between the build and the first
/// frame is the 2,000 ms the window spends being built.
#[derive(Clone)]
struct ManualClock {
    elapsed: Arc<Mutex<Duration>>,
    origin: Instant,
}

impl ManualClock {
    fn new() -> Self {
        Self {
            elapsed: Arc::new(Mutex::new(Duration::ZERO)),
            origin: Instant::now(),
        }
    }

    fn now(&self) -> Instant {
        self.origin + *self.elapsed.lock().expect("build clock")
    }

    fn advance(&self, by: Duration) {
        *self.elapsed.lock().expect("build clock") += by;
    }
}

fn install_test_fonts(ctx: &egui::Context) {
    let dir = repo_root().join("ui/assets/fonts");
    let regular = std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).expect("regular font");
    let bold = std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).expect("bold font");
    hangul_font::install_fonts(ctx, regular, bold);
}

/// The preview of `name`, built, then advanced two seconds before the harness
/// reads the production clock.
fn built(name: &str, size: (f32, f32)) -> (Harness<'static, OverlayApp>, ManualClock) {
    built_from(Some(&runtime()), name, size)
}

/// Same construction as [`built`], with an optional recorded runtime.
/// `None` is the file-only path: no `preview-runtime.json` export.
fn built_from(
    runtime: Option<&PreviewRuntime>,
    name: &str,
    size: (f32, f32),
) -> (Harness<'static, OverlayApp>, ManualClock) {
    let clock = ManualClock::new();
    let read = clock.clone();
    let app = preview::preview_app_at(&fixtures(), runtime, name, OverlayState::new(), move || {
        read.now()
    })
    .expect("the scenario is ready")
    .with_reduced_motion(false);
    clock.advance(Duration::from_secs(2));
    let harness = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .with_step_dt(0.05)
        .build_eframe(move |cc| {
            install_test_fonts(&cc.egui_ctx);
            // The builder's RawInput never carries inner_rect, and the harness
            // copies that input into InputState before the app runs. The page
            // reads the window origin from InputState.raw (`minimap::origin_of`),
            // so the first frame would see no window. This callback runs on the
            // root Ui before the app, which is the first moment the frame's
            // input exists.
            cc.egui_ctx.on_begin_pass(
                "preview viewport origin",
                Arc::new(move |ui| {
                    ui.ctx().input_mut(|input| {
                        input
                            .raw
                            .viewports
                            .get_mut(&egui::ViewportId::ROOT)
                            .expect("root viewport")
                            .inner_rect = Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(size.0, size.1),
                        ));
                    });
                }),
            );
            app
        });
    (harness, clock)
}

/// The same preview after two frames of the production clock.
fn painted(name: &str, size: (f32, f32)) -> Harness<'static, OverlayApp> {
    let (mut harness, _) = built(name, size);
    harness.run_steps(2);
    harness
}

/// What the page shows after the round, plus the loadscreen's tracks when it
/// paints any: the surfaces the shell has to have painted.
fn expected(name: &str) -> BTreeSet<String> {
    let runtime = runtime();
    let scenario = runtime
        .scenario(name)
        .expect("the runtime has the scenario");
    let mut surfaces: BTreeSet<String> = scenario.visible().iter().cloned().collect();
    if scenario
        .loadscreen_tracks()
        .is_some_and(|tracks| tracks > 0)
    {
        surfaces.insert("loadscreen".to_owned());
    }
    surfaces
}

fn check(name: &str, size: (f32, f32)) {
    let mut harness = painted(name, size);
    let surfaces: BTreeSet<String> = harness
        .state()
        .painted()
        .iter()
        .map(|surface| (*surface).to_owned())
        .collect();
    assert_eq!(
        surfaces,
        expected(name),
        "{name} at {}x{}: the surfaces the shell painted, against the ones the page shows",
        size.0,
        size.1
    );
    let runtime = runtime();
    if let Some(tracks) = runtime
        .scenario(name)
        .and_then(|scenario| scenario.loadscreen_tracks())
    {
        assert_eq!(
            harness.query_all_by_label_contains("loadscreen:").count(),
            tracks,
            "{name}: the tracks of the loadscreen page"
        );
    }
    harness.snapshot(format!("scenario_{name}_{}x{}", size.0, size.1));
}

const FULL_HD: (f32, f32) = (1920.0, 1080.0);
const QHD: (f32, f32) = (2560.0, 1440.0);

/// The first frame of `build_eframe` already ran on the production clock,
/// two seconds after the window started being built. The route and the
/// loadscreen must be on that frame, not only after a later `run_steps`.
#[test]
fn the_frozen_route_evidence_starts_at_the_first_frame() {
    for name in ["ingame-jungle-route", "ingame-jungle-route-red"] {
        let (mut harness, clock) = built(name, FULL_HD);
        assert!(
            harness.state().painted().contains("jungle-route"),
            "{name}: the route is on the first frame"
        );

        clock.advance(Duration::from_millis(1000));
        harness.run_steps(2);
        let painted = harness.state().painted();
        assert!(
            painted.contains("jungle-route"),
            "{name}: still showing at +1s"
        );
        assert!(
            painted.contains("jungle-route-minimap"),
            "{name}: the minimap path is on the frame after the origin is set"
        );

        clock.advance(Duration::from_millis(500));
        harness.run_steps(2);
        let painted = harness.state().painted();
        assert!(
            !painted.contains("jungle-route"),
            "{name}: the route is gone half a second later"
        );
        assert!(
            !painted.contains("jungle-route-minimap"),
            "{name}: the minimap path is gone with it"
        );
    }

    let (harness, _) = built("loadscreen", FULL_HD);
    assert!(
        harness.state().painted().contains("loadscreen"),
        "the loadscreen is on the first frame"
    );
    assert_eq!(
        harness.query_all_by_label_contains("loadscreen:").count(),
        10,
        "the loadscreen's ten tracks are on the first frame"
    );
}

/// The loadscreen fixture paints without `preview-runtime.json`. The file
/// path still inlines the tracks, so the first frame already has them.
#[test]
fn the_loadscreen_fixture_works_without_the_runtime_export() {
    let (harness, _) = built_from(None, "loadscreen", FULL_HD);
    assert!(
        harness.state().painted().contains("loadscreen"),
        "the loadscreen is on the first frame without the runtime export"
    );
    assert_eq!(
        harness.query_all_by_label_contains("loadscreen:").count(),
        10,
        "the loadscreen's ten tracks are on the first frame without the runtime export"
    );
}

/// Two tests per scenario, one per window size.
macro_rules! scenarios {
    ($($test:ident => $name:literal,)*) => {
        /// The scenarios the macro covers.
        const COVERED: &[&str] = &[$($name),*];
        $(
            mod $test {
                #[test]
                fn at_1920x1080() {
                    super::check($name, super::FULL_HD);
                }

                #[test]
                fn at_2560x1440() {
                    super::check($name, super::QHD);
                }
            }
        )*
    };
}

scenarios! {
    ingame_aram_mayhem => "ingame-aram-mayhem",
    ingame_augment_choice => "ingame-augment-choice",
    ingame_early => "ingame-early",
    ingame_full_build => "ingame-full-build",
    ingame_gold_short => "ingame-gold-short",
    ingame_jinx => "ingame-jinx",
    ingame_jungle_route => "ingame-jungle-route",
    ingame_jungle_route_red => "ingame-jungle-route-red",
    ingame_jungler => "ingame-jungler",
    ingame_late => "ingame-late",
    ingame_mid => "ingame-mid",
    loading_ended => "loading-ended",
    loading_live => "loading-live",
    loading_roster => "loading-roster",
    overlay_hidden => "overlay-hidden",
    overlay_visible => "overlay-visible",
    overlay_w2_inhib_aram => "overlay-w2-inhib-aram",
    overlay_w2_inhib_sr => "overlay-w2-inhib-sr",
    overlay_w2_items => "overlay-w2-items",
    overlay_w2_relic => "overlay-w2-relic",
    overlay_w2_relic_stale => "overlay-w2-relic-stale",
    overlay_w2_relic_unknown => "overlay-w2-relic-unknown",
    overlay_w2_wards => "overlay-w2-wards",
}

/// The overlay scenarios on disk.
fn overlay_scenarios_on_disk() -> BTreeSet<String> {
    std::fs::read_dir(repo_root().join("crates/companion-core/tests/fixtures/scenarios"))
        .expect("the scenario folder exists")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let name = name.strip_suffix(".json")?.to_owned();
            (name == "loadscreen"
                || ["overlay-", "ingame-", "loading-"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix)))
            .then_some(name)
        })
        .collect()
}

#[test]
fn every_overlay_scenario_is_painted_and_recorded() {
    let on_disk = overlay_scenarios_on_disk();
    let mut covered: BTreeSet<String> = COVERED.iter().map(|name| (*name).to_owned()).collect();
    covered.insert("loadscreen".to_owned());
    assert_eq!(covered, on_disk, "a test per overlay scenario");
    let recorded: BTreeSet<String> = runtime().scenario_names().map(str::to_owned).collect();
    assert_eq!(
        recorded, on_disk,
        "the runtime records every overlay scenario"
    );
    // The loadscreen keeps its dedicated first-frame test. Every recorded
    // runtime scenario, including it, is built here and compared on the frame
    // `build_eframe` already painted — before any later `run_steps`.
    for name in &recorded {
        let (harness, _) = built(name, FULL_HD);
        let surfaces: BTreeSet<String> = harness
            .state()
            .painted()
            .iter()
            .map(|surface| (*surface).to_owned())
            .collect();
        assert_eq!(
            surfaces,
            expected(name),
            "{name}: the surfaces on the first frame"
        );
        if name.starts_with("loading-") || name == "loadscreen" {
            let tracks = runtime()
                .scenario(name)
                .and_then(|scenario| scenario.loadscreen_tracks());
            assert_eq!(
                harness.query_all_by_label_contains("loadscreen:").count(),
                tracks.unwrap_or_else(|| panic!("{name}: a loading page records its track count")),
                "{name}: the tracks of the loadscreen page on the first frame"
            );
        }
    }
}

#[test]
fn the_preview_answers_routes_like_the_mock() {
    // overlay-w3-integration.test.mjs:496 — Lee Sin's two sides in their own
    // camps, every other champion `unavailable`, and each answer its own copy.
    use companion_core::overlay::jungle_route::Side;
    use companion_ipc::commands::{GetJungleRouteArgs, JungleRouteSide};
    let runtime = runtime();
    let unavailable = serde_json::json!({
        "status": "unavailable", "source": "blitz-junglePaths",
        "fetchedAtUnixMs": null, "steps": []
    });
    let blue = runtime.jungle_route("LeeSin", Side::Blue);
    assert_eq!(
        blue,
        serde_json::json!({
            "status": "ok",
            "source": "blitz-junglePaths",
            "fetchedAtUnixMs": 1_792_108_800_000_u64,
            "steps": [
                { "campId": 4, "expectedTime": 105 },
                { "campId": 3, "expectedTime": 119 },
                { "campId": 13, "expectedTime": 152 }
            ]
        })
    );
    let red = runtime.jungle_route("LeeSin", Side::Red);
    assert_eq!(red["status"], "ok");
    assert_eq!(
        red["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .map(|step| step["campId"].as_u64().expect("camp"))
            .collect::<Vec<_>>(),
        [10, 9, 14]
    );
    for champion in ["leesin", "Lee Sin", "Lee-Sin", "", &"A".repeat(65), "Diana"] {
        assert_eq!(
            runtime.jungle_route(champion, Side::Blue),
            unavailable,
            "{champion:?}"
        );
    }
    // The wire type is `championKey: String` and `side: "blue" | "red"`.
    // Non-strings and any other side never become arguments. The JS mock also
    // rejects those sides by name before the fixture; that check is not part
    // of this typed entry.
    for raw in [
        serde_json::json!({ "championKey": 7, "side": "blue" }),
        serde_json::json!({ "championKey": null, "side": "blue" }),
        serde_json::json!({ "side": "blue" }),
        serde_json::json!({ "championKey": "LeeSin", "side": "Blue" }),
        serde_json::json!({ "championKey": "LeeSin", "side": "ORDER" }),
        serde_json::json!({ "championKey": "LeeSin", "side": "100" }),
        serde_json::json!({ "championKey": "LeeSin", "side": "" }),
        serde_json::json!({ "championKey": "LeeSin", "side": null }),
        serde_json::json!({ "championKey": "LeeSin" }),
    ] {
        assert!(
            serde_json::from_value::<GetJungleRouteArgs>(raw.clone()).is_err(),
            "{raw}"
        );
    }
    for (champion_key, side) in [
        ("LeeSin", JungleRouteSide::Blue),
        ("LeeSin", JungleRouteSide::Red),
        ("Diana", JungleRouteSide::Blue),
    ] {
        let answer = runtime.answer_jungle_route(&GetJungleRouteArgs {
            champion_key: champion_key.to_owned(),
            side,
        });
        let expected = match side {
            JungleRouteSide::Blue => runtime.jungle_route(champion_key, Side::Blue),
            JungleRouteSide::Red => runtime.jungle_route(champion_key, Side::Red),
        };
        assert_eq!(answer, expected, "{champion_key} {side:?}");
    }
    let mut first = runtime.jungle_route("LeeSin", Side::Blue);
    first["steps"].as_array_mut().expect("steps").clear();
    assert_eq!(
        runtime.jungle_route("LeeSin", Side::Blue)["steps"]
            .as_array()
            .expect("steps")
            .len(),
        3
    );
}

#[test]
fn only_the_route_scenarios_seed_the_route_opt_in() {
    // overlay-w3-integration.test.mjs:527 — and no scenario opts the
    // tracker in through the storage.
    let runtime = runtime();
    for name in overlay_scenarios_on_disk() {
        let storage = runtime.scenario(&name).expect("recorded").storage();
        let route = storage.iter().find(|(key, _)| key == "jungleRoute_v1");
        if name.starts_with("ingame-jungle-route") {
            assert_eq!(route.map(|(_, value)| value.as_str()), Some("1"), "{name}");
        } else {
            assert!(route.is_none(), "{name} seeds no route");
        }
    }
}

#[test]
fn the_w2_rounds_carry_a_numeric_map_and_an_observation_of_their_moment() {
    // overlay-w2-contracts.test.mjs:257 — raw numeric map numbers equal to
    // the map id, a live session, and payloads observed when they were sent.
    let runtime = runtime();
    for name in overlay_scenarios_on_disk()
        .into_iter()
        .filter(|name| name.starts_with("overlay-w2-"))
    {
        let events = runtime.scenario(&name).expect("recorded").events();
        let live = events
            .iter()
            .find(|event| event.name == companion_ipc::events::EventName::Live)
            .expect("a live event");
        let live: serde_json::Value = serde_json::from_str(live.payload.get()).expect("JSON");
        assert!(live["mapNumber"].is_u64(), "{name}");
        assert_eq!(live["mapNumber"], live["mapId"], "{name}");
        assert!(live["gameId"].as_u64().is_some_and(|id| id > 0), "{name}");
        assert_eq!(
            live["observedAtUnixMs"],
            runtime.wall_clock_ms() as u64,
            "{name}"
        );
        for relic in events
            .iter()
            .filter(|event| event.name == companion_ipc::events::EventName::RelicTimers)
        {
            let relic: serde_json::Value = serde_json::from_str(relic.payload.get()).expect("JSON");
            assert_eq!(relic["relics"].as_array().map(Vec::len), Some(4), "{name}");
        }
    }
}

#[test]
fn the_round_of_the_runtime_is_the_round_of_the_scenario_file() {
    // The runtime's events are the scenario's entries in their order, the
    // payloads the browser preview builds when it sends them filled in.
    let runtime = runtime();
    for name in overlay_scenarios_on_disk() {
        let file = preview::Scenario::load(&fixtures(), &name).expect("the scenario loads");
        let recorded = runtime.scenario(&name).expect("recorded").events();
        let names = |events: &[companion_ipc::events::AppEvent]| {
            events.iter().map(|event| event.name).collect::<Vec<_>>()
        };
        assert_eq!(names(recorded), names(file.events()), "{name}");
    }
}
