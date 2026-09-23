use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

// Beschränkte Diagnose-ROI, kein Kartenanker. OCR-Rohtext wird nie ausgegeben.
pub fn analysis_crop(frame: Rect, client: Rect) -> Option<Rect> {
    if client.width < 100 || client.height < 100 || client.width > 16384 || client.height > 16384 {
        return None;
    }
    let dx = i64::from(client.x) - i64::from(frame.x);
    let dy = i64::from(client.y) - i64::from(frame.y);
    if dx < 0
        || dy < 0
        || dx + i64::from(client.width) > i64::from(frame.width)
        || dy + i64::from(client.height) > i64::from(frame.height)
    {
        return None;
    }
    Some(Rect {
        x: i32::try_from(dx + i64::from(client.width) / 5).ok()?,
        y: i32::try_from(dy + i64::from(client.height) * 12 / 100).ok()?,
        width: client.width * 60 / 100,
        height: client.height * 58 / 100,
    })
}

pub fn packed_bgra(bytes: &[u8], width: usize, height: usize, stride: usize) -> Option<Vec<u8>> {
    let row = width.checked_mul(4)?;
    if row == 0 || height == 0 || stride < row {
        return None;
    }
    let needed = (height - 1).checked_mul(stride)?.checked_add(row)?;
    if bytes.len() < needed {
        return None;
    }
    let mut out = Vec::with_capacity(row.checked_mul(height)?);
    for y in 0..height {
        out.extend_from_slice(&bytes[y * stride..y * stride + row]);
    }
    Some(out)
}

