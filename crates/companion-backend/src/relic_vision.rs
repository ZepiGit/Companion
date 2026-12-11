//! Pure Map12 geometry and local BGRA detection. No capture, file, process data,
//! or network access. Working areas and ring centers stay in memory.
use crate::augment_vision::Rect;
use serde_json::Value;
use std::f64::consts::PI;

pub(crate) const RELIC_IDS: [&str; 4] = ["heal:1", "heal:2", "heal:3", "heal:4"];

pub(crate) use companion_core::minimap::Point;
pub(crate) use companion_core::minimap::Rect as FloatRect;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RelicGeometry {
    pub layout_key: String,
    /// Part of the geometry's identity through `PartialEq`: the tracker resets
    /// its binding when the source changes, even if the numbers are equal.
    pub source: GeometrySource,
    pub rect: FloatRect,
    pub anchors: [Option<Point>; 4],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GeometrySource {
    User,
    Measured,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Observation {
    Present,
    Absent,
    Unknown,
}

fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}
fn positive_integer(value: &Value) -> Option<f64> {
    finite(value).filter(|number| *number > 0.0 && number.fract() == 0.0)
}
struct LayoutNumber(f64);
impl std::fmt::Display for LayoutNumber {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // JS Array.join switches to exponent notation with a plus sign from 1e21 on.
        // Normal physical HUD values stay decimal, and integers print without .0.
        if self.0 < 1e21 {
            write!(formatter, "{}", self.0)
        } else {
            let exponential = format!("{:e}", self.0);
            let (mantissa, exponent) = exponential.split_once('e').ok_or(std::fmt::Error)?;
            write!(formatter, "{mantissa}e+{exponent}")
        }
    }
}
fn valid_anchor(point: Point) -> bool {
    point.x.is_finite()
        && point.y.is_finite()
        && (0.0..=1.0).contains(&point.x)
        && (0.0..=1.0).contains(&point.y)
}
fn point(value: &Value) -> Option<Point> {
    let point = Point {
        x: finite(&value["x"])?,
        y: finite(&value["y"])?,
    };
    valid_anchor(point).then_some(point)
}
fn valid_rect(rect: FloatRect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|v| v.is_finite())
        && rect.x >= 0.0
        && rect.y >= 0.0
        && (64.0..=1200.0).contains(&rect.width)
        && (64.0..=1200.0).contains(&rect.height)
        && (rect.x + rect.width).is_finite()
        && (rect.y + rect.height).is_finite()
}

pub(crate) fn resolve_geometry(
    live: &Value,
    calibrations: Option<&Value>,
) -> Option<RelicGeometry> {
    // No mapId fallback. Even pure resolution requires raw numeric Map12 evidence.
    if finite(&live["mapNumber"])? != 12.0 || finite(&live["mapId"])? != 12.0 {
        return None;
    }
    let hud = &live["hud"];
    let client = &hud["gameClientRectPx"];
    finite(&client["x"])?;
    finite(&client["y"])?;
    let width = finite(&client["width"])?;
    let height = finite(&client["height"])?;
    if width < 640.0 || height < 480.0 {
        return None;
    }
    // Physical capture coordinates must stay representable later without saturating casts.
    if width > f64::from(u32::MAX) || height > f64::from(u32::MAX) {
        return None;
    }
    let terrain = live["mapTerrain"].as_str()?;
    let minimap = positive_integer(&hud["minimapScaleMilli"])?;
    let global = positive_integer(&hud["globalScaleMilli"])?;
    let flip = hud["flipMinimap"].as_bool()?;
    // Integer display avoids .0. No new key and no DPI scaling.
    let layout_key = format!(
        "12:{terrain}:{width}:{height}:{}:{}:{}",
        LayoutNumber(minimap),
        LayoutNumber(global),
        u8::from(flip)
    );
    if let Some(value) = calibrations
        .and_then(Value::as_object)
        .and_then(|values| values.get(&layout_key))
    {
        // A dedicated but invalid entry explicitly blocks the measured fallback.
        let rect = FloatRect {
            x: finite(&value["rect"]["x"])?,
            y: finite(&value["rect"]["y"])?,
            width: finite(&value["rect"]["width"])?,
            height: finite(&value["rect"]["height"])?,
        };
        if !valid_rect(rect) || rect.x + rect.width > width || rect.y + rect.height > height {
            return None;
        }
        let anchors = std::array::from_fn(|index| {
            value["anchors"]
                .as_object()
                .and_then(|anchors| anchors.get(RELIC_IDS[index]))
                .and_then(point)
        });
        let geometry = RelicGeometry {
            layout_key,
            source: GeometrySource::User,
            rect,
            anchors,
        };
        let crop = capture_bounds(&geometry)?;
        if f64::from(crop.x) + f64::from(crop.width) > width
            || f64::from(crop.y) + f64::from(crop.height) > height
        {
            return None;
        }
        return Some(geometry);
    }
    let profile = companion_core::minimap::MAP12_MEASURED_PROFILE;
    if layout_key != profile.key {
        return None;
    }
    // Measured profile from the existing b25 captures. No new image
    // verification, world coordinates, or blue/red/front/back mapping here.
    let anchors = std::array::from_fn(|index| {
        profile
            .anchors
            .iter()
            .find(|(id, _)| *id == RELIC_IDS[index])
            .map(|&(_, point)| Some(point))
            .unwrap_or(None)
    });
    Some(RelicGeometry {
        layout_key,
        source: GeometrySource::Measured,
        rect: profile.rect,
        anchors,
    })
}

