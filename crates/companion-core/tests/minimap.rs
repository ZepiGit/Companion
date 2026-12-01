//! Golden test for the `minimap` module: every case in
//! `tests/golden/minimap.json` (recorded from the running JS) must be
//! reproduced by the Rust port. JSON cannot carry NaN or Infinity (they
//! stringify to null), so the NaN fail-closed matrix of the JS test suite is
//! re-run here against the Rust port directly.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::minimap::{
    self, Anchor280, Calibration, Geometry, GeometrySource, Hud, Live, MinimapRectOptions, Point,
    Rect, WorldPoint, MAP12_MEASURED_PROFILE, OPGG_ARAM_HEAL_ANCHORS_280,
};
use serde_json::Value;
use std::collections::BTreeMap;

#[test]
fn minimap_reproduces_the_js_golden() {
    let cases = load_golden("minimap");
    // Porting contract (ticket 15): all six geometry functions, both maps,
    // with and without calibration, every dpi factor and viewport.
    assert!(
        cases.len() >= 50,
        "the golden file must record at least 50 cases, has {}",
        cases.len()
    );
    for case in &cases {
        // The minimap golden records through the Date.__minimapOracle bridge;
        // the real function name travels in args[0] (see dispatch below).
        assert_eq!(
            case.function, "Date.__minimapOracle",
            "minimap golden cases record the oracle dispatcher"
        );
        let actual = dispatch(case);
        assert_json_close(&actual, &case.result);
    }
}

/// Maps args[0] to its Rust port. args[0] names the recorded JS function so
/// this file stays readable next to the golden file. New cases extend it.
fn dispatch(case: &common::GoldenCase) -> Value {
    let args = case.args.as_array().expect("args is a JSON array");
    let name = args
        .first()
        .and_then(Value::as_str)
        .expect("args[0] names the recorded function");
    let rest = &args[1..];
    let arg = |i: usize| {
        rest.get(i)
            .unwrap_or_else(|| panic!("case {}: missing arg {i}", case.id))
    };
    match name {
        "MinimapGeometry.minimapRect" => {
            let options: MinimapRectOptions = parse(arg(0));
            serde_json::to_value(minimap::minimap_rect(&options)).unwrap()
        }
        "MinimapGeometry.projectAnchor280" => {
            let (rect, anchor): (Rect, Anchor280) = (parse(arg(0)), parse(arg(1)));
            serde_json::to_value(minimap::project_anchor280(&rect, &anchor)).unwrap()
        }
        "MinimapGeometry.projectWorld" => {
            let (rect, world): (Rect, WorldPoint) = (parse(arg(0)), parse(arg(1)));
            let map_id = arg(2).as_i64().expect("mapId is a number") as i32;
            serde_json::to_value(minimap::project_world(&rect, &world, map_id)).unwrap()
        }
        "MinimapGeometry.layoutKey" => {
            let live: Live = parse(arg(0));
            serde_json::to_value(minimap::layout_key(&live)).unwrap()
        }
        "MinimapGeometry.validReference" => {
            let (entry, live): (Calibration, Live) = (parse(arg(0)), parse(arg(1)));
            serde_json::to_value(minimap::valid_reference(&entry, &live)).unwrap()
        }
        "MinimapGeometry.resolveGeometry" => {
            let live: Live = parse(arg(0));
            let calibrations: BTreeMap<String, Calibration> = parse(arg(1));
            let dpi = arg(2)
                .get("dpi")
                .and_then(Value::as_f64)
                .expect("options carry dpi");
            serde_json::to_value(minimap::resolve_geometry(&live, &calibrations, dpi)).unwrap()
        }
        other => panic!("case {}: no Rust port dispatches {other}", case.id),
    }
}

/// Deserialises one golden argument into its typed form.
fn parse<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).expect("typed argument")
}

// ---- Rust-native fail-closed matrix (NaN/Infinity are not JSON values) ----

fn rect_options(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    flip: bool,
    dpi: f64,
) -> MinimapRectOptions {
    MinimapRectOptions {
        client_rect: Rect {
            x,
            y,
            width: w,
            height: h,
        },
        minimap_scale: scale,
        flip,
        dpi,
    }
}

