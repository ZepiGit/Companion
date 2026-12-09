//! Pixel geometry of League's gold-framed five-row scoreboard; no visibility state.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RectPx {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowBand {
    pub y: i32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreboardGeometry {
    pub client_width: u32,
    pub client_height: u32,
    pub panel: RectPx,
    pub header_separator_y: i32,
    pub seam_x: i32,
    pub rows: [RowBand; 5],
}

/// Requires matching side borders, a full-height seam, a header rule and a top
/// border. Tooltips that hide the seam cannot invent a shorter five-row panel.
pub fn detect(bgra: &[u8], width: u32, height: u32, stride: usize) -> Option<ScoreboardGeometry> {
    let (w, h) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    if w < 100
        || h < 100
        || w > i32::MAX as usize
        || h > i32::MAX as usize
        || stride < w.checked_mul(4)?
        || bgra.len()
            < (h - 1)
                .checked_mul(stride)?
                .checked_add(w.checked_mul(4)?)?
    {
        return None;
    }
    let gold = |x: usize, y: usize| {
        let p = &bgra[y * stride + x * 4..][..3];
        let (b, g, r) = (u32::from(p[0]), u32::from(p[1]), u32::from(p[2]));
        r >= 35 && r * 100 >= g * 112 && g * 100 >= b * 115 && r >= b + 18
    };
    // Keep only the longest uninterrupted vertical run per column. Text and
    // item icons cannot supply a border running through all five player rows.
    let mut lines = vec![(0usize, 0usize); w];
    for (x, line) in lines.iter_mut().enumerate() {
        let mut start = 0;
        for y in 0..=h {
            if y < h && gold(x, y) {
                if y + 1 - start > line.1 - line.0 {
                    *line = (start, y + 1);
                }
            } else {
                start = y + 1;
            }
        }
    }
    let seam = (w * 2 / 5..w * 3 / 5).max_by_key(|&x| lines[x].1 - lines[x].0)?;
    let (seam_start, rows_end) = lines[seam];
    if rows_end - seam_start < h / 5 {
        return None;
    }
    let side = |range: std::ops::Range<usize>| {
        range
            .filter(|&x| {
                lines[x].1 >= rows_end
                    && lines[x].0 <= seam_start
                    && lines[x].1 - lines[x].0 >= rows_end - seam_start
            })
            .max_by_key(|&x| lines[x].1 - lines[x].0)
    };
    let left = side(0..seam.saturating_sub(w / 8))?;
    let right = side(seam + w / 8..w)?;
    let span = right - left;
    if span < w / 3
        || (seam - left).abs_diff(right - seam) > span / 50
        || lines[left].1.abs_diff(lines[right].1) > span / 200 + 1
    {
        return None;
    }
    let coverage = |y: usize, a: usize, b: usize| {
        (a..b).filter(|&x| gold(x, y)).count() * 100 / (b - a).max(1)
    };
    let header = (seam_start.saturating_sub(span / 30)..seam_start).find(|&y| {
        coverage(y, seam - span / 7, seam - span / 60) >= 90
            && coverage(y, seam + span / 60, seam + span / 7) >= 90
    })?;
    // Either top half may be covered by an unrelated desktop overlay. The
    // opposite half must still provide a long, horizontal gold border.
    let top = (header.saturating_sub(span / 5)..header.saturating_sub(span / 30)).find(|&y| {
        coverage(y, left + span / 20, seam - span / 15) >= 90
            || coverage(y, seam + span / 15, right - span / 20) >= 90
    })?;
    let rows_start = seam_start.checked_sub((span / 350).max(1))?;
    let row_height = (rows_end - rows_start) / 5;
    let bottom = lines[left].1.min(lines[right].1);
    if row_height < span / 20
        || row_height > span / 12
        || header <= top
        || header - top < span / 30
        || header - top > span / 10
        || bottom - rows_end > span / 50
        || rows_start <= header
    {
        return None;
    }
    Some(ScoreboardGeometry {
        client_width: width,
        client_height: height,
        panel: RectPx {
            x: left as i32,
            y: top as i32,
            width: (span + 1) as u32,
            height: (bottom - top) as u32,
        },
        header_separator_y: header as i32,
        seam_x: seam as i32,
        rows: std::array::from_fn(|i| {
            let y = rows_start + (rows_end - rows_start) * i / 5;
            let end = rows_start + (rows_end - rows_start) * (i + 1) / 5;
            RowBand {
                y: y as i32,
                height: (end - y) as u32,
            }
        }),
    })
}
