//! Golden test for the `pet` module: every case in `tests/golden/pet.json`
//! (recorded from `ui/pet.js`) must be reproduced by the Rust port.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::pet::{self, Bond, Hand, Rect};
use serde_json::{json, Value};

#[test]
fn pet_reproduces_the_js_golden() {
    let cases = load_golden("pet");
    assert!(cases.len() >= 11, "the pet golden file is incomplete");
    for case in &cases {
        assert_eq!(case.function, "Date.__petOracle", "case {}", case.id);
        assert_json_close(&dispatch(case), &case.result);
    }
}

fn dispatch(case: &common::GoldenCase) -> Value {
    let args = case.args.as_array().expect("args is a JSON array");
    match args[0].as_str().unwrap() {
        "buildOccupancy" => occupancy(&args[1], &args[2], &args[3]),
        "findPath" => path(&args[1], &args[2], &args[3], &args[4], &args[5]),
        "presenceOff" => json!(pet::off_duration(
            args[1].as_str().unwrap(),
            args[2].as_f64().unwrap(),
            args[3].as_f64().unwrap(),
            args[4].as_f64().unwrap(),
            args[5].as_f64().unwrap(),
        )),
        "biteDelay" => json!(pet::bite_delay(args[1].as_u64().unwrap() as u32)),
        "sprite" => json!(pet::frame(args[1].as_str().unwrap())),
        "spriteTable" => json!(args[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| pet::frame(key.as_str().unwrap()))
            .collect::<Vec<String>>()),
        other => panic!("{}: no port for {other}", case.id),
    }
}

fn rects(value: &Value) -> Vec<Rect> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|rect| Rect {
            x: rect["x"].as_f64().unwrap(),
            y: rect["y"].as_f64().unwrap(),
            w: rect["w"].as_f64().unwrap(),
            h: rect["h"].as_f64().unwrap(),
        })
        .collect()
}

fn occupancy(width: &Value, height: &Value, hard: &Value) -> Value {
    let grid = pet::Grid::build(
        width.as_f64().unwrap(),
        height.as_f64().unwrap(),
        &rects(hard),
    );
    json!({ "gw": grid.gw, "gh": grid.gh, "walk": grid.walk, "cost": grid.cost, "quiet": grid.quiet.len() })
}

fn path(width: &Value, height: &Value, hard: &Value, from: &Value, to: &Value) -> Value {
    let grid = pet::Grid::build(
        width.as_f64().unwrap(),
        height.as_f64().unwrap(),
        &rects(hard),
    );
    match pet::astar(
        &grid,
        from.as_u64().unwrap() as usize,
        to.as_u64().unwrap() as usize,
    ) {
        Some(cells) => json!(cells),
        None => Value::Null,
    }
}

fn saved(meals: u32) -> Bond {
    Bond::read(Some(&format!(
        r#"{{"schemaVersion":1,"mealsAccepted":{meals},"firstTouch":false,"milestones":{{}}}}"#
    )))
}

#[test]
fn a_match_cancels_the_open_feeding_and_keeps_the_meals() {
    let bond = saved(3);
    let feeding = pet::relate(&bond, Hand::Holding, 40.0, 0.0, 0.0, true, "offer");
    assert_eq!(feeding.activity, "feeding");
    let stopped = pet::relate(&bond, feeding.hand, 0.0, 0.0, 0.0, true, "match");
    assert_eq!(stopped.hand, Hand::Empty);
    assert_eq!(stopped.meals, 3);
    assert!(!stopped.wrote);
}

#[test]
fn a_meal_counts_only_after_the_store_keeps_it() {
    let bond = saved(0);
    let feeding = pet::relate(&bond, Hand::Holding, 40.0, 0.0, 0.0, true, "offer");
    let early = pet::relate(&bond, feeding.hand, 0.1, 0.0, 0.0, true, "tick");
    assert!(!early.wrote, "the bite waits for its delay");
    let bitten = pet::relate(&bond, feeding.hand, 1.0, 0.0, 0.0, true, "tick");
    assert!(bitten.wrote);
    assert_eq!(bitten.meals, 1);
    let returned = pet::relate(&saved(1), bitten.hand, 0.0, 0.0, 0.0, false, "tick");
    assert_eq!(returned.meals, 0);
    assert_eq!(returned.hand, Hand::Holding);
}

