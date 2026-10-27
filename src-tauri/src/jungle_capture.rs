//! Pure geometry and calibration suggestion for the jungle tracker. No game,
//! process, or network access: it receives rectangles and finished BGRA pixels.
//! The capture itself (WGC) lives in `augment_capture`.
//!
//! Origin: the formulas and constants come from `minimap_calibration/{config,lol,detect}`
//! in the original project. They were read statically from CPython 3.11 bytecode,
//! nothing was executed. The result of [`detect_calibration`] is a suggestion that
//! the user confirms. `confidence` measures edge evidence, not accuracy.
use crate::augment_vision::Rect;
use serde::Serialize;

const ICON_SIZE_RATIO: f64 = 0.088;
const ICON_SIZE_MIN: i64 = 16;
const ICON_SIZE_MAX: i64 = 64;
const ICON_SIZE_FALLBACK: usize = 28;

const SIDE_INTERCEPT: f64 = 0.1651;
const SIDE_SLOPE: f64 = 0.0739;
const MIN_EFFECTIVE_SCALE: f64 = 0.37;
const DEFAULT_SCALE: f64 = 1.3;

const CANNY_LO: i32 = 40;
const CANNY_HI: i32 = 120;
const LINE_FRAC: f64 = 0.55;
const NO_PRIOR_SIZE_FRAC: f64 = 0.85;
const MIN_SIZE_FRAC: f64 = 0.12;
const LINE_REF_FRAC: f64 = 0.9;
const ROI_EXPAND_FRAC: f64 = 2.2;
const ROI_MIN_SHORT_EDGE_FRAC: f64 = 0.5;

/// Reference icon size: `clamp(round(width * 0.088), 16, 64)`. Width 0 falls back to 28.
pub fn derive_icon_size(width: u32) -> usize {
    if width == 0 {
        return ICON_SIZE_FALLBACK;
    }
    let raw = (f64::from(width) * ICON_SIZE_RATIO).round_ties_even() as i64;
    raw.clamp(ICON_SIZE_MIN, ICON_SIZE_MAX) as usize
}

/// Converts the minimap rectangle from client-relative to capture coordinates.
/// Returns `None` if it does not lie fully inside both the client and the capture frame.
pub fn capture_roi(frame: Rect, client: Rect, minimap: Rect) -> Option<Rect> {
    if minimap.width == 0 || minimap.height == 0 || minimap.x < 0 || minimap.y < 0 {
        return None;
    }
    let mx = i64::from(minimap.x);
    let my = i64::from(minimap.y);
    let (mw, mh) = (i64::from(minimap.width), i64::from(minimap.height));
    if mx + mw > i64::from(client.width) || my + mh > i64::from(client.height) {
        return None;
    }
    let x = i64::from(client.x) - i64::from(frame.x) + mx;
    let y = i64::from(client.y) - i64::from(frame.y) + my;
    if x < 0 || y < 0 || x + mw > i64::from(frame.width) || y + mh > i64::from(frame.height) {
        return None;
    }
    Some(Rect {
        x: i32::try_from(x).ok()?,
        y: i32::try_from(y).ok()?,
        width: minimap.width,
        height: minimap.height,
    })
}

/// Minimap edge length from the client height and `MinimapScale` (game.cfg).
pub fn compute_side(client_height: u32, minimap_scale: Option<f64>) -> u32 {
    let scale = minimap_scale
        .unwrap_or(DEFAULT_SCALE)
        .max(MIN_EFFECTIVE_SCALE);
    let raw = (f64::from(client_height) * (SIDE_INTERCEPT + SIDE_SLOPE * scale)).round_ties_even();
    if raw.is_finite() && raw > 0.0 {
        raw.min(f64::from(u32::MAX)) as u32
    } else {
        0
    }
}

/// Computed candidate, client-relative with origin 0/0. `flip` puts the minimap on
/// the left instead of the right. Returns `None` for an empty client or an unusable scale.
pub fn compute_bounds(client: Rect, scale: Option<f64>, flip: bool) -> Option<Rect> {
    if client.width == 0 || client.height == 0 {
        return None;
    }
    if scale.is_some_and(|s| !s.is_finite() || s <= 0.0) {
        return None;
    }
    let side = compute_side(client.height, scale)
        .min(client.width)
        .min(client.height)
        .max(1);
    Some(Rect {
        x: if flip {
            0
        } else {
            i32::try_from(client.width - side).ok()?
        },
        y: i32::try_from(client.height - side).ok()?,
        width: side,
        height: side,
    })
}