pub(crate) fn capture_bounds(geometry: &RelicGeometry) -> Option<Rect> {
    let rect = geometry.rect;
    if !valid_rect(rect) {
        return None;
    }
    let (left, top) = (rect.x.floor(), rect.y.floor());
    let (right, bottom) = ((rect.x + rect.width).ceil(), (rect.y + rect.height).ceil());
    if left > f64::from(i32::MAX)
        || top > f64::from(i32::MAX)
        || right > f64::from(i32::MAX)
        || bottom > f64::from(i32::MAX)
        || right - left > f64::from(u32::MAX)
        || bottom - top > f64::from(u32::MAX)
    {
        return None;
    }
    Some(Rect {
        x: left as i32,
        y: top as i32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

// Preliminary synthetic start values, not validated live. FOW, VFX, and
// colorblind variants have no empirical accuracy evidence here.
const ROI_RADIUS_FRACTION: f64 = 0.025;
const ROI_RADIUS_MIN_PX: f64 = 7.0;
const ROI_RADIUS_MAX_PX: f64 = 30.0;
const GREEN_MIN: u8 = 90;
const GREEN_RED_DELTA_MIN: i16 = 25;
const GREEN_BLUE_DELTA_MIN: i16 = 15;
const SATURATION_MIN: u8 = 35;
const PRESENT_COMPONENT_RATIO_MIN: f64 = 0.05;
const PRESENT_COMPONENT_RATIO_MAX: f64 = 0.65;
const ABSENT_GREEN_RATIO_MAX: f64 = 0.005;
const CENTER_DISTANCE_MAX_FRACTION: f64 = 0.75;
const PAD_DIFF_MAX: f64 = 12.0;
const DARK_LUMA: f64 = 18.0;
const BRIGHT_LUMA: f64 = 245.0;
const INVALID_LUMA_RATIO_MAX: f64 = 0.80;
const MIN_LUMA_RANGE: u8 = 12;
const REFERENCE_FRAMES: u8 = 3;

type Ring = [[f64; 3]; 8];
struct DiskPixel {
    offset: usize,
    slot: usize,
}
struct RingPixel {
    offset: usize,
    sector: usize,
}
struct LumaStats {
    low: f64,
    high: f64,
    dark: usize,
    bright: usize,
}
impl LumaStats {
    fn add(&mut self, luma: f64) {
        self.low = self.low.min(luma);
        self.high = self.high.max(luma);
        self.dark += usize::from(luma < DARK_LUMA);
        self.bright += usize::from(luma > BRIGHT_LUMA);
    }
}
struct Region {
    center: Point,
    radius: f64,
    left: usize,
    top: usize,
    side: usize,
    disk: Vec<DiskPixel>,
    ring: Vec<RingPixel>,
    green: Vec<bool>,
    visited: Vec<bool>,
    queue: Vec<usize>,
    reference: Option<Ring>,
    pending_ring: Ring,
    present_count: u8,
}
impl Region {
    fn new(center: Point, radius: f64, width: usize, height: usize) -> Option<Self> {
        let outer = radius * 1.75;
        // Keep the full circle with its ring. Never clip it silently at crop edges.
        if center.x - outer < 0.0
            || center.y - outer < 0.0
            || center.x + outer > width as f64
            || center.y + outer > height as f64
        {
            return None;
        }
        let left = (center.x - radius).floor() as usize;
        let top = (center.y - radius).floor() as usize;
        let side = (2.0 * radius).ceil() as usize + 2;
        let mut region = Self {
            center,
            radius,
            left,
            top,
            side,
            disk: Vec::new(),
            ring: Vec::new(),
            green: vec![false; side * side],
            visited: vec![false; side * side],
            queue: Vec::with_capacity(side * side),
            reference: None,
            pending_ring: [[0.0; 3]; 8],
            present_count: 0,
        };
        for y in (center.y - outer).floor() as usize..(center.y + outer).ceil() as usize {
            for x in (center.x - outer).floor() as usize..(center.x + outer).ceil() as usize {
                let dx = x as f64 + 0.5 - center.x;
                let dy = y as f64 + 0.5 - center.y;
                let distance = dx * dx + dy * dy;
                let offset = (y * width + x) * 4;
                if distance <= radius * radius {
                    region.disk.push(DiskPixel {
                        offset,
                        slot: (y - top) * side + x - left,
                    });
                } else if distance >= (radius * 1.25).powi(2) && distance <= outer * outer {
                    let sector = (((dy.atan2(dx) + PI) / (PI / 4.0)).floor() as usize).min(7);
                    region.ring.push(RingPixel { offset, sector });
                }
            }
        }
        Some(region)
    }
    fn interrupt(&mut self) {
        self.present_count = 0;
        self.pending_ring = [[0.0; 3]; 8];
    }
    fn observe(&mut self, bgra: &[u8]) -> Observation {
        self.green.fill(false);
        self.visited.fill(false);
        let mut ring = [[0.0; 3]; 8];
        let mut counts = [0usize; 8];
        let mut stats = LumaStats {
            low: f64::INFINITY,
            high: 0.0,
            dark: 0,
            bright: 0,
        };
        let mut green_count = 0usize;
        for pixel in &self.disk {
            let (b, g, r) = (
                bgra[pixel.offset],
                bgra[pixel.offset + 1],
                bgra[pixel.offset + 2],
            );
            let luma = (f64::from(r) + 2.0 * f64::from(g) + f64::from(b)) / 4.0;
            stats.add(luma);
            let green = g >= GREEN_MIN
                && i16::from(g) - i16::from(r) >= GREEN_RED_DELTA_MIN
                && i16::from(g) - i16::from(b) >= GREEN_BLUE_DELTA_MIN
                && r.max(g).max(b) - r.min(g).min(b) >= SATURATION_MIN;
            self.green[pixel.slot] = green;
            green_count += usize::from(green);
        }
        for pixel in &self.ring {
            let (b, g, r) = (
                bgra[pixel.offset],
                bgra[pixel.offset + 1],
                bgra[pixel.offset + 2],
            );
            let luma = (f64::from(r) + 2.0 * f64::from(g) + f64::from(b)) / 4.0;
            stats.add(luma);
            counts[pixel.sector] += 1;
            for (channel, value) in [r, g, b].into_iter().enumerate() {
                ring[pixel.sector][channel] += f64::from(value);
            }
        }
        let total = self.disk.len() + self.ring.len();
        let invalid = total == 0
            || (stats.dark + stats.bright) as f64 / total as f64 > INVALID_LUMA_RATIO_MAX
            || stats.high - stats.low < f64::from(MIN_LUMA_RANGE)
            || counts.contains(&0);
        if invalid {
            self.interrupt();
            return Observation::Unknown;
        }
        for (sector, &count) in ring.iter_mut().zip(&counts) {
            for channel in sector.iter_mut() {
                *channel /= count as f64;
            }
        }
        if self.reference.as_ref().is_some_and(|reference| {
            // Tolerate only rounding noise in the averages, not an extra color shift.
            (0..8).any(|sector| {
                (0..3).any(|channel| {
                    (ring[sector][channel] - reference[sector][channel]).abs()
                        > PAD_DIFF_MAX + f64::EPSILON * 256.0
                })
            })
        }) {
            self.interrupt();
            return Observation::Unknown;
        }
        let mut largest = 0usize;
        let mut centroid = (0.0, 0.0);
        for pixel in &self.disk {
            if !self.green[pixel.slot] || self.visited[pixel.slot] {
                continue;
            }
            self.queue.clear();
            self.queue.push(pixel.slot);
            self.visited[pixel.slot] = true;
            let mut cursor = 0;
            let (mut sx, mut sy) = (0.0, 0.0);
            while cursor < self.queue.len() {
                let slot = self.queue[cursor];
                cursor += 1;
                let (x, y) = (slot % self.side, slot / self.side);
                sx += (self.left + x) as f64 + 0.5 - self.center.x;
                sy += (self.top + y) as f64 + 0.5 - self.center.y;
                for ny in y.saturating_sub(1)..=(y + 1).min(self.side - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(self.side - 1) {
                        let next = ny * self.side + nx;
                        if self.green[next] && !self.visited[next] {
                            self.visited[next] = true;
                            self.queue.push(next);
                        }
                    }
                }
            }
            if self.queue.len() > largest {
                largest = self.queue.len();
                centroid = (sx / largest as f64, sy / largest as f64);
            }
        }
        let min = (PRESENT_COMPONENT_RATIO_MIN * self.disk.len() as f64)
            .ceil()
            .max(3.0) as usize;
        let max = (PRESENT_COMPONENT_RATIO_MAX * self.disk.len() as f64).floor() as usize;
        if largest >= min
            && largest <= max
            && centroid.0.hypot(centroid.1) <= CENTER_DISTANCE_MAX_FRACTION * self.radius
        {
            for (pending, sector) in self.pending_ring.iter_mut().zip(&ring) {
                for (sum, channel) in pending.iter_mut().zip(sector) {
                    *sum += channel;
                }
            }
            self.present_count += 1;
            if self.present_count == REFERENCE_FRAMES {
                self.reference = Some(
                    self.pending_ring
                        .map(|sector| sector.map(|channel| channel / f64::from(REFERENCE_FRAMES))),
                );
                self.interrupt();
            }
            return Observation::Present;
        }
        self.interrupt();
        if green_count as f64 / self.disk.len() as f64 <= ABSENT_GREEN_RATIO_MAX
            && self.reference.is_some()
        {
            Observation::Absent
        } else {
            Observation::Unknown
        }
    }
}

pub(crate) struct Detector {
    width: usize,
    height: usize,
    regions: [Option<Region>; 4],
}
impl Detector {
    pub(crate) fn new(geometry: &RelicGeometry, crop: Rect) -> Option<Self> {
        if capture_bounds(geometry)? != crop {
            return None;
        }
        let width = usize::try_from(crop.width).ok()?;
        let height = usize::try_from(crop.height).ok()?;
        width.checked_mul(height)?.checked_mul(4)?;
        let radius =
            (geometry.rect.width * ROI_RADIUS_FRACTION).clamp(ROI_RADIUS_MIN_PX, ROI_RADIUS_MAX_PX);
        let regions = std::array::from_fn(|index| {
            let anchor = geometry.anchors[index]?;
            if !valid_anchor(anchor) {
                return None;
            }
            Region::new(
                Point {
                    x: geometry.rect.x - f64::from(crop.x) + anchor.x * geometry.rect.width,
                    y: geometry.rect.y - f64::from(crop.y) + anchor.y * geometry.rect.height,
                },
                radius,
                width,
                height,
            )
        });
        Some(Self {
            width,
            height,
            regions,
        })
    }
    pub(crate) fn observe(&mut self, bgra: &[u8], width: usize, height: usize) -> [Observation; 4] {
        if width == 0
            || height == 0
            || width != self.width
            || height != self.height
            || width
                .checked_mul(height)
                .and_then(|pixels| pixels.checked_mul(4))
                != Some(bgra.len())
        {
            for region in self.regions.iter_mut().flatten() {
                region.interrupt();
            }
            return [Observation::Unknown; 4];
        }
        std::array::from_fn(|index| {
            self.regions[index]
                .as_mut()
                .map_or(Observation::Unknown, |region| region.observe(bgra))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn live() -> Value {
        json!({"mapNumber":12,"mapId":12,"mapTerrain":"Default","hud":{
            "gameClientRectPx":{"x":0,"y":0,"width":2560,"height":1440},
            "minimapScaleMilli":1470,"globalScaleMilli":550,"flipMinimap":false}})
    }
    fn geometry() -> RelicGeometry {
        RelicGeometry {
            layout_key: "synthetic".into(),
            source: GeometrySource::User,
            rect: FloatRect {
                x: 0.0,
                y: 0.0,
                width: 280.0,
                height: 280.0,
            },
            anchors: [Some(Point { x: 0.5, y: 0.5 }), None, None, None],
        }
    }
    fn texture() -> Vec<u8> {
        let mut frame = vec![0; 280 * 280 * 4];
        for y in 0..280 {
            for x in 0..280 {
                let color = if (x + y) % 2 == 0 {
                    [40, 55, 50, 0]
                } else {
                    [65, 70, 68, 255]
                };
                frame[(y * 280 + x) * 4..(y * 280 + x + 1) * 4].copy_from_slice(&color);
            }
        }
        frame
    }
    fn cluster(frame: &mut [u8], x: usize, y: usize, color: [u8; 4]) {
        for yy in y..y + 3 {
            for xx in x..x + 3 {
                frame[(yy * 280 + xx) * 4..(yy * 280 + xx + 1) * 4].copy_from_slice(&color);
            }
        }
    }
    fn detector(geometry: &RelicGeometry) -> Detector {
        Detector::new(geometry, capture_bounds(geometry).unwrap()).unwrap()
    }
    fn establish(detector: &mut Detector, frame: &[u8]) {
        for _ in 0..3 {
            assert_eq!(detector.observe(frame, 280, 280)[0], Observation::Present);
        }
    }
    #[test]
    fn relic_geometry_measured() {
        let mut live = live();
        let g = resolve_geometry(&live, None).unwrap();
        assert_eq!(g.layout_key, "12:Default:2560:1440:1470:550:0");
        assert_eq!(g.source, GeometrySource::Measured);
        for (index, (x, y)) in [
            (2306.0, 1304.0),
            (2339.0, 1267.5),
            (2388.0, 1219.0),
            (2426.0, 1187.0),
        ]
        .into_iter()
        .enumerate()
        {
            let p = g.anchors[index].unwrap();
            assert_eq!(
                (
                    g.rect.x + p.x * g.rect.width,
                    g.rect.y + p.y * g.rect.height
                ),
                (x, y)
            );
        }
        live["hud"]["gameClientRectPx"]["x"] = json!(-1920);
        assert_eq!(resolve_geometry(&live, None).unwrap(), g);
        let native_crop = capture_bounds(&g).unwrap();
        let native_detector = Detector::new(&g, native_crop).unwrap();
        assert_eq!(native_detector.regions[1].as_ref().unwrap().center.y, 225.5);
        let mut float = g.clone();
        float.rect.x += 0.25;
        float.rect.y += 0.5;
        let crop = capture_bounds(&float).unwrap();
        assert_eq!(
            crop,
            Rect {
                x: 2164,
                y: 1042,
                width: 382,
                height: 384
            }
        );
        let d = Detector::new(&float, crop).unwrap();
        assert_eq!(d.regions[1].as_ref().unwrap().center.y, 226.0);
    }
    #[test]
    fn relic_geometry_user_priority() {
        let live = live();
        let key = "12:Default:2560:1440:1470:550:0";
        let mut values = json!({(key):{"rect":{"x":100,"y":100,"width":200,"height":200},"anchors":{
            "heal:1":{"x":0.25,"y":0.75},"heal:2":{"x":-1,"y":0},"blue:front":{"x":0.5,"y":0.5}}}});
        let g = resolve_geometry(&live, Some(&values)).unwrap();
        assert_eq!(g.source, GeometrySource::User);
        assert_eq!(
            g.anchors,
            [Some(Point { x: 0.25, y: 0.75 }), None, None, None]
        );
        assert_eq!(
            (
                g.rect.x + g.anchors[0].unwrap().x * g.rect.width,
                g.rect.y + g.anchors[0].unwrap().y * g.rect.height
            ),
            (150.0, 250.0)
        );
        values[key]["rect"]["width"] = json!(3000);
        assert!(resolve_geometry(&live, Some(&values)).is_none());
        for (field, value) in [
            ("mapId", json!(11)),
            ("mapId", json!(14)),
            ("mapNumber", json!("12")),
            ("mapNumber", Value::Null),
            ("mapTerrain", json!("Other")),
        ] {
            let mut changed = live.clone();
            changed[field] = value;
            assert!(resolve_geometry(&changed, None).is_none());
        }
        for (field, value) in [
            ("minimapScaleMilli", json!("1470")),
            ("globalScaleMilli", json!(0)),
            ("flipMinimap", json!(true)),
            ("gameClientRectPx", Value::Null),
        ] {
            let mut changed = live.clone();
            changed["hud"][field] = value;
            assert!(resolve_geometry(&changed, None).is_none());
        }
        for (field, value) in [
            ("minimapScaleMilli", json!(1471)),
            ("globalScaleMilli", json!(551)),
        ] {
            let mut changed = live.clone();
            changed["hud"][field] = value;
            assert!(resolve_geometry(&changed, None).is_none());
        }
        let mut resized = live.clone();
        resized["hud"]["gameClientRectPx"]["width"] = json!(1920);
        assert!(resolve_geometry(&resized, None).is_none());
        let mut float_live = live.clone();
        float_live["hud"]["gameClientRectPx"]["width"] = json!(2560.0);
        float_live["hud"]["minimapScaleMilli"] = json!(1470.0);
        assert_eq!(resolve_geometry(&float_live, None).unwrap().layout_key, key);
        float_live["hud"]["minimapScaleMilli"] = json!(1e21);
        let large_key = "12:Default:2560:1440:1e+21:550:0";
        let profile = json!({(large_key):{"rect":{"x":100,"y":100,"width":200,"height":200}}});
        assert_eq!(
            resolve_geometry(&float_live, Some(&profile))
                .unwrap()
                .layout_key,
            large_key
        );
        for field in [
            "width",
            "height",
            "minimapScaleMilli",
            "globalScaleMilli",
            "flipMinimap",
        ] {
            let mut missing = live.clone();
            if matches!(field, "width" | "height") {
                missing["hud"]["gameClientRectPx"]
                    .as_object_mut()
                    .unwrap()
                    .remove(field);
            } else {
                missing["hud"].as_object_mut().unwrap().remove(field);
            }
            assert!(resolve_geometry(&missing, None).is_none());
        }
        let mut outside = json!({(key):{"rect":{"x":2500,"y":100,"width":200,"height":200}}});
        assert!(resolve_geometry(&live, Some(&outside)).is_none());
        outside[key]["rect"]["x"] = json!(100);
        let empty = resolve_geometry(&live, Some(&outside)).unwrap();
        assert_eq!(empty.anchors, [None; 4]);
        let mut invalid = g.clone();
        invalid.rect.x = f64::NAN;
        assert!(capture_bounds(&invalid).is_none());
        invalid.rect.x = f64::MAX;
        assert!(capture_bounds(&invalid).is_none());
    }
    #[test]
    fn relic_geometry_source_is_part_of_identity() {
        let user = geometry();
        let mut measured = user.clone();
        measured.source = GeometrySource::Measured;
        assert_eq!(measured.layout_key, user.layout_key);
        assert_eq!(measured.rect, user.rect);
        assert_eq!(measured.anchors, user.anchors);
        assert_ne!(measured, user);
    }
    #[test]
    fn relic_vision_present() {
        let g = geometry();
        let mut frame = texture();
        cluster(&mut frame, 139, 139, [40, 180, 70, 255]);
        establish(&mut detector(&g), &frame);
        let mut bgra = texture();
        cluster(&mut bgra, 139, 139, [105, 120, 70, 0]);
        assert_eq!(
            detector(&g).observe(&bgra, 280, 280)[0],
            Observation::Present
        );
        let mut rgba = texture();
        cluster(&mut rgba, 139, 139, [70, 120, 105, 255]);
        assert_eq!(
            detector(&g).observe(&rgba, 280, 280)[0],
            Observation::Unknown
        );
        for color in [[70, 40, 180, 255], [70, 40, 180, 0]] {
            let mut red = texture();
            cluster(&mut red, 139, 139, color);
            assert_eq!(
                detector(&g).observe(&red, 280, 280)[0],
                Observation::Unknown
            );
        }
        let mut split = texture();
        for (x, y) in [(137, 139), (137, 140), (142, 139), (142, 140)] {
            split[(y * 280 + x) * 4..(y * 280 + x + 1) * 4].copy_from_slice(&[40, 180, 70, 255]);
        }
        assert_eq!(
            detector(&g).observe(&split, 280, 280)[0],
            Observation::Unknown
        );
        let mut edge = texture();
        cluster(&mut edge, 145, 139, [40, 180, 70, 255]);
        assert_eq!(
            detector(&g).observe(&edge, 280, 280)[0],
            Observation::Unknown
        );
        let mut broad = texture();
        for y in 132..148 {
            for x in 132..148 {
                broad[(y * 280 + x) * 4..(y * 280 + x + 1) * 4]
                    .copy_from_slice(&[40, 180, 70, 255]);
            }
        }
        assert_eq!(
            detector(&g).observe(&broad, 280, 280)[0],
            Observation::Unknown
        );
    }
    #[test]
    fn relic_vision_absent() {
        let g = geometry();
        let empty = texture();
        let mut present = empty.clone();
        cluster(&mut present, 139, 139, [40, 180, 70, 255]);
        let mut d = detector(&g);
        assert_eq!(d.observe(&empty, 280, 280)[0], Observation::Unknown);
        establish(&mut d, &present);
        assert_eq!(d.observe(&empty, 280, 280)[0], Observation::Absent);
        for (delta, expected) in [(12, Observation::Absent), (13, Observation::Unknown)] {
            let mut altered = empty.clone();
            for p in &d.regions[0].as_ref().unwrap().ring {
                for channel in 0..3 {
                    altered[p.offset + channel] += delta;
                }
            }
            assert_eq!(d.observe(&altered, 280, 280)[0], expected);
        }
        let mut speck = empty.clone();
        speck[(140 * 280 + 140) * 4..(140 * 280 + 141) * 4].copy_from_slice(&[40, 180, 70, 255]);
        assert_eq!(d.observe(&speck, 280, 280)[0], Observation::Unknown);
        for color in [[0, 0, 0, 255], [255, 255, 255, 255], [60, 60, 60, 255]] {
            let frame = color.repeat(280 * 280);
            assert_eq!(d.observe(&frame, 280, 280)[0], Observation::Unknown);
        }
        assert_eq!(
            d.observe(&empty[..empty.len() - 1], 280, 280),
            [Observation::Unknown; 4]
        );
        assert_eq!(d.observe(&[], usize::MAX, 2), [Observation::Unknown; 4]);
        assert_eq!(
            detector(&g).observe(&empty, 280, 280)[0],
            Observation::Unknown
        );
        let mut corner = g;
        corner.anchors[0] = Some(Point { x: 0.0, y: 0.0 });
        assert_eq!(
            detector(&corner).observe(&present, 280, 280)[0],
            Observation::Unknown
        );
    }
    #[test]
    fn relic_vision_three_frame_reference() {
        let g = geometry();
        let mut d = detector(&g);
        let base = texture();
        let mut present = base.clone();
        cluster(&mut present, 139, 139, [40, 180, 70, 255]);
        for delta in [0u8, 3, 6] {
            let mut frame = present.clone();
            for pixel in &d.regions[0].as_ref().unwrap().ring {
                for channel in 0..3 {
                    frame[pixel.offset + channel] += delta;
                }
            }
            assert_eq!(d.observe(&frame, 280, 280)[0], Observation::Present);
            if delta < 6 {
                assert!(d.regions[0].as_ref().unwrap().reference.is_none());
            }
        }
        let reference = d.regions[0].as_ref().unwrap().reference.unwrap();
        let mut fresh = detector(&g);
        establish(&mut fresh, &present);
        let original = fresh.regions[0].as_ref().unwrap().reference.unwrap();
        for sector in 0..8 {
            for channel in 0..3 {
                assert!(
                    (reference[sector][channel] - original[sector][channel] - 3.0).abs() < 1e-10
                );
            }
        }
        let mut interrupted = detector(&g);
        interrupted.observe(&present, 280, 280);
        interrupted.observe(&[0; 4], 1, 1);
        for _ in 0..2 {
            interrupted.observe(&present, 280, 280);
        }
        assert!(interrupted.regions[0].as_ref().unwrap().reference.is_none());
    }
    #[test]
    fn relic_vision_independent_regions() {
        let mut g = geometry();
        g.anchors = [
            Some(Point { x: 0.25, y: 0.25 }),
            Some(Point { x: 0.75, y: 0.25 }),
            Some(Point { x: 0.25, y: 0.75 }),
            Some(Point { x: 0.75, y: 0.75 }),
        ];
        let mut frame = texture();
        cluster(&mut frame, 69, 69, [40, 180, 70, 255]);
        let mut d = detector(&g);
        establish(&mut d, &frame);
        assert_eq!(
            d.observe(&texture(), 280, 280),
            [
                Observation::Absent,
                Observation::Unknown,
                Observation::Unknown,
                Observation::Unknown
            ]
        );
    }
}