#[test]
fn minimap_rect_fails_closed_on_nan_and_infinity() {
    let ok = rect_options(0.0, 0.0, 1920.0, 1080.0, 1.0, false, 1.0);
    assert!(
        minimap::minimap_rect(&ok).is_some(),
        "base case stays valid"
    );
    for scale in [f64::NAN, f64::INFINITY, -0.001] {
        assert_eq!(
            minimap::minimap_rect(&rect_options(0.0, 0.0, 1920.0, 1080.0, scale, false, 1.0)),
            None,
            "scale {scale}"
        );
    }
    // scale 100 makes S larger than the client: rejected.
    assert_eq!(
        minimap::minimap_rect(&rect_options(0.0, 0.0, 1920.0, 1080.0, 100.0, false, 1.0)),
        None
    );
    for dpi in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            minimap::minimap_rect(&rect_options(0.0, 0.0, 1920.0, 1080.0, 1.0, false, dpi)),
            None,
            "dpi {dpi}"
        );
    }
    for (x, y, w, h) in [
        (f64::NAN, 0.0, 1920.0, 1080.0),
        (0.0, f64::INFINITY, 1920.0, 1080.0),
        (0.0, 0.0, 0.0, 1080.0),
        (0.0, 0.0, 1920.0, -5.0),
        (0.0, 0.0, 1920.0, f64::NAN),
        (0.0, 0.0, f64::INFINITY, 1080.0),
    ] {
        assert_eq!(
            minimap::minimap_rect(&rect_options(x, y, w, h, 1.0, false, 1.0)),
            None,
            "client {x} {y} {w} {h}"
        );
    }
    // A negative client origin is fine: the client origin on the desktop is
    // never part of the geometry.
    assert!(minimap::minimap_rect(&rect_options(
        -5000.0, -5000.0, 1920.0, 1080.0, 1.0, false, 1.0
    ))
    .is_some());
    // A taller-than-wide client cannot host the square.
    assert_eq!(
        minimap::minimap_rect(&rect_options(0.0, 0.0, 200.0, 1080.0, 1.0, false, 1.0)),
        None
    );
}

#[test]
fn dpi_overflow_fails_closed_like_number_min_value() {
    // Number.MIN_VALUE (5e-324) is greater than 0 and finite, but physical /
    // dpi overflows to Infinity, so the css result fails closed.
    let tiny = f64::from_bits(1);
    assert!(tiny > 0.0 && tiny.is_finite());
    for flip in [false, true] {
        assert_eq!(
            minimap::minimap_rect(&rect_options(0.0, 0.0, 1920.0, 1080.0, 1.0, flip, tiny)),
            None,
            "minimapRect flip {flip}"
        );
    }
    let empty = BTreeMap::new();
    assert!(minimap::resolve_geometry(&live12(), &empty, 1.0).is_some());
    assert_eq!(
        minimap::resolve_geometry(&live12(), &empty, tiny),
        None,
        "measured profile"
    );
    assert!(minimap::resolve_geometry(&live11(), &empty, 1.0).is_some());
    assert_eq!(
        minimap::resolve_geometry(&live11(), &empty, tiny),
        None,
        "formula"
    );
}

#[test]
fn project_anchor280_fails_closed_on_bad_bounds_and_nan() {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 280.0,
        height: 280.0,
    };
    let anchor = Anchor280 {
        left: 21.0,
        top: 202.0,
        width: 24.0,
    };
    assert!(minimap::project_anchor280(&rect, &anchor).is_some());
    for a in [
        Anchor280 {
            left: -1.0,
            top: 0.0,
            width: 24.0,
        },
        Anchor280 {
            left: 0.0,
            top: -1.0,
            width: 24.0,
        },
        Anchor280 {
            left: 0.0,
            top: 0.0,
            width: 0.0,
        },
        Anchor280 {
            left: 0.0,
            top: 0.0,
            width: -1.0,
        },
        Anchor280 {
            left: 257.0,
            top: 0.0,
            width: 24.0,
        },
        Anchor280 {
            left: 0.0,
            top: 281.0,
            width: 24.0,
        },
        Anchor280 {
            left: f64::NAN,
            top: 0.0,
            width: 24.0,
        },
        Anchor280 {
            left: 0.0,
            top: f64::INFINITY,
            width: 24.0,
        },
    ] {
        assert_eq!(minimap::project_anchor280(&rect, &a), None, "anchor {a:?}");
    }
    for r in [
        Rect {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 280.0,
        },
        Rect {
            x: 0.0,
            y: 0.0,
            width: 280.0,
            height: -1.0,
        },
        Rect {
            x: f64::NAN,
            y: 0.0,
            width: 280.0,
            height: 280.0,
        },
        Rect {
            x: 0.0,
            y: 0.0,
            width: f64::INFINITY,
            height: 280.0,
        },
    ] {
        assert_eq!(minimap::project_anchor280(&r, &anchor), None, "rect {r:?}");
    }
    // A huge rect overflows the result: fail closed instead of Infinity.
    let huge = Rect {
        x: 1.7e308,
        y: 0.0,
        width: 1.7e308,
        height: 280.0,
    };
    let edge = Anchor280 {
        left: 256.0,
        top: 0.0,
        width: 24.0,
    };
    assert_eq!(minimap::project_anchor280(&huge, &edge), None);
}