pub fn text_key(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn crop_bgra(
    bytes: &[u8],
    width: usize,
    height: usize,
    rect: Rect,
    scale: usize,
) -> Option<Vec<u8>> {
    if width == 0
        || height == 0
        || scale == 0
        || rect.width == 0
        || rect.height == 0
        || rect.x < 0
        || rect.y < 0
        || rect.x as usize + rect.width as usize > width
        || rect.y as usize + rect.height as usize > height
    {
        return None;
    }
    let row = width.checked_mul(4)?;
    if bytes.len() < row.checked_mul(height)? || scale > 4 {
        return None;
    }
    let capacity = (rect.width as usize)
        .checked_mul(rect.height as usize)?
        .checked_mul(4)?
        .checked_mul(scale)?
        .checked_mul(scale)?;
    if capacity > 64 * 1024 * 1024 {
        return None;
    }
    let mut out = Vec::with_capacity(capacity);
    for y in rect.y as usize..rect.y as usize + rect.height as usize {
        for _ in 0..scale {
            for x in rect.x as usize..rect.x as usize + rect.width as usize {
                let px = &bytes[y * row + x * 4..y * row + x * 4 + 4];
                for _ in 0..scale {
                    out.extend_from_slice(px);
                }
            }
        }
    }
    Some(out)
}

// Kandidatengeometrie, noch keine Augment-Klassifikation. Nur zusammenhängende
// Rahmen werden gemessen; Kartennamen und verdeckende Dialoge prüft der Caller.
pub fn card_frames(
    bytes: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    client_height: usize,
) -> Vec<Rect> {
    let Some(total) = width.checked_mul(height).filter(|n| *n <= 16_777_216) else {
        return vec![];
    };
    if width == 0
        || height == 0
        || stride < width * 4
        || stride.checked_mul(height).is_none_or(|n| bytes.len() < n)
    {
        return vec![];
    }
    let mut mask = vec![false; total];
    for y in 0..height {
        for x in 0..width {
            let p = &bytes[y * stride + x * 4..y * stride + x * 4 + 3];
            mask[y * width + x] =
                (u32::from(p[0]) * 114 + u32::from(p[1]) * 587 + u32::from(p[2]) * 299) / 1000
                    > 135;
        }
    }
    let mut candidates = Vec::new();
    let mut stack = Vec::new();
    for index in 0..total {
        if !mask[index] {
            continue;
        }
        mask[index] = false;
        stack.push(index);
        let (mut left, mut right, mut top, mut bottom) =
            (index % width, index % width, index / width, index / width);
        let mut area = 0;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % width, i / width);
            area += 1;
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
            for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let j = ny * width + nx;
                    if mask[j] {
                        mask[j] = false;
                        stack.push(j);
                    }
                }
            }
        }
        let (w, h) = (right - left + 1, bottom - top + 1);
        if h < client_height * 30 / 100
            || h > client_height * 75 / 100
            || w * 100 < h * 40
            || w * 100 > h * 85
            || area < (w + h) * 2
            || area > w * h / 2
        {
            continue;
        }
        candidates.push(Rect {
            x: left as i32,
            y: top as i32,
            width: w as u32,
            height: h as u32,
        });
    }
    candidates.sort_by_key(|r| std::cmp::Reverse(r.width * r.height));
    let mut cards: Vec<Rect> = Vec::new();
    for r in candidates {
        if cards.iter().any(|a| {
            r.x < a.x + a.width as i32
                && r.x + r.width as i32 > a.x
                && r.y < a.y + a.height as i32
                && r.y + r.height as i32 > a.y
        }) {
            continue;
        }
        cards.push(r);
    }
    cards.sort_by_key(|r| r.x);
    if cards.len() != 3 {
        return vec![];
    }
    let reference = &cards[1];
    if cards.iter().any(|r| {
        r.y.abs_diff(reference.y) > reference.height / 12
            || r.height.abs_diff(reference.height) > reference.height / 8
            || r.width.abs_diff(reference.width) > reference.width / 6
    }) {
        return vec![];
    }
    let gaps = [
        cards[1].x - cards[0].x - cards[0].width as i32,
        cards[2].x - cards[1].x - cards[1].width as i32,
    ];
    if gaps[0] <= 0 || gaps[1] <= 0 || gaps[0].abs_diff(gaps[1]) > reference.width / 4 {
        return vec![];
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_translates_negative_monitor_origin_without_monitor_scaling() {
        let frame = Rect {
            x: -1928,
            y: -8,
            width: 1616,
            height: 938,
        };
        let client = Rect {
            x: -1920,
            y: 22,
            width: 1600,
            height: 900,
        };
        assert_eq!(
            analysis_crop(frame, client),
            Some(Rect {
                x: 328,
                y: 138,
                width: 960,
                height: 522
            })
        );
    }

    #[test]
    fn crop_rejects_stale_or_out_of_frame_client_geometry() {
        let frame = Rect {
            x: 0,
            y: 0,
            width: 1600,
            height: 900,
        };
        assert!(analysis_crop(frame, Rect { x: -1, ..frame }).is_none());
        assert!(analysis_crop(frame, Rect { width: 0, ..frame }).is_none());
        assert!(analysis_crop(
            frame,
            Rect {
                x: i32::MAX,
                ..frame
            }
        )
        .is_none());
    }

    #[test]
    fn strided_texture_copy_ignores_row_padding() {
        assert_eq!(
            packed_bgra(&[1, 2, 3, 4, 99, 99, 99, 99, 5, 6, 7, 8], 1, 2, 8),
            Some(vec![1, 2, 3, 4, 5, 6, 7, 8])
        );
        assert!(packed_bgra(&[1, 2, 3], 1, 1, 4).is_none());
        assert!(packed_bgra(&[0; 16], 2, 2, 4).is_none());
    }

    #[test]
    fn card_frames_require_three_aligned_closed_regions() {
        let (w, h) = (800, 450);
        let mut pixels = vec![0; w * h * 4];
        for left in [180, 325, 470] {
            for y in 80..310 {
                for x in left..left + 125 {
                    if !(left + 5..left + 120).contains(&x) || !(85..305).contains(&y) {
                        pixels[(y * w + x) * 4..(y * w + x) * 4 + 3].fill(210);
                    }
                }
            }
        }
        let found = card_frames(&pixels, w, h, w * 4, h);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].x, 180);
        assert_eq!(found[2].width, 125);
        for y in 80..310 {
            for x in 325..450 {
                pixels[(y * w + x) * 4..(y * w + x) * 4 + 3].fill(0);
            }
        }
        assert!(card_frames(&pixels, w, h, w * 4, h).is_empty());
    }

    #[test]
    fn text_crop_is_bounded_and_scaled_without_row_padding() {
        let p = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        assert_eq!(
            crop_bgra(
                &p,
                2,
                2,
                Rect {
                    x: 1,
                    y: 0,
                    width: 1,
                    height: 2
                },
                1
            ),
            Some(vec![5, 6, 7, 8, 13, 14, 15, 16])
        );
        assert!(crop_bgra(
            &p,
            2,
            2,
            Rect {
                x: 2,
                y: 0,
                width: 1,
                height: 2
            },
            1
        )
        .is_none());
        assert!(crop_bgra(
            &p,
            2,
            2,
            Rect {
                x: 0,
                y: 0,
                width: 2,
                height: 2
            },
            0
        )
        .is_none());
    }

    #[test]
    fn matching_is_exact_not_a_fuzzy_identity_decision() {
        assert_eq!(text_key("  It's   Critical! "), "it's critical!");
        assert_ne!(text_key("Scopier Weapons"), text_key("Scopiest Weapons"));
        assert_ne!(text_key("Rite of Ascension"), text_key("Rite of Ascenslon"));
    }
}