#[test]
fn the_first_touch_waits_for_six_meals_and_its_own_write() {
    let shy = pet::relate(&saved(5), Hand::Empty, 10.0, 0.0, 0.0, true, "touch");
    assert_eq!(shy.activity, "shy");
    assert!(!shy.wrote);
    let touched = pet::relate(&saved(6), Hand::Empty, 10.0, 0.0, 0.0, true, "touch");
    assert!(touched.wrote);
    assert!(touched.first_touch);
    let again = pet::relate(&saved(6), Hand::Empty, 10.0, 0.0, 9.0, true, "touch");
    assert_eq!(again.activity, "idle");
    assert!(!again.wrote);
}

/// The appearance switches paint and nothing else. `pet-bond.test.mjs` turns a
/// switch while food is offered and the pet stands still; the port keeps that
/// separation by construction, since `relate` and `grass_after` take no
/// presentation value at all.
#[test]
fn the_presentation_switches_change_only_the_drawing() {
    let base = pet::Settings::read(None);
    let normal = pet::drawing(&base, true, false);
    assert_eq!(
        normal.mode, "normal",
        "the defaults paint the animated pose"
    );

    let mut settings = base.clone();
    settings.bubbles = false;
    let drawn = pet::drawing(&settings, true, false);
    assert!(!drawn.bubbles && drawn.e1 && drawn.e4 && drawn.e6 && drawn.horizon);
    assert_eq!(drawn.mode, "normal", "bubbles must not change the mode");

    let mut settings = base.clone();
    settings.e1 = false;
    let drawn = pet::drawing(&settings, true, false);
    assert!(drawn.bubbles && !drawn.e1 && drawn.e4 && drawn.e6 && drawn.horizon);
    assert_eq!(drawn.mode, "normal", "e1 must not change the mode");

    let mut settings = base.clone();
    settings.e4 = false;
    let drawn = pet::drawing(&settings, true, false);
    assert!(drawn.bubbles && drawn.e1 && !drawn.e4 && drawn.e6 && drawn.horizon);
    assert_eq!(drawn.mode, "normal", "e4 must not change the mode");

    let mut settings = base.clone();
    settings.e6 = false;
    let drawn = pet::drawing(&settings, true, false);
    assert!(drawn.bubbles && drawn.e1 && drawn.e4 && !drawn.e6 && drawn.horizon);
    assert_eq!(drawn.mode, "normal", "e6 must not change the mode");

    let mut settings = base.clone();
    settings.horizon = false;
    let drawn = pet::drawing(&settings, true, false);
    assert!(drawn.bubbles && drawn.e1 && drawn.e4 && drawn.e6 && !drawn.horizon);
    assert_eq!(drawn.mode, "normal", "horizon must not change the mode");

    let mut settings = base.clone();
    settings.reduce = "on".to_owned();
    let drawn = pet::drawing(&settings, true, false);
    assert_eq!(drawn.mode, "static", "reduce owns the mode");
    assert!(drawn.bubbles && drawn.e1 && drawn.e4 && drawn.e6 && drawn.horizon);

    // Every combination of the six switches feeds the same hand and grows the
    // same tuft: presentation values never reach the behaviour.
    let bond = saved(0);
    let mut outcomes = Vec::new();
    for mask in 0..64u32 {
        let mut settings = base.clone();
        settings.reduce = if mask & 32 != 0 { "on" } else { "auto" }.to_owned();
        settings.bubbles = mask & 1 == 0;
        settings.e1 = mask & 2 == 0;
        settings.e4 = mask & 4 == 0;
        settings.e6 = mask & 8 == 0;
        settings.horizon = mask & 16 == 0;
        let presentation = pet::drawing(&settings, true, false);
        let feeding = pet::relate(&bond, Hand::Holding, 40.0, 0.0, 0.0, true, "offer");
        assert_eq!(
            feeding.activity, "feeding",
            "{presentation:?} must not stop the offer"
        );
        let bitten = pet::relate(&bond, feeding.hand, 3.0, 0.0, 0.0, true, "tick");
        assert!(bitten.wrote, "{presentation:?} must not delay the bite");
        assert_eq!(
            bitten.meals, 1,
            "{presentation:?} must not change the meal count"
        );
        outcomes.push((
            feeding,
            bitten,
            pet::grass_after(true, 150.0, 1),
            pet::grass_after(false, 60.0, 1),
        ));
    }
    assert!(
        outcomes[1..].iter().all(|outcome| outcome == &outcomes[0]),
        "presentation must not reach relate or grass_after"
    );
    assert_eq!(outcomes[0].2, 1, "hidden time grows nothing");
    assert_eq!(outcomes[0].3, 2, "visible time grows the second tuft");
}

