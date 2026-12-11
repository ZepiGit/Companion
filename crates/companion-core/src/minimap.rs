//! Minimap geometry from the `MinimapGeometry` global
//! (`ui/minimap-geometry.js`).
//!
//! Pure rectangle and anchor math with no I/O, no clock and no network.
//! Coordinate spaces (kept apart, never mixed):
//! - "physical": game client pixels, origin at the top-left corner of the game
//!   client. The client origin on the desktop is never added here.
//! - "css": physical / dpi (the overlay CSS scale factor, not a 96 or 144
//!   value). DPI is applied exactly once, here, and never again in a consumer.
//! - Normalised anchors in 0..1 refer to their rect and are not mirrored (a
//!   flip moves the rect only, never the anchors).
//!
//! All arithmetic runs in f64 in the same order as the JS original so the
//! golden numbers in `tests/golden/minimap.json` hit exactly. Everything is
//! fail closed: invalid input yields `None`, never a best guess.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A rect `{x, y, width, height}` in physical or css pixels.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    /// ui/minimap-geometry.js `validRect`: finite numbers, positive sides.
    fn is_valid(&self) -> bool {
        all_finite(&[self.x, self.y, self.width, self.height])
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// A point in a rect (css or physical pixels) or a normalised anchor.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A world position in world units (x east, z south on Summoner's Rift).
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorldPoint {
    pub x: f64,
    pub z: f64,
}

/// The minimap world area in world units for one map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldSize {
    pub x: f64,
    pub z: f64,
}

/// Map11 only: the Riot locators and the default MapSkin from the public
/// CommunityDragon 16.20 dataset. No world area is documented for Map12 (only
/// measured image anchors), so there is no entry for it.
pub const MAP11_WORLD_SIZE: WorldSize = WorldSize {
    x: 14850.0,
    z: 14850.0,
};

/// ui/minimap-geometry.js `WORLD_SIZE_BY_MAP`, ported as a total function:
/// unknown map ids (including 12) have no world area.
#[cfg(any(test, feature = "test-support"))]
pub fn world_size(map_id: i32) -> Option<WorldSize> {
    match map_id {
        11 => Some(MAP11_WORLD_SIZE),
        _ => None,
    }
}

/// A raw 280-px reference anchor: left/top of the text box plus its width.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Anchor280 {
    pub left: f64,
    pub top: f64,
    pub width: f64,
}

/// OP.GG 280-px text-label reference for the six inhibitor timer labels on
/// Summoner's Rift (Map11) — raw left/top positions of the labels in a
/// 280x280 container, width 24 (`.timer`, centred horizontally; text centre
/// = left + 12). Not measured world or building centres. No Map12 fallback.
pub const INHIBITOR_ANCHORS_280: &[(&str, Anchor280)] = &[
    (
        "ORDER:top",
        Anchor280 {
            left: 21.0,
            top: 202.0,
            width: 24.0,
        },
    ),
    (
        "ORDER:mid",
        Anchor280 {
            left: 56.0,
            top: 207.0,
            width: 24.0,
        },
    ),
    (
        "ORDER:bot",
        Anchor280 {
            left: 61.0,
            top: 240.0,
            width: 24.0,
        },
    ),
    (
        "CHAOS:top",
        Anchor280 {
            left: 196.0,
            top: 26.0,
            width: 24.0,
        },
    ),
    (
        "CHAOS:mid",
        Anchor280 {
            left: 202.0,
            top: 61.0,
            width: 24.0,
        },
    ),
    (
        "CHAOS:bot",
        Anchor280 {
            left: 236.0,
            top: 66.0,
            width: 24.0,
        },
    ),
];

/// OP.GG origin table for the ARAM heal relic timers (Map12): left/bottom of a
/// variable timer box, height and the mapping to Companion heal IDs are not
/// documented. Raw reference data only — deliberately no conversion and no
/// automatic use (the JS comment forbids feeding it to `projectAnchor280`).
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OpggHealAnchor {
    pub left: f64,
    pub bottom: f64,
}

// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub const OPGG_ARAM_HEAL_ANCHORS_280: &[(&str, OpggHealAnchor)] = &[
    (
        "blue:front",
        OpggHealAnchor {
            left: 118.0,
            bottom: 97.0,
        },
    ),
    (
        "blue:back",
        OpggHealAnchor {
            left: 96.0,
            bottom: 72.0,
        },
    ),
    (
        "red:front",
        OpggHealAnchor {
            left: 152.0,
            bottom: 129.0,
        },
    ),
    (
        "red:back",
        OpggHealAnchor {
            left: 177.0,
            bottom: 151.0,
        },
    ),
];

/// Companion's existing Map12 measurement (minimap-timers.js:125-133, from
/// b25-game.png and b25-reroll-proof.png). Applies only to this Map12 /
/// default / HUD profile (2560x1440, MinimapScale 1.47, GlobalScale 0.55,
/// right side). The rect is client-local, physical and deliberately not
/// square; the anchors are point centres normalised to that rect. heal:1..4
/// are not mapped to blue/red/front/back (still open in ist-aram-heal.md).
const fn at(a: f64, b: f64) -> Point {
    Point {
        x: (a - 44.0) / 381.0,
        y: (b - 42.0) / 383.0,
    }
}

/// The exactly measured Map12 profile, unlocked by its layout key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredProfile {
    pub key: &'static str,
    pub rect: Rect,
    pub anchors: &'static [(&'static str, Point)],
}

pub const MAP12_MEASURED_PROFILE: MeasuredProfile = MeasuredProfile {
    key: "12:Default:2560:1440:1470:550:0",
    rect: Rect {
        x: 2164.0,
        y: 1042.0,
        width: 381.0,
        height: 383.0,
    },
    anchors: &[
        ("inhib:T1:C", at(136.0, 326.0)),
        ("inhib:T2:C", at(330.0, 138.0)),
        ("heal:1", at(186.0, 304.0)),
        ("heal:2", at(219.0, 267.5)),
        ("heal:3", at(268.0, 219.0)),
        ("heal:4", at(306.0, 187.0)),
    ],
};

/// One `minimapCalibration_v1` entry: a user-measured rect in client-local
/// physical pixels plus anchors normalised to that rect. The JSON form is the
/// storage contract and must not change.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Calibration {
    pub rect: Rect,
    #[serde(default)]
    pub anchors: BTreeMap<String, Point>,
}

/// The live HUD slice the geometry reads. Extra HUD fields the feed carries
/// are ignored by the serde model, mirroring the JS property reads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub map_id: i32,
    pub map_terrain: Option<String>,
    pub hud: Option<Hud>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hud {
    pub game_client_rect_px: Option<Rect>,
    pub flip_minimap: bool,
    /// Whole milli-units; `Number.isInteger` in the JS is the i64 type here.
    pub minimap_scale_milli: Option<i64>,
    /// Stays in the layout key but never enters the geometry.
    pub global_scale_milli: Option<i64>,
}

/// The single options object of `minimapRect` (client-local physical pixels).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MinimapRectOptions {
    pub client_rect: Rect,
    pub minimap_scale: f64,
    pub flip: bool,
    pub dpi: f64,
}

/// Physical and css result of `minimapRect`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RectPair {
    pub physical: Rect,
    pub css: Rect,
}

/// A 280-px reference anchor projected into one rect; the unit follows the
/// rect. `top` stays the top edge of the text box.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Projected280 {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub center_x: f64,
}

/// Where a resolved geometry came from. The JS literals are `user`,
/// `measured` and `formula`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GeometrySource {
    User,
    Measured,
    Formula,
}

/// The resolved geometry: rects in both spaces plus the anchor table that
/// applies to the `physical` rect (normalised 0..1, not mirrored).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    /// The layout key of the live view; `None` when the live data cannot
    /// form one (then no user profile and no measured profile can apply).
    pub key: Option<String>,
    pub source: GeometrySource,
    pub physical: Rect,
    pub css: Rect,
    pub anchors: BTreeMap<String, Point>,
}

fn all_finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite())
}