#[test]
fn project_world_fails_closed_outside_the_world_area() {
    let rect = Rect {
        x: 1640.0,
        y: 800.0,
        width: 280.0,
        height: 280.0,
    };
    assert!(minimap::project_world(&rect, &WorldPoint { x: 0.0, z: 14850.0 }, 11).is_some());
    for w in [
        WorldPoint { x: -0.001, z: 0.0 },
        WorldPoint { x: 0.0, z: -0.001 },
        WorldPoint {
            x: 14850.001,
            z: 0.0,
        },
        WorldPoint {
            x: 0.0,
            z: 14850.001,
        },
        WorldPoint {
            x: f64::NAN,
            z: 0.0,
        },
        WorldPoint {
            x: 0.0,
            z: f64::INFINITY,
        },
    ] {
        assert_eq!(minimap::project_world(&rect, &w, 11), None, "world {w:?}");
    }
    // A huge rect overflows the result: fail closed instead of Infinity.
    let huge = Rect {
        x: 1.7e308,
        y: 0.0,
        width: 1.7e308,
        height: 1.0,
    };
    assert_eq!(
        minimap::project_world(&huge, &WorldPoint { x: 14850.0, z: 0.0 }, 11),
        None
    );
}

#[test]
fn layout_key_rejects_and_formats_exactly() {
    assert_eq!(
        minimap::layout_key(&live12()).as_deref(),
        Some("12:Default:2560:1440:1470:550:0")
    );
    assert_eq!(
        minimap::layout_key(&live11()).as_deref(),
        Some("11:Default:1920:1080:1000:550:0")
    );
    // Moving the window keeps the key: origin and dpi are not part of it.
    let moved = live12_client(Rect {
        x: -1920.0,
        y: 77.0,
        width: 2560.0,
        height: 1440.0,
    });
    assert_eq!(
        minimap::layout_key(&moved).as_deref(),
        Some("12:Default:2560:1440:1470:550:0")
    );
    // Sensitive to everything else: flip, scale milli, global scale, terrain.
    assert_eq!(
        minimap::layout_key(&live12_flip()).as_deref(),
        Some("12:Default:2560:1440:1470:550:1")
    );
    assert_eq!(
        minimap::layout_key(&live12_scale_milli(1471)).as_deref(),
        Some("12:Default:2560:1440:1471:550:0")
    );
    let mut other_global = live12();
    other_global.hud.as_mut().unwrap().global_scale_milli = Some(551);
    assert_eq!(
        minimap::layout_key(&other_global).as_deref(),
        Some("12:Default:2560:1440:1470:551:0")
    );
    // Fail closed: too small client, scale 0, missing terrain, hud or rect,
    // NaN in the client rect, other maps.
    assert_eq!(
        minimap::layout_key(&live11_client(Rect {
            x: 0.0,
            y: 0.0,
            width: 639.0,
            height: 1080.0
        })),
        None
    );
    assert_eq!(
        minimap::layout_key(&live11_client(Rect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 479.0
        })),
        None
    );
    let mut zero_scale = live11();
    zero_scale.hud.as_mut().unwrap().minimap_scale_milli = Some(0);
    assert_eq!(minimap::layout_key(&zero_scale), None);
    let mut zero_global = live11();
    zero_global.hud.as_mut().unwrap().global_scale_milli = Some(0);
    assert_eq!(minimap::layout_key(&zero_global), None);
    // Number.isInteger on the milli fields is carried by the i64 types; a
    // milli value of 0 must still be rejected at run time (checked above).
    let no_terrain = Live {
        map_terrain: None,
        ..live11()
    };
    assert_eq!(minimap::layout_key(&no_terrain), None);
    let no_hud = Live {
        hud: None,
        ..live11()
    };
    assert_eq!(minimap::layout_key(&no_hud), None);
    let mut no_client = live11();
    no_client.hud.as_mut().unwrap().game_client_rect_px = None;
    assert_eq!(minimap::layout_key(&no_client), None);
    assert_eq!(
        minimap::layout_key(&live11_client(Rect {
            x: f64::NAN,
            y: 0.0,
            width: 2560.0,
            height: 1440.0
        })),
        None
    );
    assert_eq!(
        minimap::layout_key(&Live {
            map_id: 14,
            ..live11()
        }),
        None
    );
    assert_eq!(
        minimap::layout_key(&Live {
            map_id: 13,
            ..live12()
        }),
        None
    );
}

