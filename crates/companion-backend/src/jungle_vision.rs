//! Pure image analysis of the visible minimap for the Jungle Tracker. No game,
//! process, or network access: it receives ready BGRA pixels of the calibrated
//! minimap crop and public icon PNGs, and returns sightings.
//!
//! Port of the reference pipeline (`cv_tracker/{detector,extractor,scorer,utils}`,
//! read statically from CPython 3.11 bytecode, nothing executed):
//!
//! 1. 8-bit HSV red mask (H 0..12 and 165..179, S/V >= 150), 3x3 dilation and
//!    closing.
//! 2. Ring search (`ring_filter = "annulus"`): correlation of a thin circular ring
//!    mask at scales 0.9/1.0/1.1, 5x5 maximum search, plateau centers, at most
//!    64 candidates, sector coverage (16 sectors) and a free outer ring.
//! 3. Inner face (25% margin) of each candidate against every enemy template:
//!    `TM_CCOEFF_NORMED` on BGR and HSV histogram (`HISTCMP_CORREL`), combined
//!    0.7 / 0.3, best variant per champion.
//! 4. Global greedy assignment (largest value first, once per candidate and
//!    champion), threshold 0.35.
//!
//! The OpenCV functions are reimplemented (HSV tables, 8U fixed-point `resize`,
//! histogram, correlation). Resize and grayscale were checked byte for byte
//! against OpenCV 4.13. Floating-point correlation is pinned by numeric oracles,
//! not claimed to be bit-identical to every OpenCV execution path.
//!
//! The reference's 2-second hold (`state_decay_timeout`) belongs to the caller:
//! [`Detector::detect`] reports only what is seen in the given image.
use std::io::Cursor;
use std::sync::LazyLock;

/// Allowed edge length of reference icons (pixels).
const MIN_ICON_SIZE: usize = 8;
const MAX_ICON_SIZE: usize = 128;
/// Upper bound per side of the minimap crop.
const MAX_FRAME_DIM: usize = 2048;
const MAX_PNG_DIM: u32 = 4096;

// VisionParams / TrackerParams / detector_internal (sensor-parameters.json)
const RING_BAND_FRAC: f64 = 0.055;
const RING_MIN_COVERAGE: f64 = 0.45;
const RING_MIN_CLOSURE: f64 = 0.6;
const RING_MAX_HALO: f64 = 0.35;
const RING_SECTORS: usize = 16;
const RING_SECTOR_RED_FRAC: f64 = 0.5;
const RING_SECTOR_HALO_FRAC: f64 = 0.5;
const RING_HALO_GAP_PX: f64 = 1.5;
const RING_MIN_SEPARATION_FRAC: f64 = 0.4;
const RING_MAX_CANDIDATES: usize = 64;
const RING_SCALES: [f64; 3] = [0.9, 1.0, 1.1];
const SECTOR_IN_FRAME_FRAC: f64 = 0.5;
const PLATEAU_TOL: f32 = 0.001;
/// Width of a tile of response columns whose red-pixel count is computed once
/// via the summed-area table (`Detector::annulus_centers`).
const RESPONSE_TILE: usize = 32;
/// Response cells whose red-pixel upper bound falls below this are set to `0.0`.
///
/// Equivalence to the full convolution: a cell's response is
/// `ring_red_pixels * kernel_value`, so at most `rect_red_pixels *
/// kernel_value` (the f32 conversion and multiplication are monotonic). If that
/// is below `SKIP_BOUND` (~0.448), the true response is below it too, and no
/// decision reads it. Candidates need `best >= 0.45` (`RING_MIN_COVERAGE`).
/// The 5x5 window maximum changes the `best >= window maximum` comparison only
/// through cells above a valid candidate (>= 0.45). The plateau counts only cells
/// `>= peak - PLATEAU_TOL` (>= 0.449), and `order` only scales with a response
/// `>= 0.45`. A capped cell therefore changes neither candidates, plateau
/// centers, nor scale order.
const SKIP_BOUND: f32 = (RING_MIN_COVERAGE - 0.002) as f32;
// The bound holds in the same f32 arithmetic as `floor = peak - PLATEAU_TOL`
// (`peak >= RING_MIN_COVERAGE as f32`). Later threshold changes must not
// silently break the proof above.
const _: () = assert!(SKIP_BOUND < RING_MIN_COVERAGE as f32 - PLATEAU_TOL);
pub(crate) const MIN_CLASSIFICATION_CONFIDENCE: f64 = 0.35;
const HIST_WEIGHT: f64 = 0.3;
const FACE_CROP_PADDING: usize = 4; // int(N * 0.25) == N / 4
const HIST_H_BINS: usize = 30;
const HIST_S_BINS: usize = 32;

/// One detection, the estimator's sighting type: the detector hands its
/// sightings to the estimator without a field-by-field copy.
pub use crate::jungle_estimator::Sighting;

struct HsvTables {
    s: [i32; 256],
    h: [i32; 256],
}

static HSV_TABLES: LazyLock<HsvTables> = LazyLock::new(|| {
    let mut t = HsvTables {
        s: [0; 256],
        h: [0; 256],
    };
    for i in 1..256usize {
        t.s[i] = ((255i64 << 12) as f64 / i as f64).round_ties_even() as i32;
        t.h[i] = ((180i64 << 12) as f64 / (6.0 * i as f64)).round_ties_even() as i32;
    }
    t
});

/// OpenCV `COLOR_BGR2HSV` for 8-bit images (H 0..179, S/V 0..255), same fixed-point arithmetic.
fn bgr_to_hsv(b: u8, g: u8, r: u8) -> (i32, i32, i32) {
    let t = &*HSV_TABLES;
    let (b, g, r) = (i32::from(b), i32::from(g), i32::from(r));
    let v = b.max(g).max(r);
    let diff = v - b.min(g).min(r);
    let vr = if v == r { -1 } else { 0 };
    let vg = if v == g { -1 } else { 0 };
    let s = (diff * t.s[v as usize] + (1 << 11)) >> 12;
    let mut h = (vr & (g - b)) + (!vr & ((vg & (b - r + 2 * diff)) + (!vg & (r - g + 4 * diff))));
    h = (h * t.h[diff as usize] + (1 << 11)) >> 12;
    if h < 0 {
        h += 180;
    }
    (h, s, v)
}

fn is_red(b: u8, g: u8, r: u8) -> bool {
    let (h, s, v) = bgr_to_hsv(b, g, r);
    s >= 150 && v >= 150 && ((0..=12).contains(&h) || (165..=179).contains(&h))
}

/// [`is_red`] with an exact pre-filter before the HSV conversion. `V >= 150`
/// and H in 0..=12 or 165..=179 require `V == R` (green as maximum gives
/// H >= 30, blue as maximum gives H >= 90), so `r >= 150 && r >= g && r >= b`.
/// The result equals [`is_red`] for all 2^24 BGR values (test
/// `red_prefilter_equals_is_red_for_all_bgr_values`).
#[inline]
fn is_red_prefiltered(b: u8, g: u8, r: u8) -> bool {
    r >= 150 && r >= g && r >= b && is_red(b, g, r)
}

/// OpenCV `INTER_LINEAR` for 8-bit BGR. The vertical partial products are
/// truncated separately. A shared 22-bit rounding would change the HSV bins.
fn resize_linear(src: &[u8], sw: usize, sh: usize, n: usize) -> Vec<u8> {
    if sw == n && sh == n {
        return src.to_vec();
    }
    let mut out = vec![0u8; n * n * 3];
    // OpenCV switches to INTER_AREA at exactly a 2x downscale.
    if sw == 2 * n && sh == 2 * n {
        for y in 0..n {
            for x in 0..n {
                let top = (2 * y * sw + 2 * x) * 3;
                let bottom = top + sw * 3;
                for c in 0..3 {
                    let sum = u16::from(src[top + c])
                        + u16::from(src[top + 3 + c])
                        + u16::from(src[bottom + c])
                        + u16::from(src[bottom + 3 + c]);
                    out[(y * n + x) * 3 + c] = ((sum + 2) >> 2) as u8;
                }
            }
        }
        return out;
    }
    fn weights(dst: usize, src_len: usize, horizontal: bool) -> Vec<(usize, usize, i32, i32)> {
        let scale = src_len as f64 / dst as f64;
        (0..dst)
            .map(|d| {
                let f = ((d as f64 + 0.5) * scale - 0.5) as f32;
                let mut s = f.floor() as i64;
                let mut frac = f - s as f32;
                if horizontal && (s < 0 || s >= src_len as i64 - 1) {
                    s = s.clamp(0, src_len as i64 - 1);
                    frac = 0.0;
                }
                let s0 = s.clamp(0, src_len as i64 - 1) as usize;
                let s1 = (s + 1).clamp(0, src_len as i64 - 1) as usize;
                let a0 = ((1.0 - frac) * 2048.0).round_ties_even() as i32;
                let a1 = (frac * 2048.0).round_ties_even() as i32;
                (s0, s1, a0, a1)
            })
            .collect()
    }
    let xw = weights(n, sw, true);
    let yw = weights(n, sh, false);
    // Horizontal pass: rows x n x 3 as i32
    let mut hbuf = vec![0i32; sh * n * 3];
    for y in 0..sh {
        let row = &src[y * sw * 3..(y + 1) * sw * 3];
        for (dx, &(sx, x1, a0, a1)) in xw.iter().enumerate() {
            for c in 0..3 {
                hbuf[(y * n + dx) * 3 + c] =
                    i32::from(row[sx * 3 + c]) * a0 + i32::from(row[x1 * 3 + c]) * a1;
            }
        }
    }
    for (dy, &(sy, y1, b0, b1)) in yw.iter().enumerate() {
        for i in 0..n * 3 {
            let top = (b0 * (hbuf[sy * n * 3 + i] >> 4)) >> 16;
            let bottom = (b1 * (hbuf[y1 * n * 3 + i] >> 4)) >> 16;
            out[dy * n * 3 + i] = ((top + bottom + 2) >> 2) as u8;
        }
    }
    out
}

type FaceHist = [f32; HIST_H_BINS * HIST_S_BINS];

/// 30x32 H/S histogram of the face, L2-normalized (`compute_face_hist`).
fn fill_face_hist(face_bgr: &[u8], hist: &mut FaceHist) {
    hist.fill(0.0);
    for px in face_bgr.as_chunks::<3>().0 {
        let (h, s, _) = bgr_to_hsv(px[0], px[1], px[2]);
        let hb = ((h * HIST_H_BINS as i32) / 180).clamp(0, HIST_H_BINS as i32 - 1) as usize;
        let sb = (s / 8).clamp(0, HIST_S_BINS as i32 - 1) as usize;
        hist[hb * HIST_S_BINS + sb] += 1.0;
    }
    let norm = hist
        .iter()
        .map(|&v| f64::from(v) * f64::from(v))
        .sum::<f64>()
        .sqrt();
    let scale = if norm > f64::EPSILON {
        (1.0 / norm) as f32
    } else {
        0.0
    };
    for v in hist {
        *v *= scale;
    }
}