/// A page is mostly walkable: the text runs are thin, and a tall viewport
/// turns the grid into hundreds of thousands of cells. The open list must stay
/// a heap - the sorted list this replaced needed 103 s on this grid (native
/// debug) and gave up at the step cap, so one measure pass froze the page.
#[test]
fn a_tall_open_page_finds_the_walk_across_its_pocket() {
    let grid = pet::Grid::build(1568.0, 2400.0, &[]);
    let (from, to) = pet::largest_region(&grid).expect("the open page is one pocket");
    let path = pet::astar(&grid, from, to).expect("a path from the first to the last cell");
    assert_eq!(path[0], from);
    assert_eq!(path[path.len() - 1], to);
    assert!(
        path.len() > 500,
        "the walk crosses the page: {}",
        path.len()
    );
    for step in path.windows(2) {
        let (cx, cy) = (step[0] % grid.gw, step[0] / grid.gw);
        let (nx, ny) = (step[1] % grid.gw, step[1] / grid.gw);
        assert!(
            cx.abs_diff(nx) <= 1 && cy.abs_diff(ny) <= 1,
            "steps stay neighbours"
        );
        assert_eq!(grid.walk[step[1]], 1, "every step lands on a walkable cell");
    }
}

/// `cellOf` of `ui/pet.js:253`.
fn cell_of(grid: &pet::Grid, x: f64, y: f64) -> Option<usize> {
    let cx = (x / 4.0).floor();
    let cy = ((y - 1.0) / 4.0).floor();
    if cx < 0.0 || cy < 0.0 || cx >= grid.gw as f64 || cy >= grid.gh as f64 {
        return None;
    }
    Some(cy as usize * grid.gw + cx as usize)
}

/// A tall page whose titlebar and text runs cut the field: the walk between
/// the ends of the biggest pocket burns the 120 000-step cap and `astar`
/// answers `None`. The pose must then come from the pocket itself. Keeping the
/// literal start `(34, 40)` left the pet on a cell the grid marks blocked -
/// inside the titlebar - where `#pet-touch` could neither be fed nor touched.
///
/// `largest_region` answers two cells of one connected pocket, so a walk
/// between them exists; `None` here is the cap, not a missing path.
#[test]
fn a_tall_page_whose_walk_hits_the_step_cap_poses_on_its_pocket() {
    let mut hard = vec![
        // The titlebar, the band the literal start sits in.
        Rect {
            x: 0.0,
            y: 0.0,
            w: 1568.0,
            h: 44.0,
        },
        // One text run of the content area.
        Rect {
            x: 72.0,
            y: 700.0,
            w: 1200.0,
            h: 14.0,
        },
    ];
    for line in 0..40 {
        hard.push(Rect {
            x: 80.0,
            y: 60.0 + line as f64 * 58.0,
            w: 1200.0,
            h: 14.0,
        });
    }
    let grid = pet::Grid::build(1568.0, 2400.0, &hard);
    // The start cell of `PetHost` is under the titlebar, so the pose cannot
    // stay there.
    let start = cell_of(&grid, 34.0, 40.0).expect("the start cell is inside the grid");
    assert_eq!(grid.walk[start], 0, "the titlebar blocks the literal start");
    let (from, to) = pet::largest_region(&grid).expect("the field is one pocket");
    assert!(
        pet::astar(&grid, from, to).is_none(),
        "the walk burns the 120 000-step cap"
    );
    let pose = pet::pose_along(&grid, &[from], 0, 0.0);
    assert_eq!(pose.x, from as f64 % grid.gw as f64 * 4.0 + 2.0);
    assert_ne!((pose.x, pose.y), (34.0, 40.0), "the start pose is gone");
    assert!(
        pose.y - 14.0 >= 44.0,
        "the sprite clears the titlebar: {}",
        pose.y
    );
    assert_eq!(grid.walk[from], 1, "the pose is a walkable cell");
}

/// `#pet-grass` paints the tuft as the hand-made `box-shadow` of
/// `ui/pet.js:127`. The port keeps the list byte for byte; this reads the
/// literal out of the page so a repaint of the art cannot drift.
#[test]
fn the_plant_sprite_is_the_page_literal() {
    let page = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/pet.js"))
        .expect("ui/pet.js is in the repository");
    assert!(
        page.contains(&format!("box-shadow:{};", pet::PLANT_SPRITE)),
        "the plant list is no longer the page's"
    );
    assert!(!pet::PLANT_SPRITE.is_empty());
}