#[test]
fn valid_reference_bounds_match_the_js_contract() {
    let live = live12();
    let entry = |rect: Rect| Calibration {
        rect,
        anchors: BTreeMap::new(),
    };
    let r = |x: f64, y: f64, w: f64, h: f64| Rect {
        x,
        y,
        width: w,
        height: h,
    };
    // 64 and 1200 are valid, 63 and 1201 are not.
    assert!(minimap::valid_reference(&entry(r(0.0, 0.0, 64.0, 64.0)), &live).is_some());
    assert!(minimap::valid_reference(&entry(r(0.0, 0.0, 1200.0, 1200.0)), &live).is_some());
    assert!(minimap::valid_reference(&entry(r(1360.0, 240.0, 1200.0, 1200.0)), &live).is_some());
    for bad in [
        r(0.0, 0.0, 63.0, 64.0),
        r(0.0, 0.0, 64.0, 63.0),
        r(0.0, 0.0, 1201.0, 64.0),
        r(0.0, 0.0, 64.0, 1201.0),
        r(-1.0, 0.0, 64.0, 64.0),
        r(0.0, -1.0, 64.0, 64.0),
        // Outside the 2560x1440 client.
        r(2497.0, 0.0, 64.0, 64.0),
        r(0.0, 1377.0, 64.0, 64.0),
        r(f64::NAN, 0.0, 64.0, 64.0),
        r(0.0, 0.0, f64::INFINITY, 100.0),
    ] {
        assert_eq!(
            minimap::valid_reference(&entry(bad), &live),
            None,
            "rect {bad:?}"
        );
    }
    // A client without a rect drops every reference.
    let mut no_client = live12();
    no_client.hud.as_mut().unwrap().game_client_rect_px = None;
    assert_eq!(
        minimap::valid_reference(&entry(r(0.0, 0.0, 200.0, 200.0)), &no_client),
        None
    );
    // Invalid anchors drop individually, 0 and 1 stay.
    let anchors: BTreeMap<String, Point> = [
        ("keep", Point { x: 0.0, y: 1.0 }),
        ("high", Point { x: 1.01, y: 0.5 }),
        ("low", Point { x: 0.5, y: -0.01 }),
        (
            "nan",
            Point {
                x: f64::NAN,
                y: 0.0,
            },
        ),
    ]
    .into_iter()
    .map(|(id, p)| (id.to_string(), p))
    .collect();
    let got = minimap::valid_reference(
        &Calibration {
            rect: r(100.0, 100.0, 200.0, 200.0),
            anchors,
        },
        &live,
    )
    .unwrap();
    assert_eq!(got.anchors.len(), 1, "only the valid anchor stays");
    assert_eq!(got.anchors["keep"], Point { x: 0.0, y: 1.0 });
}