/// Equivalent of `cv2.compareHist(a, b, HISTCMP_CORREL)`.
fn hist_correl(a: &[f32], b: &[f32]) -> f64 {
    let n = a.len() as f64;
    let (mut s1, mut s2, mut s11, mut s22, mut s12) = (0f64, 0f64, 0f64, 0f64, 0f64);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (f64::from(x), f64::from(y));
        s1 += x;
        s2 += y;
        s11 += x * x;
        s22 += y * y;
        s12 += x * y;
    }
    let scale = 1.0 / n;
    let num = s12 - s1 * s2 * scale;
    let denom2 = (s11 - s1 * s1 * scale) * (s22 - s2 * s2 * scale);
    if denom2.abs() > f64::EPSILON {
        num / denom2.sqrt()
    } else {
        1.0
    }
}

/// Equivalent of `cv2.matchTemplate(live, tpl, TM_CCOEFF_NORMED)` for equal-size
/// BGR images (one match only). Channels are normalized together, not separately.
fn tm_ccoeff_normed(live: &[u8], tpl: &[u8]) -> f32 {
    let area = live.len() / 3;
    let (mut sa, mut sb) = ([0i64; 3], [0i64; 3]);
    let (mut saa, mut sbb, mut sab) = ([0i64; 3], [0i64; 3], [0i64; 3]);
    for (a, b) in live.as_chunks::<3>().0.iter().zip(tpl.as_chunks::<3>().0) {
        for c in 0..3 {
            let (x, y) = (i64::from(a[c]), i64::from(b[c]));
            sa[c] += x;
            sb[c] += y;
            saa[c] += x * x;
            sbb[c] += y * y;
            sab[c] += x * y;
        }
    }
    let n = area as i64;
    let (mut num, mut va, mut vb) = (0i64, 0i64, 0i64);
    for c in 0..3 {
        num += n * sab[c] - sa[c] * sb[c];
        va += n * saa[c] - sa[c] * sa[c];
        vb += n * sbb[c] - sb[c] * sb[c];
    }
    let nf = n as f64;
    // Template without variance: OpenCV sets the result to 1.
    if (vb as f64) / (nf * nf) < f64::EPSILON {
        return 1.0;
    }
    let num = num as f64 / nf;
    let t = ((va as f64) / nf).max(0.0).sqrt() * ((vb as f64) / nf).sqrt();
    let r = if num.abs() < t {
        num / t
    } else if num.abs() < t * 1.125 {
        if num > 0.0 {
            1.0
        } else {
            -1.0
        }
    } else {
        0.0
    };
    r as f32
}

struct Decoded {
    w: usize,
    h: usize,
    bgr: Vec<u8>,
    alpha: Option<Vec<f32>>,
}

/// Whether `bytes` is a PNG usable as a template (same decoder).
pub fn png_is_valid(bytes: &[u8]) -> bool {
    decode_png(bytes).is_ok()
}

/// PNG to 8-bit BGR (as `IMREAD_COLOR`; 16-bit uses the high byte). RGBA/GA gives
/// alpha 0..1 (as `IMREAD_UNCHANGED`, which expands grayscale with alpha to BGRA).
fn decode_png(bytes: &[u8]) -> Result<Decoded, String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG ungültig: {e}"))?;
    let (w, h) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if w == 0 || h == 0 || w > MAX_PNG_DIM || h > MAX_PNG_DIM {
        return Err(format!("PNG-Größe {w}x{h} nicht zulässig"));
    }
    let (color, depth) = reader.output_color_type();
    let samples = match color {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("PNG-Palette nicht expandiert".into()),
    };
    let wide = match depth {
        png::BitDepth::Eight => false,
        png::BitDepth::Sixteen => true,
        _ => return Err("PNG-Bittiefe nicht unterstützt".into()),
    };
    let line = reader
        .output_line_size(w)
        .ok_or_else(|| "PNG-Zeile zu groß".to_string())?;
    let total = line
        .checked_mul(h as usize)
        .ok_or_else(|| "PNG zu groß".to_string())?;
    let mut buf = vec![0u8; total];
    reader
        .next_frame(&mut buf)
        .map_err(|e| format!("PNG ungültig: {e}"))?;

    let (w, h) = (w as usize, h as usize);
    let bps = if wide { 2 } else { 1 };
    let hi = |row: &[u8], px: usize, ch: usize| row[(px * samples + ch) * bps];
    let mut bgr = Vec::with_capacity(w * h * 3);
    let alpha_channel = match color {
        png::ColorType::Rgba => Some(3),
        png::ColorType::GrayscaleAlpha => Some(1),
        _ => None,
    };
    let mut alpha = alpha_channel.map(|_| Vec::with_capacity(w * h));
    for y in 0..h {
        let row = &buf[y * line..(y + 1) * line];
        for x in 0..w {
            let (r, g, b) = if samples >= 3 {
                (hi(row, x, 0), hi(row, x, 1), hi(row, x, 2))
            } else {
                let v = hi(row, x, 0);
                (v, v, v)
            };
            bgr.extend_from_slice(&[b, g, r]);
            if let (Some(a), Some(channel)) = (alpha.as_mut(), alpha_channel) {
                let i = (x * samples + channel) * bps;
                let value = if wide {
                    f32::from(u16::from_be_bytes([row[i], row[i + 1]])) / 65535.0
                } else {
                    f32::from(row[i]) / 255.0
                };
                a.push(value);
            }
        }
    }
    Ok(Decoded { w, h, bgr, alpha })
}

#[derive(Clone, Debug)]
struct Variant {
    /// Inner face, BGR, `(n - 2p)^2 * 3` bytes.
    face: Vec<u8>,
    hist: FaceHist,
}

fn build_variant(bytes: &[u8], n: usize) -> Result<Variant, String> {
    let mut d = decode_png(bytes)?;
    if let Some(alpha) = &d.alpha {
        // Blend onto black before scaling: uint8(float32(c) * a + 0.5).
        for (px, &a) in d.bgr.as_chunks_mut::<3>().0.iter_mut().zip(alpha) {
            for c in px {
                *c = (f32::from(*c) * a + 0.5) as u8;
            }
        }
    }
    let icon = resize_linear(&d.bgr, d.w, d.h, n);
    let p = n / FACE_CROP_PADDING;
    let mut face = Vec::with_capacity((n - 2 * p) * (n - 2 * p) * 3);
    for y in p..n - p {
        face.extend_from_slice(&icon[(y * n + p) * 3..(y * n + n - p) * 3]);
    }
    let mut hist = [0.0; HIST_H_BINS * HIST_S_BINS];
    fill_face_hist(&face, &mut hist);
    Ok(Variant { face, hist })
}

/// Reference image(s) of one champion. All variants (square, HUD circle,
/// transforms) belong to **one** assignment row.
#[derive(Clone, Debug)]
pub struct Template {
    name: String,
    icon_size: usize,
    variants: Vec<Variant>,
}

impl Template {
    /// Scales the main image (for example the Data Dragon square) to `icon_size`
    /// and prepares the inner face with its histogram.
    pub fn from_png(name: String, bytes: &[u8], icon_size: usize) -> Result<Template, String> {
        if name.trim().is_empty() {
            return Err("Champion-Name fehlt".into());
        }
        if !(MIN_ICON_SIZE..=MAX_ICON_SIZE).contains(&icon_size) {
            return Err(format!(
                "Icon-Größe {icon_size} außerhalb {MIN_ICON_SIZE}..={MAX_ICON_SIZE}"
            ));
        }
        let variant = build_variant(bytes, icon_size).map_err(|e| format!("{name}: {e}"))?;
        Ok(Template {
            name,
            icon_size,
            variants: vec![variant],
        })
    }

    /// Another appearance of the same champion (HUD circle, Kayn form). The best
    /// variant wins per candidate. It does not create a separate row.
    pub fn add_variant_png(&mut self, bytes: &[u8]) -> Result<(), String> {
        let variant =
            build_variant(bytes, self.icon_size).map_err(|e| format!("{}: {e}", self.name))?;
        self.variants.push(variant);
        Ok(())
    }
}

/// Python `round(x, 2)` for the finite, small ring-geometry values. It scales
/// the exact binary mantissa instead of rounding `x * 100.0` first.
fn round2(x: f64) -> f64 {
    let bits = x.abs().to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let mantissa = (bits & ((1u64 << 52) - 1)) | if exponent == 0 { 0 } else { 1u64 << 52 };
    let shift = if exponent == 0 { 1074 } else { 1075 - exponent };
    if shift <= 0 {
        return x;
    }
    if shift >= 128 {
        return 0.0f64.copysign(x);
    }
    let scaled = u128::from(mantissa) * 100;
    let whole = scaled >> shift;
    let remainder = scaled & ((1u128 << shift) - 1);
    let half = 1u128 << (shift - 1);
    let round_up = remainder > half || (remainder == half && whole & 1 != 0);
    ((whole + u128::from(round_up)) as f64 / 100.0).copysign(x)
}

/// Kernels and counts for one ring radius (`_annulus_geometry`).
struct ScaleGeom {
    /// Contiguous ring runs per kernel row: (row, x_start, x_end).
    runs: Vec<(u16, u16, u16)>,
    kernel_value: f32,
    /// Bounding box of all `runs` on the kernel grid
    /// (`[y_min, y_max, x_min, x_max]`, inclusive). Every ring window of a
    /// response cell lies inside it.
    bounds: [usize; 4],
    ring_px: Vec<(i16, i16, u8)>,
    halo_px: Vec<(i16, i16, u8)>,
    ring_sizes: [u32; RING_SECTORS],
}