/// Result of the edge search. `confidence` is an edge score in 0..1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Calibration {
    pub rect: Rect,
    pub confidence: f64,
}

/// Edge search from the original (`detect_corner_anchored_square`): Canny 40/120 in
/// the corner region, strong rows and columns, and a rectangle on the best edge.
/// `bgra` is the full client image. `candidate` is the client-relative value from
/// [`compute_bounds`]. Without edge evidence the given corner square comes back
/// with confidence 0. As in the original, the result may be non-square and is not
/// clamped to the image. The caller checks it before saving.
pub fn detect_calibration(
    bgra: &[u8],
    width: usize,
    height: usize,
    candidate: Rect,
) -> Option<Calibration> {
    if width == 0 || height == 0 || bgra.len() != width.checked_mul(height)?.checked_mul(4)? {
        return None;
    }
    let (fw, fh) = (i64::try_from(width).ok()?, i64::try_from(height).ok()?);
    let size_prior = i64::from(candidate.width.max(candidate.height));
    if candidate.width == 0
        || candidate.height == 0
        || candidate.x < 0
        || candidate.y < 0
        || i64::from(candidate.x) + i64::from(candidate.width) > fw
        || i64::from(candidate.y) + i64::from(candidate.height) > fh
    {
        return None;
    }
    // Corner side: left when the candidate is closer to the left edge than the right.
    let flip = i64::from(candidate.x) < fw - i64::from(candidate.x) - i64::from(candidate.width);
    let short = fw.min(fh);
    let roi_side = short.min(
        ((ROI_EXPAND_FRAC * size_prior as f64).round_ties_even() as i64)
            .max((ROI_MIN_SHORT_EDGE_FRAC * short as f64).round_ties_even() as i64),
    );
    let roi_x = if flip { 0 } else { fw - roi_side };
    let roi_y = fh - roi_side;

    let x0 = roi_x.clamp(0, fw - 1);
    let y0 = roi_y.clamp(0, fh - 1);
    let x1 = (x0 + 1).max((roi_x + roi_side).min(fw));
    let y1 = (y0 + 1).max((roi_y + roi_side).min(fh));
    let (sw, sh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let sub_min = sw.min(sh) as f64;

    let gray = gray_sub(bgra, width, x0 as usize, y0 as usize, sw, sh);
    let edges = canny(&gray, sw, sh, CANNY_LO, CANNY_HI);
    let mut row_mass = vec![0.0f64; sh];
    let mut col_mass = vec![0.0f64; sw];
    for y in 0..sh {
        for x in 0..sw {
            if edges[y * sw + x] {
                row_mass[y] += 1.0;
                col_mass[x] += 1.0;
            }
        }
    }
    let size_ref = (MIN_SIZE_FRAC * sub_min).max((size_prior as f64).min(sub_min));
    let _ = NO_PRIOR_SIZE_FRAC; // The original runs without a prior. Here a prior always exists.
    let row_peak = row_mass.iter().copied().fold(0.0, f64::max);
    let col_peak = col_mass.iter().copied().fold(0.0, f64::max);

    let rect_of = |left: i64, top: i64, w: i64, h: i64, confidence: f64| {
        Some(Calibration {
            rect: Rect {
                x: i32::try_from(x0 + left).ok()?,
                y: i32::try_from(y0 + top).ok()?,
                width: u32::try_from(w).ok()?,
                height: u32::try_from(h).ok()?,
            },
            confidence,
        })
    };

    if row_peak <= 0.0 || col_peak <= 0.0 {
        let size = (size_ref.round_ties_even() as i64)
            .min(sw as i64)
            .min(sh as i64)
            .max(1);
        let left = if flip { 0 } else { sw as i64 - size };
        return rect_of(left, sh as i64 - size, size, size, 0.0);
    }
    let strong_rows: Vec<i64> = (0..sh)
        .filter(|&i| row_mass[i] >= LINE_FRAC * row_peak)
        .map(|i| i as i64)
        .collect();
    let strong_cols: Vec<i64> = (0..sw)
        .filter(|&i| col_mass[i] >= LINE_FRAC * col_peak)
        .map(|i| i as i64)
        .collect();
    let bottom = *strong_rows.iter().max()?;
    let (left, right) = if flip {
        let left = *strong_cols.iter().min()?;
        let right = nearest_strong(&strong_cols, left, left as f64 + size_ref, true);
        (left, right)
    } else {
        let right = *strong_cols.iter().max()?;
        let left = nearest_strong(&strong_cols, right, right as f64 - size_ref, false);
        (left, right)
    };
    let top = nearest_strong(&strong_rows, bottom, bottom as f64 - size_ref, false);
    let w = (right - left).max(1);
    let h = (bottom - top).max(1);

    let line_ref = (LINE_REF_FRAC * size_ref).max(1.0);
    let mass_top = *row_mass.get(usize::try_from(top).ok()?)?;
    let mass_left = *col_mass.get(usize::try_from(left).ok()?)?;
    let line_conf = ((mass_top + mass_left) / (2.0 * line_ref)).min(1.0);
    let (wf, hf) = (w as f64, h as f64);
    let squareness = 1.0 - ((wf - hf).abs() / wf.max(hf)).min(1.0);
    let size_match = 1.0 - (((wf + hf) / 2.0 - size_ref).abs() / size_ref).min(1.0);
    let confidence = 0.5 * line_conf + 0.25 * squareness + 0.25 * size_match;
    rect_of(left, top, w, h, confidence)
}

/// Nearest strong line on one side of `limit` to the target. If none exists, the
/// rounded target is used (at least `limit + 1` when `beyond`).
fn nearest_strong(strong: &[i64], limit: i64, target: f64, beyond: bool) -> i64 {
    let t = target.max(0.0);
    let mut best: Option<(f64, i64)> = None;
    for &c in strong {
        if (beyond && c > limit) || (!beyond && c < limit) {
            let d = (c as f64 - t).abs();
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, c));
            }
        }
    }
    match best {
        Some((_, c)) => c,
        None => (if beyond { limit + 1 } else { 0 }).max(target.round_ties_even() as i64),
    }
}