#[test]
fn resolve_geometry_priority_and_fail_closed_branches() {
    let empty = BTreeMap::new();
    // Formula on map 11.
    let formula = minimap::resolve_geometry(&live11(), &empty, 1.0).expect("formula applies");
    assert_eq!(formula.source, GeometrySource::Formula);
    assert_eq!(
        formula.key.as_deref(),
        Some("11:Default:1920:1080:1000:550:0")
    );
    assert_eq!(
        formula.physical,
        Rect {
            x: 1640.0,
            y: 800.0,
            width: 280.0,
            height: 280.0
        }
    );
    assert!(formula.anchors.is_empty(), "the formula grants no anchors");
    // Flip docks left.
    let flipped = minimap::resolve_geometry(&live11_flip(), &empty, 1.0).unwrap();
    assert_eq!(
        flipped.physical,
        Rect {
            x: 0.0,
            y: 800.0,
            width: 280.0,
            height: 280.0
        }
    );
    // Measured profile on map 12 with its six anchors.
    let measured = minimap::resolve_geometry(&live12(), &empty, 1.0).expect("measured profile");
    assert_eq!(measured.source, GeometrySource::Measured);
    assert_eq!(measured.key.as_deref(), Some(MAP12_MEASURED_PROFILE.key));
    assert_eq!(
        measured.physical,
        Rect {
            x: 2164.0,
            y: 1042.0,
            width: 381.0,
            height: 383.0
        }
    );
    assert_eq!(measured.anchors.len(), 6);
    let heal1 = measured.anchors["heal:1"];
    assert!((heal1.x - 142.0 / 381.0).abs() <= 1e-9);
    let point = |g: &Geometry, id: &str| Point {
        x: g.physical.x + g.anchors[id].x * g.physical.width,
        y: g.physical.y + g.anchors[id].y * g.physical.height,
    };
    assert!((point(&measured, "heal:2").x - 2339.0).abs() <= 1e-9);
    assert!((point(&measured, "heal:2").y - 1267.5).abs() <= 1e-9);
    assert!((point(&measured, "inhib:T1:C").x - 2256.0).abs() <= 1e-9);
    // User profile wins over the measured profile.
    let entry = Calibration {
        rect: Rect {
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 200.0,
        },
        anchors: BTreeMap::from([("heal:1".to_string(), Point { x: 0.25, y: 0.75 })]),
    };
    let with_user = BTreeMap::from([(MAP12_MEASURED_PROFILE.key.to_string(), entry.clone())]);
    let user = minimap::resolve_geometry(&live12(), &with_user, 1.0).unwrap();
    assert_eq!(user.source, GeometrySource::User);
    assert_eq!(user.physical, entry.rect);
    // Moving the window keeps the measured profile (origin is not in the key).
    let moved = live12_client(Rect {
        x: -2560.0,
        y: 30.0,
        width: 2560.0,
        height: 1440.0,
    });
    assert_eq!(
        minimap::resolve_geometry(&moved, &empty, 1.0)
            .unwrap()
            .source,
        GeometrySource::Measured
    );
    // A changed context never transfers the profile.
    for other in [
        live12_flip(),
        live12_scale_milli(1000),
        live12_terrain("Other"),
    ] {
        assert_eq!(
            minimap::resolve_geometry(&other, &empty, 1.0),
            None,
            "no profile transfer"
        );
    }
    // Map 11 keeps the formula alive without a key; map 12 does not.
    let mut no_global = live11();
    no_global.hud.as_mut().unwrap().global_scale_milli = None;
    let no_key = minimap::resolve_geometry(&no_global, &empty, 1.0).unwrap();
    assert_eq!(no_key.source, GeometrySource::Formula);
    assert_eq!(no_key.key, None);
    assert_eq!(
        no_key.physical,
        Rect {
            x: 1640.0,
            y: 800.0,
            width: 280.0,
            height: 280.0
        }
    );
    let mut no_global12 = live12();
    no_global12.hud.as_mut().unwrap().global_scale_milli = None;
    assert_eq!(minimap::resolve_geometry(&no_global12, &empty, 1.0), None);
    // A user profile without a key cannot be selected either.
    let ghost = BTreeMap::from([(
        "11:Default:1920:1080:1000:null:0".to_string(),
        entry.clone(),
    )]);
    assert_eq!(
        minimap::resolve_geometry(&no_global, &ghost, 1.0)
            .unwrap()
            .source,
        GeometrySource::Formula
    );
    // minimapScaleMilli 0: formula applies, key stays empty (already golden).
    let mut zero_scale = live11();
    zero_scale.hud.as_mut().unwrap().minimap_scale_milli = Some(0);
    let zero = minimap::resolve_geometry(&zero_scale, &empty, 1.0).unwrap();
    assert_eq!(zero.source, GeometrySource::Formula);
    assert_eq!(
        zero.physical,
        Rect {
            x: 1710.0,
            y: 870.0,
            width: 210.0,
            height: 210.0
        }
    );
    // Fail-closed dpi on every branch.
    for dpi in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            minimap::resolve_geometry(&live11(), &empty, dpi),
            None,
            "formula dpi {dpi}"
        );
        assert_eq!(
            minimap::resolve_geometry(&live12(), &empty, dpi),
            None,
            "measured dpi {dpi}"
        );
        assert_eq!(
            minimap::resolve_geometry(&live12(), &with_user, dpi),
            None,
            "user dpi {dpi}"
        );
    }
    // Other maps and missing hud or negative milli: no formula fallback.
    assert_eq!(
        minimap::resolve_geometry(
            &Live {
                map_id: 14,
                ..live11()
            },
            &empty,
            1.0
        ),
        None
    );
    assert_eq!(
        minimap::resolve_geometry(
            &Live {
                hud: None,
                ..live11()
            },
            &empty,
            1.0
        ),
        None
    );
    let mut negative = live11();
    negative.hud.as_mut().unwrap().minimap_scale_milli = Some(-1);
    assert_eq!(minimap::resolve_geometry(&negative, &empty, 1.0), None);
}