fn build_scale_geom(radius: f64, half_width: f64, reach: i64, conv_reach: i64) -> ScaleGeom {
    let halo_lo = radius + half_width + RING_HALO_GAP_PX;
    let mut ring_px = Vec::new();
    let mut halo_px = Vec::new();
    let mut ring_sizes = [0u32; RING_SECTORS];
    let mut ring_count = 0u32;
    let mut runs = Vec::new();
    for y in -reach..=reach {
        let mut run_start: Option<i64> = None;
        for x in -reach..=reach {
            let dist = (x as f64).hypot(y as f64);
            let ring = (dist - radius).abs() <= half_width;
            let halo = dist > halo_lo && dist <= halo_lo + 2.0 * half_width;
            let angle =
                ((y as f64).atan2(x as f64) + std::f64::consts::PI) / (2.0 * std::f64::consts::PI);
            let sector = ((angle * RING_SECTORS as f64) as usize).min(RING_SECTORS - 1) as u8;
            if ring {
                ring_px.push((x as i16, y as i16, sector));
                ring_sizes[sector as usize] += 1;
                ring_count += 1;
            }
            if halo {
                halo_px.push((x as i16, y as i16, sector));
            }
            // Kernel is clipped to ±conv_reach
            let in_kernel = x.abs() <= conv_reach && y.abs() <= conv_reach;
            match (ring && in_kernel, run_start) {
                (true, None) => run_start = Some(x),
                (false, Some(s)) => {
                    runs.push((
                        (y + conv_reach) as u16,
                        (s + conv_reach) as u16,
                        (x - 1 + conv_reach) as u16,
                    ));
                    run_start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = run_start {
            runs.push((
                (y + conv_reach) as u16,
                (s + conv_reach) as u16,
                (reach + conv_reach).min(2 * conv_reach) as u16,
            ));
        }
    }
    runs.retain(|&(ky, _, _)| i64::from(ky) <= 2 * conv_reach);
    let bounds = runs
        .iter()
        .fold(None, |acc: Option<[usize; 4]>, &(ky, xs, xe)| {
            let (ky, xs, xe) = (usize::from(ky), usize::from(xs), usize::from(xe));
            Some(match acc {
                None => [ky, ky, xs, xe],
                Some([y0, y1, x0, x1]) => [y0.min(ky), y1.max(ky), x0.min(xs), x1.max(xe)],
            })
        });
    ScaleGeom {
        bounds: bounds.unwrap_or([0; 4]),
        runs,
        kernel_value: 1.0f32 / (ring_count.max(1) as f32),
        ring_px,
        halo_px,
        ring_sizes,
    }
}

/// Red-pixel count via a summed-area table over the mask (image coordinates).
struct MaskSat<'a> {
    table: &'a [u32],
    w: usize,
    h: usize,
    pad: usize,
}

impl MaskSat<'_> {
    /// Red pixels in the rectangle `rows` x `cols` (start inclusive, end exclusive)
    /// of the grid padded by `pad`. Padded pixels are never red, so the rectangle
    /// is clamped to the image.
    fn count(&self, rows: (usize, usize), cols: (usize, usize)) -> u32 {
        let clip = |(lo, hi): (usize, usize), len: usize| {
            (
                lo.clamp(self.pad, self.pad + len) - self.pad,
                hi.clamp(self.pad, self.pad + len) - self.pad,
            )
        };
        let (y0, y1) = clip(rows, self.h);
        let (x0, x1) = clip(cols, self.w);
        if y0 >= y1 || x0 >= x1 {
            return 0;
        }
        let sw = self.w + 1;
        let t = self.table;
        (t[y1 * sw + x1] + t[y0 * sw + x0]) - (t[y0 * sw + x1] + t[y1 * sw + x0])
    }
}

/// Detects enemy champion rings in a fixed-size minimap crop and matches them to
/// the given templates. Buffers are reused across calls.
pub struct Detector {
    width: usize,
    height: usize,
    n: usize,
    templates: Vec<Template>,
    pad: usize,
    conv_reach: usize,
    scales: Vec<ScaleGeom>,
    min_separation: f64,
    half_window: usize,
    resp_w: usize,
    resp_h: usize,
    mask: Vec<u8>,
    mask_tmp: Vec<u8>,
    prefix: Vec<u32>,
    /// Summed-area table of the mask after morphology, `(height + 1) x (width + 1)`
    /// in image coordinates. Row 0 and column 0 stay 0 (never written). Everything
    /// else is fully rewritten each frame.
    sat: Vec<u32>,
    row_sum: Vec<u32>,
    responses: Vec<Vec<f32>>,
    best: Vec<f32>,
    cands: Vec<(usize, usize, f32)>,
    faces: Vec<u8>,
    face_hists: Vec<FaceHist>,
    boxes: Vec<(usize, usize)>,
    matrix: Vec<f32>,
    /// Tests only: BOUND-SKIP can be disabled to check TILE-SKIP alone bit for bit.
    #[cfg(test)]
    bound_skip: bool,
}

impl Detector {
    /// `width`/`height`: size of the crop that [`Detector::detect`] receives.
    /// All templates must share one icon size and have unique names.
    pub fn new(width: usize, height: usize, templates: Vec<Template>) -> Result<Detector, String> {
        if width == 0 || height == 0 || width > MAX_FRAME_DIM || height > MAX_FRAME_DIM {
            return Err(format!("Ausschnitt {width}x{height} nicht zulässig"));
        }
        let first = templates.first().ok_or("Keine Vorlagen")?;
        let n = first.icon_size;
        for (i, t) in templates.iter().enumerate() {
            if t.icon_size != n {
                return Err(format!("{}: Icon-Größe {} statt {n}", t.name, t.icon_size));
            }
            if t.variants.is_empty() {
                return Err(format!("{}: keine Variante", t.name));
            }
            if templates[..i].iter().any(|o| o.name == t.name) {
                return Err(format!("Vorlage doppelt: {}", t.name));
            }
        }

        let half_width = (RING_BAND_FRAC * n as f64).max(1.5);
        let radii: Vec<f64> = RING_SCALES
            .iter()
            .map(|s| (n as f64 * s / 2.0 - 1.0).max(3.0))
            .collect();
        let max_radius = radii.iter().copied().fold(f64::MIN, f64::max);
        let conv_reach = (max_radius + half_width).ceil() as i64;
        let pad = (max_radius + 3.0 * half_width + RING_HALO_GAP_PX).ceil() as i64 + 1;
        let scales: Vec<ScaleGeom> = radii
            .iter()
            .map(|&r| build_scale_geom(round2(r), round2(half_width), pad, conv_reach))
            .collect();
        let (pad, conv_reach) = (pad as usize, conv_reach as usize);
        let resp_w = width + 2 * pad - 2 * conv_reach;
        let resp_h = height + 2 * pad - 2 * conv_reach;
        let min_separation = RING_MIN_SEPARATION_FRAC * n as f64;
        Ok(Detector {
            width,
            height,
            n,
            templates,
            pad,
            conv_reach,
            half_window: ((min_separation / 2.0) as usize).max(1),
            min_separation,
            resp_w,
            resp_h,
            mask: vec![0; width * height],
            mask_tmp: vec![0; width * height],
            prefix: vec![0; height * (width + 2 * pad + 1)],
            sat: vec![0; (height + 1) * (width + 1)],
            row_sum: vec![0; resp_w],
            responses: scales.iter().map(|_| vec![0.0; resp_w * resp_h]).collect(),
            best: vec![0.0; resp_w * resp_h],
            cands: Vec::new(),
            faces: Vec::new(),
            face_hists: Vec::new(),
            boxes: Vec::new(),
            matrix: Vec::new(),
            #[cfg(test)]
            bound_skip: true,
            scales,
        })
    }

    /// Analyzes a BGRA image (`width * height * 4` bytes, no gaps). A wrong length
    /// or no match returns an empty list.
    pub fn detect(&mut self, bgra: &[u8], timestamp: f64) -> Vec<Sighting> {
        let (w, h) = (self.width, self.height);
        if bgra.len() != w * h * 4 {
            return Vec::new();
        }
        if !self.build_mask(bgra) {
            return Vec::new();
        }
        let centers = self.annulus_centers();
        if centers.is_empty() {
            return Vec::new();
        }
        self.score_and_assign(bgra, &centers, timestamp)
    }

    /// Builds the red mask with closing. Returns `false` when the raw mask is
    /// completely empty. Then `mask` stays 0 throughout (morphology of an empty
    /// mask is empty), and the ring search and identification are skipped.
    fn build_mask(&mut self, bgra: &[u8]) -> bool {
        let mut any_red = false;
        for (m, px) in self.mask.iter_mut().zip(bgra.as_chunks::<4>().0) {
            let red = is_red_prefiltered(px[0], px[1], px[2]);
            any_red |= red;
            *m = if red { 255 } else { 0 };
        }
        if !any_red {
            return false;
        }
        // dilate; dilate; erode (closing) with 3x3, border ignored as in OpenCV
        morph3(
            &mut self.mask,
            &mut self.mask_tmp,
            self.width,
            self.height,
            true,
        );
        morph3(
            &mut self.mask,
            &mut self.mask_tmp,
            self.width,
            self.height,
            true,
        );
        morph3(
            &mut self.mask,
            &mut self.mask_tmp,
            self.width,
            self.height,
            false,
        );
        true
    }

    fn annulus_centers(&mut self) -> Vec<(i32, i32)> {
        let (w, h, pad) = (self.width, self.height, self.pad);
        let (rw, rh) = (self.resp_w, self.resp_h);
        let pw = w + 2 * pad;
        let sw = w + 1;
        for (y, row) in self.mask.chunks_exact(w).enumerate() {
            // Row prefix sums of the mask at the padded width. The padding is never
            // red, so the left part stays 0 and the right part repeats the row total.
            let line = &mut self.prefix[y * (pw + 1)..(y + 1) * (pw + 1)];
            line[..=pad].fill(0);
            let mut run = 0u32;
            for (out, &m) in line[pad + 1..=pad + w].iter_mut().zip(row) {
                run += u32::from(m != 0);
                *out = run;
            }
            line[pad + w + 1..].fill(run);
            // Summed-area table of the finished mask (image coordinates) for the tile
            // check: the row above plus this row's prefix sums.
            let (above, below) = self.sat.split_at_mut((y + 1) * sw);
            let previous = &above[y * sw + 1..];
            for ((cell, &up), &left) in below[1..sw]
                .iter_mut()
                .zip(previous)
                .zip(&line[pad + 1..=pad + w])
            {
                *cell = up + left;
            }
        }
        let sat = MaskSat {
            table: &self.sat,
            w,
            h,
            pad,
        };
        #[cfg(test)]
        let bound_skip = self.bound_skip;
        #[cfg(not(test))]
        let bound_skip = true;
        for (s, geom) in self.scales.iter().enumerate() {
            let out = &mut self.responses[s];
            let [ky_min, ky_max, kx_min, kx_max] = geom.bounds;
            for i in 0..rh {
                for j0 in (0..rw).step_by(RESPONSE_TILE) {
                    let j1 = (j0 + RESPONSE_TILE).min(rw);
                    let cells = &mut out[i * rw + j0..i * rw + j1];
                    // Rectangle that contains the ring windows of all cells in the tile
                    // (rows i+ky_min ..= i+ky_max, columns j0+kx_min ..= j1-1+kx_max,
                    // padded grid; the kernel reaches only 2*conv_reach, not pad).
                    let count = sat.count((i + ky_min, i + ky_max + 1), (j0 + kx_min, j1 + kx_max));
                    // Without red pixels the convolution is exactly 0 (TILE-SKIP). If the
                    // upper bound is also below SKIP_BOUND, no stage decides the cell
                    // (BOUND-SKIP, proof at `SKIP_BOUND`).
                    if count == 0 || (bound_skip && count as f32 * geom.kernel_value < SKIP_BOUND) {
                        cells.fill(0.0);
                        continue;
                    }
                    let row_sum = &mut self.row_sum[..j1 - j0];
                    row_sum.fill(0);
                    for &(ky, xs, xe) in &geom.runs {
                        let row = i + usize::from(ky);
                        if row < pad || row >= pad + h {
                            continue;
                        }
                        let base = (row - pad) * (pw + 1);
                        let (lo, hi) =
                            (base + usize::from(xs) + j0, base + usize::from(xe) + 1 + j0);
                        let (hi_row, lo_row) = (
                            &self.prefix[hi..hi + row_sum.len()],
                            &self.prefix[lo..lo + row_sum.len()],
                        );
                        for (acc, (&a, &b)) in row_sum.iter_mut().zip(hi_row.iter().zip(lo_row)) {
                            *acc += a - b;
                        }
                    }
                    for (o, &sum) in cells.iter_mut().zip(row_sum.iter()) {
                        *o = sum as f32 * geom.kernel_value;
                    }
                }
            }
        }
        self.best.copy_from_slice(&self.responses[0]);
        for resp in &self.responses[1..] {
            for (b, &r) in self.best.iter_mut().zip(resp) {
                if r > *b {
                    *b = r;
                }
            }
        }
        // A candidate is a cell of at least RING_MIN_COVERAGE that no cell of its
        // 5x5 window exceeds (`cv2.dilate` with a 5x5 ones kernel, border
        // ignored). Only those cells need their window's maximum, so it is taken
        // here instead of filtering the whole grid. The values are finite and never
        // -0.0, so the maximum does not depend on the order it is taken in.
        let min_cov_f32 = RING_MIN_COVERAGE as f32;
        self.cands.clear();
        for y in 0..rh {
            let rows = y.saturating_sub(2)..(y + 3).min(rh);
            for x in 0..rw {
                let value = self.best[y * rw + x];
                if value < min_cov_f32 {
                    continue;
                }
                let (x0, x1) = (x.saturating_sub(2), (x + 3).min(rw));
                let peak = rows.clone().all(|yy| {
                    self.best[yy * rw + x0..yy * rw + x1]
                        .iter()
                        .all(|&other| other <= value)
                });
                if peak {
                    self.cands.push((y, x, value));
                }
            }
        }
        self.cands.sort_by(|a, b| b.2.total_cmp(&a.2));

        let off = self.conv_reach as i64 - pad as i64;
        let sep2 = self.min_separation * self.min_separation;
        let half = self.half_window;
        let mut kept: Vec<(i32, i32, Vec<usize>)> = Vec::new();
        for &(y, x, _) in &self.cands {
            let peak = self.best[y * rw + x];
            let (y0, y1) = (y.saturating_sub(half), (y + half + 1).min(rh));
            let (x0, x1) = (x.saturating_sub(half), (x + half + 1).min(rw));
            let (mut sy, mut sx, mut count) = (0i64, 0i64, 0i64);
            let floor = peak - PLATEAU_TOL;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    if self.best[yy * rw + xx] >= floor {
                        sy += (yy - y0) as i64;
                        sx += (xx - x0) as i64;
                        count += 1;
                    }
                }
            }
            if count == 0 {
                continue;
            }
            let cy = y0 as i64 + (sy as f64 / count as f64).round_ties_even() as i64 + off;
            let cx = x0 as i64 + (sx as f64 / count as f64).round_ties_even() as i64 + off;
            if cx < 0 || cy < 0 || cx >= w as i64 || cy >= h as i64 {
                continue;
            }
            let (cx, cy) = (cx as i32, cy as i32);
            if kept.iter().any(|&(kx, ky, _)| {
                let (dx, dy) = (f64::from(cx - kx), f64::from(cy - ky));
                dx * dx + dy * dy < sep2
            }) {
                continue;
            }
            let vals: Vec<f64> = self
                .responses
                .iter()
                .map(|r| f64::from(r[y * rw + x]))
                .collect();
            let mut order: Vec<usize> = (0..vals.len())
                .filter(|&i| vals[i] >= RING_MIN_COVERAGE)
                .collect();
            order.sort_by(|&a, &b| {
                vals[b].total_cmp(&vals[a]).then(
                    (RING_SCALES[a] - 1.0)
                        .abs()
                        .total_cmp(&(RING_SCALES[b] - 1.0).abs()),
                )
            });
            kept.push((cx, cy, order));
            if kept.len() >= RING_MAX_CANDIDATES {
                break;
            }
        }
        kept.into_iter()
            .filter(|(cx, cy, order)| {
                order
                    .iter()
                    .any(|&g| self.validate_ring(*cx, *cy, &self.scales[g]))
            })
            .map(|(cx, cy, _)| (cx, cy))
            .collect()
    }

    /// Coverage and free outer ring around (cx, cy), using only pixels inside the
    /// image (`_validate_ring`).
    fn validate_ring(&self, cx: i32, cy: i32, geom: &ScaleGeom) -> bool {
        let (w, h) = (self.width as i32, self.height as i32);
        let at = |dx: i16, dy: i16| -> Option<bool> {
            let (x, y) = (cx + i32::from(dx), cy + i32::from(dy));
            (x >= 0 && y >= 0 && x < w && y < h)
                .then(|| self.mask[y as usize * self.width + x as usize] != 0)
        };
        let mut halo_n = [0u32; RING_SECTORS];
        let mut halo_red = [0u32; RING_SECTORS];
        for &(dx, dy, s) in &geom.halo_px {
            if let Some(red) = at(dx, dy) {
                halo_n[s as usize] += 1;
                halo_red[s as usize] += u32::from(red);
            }
        }
        let total_n: u32 = halo_n.iter().sum();
        if total_n > 0 {
            let total_red: u32 = halo_red.iter().sum();
            if f64::from(total_red) / f64::from(total_n) > RING_MAX_HALO {
                return false;
            }
        }
        let mut ring_n = [0u32; RING_SECTORS];
        let mut ring_red = [0u32; RING_SECTORS];
        for &(dx, dy, s) in &geom.ring_px {
            if let Some(red) = at(dx, dy) {
                ring_n[s as usize] += 1;
                ring_red[s as usize] += u32::from(red);
            }
        }
        let (mut usable, mut edge) = (0u32, 0u32);
        for s in 0..RING_SECTORS {
            if f64::from(ring_n[s]) < SECTOR_IN_FRAME_FRAC * f64::from(geom.ring_sizes[s]) {
                continue;
            }
            usable += 1;
            if f64::from(ring_red[s]) >= RING_SECTOR_RED_FRAC * f64::from(ring_n[s].max(1))
                && f64::from(halo_red[s]) <= RING_SECTOR_HALO_FRAC * f64::from(halo_n[s].max(1))
            {
                edge += 1;
            }
        }
        if (usable as usize) * 2 < RING_SECTORS {
            return false;
        }
        f64::from(edge) >= RING_MIN_CLOSURE * f64::from(usable)
    }

    fn score_and_assign(
        &mut self,
        bgra: &[u8],
        centers: &[(i32, i32)],
        timestamp: f64,
    ) -> Vec<Sighting> {
        let (w, h, n) = (self.width, self.height, self.n);
        if w < n || h < n {
            return Vec::new();
        }
        let p = n / FACE_CROP_PADDING;
        let f = n - 2 * p;
        self.faces.clear();
        self.boxes.clear();
        if self.face_hists.len() < centers.len() {
            self.face_hists
                .resize(centers.len(), [0.0; HIST_H_BINS * HIST_S_BINS]);
        }
        for (d, &(cx, cy)) in centers.iter().enumerate() {
            let (x1, y1) = clamp_box(i64::from(cx), i64::from(cy), n, w, h);
            self.boxes.push((x1, y1));
            let start = self.faces.len();
            for y in y1 + p..y1 + n - p {
                for x in x1 + p..x1 + n - p {
                    let i = (y * w + x) * 4;
                    self.faces.extend_from_slice(&bgra[i..i + 3]);
                }
            }
            fill_face_hist(&self.faces[start..], &mut self.face_hists[d]);
        }
        let (nd, nt) = (centers.len(), self.templates.len());
        let face_len = f * f * 3;
        self.matrix.clear();
        self.matrix.resize(nd * nt, -1.0);
        for d in 0..nd {
            let live = &self.faces[d * face_len..(d + 1) * face_len];
            for (t, tpl) in self.templates.iter().enumerate() {
                let mut best: Option<f64> = None;
                for v in &tpl.variants {
                    let tm = tm_ccoeff_normed(live, &v.face);
                    if tm == -1.0 || !tm.is_finite() {
                        continue;
                    }
                    let hist = hist_correl(&self.face_hists[d], &v.hist);
                    let combined = if hist == -1.0 || !hist.is_finite() {
                        f64::from(tm)
                    } else {
                        (1.0 - HIST_WEIGHT) * f64::from(tm) + HIST_WEIGHT * hist
                    };
                    if best.is_none_or(|b| combined > b) {
                        best = Some(combined);
                    }
                }
                if let Some(score) = best {
                    self.matrix[d * nt + t] = score as f32;
                }
            }
        }
        // Global greedy: take the largest value (first in row order), then lock its row and column.
        let mut assigned: Vec<Option<(usize, f64)>> = vec![None; nd];
        loop {
            let mut at = 0usize;
            let mut top = f32::MIN;
            for (i, &v) in self.matrix.iter().enumerate() {
                if v > top {
                    top = v;
                    at = i;
                }
            }
            if self.matrix.is_empty() || f64::from(top) < MIN_CLASSIFICATION_CONFIDENCE {
                break;
            }
            let (d, t) = (at / nt, at % nt);
            assigned[d] = Some((t, f64::from(top)));
            self.matrix[d * nt..(d + 1) * nt].fill(-1.0);
            for row in 0..nd {
                self.matrix[row * nt + t] = -1.0;
            }
        }
        assigned
            .iter()
            .enumerate()
            .filter_map(|(d, a)| {
                let (t, confidence) = (*a)?;
                let (x1, y1) = self.boxes[d];
                Some(Sighting {
                    champion: self.templates[t].name.clone(),
                    x: ((x1 + x1 + n) / 2) as f64 / w as f64,
                    y: ((y1 + y1 + n) / 2) as f64 / h as f64,
                    confidence,
                    timestamp,
                })
            })
            .collect()
    }
}