/// `cv2.cvtColor(BGRA→GRAY)` on a sub-image, using OpenCV 8U fixed point (15 bits).
fn gray_sub(bgra: &[u8], stride_px: usize, x0: usize, y0: usize, w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = ((y0 + y) * stride_px + x0) * 4;
        for px in bgra[row..row + w * 4].as_chunks::<4>().0 {
            let v = u32::from(px[0]) * 3735 + u32::from(px[1]) * 19235 + u32::from(px[2]) * 9798;
            out.push(((v + (1 << 14)) >> 15) as u8);
        }
    }
    out
}

/// `cv2.Canny(gray, lo, hi, apertureSize=3)` with the L1 norm: 3x3 Sobel (border
/// replicated), non-maximum suppression as in OpenCV (tan 22.5° in Q15), and
/// hysteresis over the 8 neighbours.
fn canny(gray: &[u8], w: usize, h: usize, lo: i32, hi: i32) -> Vec<bool> {
    const SHIFT: i32 = 15;
    const TG22: i32 = 13573;
    let (low, high) = if lo > hi { (hi, lo) } else { (lo, hi) };
    let at = |x: isize, y: isize| -> i32 {
        let xc = x.clamp(0, w as isize - 1) as usize;
        let yc = y.clamp(0, h as isize - 1) as usize;
        i32::from(gray[yc * w + xc])
    };
    let mut dx = vec![0i32; w * h];
    let mut dy = vec![0i32; w * h];
    let mut mag = vec![0i32; w * h];
    for y in 0..h as isize {
        for x in 0..w as isize {
            let gx = -at(x - 1, y - 1) + at(x + 1, y - 1) - 2 * at(x - 1, y) + 2 * at(x + 1, y)
                - at(x - 1, y + 1)
                + at(x + 1, y + 1);
            let gy = -at(x - 1, y - 1) - 2 * at(x, y - 1) - at(x + 1, y - 1)
                + at(x - 1, y + 1)
                + 2 * at(x, y + 1)
                + at(x + 1, y + 1);
            let i = y as usize * w + x as usize;
            dx[i] = gx;
            dy[i] = gy;
            mag[i] = gx.abs() + gy.abs();
        }
    }
    let m_at = |x: isize, y: isize| -> i32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            0
        } else {
            mag[y as usize * w + x as usize]
        }
    };
    // 0 = no candidate, 1 = weak candidate, 2 = strong candidate
    let mut cand = vec![0u8; w * h];
    for y in 0..h as isize {
        for x in 0..w as isize {
            let i = y as usize * w + x as usize;
            let m = mag[i];
            if m <= low {
                continue;
            }
            let (xs, ys) = (dx[i], dy[i]);
            let ax = xs.abs();
            let ay = ys.abs() << SHIFT;
            let tg22x = ax * TG22;
            let keep = if ay < tg22x {
                m > m_at(x - 1, y) && m >= m_at(x + 1, y)
            } else {
                let tg67x = tg22x + (ax << (SHIFT + 1));
                if ay > tg67x {
                    m > m_at(x, y - 1) && m >= m_at(x, y + 1)
                } else {
                    let s: isize = if (xs ^ ys) < 0 { -1 } else { 1 };
                    m > m_at(x - s, y - 1) && m > m_at(x + s, y + 1)
                }
            };
            if keep {
                cand[i] = if m > high { 2 } else { 1 };
            }
        }
    }
    let mut edge = vec![false; w * h];
    let mut stack: Vec<usize> = Vec::new();
    for (i, c) in cand.iter().enumerate() {
        if *c == 2 {
            edge[i] = true;
            stack.push(i);
        }
    }
    while let Some(i) = stack.pop() {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        for ny in y - 1..=y + 1 {
            for nx in x - 1..=x + 1 {
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                if cand[j] == 1 && !edge[j] {
                    edge[j] = true;
                    stack.push(j);
                }
            }
        }
    }
    edge
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn icon_size_follows_width_and_clamps() {
        assert_eq!(derive_icon_size(0), 28);
        assert_eq!(derive_icon_size(318), 28);
        assert_eq!(derive_icon_size(10), 16);
        assert_eq!(derive_icon_size(5000), 64);
        // 0.088 * 125 = 11.0 clamps to the lower bound; 0.088 * 250 = 22.0
        assert_eq!(derive_icon_size(250), 22);
    }

    #[test]
    fn roi_moves_between_client_and_capture_space() {
        let frame = rect(100, 100, 1936, 1119);
        let client = rect(108, 131, 1920, 1080);
        let roi = capture_roi(frame, client, rect(1500, 800, 400, 280)).unwrap();
        assert_eq!(roi, rect(1508, 831, 400, 280));
    }

    #[test]
    fn roi_rejects_anything_outside_the_captured_frame_or_client() {
        let frame = rect(0, 0, 1920, 1080);
        let client = rect(0, 0, 1920, 1080);
        assert!(capture_roi(frame, client, rect(1600, 800, 400, 280)).is_none());
        assert!(capture_roi(frame, client, rect(-1, 0, 100, 100)).is_none());
        assert!(capture_roi(frame, client, rect(0, 0, 0, 100)).is_none());
        // The client extends past the frame, so the capture does not contain the area.
        let shifted = rect(-10, 0, 1930, 1080);
        assert!(capture_roi(frame, shifted, rect(0, 0, 100, 100)).is_none());
        assert!(capture_roi(frame, rect(i32::MAX, 0, 10, 10), rect(0, 0, 5, 5)).is_none());
    }

    #[test]
    fn bounds_sit_in_the_bottom_corner_and_flip_moves_them_left() {
        let client = rect(900, 50, 1920, 1080);
        let right = compute_bounds(client, Some(1.0), false).unwrap();
        // round(1080 * (0.1651 + 0.0739)) = round(258.12) = 258
        assert_eq!(right, rect(1920 - 258, 1080 - 258, 258, 258));
        let left = compute_bounds(client, Some(1.0), true).unwrap();
        assert_eq!(left, rect(0, 1080 - 258, 258, 258));
    }

    #[test]
    fn bounds_floor_the_scale_and_default_when_absent() {
        let client = rect(0, 0, 1000, 1000);
        let tiny = compute_bounds(client, Some(0.01), false).unwrap();
        let floor = compute_bounds(client, Some(0.37), false).unwrap();
        assert_eq!(tiny, floor);
        let absent = compute_bounds(client, None, false).unwrap();
        let explicit = compute_bounds(client, Some(1.3), false).unwrap();
        assert_eq!(absent, explicit);
        assert!(compute_bounds(client, Some(f64::NAN), false).is_none());
        assert!(compute_bounds(client, Some(-1.0), false).is_none());
        assert!(compute_bounds(rect(0, 0, 0, 100), None, false).is_none());
    }

    #[test]
    fn side_never_exceeds_the_client() {
        let narrow = compute_bounds(rect(0, 0, 50, 1000), Some(2.0), false).unwrap();
        assert_eq!((narrow.width, narrow.height), (50, 50));
    }

    /// Dark image with a bright square `square` whose edges act as the minimap frame.
    fn image_with_square(w: usize, h: usize, square: Rect) -> Vec<u8> {
        let mut px = vec![0u8; w * h * 4];
        for p in px.as_chunks_mut::<4>().0 {
            p.copy_from_slice(&[20, 20, 20, 255]);
        }
        for y in square.y as usize..(square.y as u32 + square.height) as usize {
            for x in square.x as usize..(square.x as u32 + square.width) as usize {
                let i = (y * w + x) * 4;
                px[i..i + 4].copy_from_slice(&[200, 200, 200, 255]);
            }
        }
        px
    }

    #[test]
    fn edge_snap_finds_a_minimap_box_near_the_formula_candidate() {
        let (w, h) = (640usize, 480usize);
        let candidate = compute_bounds(rect(0, 0, w as u32, h as u32), Some(1.0), false).unwrap();
        // The real minimap is slightly smaller and inset by 3 px.
        let truth = rect(
            candidate.x + 6,
            candidate.y - 3,
            candidate.width - 6,
            candidate.height - 3,
        );
        let truth = rect(
            truth.x,
            truth.y,
            truth.width.min(w as u32 - truth.x as u32 - 3),
            truth.height,
        );
        let img = image_with_square(w, h, truth);
        let found = detect_calibration(&img, w, h, candidate).unwrap();
        assert!(found.confidence > 0.5, "confidence {}", found.confidence);
        assert!(
            (found.rect.x - truth.x).abs() <= 2,
            "{found:?} vs {truth:?}"
        );
        assert!(
            (found.rect.y - truth.y).abs() <= 2,
            "{found:?} vs {truth:?}"
        );
        assert!((found.rect.width as i32 - truth.width as i32).abs() <= 3);
        assert!((found.rect.height as i32 - truth.height as i32).abs() <= 3);
    }

    #[test]
    fn edge_snap_without_edges_returns_the_prior_box_with_zero_confidence() {
        let (w, h) = (640usize, 480usize);
        let img = vec![40u8; w * h * 4];
        let candidate = compute_bounds(rect(0, 0, w as u32, h as u32), Some(1.0), false).unwrap();
        let found = detect_calibration(&img, w, h, candidate).unwrap();
        assert_eq!(found.confidence, 0.0);
        assert_eq!(found.rect, candidate);
    }

    #[test]
    fn edge_snap_rejects_malformed_input_without_panicking() {
        let candidate = rect(400, 300, 200, 150);
        assert!(detect_calibration(&[0u8; 10], 640, 480, candidate).is_none());
        assert!(detect_calibration(&[], 0, 0, candidate).is_none());
        let img = vec![0u8; 640 * 480 * 4];
        assert!(detect_calibration(&img, 640, 480, rect(500, 400, 200, 200)).is_none());
        assert!(detect_calibration(&img, 640, 480, rect(0, 0, 0, 0)).is_none());
        assert!(detect_calibration(&img, usize::MAX, 2, candidate).is_none());
    }

    #[test]
    fn grayscale_matches_opencv_8u_coefficients() {
        let pixels = [
            61, 34, 12, 255, 19, 77, 205, 0, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255,
            255, 255, 0, 5, 11, 53, 128, 190, 203, 39, 23,
        ];
        assert_eq!(
            gray_sub(&pixels, 8, 0, 0, 8, 1),
            [30, 109, 29, 150, 76, 255, 23, 152]
        );
    }

    #[test]
    fn canny_does_not_promote_a_color_step_at_the_high_threshold() {
        let (w, h) = (75usize, 73usize);
        let mut pixels = [0, 0, 0, 255].repeat(w * h);
        for y in 0..h {
            for x in 33..w {
                let i = (y * w + x) * 4;
                pixels[i..i + 4].copy_from_slice(&[61, 34, 12, 255]);
            }
        }
        let gray = gray_sub(&pixels, w, 0, 0, w, h);
        assert_eq!(gray[33], 30);
        assert!(!canny(&gray, w, h, CANNY_LO, CANNY_HI)
            .into_iter()
            .any(|edge| edge));
        let candidate = rect(33, 31, 42, 42);
        let calibration = detect_calibration(&pixels, w, h, candidate).unwrap();
        assert_eq!(calibration.rect, candidate);
        assert_eq!(calibration.confidence, 0.0);
    }

    #[test]
    fn left_hand_hud_searches_the_left_corner() {
        let (w, h) = (640usize, 480usize);
        let candidate = compute_bounds(rect(0, 0, w as u32, h as u32), Some(1.0), true).unwrap();
        let truth = rect(4, candidate.y - 4, candidate.width - 4, candidate.height);
        let img = image_with_square(w, h, truth);
        let found = detect_calibration(&img, w, h, candidate).unwrap();
        assert!(found.rect.x <= 8, "{found:?}");
        assert!(found.confidence > 0.3, "{found:?}");
    }
}