#[test]
fn reference_tables_keep_the_raw_js_values() {
    // Raw inhibitor label boxes: left/top preserved, width 24 each.
    let raw = [
        ("ORDER:top", 21.0, 202.0),
        ("ORDER:mid", 56.0, 207.0),
        ("ORDER:bot", 61.0, 240.0),
        ("CHAOS:top", 196.0, 26.0),
        ("CHAOS:mid", 202.0, 61.0),
        ("CHAOS:bot", 236.0, 66.0),
    ];
    assert_eq!(minimap::INHIBITOR_ANCHORS_280.len(), raw.len());
    for (id, left, top) in raw {
        let a = minimap::INHIBITOR_ANCHORS_280
            .iter()
            .find(|(k, _)| *k == id)
            .unwrap()
            .1;
        assert_eq!((a.left, a.top, a.width), (left, top, 24.0), "{id}");
    }
    // Raw ARAM heal reference: only left and bottom, no invented fields.
    assert_eq!(OPGG_ARAM_HEAL_ANCHORS_280.len(), 4);
    let blue_front = OPGG_ARAM_HEAL_ANCHORS_280[0];
    assert_eq!(
        (blue_front.0, blue_front.1.left, blue_front.1.bottom),
        ("blue:front", 118.0, 97.0)
    );
    // World area: map 11 only, 14850 surface, no entry for map 12.
    assert_eq!(minimap::world_size(11), Some(minimap::MAP11_WORLD_SIZE));
    assert_eq!(minimap::MAP11_WORLD_SIZE.x, 14850.0);
    assert_eq!(minimap::MAP11_WORLD_SIZE.z, 14850.0);
    assert_eq!(minimap::world_size(12), None);
    assert_eq!(minimap::world_size(14), None);
}

// ---- helpers mirroring the JS test's live() factories ----

fn live_from(map_id: i32, hud: Hud, terrain: &str) -> Live {
    Live {
        map_id,
        map_terrain: Some(terrain.to_string()),
        hud: Some(hud),
    }
}

fn live11() -> Live {
    live_from(
        11,
        Hud {
            game_client_rect_px: Some(Rect {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            }),
            flip_minimap: false,
            minimap_scale_milli: Some(1000),
            global_scale_milli: Some(550),
        },
        "Default",
    )
}

fn live11_client(client: Rect) -> Live {
    let mut l = live11();
    l.hud.as_mut().unwrap().game_client_rect_px = Some(client);
    l
}

fn live11_flip() -> Live {
    let mut l = live11();
    l.hud.as_mut().unwrap().flip_minimap = true;
    l
}

fn live12() -> Live {
    live_from(
        12,
        Hud {
            game_client_rect_px: Some(Rect {
                x: 0.0,
                y: 0.0,
                width: 2560.0,
                height: 1440.0,
            }),
            flip_minimap: false,
            minimap_scale_milli: Some(1470),
            global_scale_milli: Some(550),
        },
        "Default",
    )
}

fn live12_client(client: Rect) -> Live {
    let mut l = live12();
    l.hud.as_mut().unwrap().game_client_rect_px = Some(client);
    l
}

fn live12_flip() -> Live {
    let mut l = live12();
    l.hud.as_mut().unwrap().flip_minimap = true;
    l
}

fn live12_scale_milli(milli: i64) -> Live {
    let mut l = live12();
    l.hud.as_mut().unwrap().minimap_scale_milli = Some(milli);
    l
}

fn live12_terrain(terrain: &str) -> Live {
    Live {
        map_terrain: Some(terrain.to_string()),
        ..live12()
    }
}