/// Top-left corner of the n x n box around (cx, cy), shifted inward (`clamp_box`).
fn clamp_box(cx: i64, cy: i64, n: usize, w: usize, h: usize) -> (usize, usize) {
    let (half, n, w, h) = ((n / 2) as i64, n as i64, w as i64, h as i64);
    let mut x1 = (cx - half).max(0);
    let mut y1 = (cy - half).max(0);
    if x1 + n > w {
        x1 = (w - n).max(0);
    }
    if y1 + n > h {
        y1 = (h - n).max(0);
    }
    (x1 as usize, y1 as usize)
}

/// 3x3 dilation (`grow`) or erosion of the 0/255 mask. Pixels outside do not count.
fn morph3(mask: &mut [u8], tmp: &mut [u8], w: usize, h: usize, grow: bool) {
    if grow {
        morph3_with(mask, tmp, w, h, u8::max);
    } else {
        morph3_with(mask, tmp, w, h, u8::min);
    }
}

/// [`morph3`] as a row pass into `tmp` and a column pass back into `mask`, each
/// combining whole shifted rows, so edge pixels simply have one neighbour fewer
/// and no pixel is tested for being at an edge.
fn morph3_with(mask: &mut [u8], tmp: &mut [u8], w: usize, h: usize, pick: impl Fn(u8, u8) -> u8) {
    for (src, dst) in mask.chunks_exact(w).zip(tmp.chunks_exact_mut(w)) {
        dst.copy_from_slice(src);
        for (out, &left) in dst[1..].iter_mut().zip(src) {
            *out = pick(*out, left);
        }
        for (out, &right) in dst.iter_mut().zip(&src[1..]) {
            *out = pick(*out, right);
        }
    }
    for (y, out) in mask.chunks_exact_mut(w).enumerate() {
        out.copy_from_slice(&tmp[y * w..(y + 1) * w]);
        if y > 0 {
            for (out, &up) in out.iter_mut().zip(&tmp[(y - 1) * w..y * w]) {
                *out = pick(*out, up);
            }
        }
        if y + 1 < h {
            for (out, &down) in out.iter_mut().zip(&tmp[(y + 1) * w..(y + 2) * w]) {
                *out = pick(*out, down);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes(
        width: u32,
        height: u32,
        color: png::ColorType,
        depth: png::BitDepth,
        pixels: &[u8],
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, width, height);
            encoder.set_color(color);
            encoder.set_depth(depth);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(pixels).unwrap();
        }
        bytes
    }

    fn gray_alpha_png(wide: bool) -> Vec<u8> {
        let mut pixels = Vec::new();
        for _y in 0..8 {
            for x in 0..8 {
                if wide {
                    pixels.extend_from_slice(&0xc8ffu16.to_be_bytes());
                    pixels.extend_from_slice(&[0u16, 0x8000, 0xffff, 0x0100][x % 4].to_be_bytes());
                } else {
                    pixels.extend_from_slice(&[200, [0, 128, 255, 1][x % 4]]);
                }
            }
        }
        png_bytes(
            8,
            8,
            png::ColorType::GrayscaleAlpha,
            if wide {
                png::BitDepth::Sixteen
            } else {
                png::BitDepth::Eight
            },
            &pixels,
        )
    }

    #[test]
    fn resize_matches_default_opencv_linear_bytes() {
        // OpenCV 4.13 INTER_LINEAR, including border interpolation and >>4/>>16.
        let mut source = Vec::new();
        for y in 0..5 {
            for x in 0..3 {
                for c in 0..3 {
                    source.push(((x * 47 + y * 31 + c * 73 + 19) % 256) as u8);
                }
            }
        }
        assert_eq!(
            resize_linear(&source, 3, 5, 4),
            [
                23, 96, 169, 52, 125, 198, 87, 160, 137, 117, 190, 7, 62, 135, 208, 91, 164, 177,
                126, 199, 116, 156, 229, 46, 100, 173, 86, 130, 203, 56, 165, 178, 55, 194, 107,
                84, 139, 212, 29, 168, 101, 58, 204, 41, 94, 233, 50, 123,
            ]
        );
    }

    #[test]
    fn resize_preserves_identity_and_twofold_area_rounding() {
        let source = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        assert_eq!(resize_linear(&source, 2, 2, 2), source);
        assert_eq!(resize_linear(&source, 2, 2, 1), [5, 6, 7]);
    }

    #[test]
    fn round2_matches_python_for_all_permitted_icon_sizes() {
        let expected_hundredths = [
            150, 150, 150, 150, 150, 150, 150, 150, 150, 150, 150, 150, 150, 150, 150, 150, 150,
            150, 150, 150, 154, 159, 165, 171, 176, 181, 187, 193, 198, 204, 209, 215, 220, 225,
            231, 237, 242, 248, 253, 258, 264, 269, 275, 281, 286, 292, 297, 302, 308, 314, 319,
            325, 330, 335, 341, 346, 352, 358, 363, 369, 374, 379, 385, 390, 396, 401, 407, 412,
            418, 424, 429, 434, 440, 446, 451, 457, 462, 467, 473, 479, 484, 490, 495, 500, 506,
            512, 517, 522, 528, 533, 539, 545, 550, 555, 561, 567, 572, 578, 583, 588, 594, 600,
            605, 611, 616, 621, 627, 633, 638, 643, 649, 654, 660, 666, 671, 676, 682, 688, 693,
            699, 704,
        ];
        for (n, hundredths) in (MIN_ICON_SIZE..=MAX_ICON_SIZE).zip(expected_hundredths) {
            let expected = f64::from(hundredths) / 100.0;
            assert_eq!(
                round2((RING_BAND_FRAC * n as f64).max(1.5)),
                expected,
                "N={n}"
            );
        }
        assert_eq!(round2(2.675), 2.67);
        assert_eq!(round2(1.125), 1.12);
        assert_eq!(round2(1.375), 1.38);
        assert_eq!(round2(-2.675), -2.67);
    }

    #[test]
    fn odd_icon_ring_geometry_uses_python_decimal_rounding() {
        let g = build_scale_geom(23.5, round2(0.055 * 49.0), 40, 30);
        assert_eq!(g.ring_px.len(), 800);
        assert_eq!(g.halo_px.len(), 1024);
    }

    #[test]
    fn grayscale_alpha_is_composited_before_resize_for_both_depths() {
        for wide in [false, true] {
            let bytes = gray_alpha_png(wide);
            let variant = build_variant(&bytes, 8).unwrap();
            let row = [200, 200, 200, 1, 1, 1, 0, 0, 0, 100, 100, 100];
            assert_eq!(variant.face, row.repeat(4), "wide={wide}");
        }
    }

    #[test]
    fn rgba_is_composited_before_resize_for_both_depths() {
        for wide in [false, true] {
            let pixel: Vec<u8> = if wide {
                [0x64ffu16, 0x96ff, 0xc8ff, 0x8000]
                    .into_iter()
                    .flat_map(u16::to_be_bytes)
                    .collect()
            } else {
                vec![100, 150, 200, 128]
            };
            let bytes = png_bytes(
                8,
                8,
                png::ColorType::Rgba,
                if wide {
                    png::BitDepth::Sixteen
                } else {
                    png::BitDepth::Eight
                },
                &pixel.repeat(64),
            );
            assert_eq!(
                build_variant(&bytes, 8).unwrap().face,
                [100, 75, 50].repeat(16)
            );
        }
    }

    #[test]
    fn histogram_buffer_survives_fewer_candidates_and_is_refilled() {
        let primary = gray_alpha_png(false);
        let template = Template::from_png("A".into(), &primary, 8).unwrap();
        let mut detector = Detector::new(20, 20, vec![template]).unwrap();
        let frame = [10, 90, 180, 255].repeat(400);
        let _ = detector.score_and_assign(&frame, &[(5, 5), (15, 15)], 1.0);
        let pointer = detector.face_hists.as_ptr();
        let expected = detector.face_hists[0];
        detector.face_hists[0].fill(999.0);
        let _ = detector.score_and_assign(&frame, &[(5, 5)], 2.0);
        assert_eq!(detector.face_hists.as_ptr(), pointer);
        assert_eq!(detector.face_hists.len(), 2);
        assert_eq!(detector.face_hists[0], expected);
    }

    #[test]
    fn png_validation_decodes_payload_and_invalid_variants_do_not_replace_primary() {
        let bytes = gray_alpha_png(false);
        assert!(png_is_valid(&bytes));
        assert!(!png_is_valid(&bytes[..8]));
        assert!(!png_is_valid(&bytes[..bytes.len() / 2]));
        let mut template = Template::from_png("A".into(), &bytes, 8).unwrap();
        assert!(template.add_variant_png(&bytes[..8]).is_err());
        assert_eq!(template.variants.len(), 1);
    }

    #[test]
    fn a_valid_second_variant_is_stored_alongside_the_primary() {
        let primary = gray_alpha_png(false);
        let mut template = Template::from_png("A".into(), &primary, 8).unwrap();
        let pixel: Vec<u8> = vec![100, 150, 200, 128];
        let secondary = png_bytes(
            8,
            8,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &pixel.repeat(64),
        );
        template.add_variant_png(&secondary).unwrap();
        assert_eq!(template.variants.len(), 2);
        // Alpha-composited onto black at the template size, as in the RGBA test.
        assert_eq!(template.variants[1].face, [100, 75, 50].repeat(16));
        assert_ne!(template.variants[0].face, template.variants[1].face);
    }

    #[test]
    fn detector_handles_odd_edge_crops_and_wrong_lengths() {
        let bytes = gray_alpha_png(false);
        for n in MIN_ICON_SIZE..=MAX_ICON_SIZE {
            let template = Template::from_png("A".into(), &bytes, n).unwrap();
            let mut detector = Detector::new(129, 131, vec![template]).unwrap();
            assert!(detector.detect(&[1, 2, 3], 1.0).is_empty());
            let frame = [20, 40, 60, 255].repeat(129 * 131);
            let _ = detector.score_and_assign(&frame, &[(0, 0), (128, 130)], 1.0);
        }
    }

    // Faces from verification/portrait-{a,b}.png after cv2.resize(28,28), crop 7:21.
    const PORTRAIT_A_FACE: [u8; 588] = [
        99, 70, 129, 120, 70, 157, 123, 158, 39, 81, 171, 75, 163, 65, 176, 122, 126, 167, 155, 61,
        120, 107, 137, 71, 142, 148, 143, 143, 120, 89, 89, 123, 167, 146, 153, 167, 140, 170, 127,
        161, 132, 148, 95, 94, 167, 95, 156, 143, 51, 110, 73, 96, 139, 127, 103, 79, 139, 125,
        134, 147, 93, 116, 141, 64, 157, 140, 128, 135, 129, 111, 99, 136, 118, 156, 76, 165, 135,
        139, 118, 196, 116, 153, 138, 132, 136, 87, 176, 60, 205, 81, 152, 193, 142, 118, 191, 94,
        166, 96, 99, 80, 126, 155, 167, 115, 70, 93, 120, 64, 87, 83, 150, 33, 33, 45, 137, 96,
        132, 41, 93, 71, 147, 123, 169, 110, 114, 67, 123, 168, 118, 112, 181, 146, 176, 82, 158,
        141, 56, 73, 83, 127, 59, 100, 103, 94, 126, 92, 157, 57, 167, 112, 54, 124, 121, 113, 109,
        95, 77, 105, 116, 60, 158, 139, 174, 137, 152, 121, 195, 154, 190, 120, 172, 77, 163, 90,
        158, 51, 43, 128, 54, 120, 209, 38, 106, 139, 52, 158, 178, 114, 77, 117, 52, 136, 171, 58,
        129, 84, 91, 120, 135, 175, 191, 50, 63, 84, 61, 93, 151, 74, 126, 204, 117, 202, 123, 139,
        135, 114, 166, 66, 121, 66, 124, 78, 149, 56, 160, 78, 145, 154, 82, 144, 68, 126, 152,
        135, 112, 86, 94, 141, 177, 129, 86, 106, 125, 156, 102, 121, 138, 76, 64, 119, 61, 123,
        155, 170, 168, 101, 118, 125, 72, 44, 145, 113, 106, 103, 66, 113, 140, 124, 122, 147, 69,
        195, 139, 179, 151, 91, 124, 55, 151, 80, 205, 109, 134, 136, 55, 182, 182, 82, 103, 151,
        125, 126, 128, 99, 83, 186, 139, 157, 99, 81, 188, 167, 73, 115, 127, 66, 55, 104, 123,
        138, 168, 131, 163, 62, 94, 123, 101, 134, 122, 119, 171, 50, 116, 95, 74, 147, 157, 148,
        124, 116, 143, 158, 93, 89, 94, 118, 133, 155, 99, 110, 159, 93, 143, 147, 138, 178, 131,
        125, 78, 136, 187, 75, 176, 64, 88, 142, 154, 119, 119, 181, 115, 88, 122, 55, 70, 63, 95,
        127, 123, 116, 124, 66, 189, 177, 156, 98, 164, 139, 139, 81, 90, 197, 82, 164, 158, 197,
        172, 165, 158, 119, 200, 71, 95, 167, 155, 210, 150, 160, 128, 108, 110, 61, 59, 120, 157,
        192, 122, 55, 193, 117, 118, 129, 43, 47, 155, 126, 194, 83, 128, 73, 97, 98, 114, 107,
        168, 99, 50, 147, 86, 117, 95, 88, 89, 116, 185, 188, 97, 150, 136, 160, 147, 65, 71, 97,
        125, 110, 117, 126, 143, 145, 144, 95, 129, 105, 118, 209, 138, 73, 142, 167, 125, 165,
        156, 146, 171, 83, 114, 47, 80, 103, 67, 72, 161, 173, 173, 108, 162, 73, 140, 182, 64,
        144, 157, 157, 94, 135, 150, 107, 173, 48, 171, 101, 122, 102, 132, 170, 134, 163, 148,
        154, 140, 125, 47, 52, 138, 202, 58, 131, 117, 88, 134, 94, 188, 103, 154, 145, 81, 149,
        59, 74, 116, 159, 63, 122, 93, 83, 79, 127, 139, 115, 67, 176, 161, 180, 145, 121, 163,
        171, 118, 170, 91, 141, 73, 105, 137, 89, 143, 128, 132, 175, 138, 147, 68, 50, 106, 166,
        89, 81, 108, 90, 70, 101, 158, 138, 108, 161, 114, 183, 103, 64, 138, 202, 156, 164, 169,
        108, 54, 123, 83, 77, 153, 80, 86, 111, 118, 89, 88, 85,
    ];
    const PORTRAIT_B_FACE: [u8; 588] = [
        111, 92, 123, 106, 120, 120, 160, 126, 193, 101, 63, 55, 77, 48, 120, 125, 86, 123, 169,
        83, 145, 86, 104, 98, 75, 76, 92, 52, 188, 113, 94, 119, 67, 95, 73, 178, 91, 71, 145, 94,
        96, 88, 126, 124, 125, 72, 133, 134, 76, 119, 144, 147, 119, 119, 128, 88, 114, 78, 92, 98,
        39, 140, 127, 121, 136, 126, 120, 128, 163, 165, 147, 119, 106, 141, 103, 107, 123, 184,
        121, 112, 80, 73, 110, 127, 91, 125, 209, 98, 84, 206, 192, 102, 191, 147, 67, 63, 142, 75,
        65, 62, 77, 178, 69, 106, 105, 169, 116, 96, 53, 158, 139, 148, 52, 116, 92, 90, 74, 99,
        103, 158, 156, 99, 115, 82, 167, 151, 65, 91, 129, 90, 111, 136, 127, 158, 102, 96, 134,
        144, 199, 157, 34, 113, 52, 93, 126, 111, 81, 90, 150, 118, 110, 146, 124, 113, 124, 43,
        104, 77, 162, 93, 174, 153, 94, 97, 79, 125, 119, 169, 152, 87, 106, 121, 168, 190, 190,
        108, 133, 39, 118, 87, 37, 112, 29, 82, 151, 109, 78, 78, 164, 108, 91, 151, 67, 177, 158,
        91, 44, 187, 122, 76, 115, 57, 41, 106, 94, 78, 115, 174, 172, 175, 146, 151, 169, 160, 95,
        82, 155, 139, 130, 169, 89, 124, 46, 109, 118, 121, 34, 149, 78, 152, 136, 133, 143, 133,
        71, 99, 194, 120, 188, 120, 91, 135, 154, 150, 150, 55, 149, 117, 103, 122, 90, 108, 181,
        83, 193, 162, 172, 161, 79, 168, 162, 116, 183, 101, 170, 50, 126, 155, 84, 63, 77, 101,
        150, 159, 135, 48, 47, 127, 109, 114, 71, 78, 122, 152, 83, 82, 126, 159, 114, 75, 122,
        125, 165, 64, 176, 84, 143, 170, 129, 141, 62, 174, 121, 67, 106, 134, 122, 101, 155, 75,
        206, 126, 100, 98, 74, 172, 130, 146, 185, 90, 124, 78, 125, 32, 44, 74, 122, 145, 71, 157,
        58, 158, 131, 65, 75, 150, 126, 133, 173, 149, 163, 92, 94, 41, 136, 88, 141, 127, 145,
        110, 46, 73, 139, 135, 104, 71, 158, 158, 87, 140, 170, 91, 137, 93, 148, 65, 90, 118, 128,
        179, 158, 116, 159, 141, 118, 129, 146, 129, 205, 72, 82, 187, 199, 148, 125, 128, 201,
        114, 157, 176, 112, 35, 59, 125, 181, 98, 99, 66, 104, 97, 154, 119, 73, 87, 124, 144, 177,
        48, 124, 117, 66, 133, 134, 39, 96, 91, 108, 183, 57, 163, 137, 159, 144, 117, 140, 55,
        171, 166, 164, 126, 109, 92, 147, 141, 87, 112, 135, 178, 109, 96, 138, 73, 49, 153, 132,
        121, 169, 81, 148, 71, 125, 139, 60, 77, 130, 148, 96, 171, 66, 174, 55, 122, 165, 147, 95,
        54, 90, 93, 203, 53, 143, 157, 79, 141, 202, 118, 205, 90, 142, 56, 63, 63, 84, 133, 128,
        165, 148, 121, 129, 40, 52, 42, 108, 72, 101, 103, 147, 85, 141, 105, 96, 164, 131, 111,
        67, 92, 148, 135, 147, 166, 207, 152, 189, 96, 104, 128, 83, 114, 131, 93, 113, 130, 139,
        79, 143, 99, 110, 134, 75, 110, 118, 88, 187, 123, 112, 154, 108, 81, 154, 119, 115, 144,
        134, 172, 151, 120, 62, 69, 174, 128, 127, 137, 207, 186, 98, 107, 109, 110, 89, 192, 163,
        124, 125, 141, 159, 166, 70, 158, 173, 171, 131, 169, 102, 97, 197, 170, 129, 122, 92, 68,
        51, 76, 173, 145, 141, 133, 103, 99,
    ];

    #[test]
    fn portrait_pair_matches_opencv_scoring_oracle() {
        let tm = tm_ccoeff_normed(&PORTRAIT_A_FACE, &PORTRAIT_B_FACE);
        let mut a = [0.0; HIST_H_BINS * HIST_S_BINS];
        let mut b = a;
        fill_face_hist(&PORTRAIT_A_FACE, &mut a);
        fill_face_hist(&PORTRAIT_B_FACE, &mut b);
        let hist = hist_correl(&a, &b);
        let combined = 0.7 * f64::from(tm) + 0.3 * hist;
        assert_eq!(f64::from(tm), 0.08072487264871597);
        assert_eq!(hist, 0.03233274172389845);
        assert_eq!(combined, 0.06620723337127071);
    }

    #[test]
    fn red_prefilter_equals_is_red_for_all_bgr_values() {
        for v in 0u32..(1 << 24) {
            let (b, g, r) = ((v >> 16) as u8, (v >> 8) as u8, v as u8);
            assert_eq!(
                is_red_prefiltered(b, g, r),
                is_red(b, g, r),
                "b={b} g={g} r={r}"
            );
        }
    }

    /// Frozen pre-change algorithm of `Detector::build_mask` (no pre-filter, no
    /// early exit, per-pixel morphology). Writes into `det.mask`.
    fn reference_build_mask(det: &mut Detector, bgra: &[u8]) {
        for (m, px) in det.mask.iter_mut().zip(bgra.as_chunks::<4>().0) {
            *m = if is_red(px[0], px[1], px[2]) { 255 } else { 0 };
        }
        let (w, h) = (det.width, det.height);
        reference_morph3(&mut det.mask, &mut det.mask_tmp, w, h, true);
        reference_morph3(&mut det.mask, &mut det.mask_tmp, w, h, true);
        reference_morph3(&mut det.mask, &mut det.mask_tmp, w, h, false);
    }

    /// Frozen pre-change `morph3`: every pixel tests its own neighbours.
    fn reference_morph3(mask: &mut [u8], tmp: &mut [u8], w: usize, h: usize, grow: bool) {
        let pick = |a: u8, b: u8| if grow { a.max(b) } else { a.min(b) };
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let mut v = mask[row + x];
                if x > 0 {
                    v = pick(v, mask[row + x - 1]);
                }
                if x + 1 < w {
                    v = pick(v, mask[row + x + 1]);
                }
                tmp[row + x] = v;
            }
        }
        for y in 0..h {
            for x in 0..w {
                let mut v = tmp[y * w + x];
                if y > 0 {
                    v = pick(v, tmp[(y - 1) * w + x]);
                }
                if y + 1 < h {
                    v = pick(v, tmp[(y + 1) * w + x]);
                }
                mask[y * w + x] = v;
            }
        }
    }

    /// Frozen pre-change 5x5 maximum filter over the whole grid (`cv2.dilate`
    /// with a 5x5 ones kernel, border ignored).
    fn max_filter5(src: &[f32], dst: &mut [f32], tmp: &mut [f32], w: usize, h: usize) {
        for y in 0..h {
            for x in 0..w {
                let (lo, hi) = (x.saturating_sub(2), (x + 3).min(w));
                tmp[y * w + x] = src[y * w + lo..y * w + hi]
                    .iter()
                    .copied()
                    .fold(f32::MIN, f32::max);
            }
        }
        for y in 0..h {
            let (lo, hi) = (y.saturating_sub(2), (y + 3).min(h));
            for x in 0..w {
                dst[y * w + x] = (lo..hi).map(|yy| tmp[yy * w + x]).fold(f32::MIN, f32::max);
            }
        }
    }

    /// Frozen pre-change algorithm of `Detector::annulus_centers` (full convolution
    /// per response cell). Works on its own buffers and returns the centers along
    /// with the response grids of all scales.
    fn reference_annulus_centers(det: &Detector) -> (Vec<(i32, i32)>, Vec<Vec<f32>>) {
        let (w, h, pad) = (det.width, det.height, det.pad);
        let (rw, rh) = (det.resp_w, det.resp_h);
        let pw = w + 2 * pad;
        let mut prefix = vec![0u32; h * (pw + 1)];
        let mut row_sum = vec![0u32; rw];
        for y in 0..h {
            let base = y * (pw + 1);
            prefix[base] = 0;
            for xp in 0..pw {
                let red = xp >= pad && xp < pad + w && det.mask[y * w + xp - pad] != 0;
                prefix[base + xp + 1] = prefix[base + xp] + u32::from(red);
            }
        }
        let mut responses: Vec<Vec<f32>> = det.scales.iter().map(|_| vec![0.0; rw * rh]).collect();
        for (s, geom) in det.scales.iter().enumerate() {
            let out = &mut responses[s];
            for i in 0..rh {
                row_sum.fill(0);
                for &(ky, xs, xe) in &geom.runs {
                    let row = i + usize::from(ky);
                    if row < pad || row >= pad + h {
                        continue;
                    }
                    let base = (row - pad) * (pw + 1);
                    let (lo, hi) = (base + usize::from(xs), base + usize::from(xe) + 1);
                    for (j, acc) in row_sum.iter_mut().enumerate() {
                        *acc += prefix[hi + j] - prefix[lo + j];
                    }
                }
                for (o, &sum) in out[i * rw..(i + 1) * rw].iter_mut().zip(&row_sum) {
                    *o = sum as f32 * geom.kernel_value;
                }
            }
        }
        let mut best = responses[0].clone();
        for resp in &responses[1..] {
            for (b, &r) in best.iter_mut().zip(resp) {
                if r > *b {
                    *b = r;
                }
            }
        }
        let mut dilated = vec![0.0f32; rw * rh];
        let mut dilate_tmp = vec![0.0f32; rw * rh];
        max_filter5(&best, &mut dilated, &mut dilate_tmp, rw, rh);

        let min_cov_f32 = RING_MIN_COVERAGE as f32;
        let mut cands: Vec<(usize, usize, f32)> = Vec::new();
        for y in 0..rh {
            for x in 0..rw {
                let i = y * rw + x;
                if best[i] >= min_cov_f32 && best[i] >= dilated[i] {
                    cands.push((y, x, best[i]));
                }
            }
        }
        cands.sort_by(|a, b| b.2.total_cmp(&a.2));

        let off = det.conv_reach as i64 - pad as i64;
        let sep2 = det.min_separation * det.min_separation;
        let half = det.half_window;
        let mut kept: Vec<(i32, i32, Vec<usize>)> = Vec::new();
        for &(y, x, _) in &cands {
            let peak = best[y * rw + x];
            let (y0, y1) = (y.saturating_sub(half), (y + half + 1).min(rh));
            let (x0, x1) = (x.saturating_sub(half), (x + half + 1).min(rw));
            let (mut sy, mut sx, mut count) = (0i64, 0i64, 0i64);
            let floor = peak - PLATEAU_TOL;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    if best[yy * rw + xx] >= floor {
                        sy += (yy - y0) as i64;
                        sx += (xx - x0) as i64;
                        count += 1;
                    }
                }
            }
            if count == 0 {
                continue;
            }
            let cy = y0 as i64 + (sy as f64 / count as f64).round_ties_even() as i64 + off;
            let cx = x0 as i64 + (sx as f64 / count as f64).round_ties_even() as i64 + off;
            if cx < 0 || cy < 0 || cx >= w as i64 || cy >= h as i64 {
                continue;
            }
            let (cx, cy) = (cx as i32, cy as i32);
            if kept.iter().any(|&(kx, ky, _)| {
                let (dx, dy) = (f64::from(cx - kx), f64::from(cy - ky));
                dx * dx + dy * dy < sep2
            }) {
                continue;
            }
            let vals: Vec<f64> = responses.iter().map(|r| f64::from(r[y * rw + x])).collect();
            let mut order: Vec<usize> = (0..vals.len())
                .filter(|&i| vals[i] >= RING_MIN_COVERAGE)
                .collect();
            order.sort_by(|&a, &b| {
                vals[b].total_cmp(&vals[a]).then(
                    (RING_SCALES[a] - 1.0)
                        .abs()
                        .total_cmp(&(RING_SCALES[b] - 1.0).abs()),
                )
            });
            kept.push((cx, cy, order));
            if kept.len() >= RING_MAX_CANDIDATES {
                break;
            }
        }
        let centers = kept
            .into_iter()
            .filter(|(cx, cy, order)| {
                order
                    .iter()
                    .any(|&g| det.validate_ring(*cx, *cy, &det.scales[g]))
            })
            .map(|(cx, cy, _)| (cx, cy))
            .collect();
        (centers, responses)
    }

    type ReferenceRun = (Vec<Sighting>, Vec<(i32, i32)>, Vec<Vec<f32>>);

    /// Pre-change `detect` with the frozen mask build and the frozen ring search.
    fn reference_detect(det: &mut Detector, bgra: &[u8], timestamp: f64) -> ReferenceRun {
        reference_build_mask(det, bgra);
        let (centers, responses) = reference_annulus_centers(det);
        let sightings = if centers.is_empty() {
            Vec::new()
        } else {
            det.score_and_assign(bgra, &centers, timestamp)
        };
        (sightings, centers, responses)
    }

    struct Lcg(u32);

    impl Lcg {
        fn step(&mut self) -> u32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            self.0 >> 8
        }
    }

    /// Terrain noise without red (R < 150).
    fn noise_frame(w: usize, h: usize, rng: &mut Lcg) -> Vec<u8> {
        let mut out = vec![0u8; w * h * 4];
        for px in out.as_chunks_mut::<4>().0 {
            let n = (rng.step() & 0xff) as u8;
            px.copy_from_slice(&[40 + n / 4, 60 + n / 3, 30 + n / 8, 255]);
        }
        out
    }

    /// Red ring (BGR 20/20/230, width about 1.6 px) with a portrait as the inner area.
    fn paste_ring(out: &mut [u8], w: usize, h: usize, (cx, cy): (i64, i64), r: f64, face: &[u8]) {
        // Inner area = the portrait scaled to icon size, once, as the template is.
        // The icon size follows from the ring radius (r = n / 2 - 1).
        let n = ((r + 1.0) * 2.0).round() as usize;
        let icon = resize_linear(face, 14, 14, n);
        let ri = (r - 1.6).max(1.0);
        for y in (cy - r.ceil() as i64 - 1)..=(cy + r.ceil() as i64 + 1) {
            for x in (cx - r.ceil() as i64 - 1)..=(cx + r.ceil() as i64 + 1) {
                if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                    continue;
                }
                let d = (((x - cx) * (x - cx) + (y - cy) * (y - cy)) as f64).sqrt();
                let i = (y as usize * w + x as usize) * 4;
                if (d - r).abs() <= 1.6 {
                    out[i..i + 3].copy_from_slice(&[20, 20, 230]);
                } else if d < ri {
                    let sx = (x - cx + (n / 2) as i64) as usize;
                    let sy = (y - cy + (n / 2) as i64) as usize;
                    let s = (sy * n + sx) * 3;
                    out[i..i + 3].copy_from_slice(&icon[s..s + 3]);
                }
            }
        }
    }

    fn paste_red_blocks(out: &mut [u8], w: usize, h: usize, rng: &mut Lcg) {
        for k in 0..31 {
            let x = rng.step() as usize % (w - 8);
            let y = rng.step() as usize % (h - 8);
            let size = if k < 25 { 3 } else { 6 };
            for yy in y..y + size {
                for xx in x..x + size {
                    let i = (yy * w + xx) * 4;
                    out[i..i + 3].copy_from_slice(&[25, 25, 220]);
                }
            }
        }
    }

    /// Random BGR pixels. Every `red_one_in`-th pixel is made red.
    fn random_mask_frame(w: usize, h: usize, rng: &mut Lcg, red_one_in: u32) -> Vec<u8> {
        let mut out = vec![0u8; w * h * 4];
        for px in out.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[rng.step() as u8, rng.step() as u8, rng.step() as u8, 255]);
            if rng.step().is_multiple_of(red_one_in) {
                px[..3].copy_from_slice(&[20, 20, 230]);
            }
        }
        out
    }

    fn portrait_png(face_bgr: &[u8]) -> Vec<u8> {
        let rgb: Vec<u8> = face_bgr
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        png_bytes(14, 14, png::ColorType::Rgb, png::BitDepth::Eight, &rgb)
    }

    /// Five templates from the embedded test portraits (A, B, and derived variants).
    fn portrait_faces() -> Vec<Vec<u8>> {
        let a = PORTRAIT_A_FACE.to_vec();
        let b = PORTRAIT_B_FACE.to_vec();
        let mut c = a.clone();
        c.reverse();
        let d: Vec<u8> = b.iter().map(|v| 255 - v).collect();
        let e: Vec<u8> = a
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[1], p[2], p[0]])
            .collect();
        vec![a, b, c, d, e]
    }

    fn portrait_templates(n: usize, faces: &[Vec<u8>]) -> Vec<Template> {
        faces
            .iter()
            .enumerate()
            .map(|(i, face)| Template::from_png(format!("C{i}"), &portrait_png(face), n).unwrap())
            .collect()
    }

    /// Compares the pre-change and post-change pipelines on one frame: mask,
    /// centers, `detect()` result (including confidence bits), and response grids.
    /// Returns the number of ring centers found.
    fn assert_equivalent(
        label: &str,
        old: &mut Detector,
        new: &mut Detector,
        frame: &[u8],
    ) -> usize {
        let (old_sightings, old_centers, old_responses) = reference_detect(old, frame, 1.0);
        let new_sightings = new.detect(frame, 1.0);
        assert_eq!(new_sightings.len(), old_sightings.len(), "{label}");
        for (n, o) in new_sightings.iter().zip(&old_sightings) {
            assert_eq!(n, o, "{label}");
            assert_eq!(n.confidence.to_bits(), o.confidence.to_bits(), "{label}");
            assert_eq!(n.x.to_bits(), o.x.to_bits(), "{label}");
            assert_eq!(n.y.to_bits(), o.y.to_bits(), "{label}");
        }
        if old.mask.iter().all(|&m| m == 0) {
            // Empty exit: no centers, old mask empty, new mask also empty.
            assert!(old_centers.is_empty(), "{label}");
            assert!(new.mask.iter().all(|&m| m == 0), "{label}");
            assert!(new_sightings.is_empty(), "{label}");
            // The production early exit stays. The ring search runs here only in the test,
            // and it must fully overwrite the response grids even after an occupied frame.
            assert_tile_only_raster(label, new, &old_centers, &old_responses);
            return 0;
        }
        assert_eq!(new.mask, old.mask, "{label}: mask");
        // `detect()` returns only matches. Check the centers themselves via the ring search.
        let new_centers = new.annulus_centers();
        assert_eq!(new_centers, old_centers, "{label}: centers");
        // Response cells are bit-identical, except where the old response was below
        // SKIP_BOUND and was capped to 0.0. TILE-SKIP is always bit-identical,
        // because the convolution is 0 there.
        for (s, (o, n)) in old_responses.iter().zip(&new.responses).enumerate() {
            assert_eq!(o.len(), n.len());
            for (k, (&ov, &nv)) in o.iter().zip(n).enumerate() {
                if ov.to_bits() == nv.to_bits() {
                    continue;
                }
                assert!(
                    nv.to_bits() == 0.0f32.to_bits() && ov < SKIP_BOUND,
                    "{label}: scale {s} cell {k}: old {ov} new {nv}"
                );
            }
        }
        assert_tile_only_raster(label, new, &old_centers, &old_responses);
        old_centers.len()
    }

    /// TILE-SKIP alone (without BOUND-SKIP): centers and full response grids of all
    /// scales are bit-identical to the frozen reference.
    fn assert_tile_only_raster(
        label: &str,
        new: &mut Detector,
        old_centers: &[(i32, i32)],
        old_responses: &[Vec<f32>],
    ) {
        new.bound_skip = false;
        let tile_centers = new.annulus_centers();
        new.bound_skip = true;
        assert_eq!(tile_centers, old_centers, "{label}: tile-only centers");
        for (s, (o, n)) in old_responses.iter().zip(&new.responses).enumerate() {
            let same = o.iter().zip(n).all(|(a, b)| a.to_bits() == b.to_bits());
            assert!(same, "{label}: tile-only scale {s} raster differs");
        }
    }

    #[test]
    fn ring_search_matches_frozen_reference_on_fixtures() {
        let faces = portrait_faces();
        let mut rng = Lcg(0x5eed_1234);
        for (w, h) in [(280usize, 280usize), (340, 340), (420, 420)] {
            let n = crate::jungle_capture::derive_icon_size(w as u32);
            let r = n as f64 / 2.0 - 1.0;
            let mut old = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();
            let mut new = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();

            // (a) noise without red
            let empty = noise_frame(w, h, &mut rng);
            assert_equivalent("noise", &mut old, &mut new, &empty);

            // (b) two and eight rings with portraits
            let mut two = noise_frame(w, h, &mut rng);
            let two_centers = [(w / 3, h / 3), (2 * w / 3, h / 2)];
            for (k, &(cx, cy)) in two_centers.iter().enumerate() {
                paste_ring(&mut two, w, h, (cx as i64, cy as i64), r, &faces[k]);
            }
            let found = assert_equivalent("two rings", &mut old, &mut new, &two);
            assert!(found >= 2, "two rings: {found} ring centers");
            let mut eight = noise_frame(w, h, &mut rng);
            for k in 0..8usize {
                let cx = n + (k % 4) * (w - 2 * n) / 3;
                let cy = n + (k / 4) * (h - 2 * n);
                paste_ring(&mut eight, w, h, (cx as i64, cy as i64), r, &faces[k % 5]);
            }
            let found = assert_equivalent("eight rings", &mut old, &mut new, &eight);
            assert!(found >= 5, "eight rings: {found} ring centers");

            // Rings at the image edge (partly outside)
            let mut edge = noise_frame(w, h, &mut rng);
            for (k, &(cx, cy)) in [
                (3i64, 3i64),
                (w as i64 - 2, h as i64 / 2),
                (w as i64 / 2, 2),
            ]
            .iter()
            .enumerate()
            {
                paste_ring(&mut edge, w, h, (cx, cy), r, &faces[k]);
            }
            let found = assert_equivalent("edge rings", &mut old, &mut new, &edge);
            assert!(found >= 1, "edge rings: {found} ring centers");

            // (c) rings plus 25-31 red dots or blocks
            let mut busy = two.clone();
            paste_red_blocks(&mut busy, w, h, &mut rng);
            let found = assert_equivalent("rings + red blocks", &mut old, &mut new, &busy);
            assert!(found >= 2, "rings + red blocks: {found} ring centers");
            let mut busy8 = eight.clone();
            paste_red_blocks(&mut busy8, w, h, &mut rng);
            assert_equivalent("eight rings + red blocks", &mut old, &mut new, &busy8);

            // Reused buffers: after an empty frame, an occupied frame again
            assert_equivalent("noise again", &mut old, &mut new, &empty);
            let found = assert_equivalent("rings again", &mut old, &mut new, &two);
            assert!(found >= 2, "rings again: {found} ring centers");
        }
    }

    #[test]
    fn ring_search_matches_frozen_reference_on_random_masks() {
        let faces = portrait_faces();
        let mut rng = Lcg(0xc0ff_ee11);
        // Calibrated crops need not be square: the odd ones catch rows and
        // columns swapped anywhere in the grids.
        for (w, h) in [
            (280usize, 280usize),
            (340, 340),
            (420, 420),
            (301, 257),
            (257, 311),
        ] {
            let n = crate::jungle_capture::derive_icon_size(w as u32);
            let mut old = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();
            let mut new = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();
            for red_one_in in [3u32, 12, 50, 400, 5000] {
                let frame = random_mask_frame(w, h, &mut rng, red_one_in);
                assert_equivalent(
                    &format!("random mask 1/{red_one_in}"),
                    &mut old,
                    &mut new,
                    &frame,
                );
            }
        }
    }

    #[test]
    fn ring_search_matches_frozen_reference_below_the_width_of_a_tall_grid() {
        // A crop taller than wide has more response rows than columns. These
        // rings sit in rows past the grid's width: a 5x5 window clipped at the
        // width instead of the height is empty there, every cell of the stacked
        // pair's bump would count as a peak and one of them as an extra centre.
        let faces = portrait_faces();
        let (w, h) = (280usize, 325usize);
        let n = crate::jungle_capture::derive_icon_size(w as u32);
        let r = n as f64 / 2.0 - 1.0;
        let mut frame = noise_frame(w, h, &mut Lcg(2_242_315));
        for (k, center) in [(148, 282), (24, 289), (16, 290)].into_iter().enumerate() {
            paste_ring(&mut frame, w, h, center, r, &faces[k]);
        }
        let mut old = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();
        let mut new = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();
        assert!(new.resp_h > new.resp_w + 2);
        let found = assert_equivalent("tall crop", &mut old, &mut new, &frame);
        assert_eq!(found, 2, "the lone ring and one of the stacked pair");
    }

    #[test]
    fn empty_mask_exit_leaves_no_stale_state() {
        let faces = portrait_faces();
        let (w, h) = (280usize, 280usize);
        let n = crate::jungle_capture::derive_icon_size(w as u32);
        let r = n as f64 / 2.0 - 1.0;
        let mut rng = Lcg(77);
        let mut scene = noise_frame(w, h, &mut rng);
        paste_ring(&mut scene, w, h, (90, 90), r, &faces[0]);
        paste_ring(&mut scene, w, h, (180, 140), r, &faces[1]);
        let empty = noise_frame(w, h, &mut rng);

        let mut fresh = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();
        let expected = fresh.detect(&scene, 1.0);
        assert!(!expected.is_empty());

        let mut reused = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();
        assert_eq!(reused.detect(&scene, 1.0), expected);
        assert!(reused.detect(&empty, 2.0).is_empty());
        assert!(reused.mask.iter().all(|&m| m == 0));
        assert_eq!(reused.detect(&scene, 1.0), expected);
    }

    /// Timing harness, not a correctness test: per-frame time of `detect()` and
    /// of its three stages on synthetic crops. Run with `cargo test --release -p
    /// companion-backend --lib bench_detect -- --ignored --nocapture`; to compare
    /// the shipped exe's profile, set `CARGO_PROFILE_RELEASE_OPT_LEVEL`
    /// (`s` / `3`), `CARGO_PROFILE_RELEASE_LTO=fat` and
    /// `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`. `BENCH_ITERS` sets the frames
    /// per case (default 300). The machine's noise is large: take the minimum
    /// of several runs pinned to one core.
    #[test]
    #[ignore]
    fn bench_detect() {
        let faces = portrait_faces();
        let mut rng = Lcg(0x5eed_1234);
        for (w, h) in [(280usize, 280usize), (340, 340), (420, 420)] {
            let n = crate::jungle_capture::derive_icon_size(w as u32);
            let r = n as f64 / 2.0 - 1.0;
            let mut det = Detector::new(w, h, portrait_templates(n, &faces)).unwrap();
            let empty = noise_frame(w, h, &mut rng);
            let mut two = noise_frame(w, h, &mut rng);
            for (k, &(cx, cy)) in [(w / 3, h / 3), (2 * w / 3, h / 2)].iter().enumerate() {
                paste_ring(&mut two, w, h, (cx as i64, cy as i64), r, &faces[k]);
            }
            let mut eight = noise_frame(w, h, &mut rng);
            for k in 0..8usize {
                let cx = n + (k % 4) * (w - 2 * n) / 3;
                let cy = n + (k / 4) * (h - 2 * n);
                paste_ring(&mut eight, w, h, (cx as i64, cy as i64), r, &faces[k % 5]);
            }
            let mut busy8 = eight.clone();
            paste_red_blocks(&mut busy8, w, h, &mut rng);
            for (label, frame) in [
                ("no red", &empty),
                ("2 rings", &two),
                ("8 rings", &eight),
                ("8 rings+red", &busy8),
            ] {
                let iters: usize = std::env::var("BENCH_ITERS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(300);
                let mut sink = 0usize;
                for _ in 0..20 {
                    sink += det.detect(frame, 1.0).len();
                }
                let t = std::time::Instant::now();
                for _ in 0..iters {
                    sink +=
                        std::hint::black_box(det.detect(std::hint::black_box(frame), 1.0)).len();
                }
                let us = t.elapsed().as_secs_f64() * 1e6 / iters as f64;
                println!("BENCH detect {w}x{h} {label:12} {us:9.1} us/frame (sink {sink})");
                let (mut tm, mut tr, mut ts) = (0f64, 0f64, 0f64);
                for _ in 0..iters {
                    let t0 = std::time::Instant::now();
                    let any = det.build_mask(frame);
                    let t1 = std::time::Instant::now();
                    let centers = if any {
                        det.annulus_centers()
                    } else {
                        Vec::new()
                    };
                    let t2 = std::time::Instant::now();
                    if !centers.is_empty() {
                        sink += det.score_and_assign(frame, &centers, 1.0).len();
                    }
                    let t3 = std::time::Instant::now();
                    tm += (t1 - t0).as_secs_f64();
                    tr += (t2 - t1).as_secs_f64();
                    ts += (t3 - t2).as_secs_f64();
                }
                let k = 1e6 / iters as f64;
                println!("STAGE {w}x{h} {label:12} mask {:8.1} ring {:8.1} score {:8.1} us (sink {sink})", tm * k, tr * k, ts * k);
            }
        }
    }
}