/// css = physical / dpi, applied exactly once. A non-finite result fails
/// closed (the JS dpi-overflow case: Number.MIN_VALUE divides to Infinity).
fn divide_rect(rect: &Rect, dpi: f64) -> Option<Rect> {
    let out = Rect {
        x: rect.x / dpi,
        y: rect.y / dpi,
        width: rect.width / dpi,
        height: rect.height / dpi,
    };
    all_finite(&[out.x, out.y, out.width, out.height]).then_some(out)
}

/// ui/minimap-geometry.js `minimapRect`: the OP.GG formula as a standalone
/// reference rect — `S = (M/6 + 1/2) * (7/18) * H`; right: x = W-S, left
/// (flip): x = 0; y = H-S. GlobalScale is deliberately absent (OP.GG does
/// not pass it). No rounding: algebraic geometry, not a measured minimap.
/// The operation order mirrors the JS so the golden numbers hit exactly.
pub fn minimap_rect(options: &MinimapRectOptions) -> Option<RectPair> {
    if !options.client_rect.is_valid() {
        return None;
    }
    if !options.minimap_scale.is_finite() || options.minimap_scale < 0.0 {
        return None;
    }
    if !options.dpi.is_finite() || options.dpi <= 0.0 {
        return None;
    }
    let w = options.client_rect.width;
    let h = options.client_rect.height;
    let s = (options.minimap_scale / 6.0 + 1.0 / 2.0) * (7.0 / 18.0) * h;
    // The square must fit the client: wider than tall is fine, taller or
    // narrower is not.
    if !s.is_finite() || s <= 0.0 || s > w || s > h {
        return None;
    }
    let physical = Rect {
        x: if options.flip { 0.0 } else { w - s },
        y: h - s,
        width: s,
        height: s,
    };
    let css = divide_rect(&physical, options.dpi)?;
    Some(RectPair { physical, css })
}

/// Projects a 280-px reference anchor into a single rect (physical or css;
/// the unit of the result follows the rect). X and Y scale separately because
/// the existing 381x383 profile is not square.
pub fn project_anchor280(rect: &Rect, anchor: &Anchor280) -> Option<Projected280> {
    if !rect.is_valid() {
        return None;
    }
    let (left, top, width) = (anchor.left, anchor.top, anchor.width);
    if !all_finite(&[left, top, width])
        || left < 0.0
        || top < 0.0
        || width <= 0.0
        || left + width > 280.0
        || top > 280.0
    {
        return None;
    }
    let sx = rect.width / 280.0;
    let sy = rect.height / 280.0;
    let out = Projected280 {
        left: rect.x + left * sx,
        top: rect.y + top * sy,
        width: width * sx,
        center_x: rect.x + (left + width / 2.0) * sx,
    };
    all_finite(&[out.left, out.top, out.width, out.center_x]).then_some(out)
}

/// World point (world units) to a point in the rect. Map11 only. No flip
/// (the flip is already in the rect) and no clamping: points outside the
/// world area give `None`.
#[cfg(any(test, feature = "test-support"))]
pub fn project_world(rect: &Rect, world: &WorldPoint, map_id: i32) -> Option<Point> {
    let size = world_size(map_id)?;
    if !rect.is_valid() {
        return None;
    }
    if !all_finite(&[world.x, world.z])
        || world.x < 0.0
        || world.x > size.x
        || world.z < 0.0
        || world.z > size.z
    {
        return None;
    }
    let u = world.x / size.x;
    let v = 1.0 - world.z / size.z;
    let out = Point {
        x: rect.x + u * rect.width,
        y: rect.y + v * rect.height,
    };
    all_finite(&[out.x, out.y]).then_some(out)
}

/// ui/minimap-geometry.js `layoutKey`, unchanged from minimap-timers.js.
/// Client origin and DPI are deliberately not part of the key (moving the
/// window must not lose a profile). GlobalScale stays in the key but never
/// enters the geometry. f64 `Display` matches JS `String()` for the practical
/// client-size domain (integral sizes print without a fraction).
pub fn layout_key(live: &Live) -> Option<String> {
    if live.map_id != 11 && live.map_id != 12 {
        return None;
    }
    let hud = live.hud.as_ref()?;
    let r = hud.game_client_rect_px.as_ref()?;
    if !all_finite(&[r.x, r.y, r.width, r.height]) || r.width < 640.0 || r.height < 480.0 {
        return None;
    }
    let minimap_scale_milli = hud.minimap_scale_milli?;
    if minimap_scale_milli <= 0 {
        return None;
    }
    let global_scale_milli = hud.global_scale_milli?;
    if global_scale_milli <= 0 {
        return None;
    }
    let terrain = live.map_terrain.as_ref()?;
    Some(format!(
        "{}:{}:{}:{}:{}:{}:{}",
        live.map_id,
        terrain,
        r.width,
        r.height,
        minimap_scale_milli,
        global_scale_milli,
        u8::from(hud.flip_minimap)
    ))
}

/// Checks the user calibration (minimap-timers.js:112-120). An invalid rect
/// drops the whole reference; invalid anchors drop individually.
pub fn valid_reference(entry: &Calibration, live: &Live) -> Option<Calibration> {
    let client = live.hud.as_ref()?.game_client_rect_px.as_ref()?;
    let r = &entry.rect;
    if !all_finite(&[r.x, r.y, r.width, r.height, client.width, client.height])
        || r.x < 0.0
        || r.y < 0.0
        || r.width < 64.0
        || r.height < 64.0
        || r.width > 1200.0
        || r.height > 1200.0
        || r.x + r.width > client.width
        || r.y + r.height > client.height
    {
        return None;
    }
    // Normalised 0 and 1 are valid; anything non-finite or outside drops.
    let anchors = entry
        .anchors
        .iter()
        .filter(|(_, p)| {
            all_finite(&[p.x, p.y]) && (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y)
        })
        .map(|(id, p)| (id.clone(), *p))
        .collect();
    Some(Calibration { rect: *r, anchors })
}

fn geometry_from(
    key: Option<String>,
    source: GeometrySource,
    reference: Calibration,
    dpi: f64,
) -> Option<Geometry> {
    let css = divide_rect(&reference.rect, dpi)?;
    Some(Geometry {
        key,
        source,
        physical: reference.rect,
        css,
        anchors: reference.anchors,
    })
}

/// Order: user profile > exactly measured Map12 profile > automatic formula
/// (Map11 only) > `None`. An existing but invalid user entry blocks every
/// fallback. The formula needs no profile key and no user confirmation; its
/// `key` may still be `None` when the live data cannot form one.
pub fn resolve_geometry(
    live: &Live,
    calibrations: &BTreeMap<String, Calibration>,
    dpi: f64,
) -> Option<Geometry> {
    if !dpi.is_finite() || dpi <= 0.0 {
        return None;
    }
    if live.map_id != 11 && live.map_id != 12 {
        return None;
    }
    let key = layout_key(live);
    if let Some(key) = key.clone() {
        if let Some(entry) = calibrations.get(&key) {
            let reference = valid_reference(entry, live)?;
            return geometry_from(Some(key), GeometrySource::User, reference, dpi);
        }
        if key == MAP12_MEASURED_PROFILE.key {
            let anchors: BTreeMap<String, Point> = MAP12_MEASURED_PROFILE
                .anchors
                .iter()
                .map(|(id, p)| ((*id).to_string(), *p))
                .collect();
            return geometry_from(
                Some(key),
                GeometrySource::Measured,
                Calibration {
                    rect: MAP12_MEASURED_PROFILE.rect,
                    anchors,
                },
                dpi,
            );
        }
    }
    if live.map_id != 11 {
        return None;
    }
    let hud = live.hud.as_ref()?;
    let client = hud.game_client_rect_px.as_ref()?;
    if !client.is_valid() {
        return None;
    }
    let minimap_scale_milli = hud.minimap_scale_milli?;
    if minimap_scale_milli < 0 {
        return None;
    }
    let rect = minimap_rect(&MinimapRectOptions {
        client_rect: *client,
        minimap_scale: minimap_scale_milli as f64 / 1000.0,
        flip: hud.flip_minimap,
        dpi,
    })?;
    Some(Geometry {
        key,
        source: GeometrySource::Formula,
        physical: rect.physical,
        css: rect.css,
        anchors: BTreeMap::new(),
    })
}
