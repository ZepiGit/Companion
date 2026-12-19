//! Pure image analysis of the augment selection (Arena and Mayhem). No game
//! access: it takes finished BGRA pixels and returns card frames, name bands and
//! catalog matches. The runtime overlay and the diagnostic probe share this code.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    fn center_x(&self) -> i64 {
        i64::from(self.x) + i64::from(self.width) / 2
    }

    pub(crate) fn inside(&self, width: u32, height: u32) -> bool {
        self.x >= 0
            && self.y >= 0
            && self.width > 0
            && self.height > 0
            && i64::from(self.x) + i64::from(self.width) <= i64::from(width)
            && i64::from(self.y) + i64::from(self.height) <= i64::from(height)
    }
}

/// Region holding the three cards, relative to the capture frame. Only this crop
/// is copied from the GPU and analyzed on each tick.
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

#[cfg(test)]
pub fn packed_bgra(bytes: &[u8], width: usize, height: usize, stride: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    packed_bgra_into(&mut out, bytes, width, height, stride)?;
    Some(out)
}

/// Bytes that `height` BGRA rows of `width` pixels span at `stride` bytes per
/// row: every row but the last up to the next row start, and the last one only
/// up to its last pixel. A mapped GPU buffer guarantees `stride` between rows,
/// not padding after the last one, so this is the most a reader may assume.
/// `None` for an empty image, a stride shorter than one row, or overflow.
pub fn bgra_span_len(width: usize, height: usize, stride: usize) -> Option<usize> {
    let row = width.checked_mul(4)?;
    if row == 0 || height == 0 || stride < row {
        return None;
    }
    (height - 1).checked_mul(stride)?.checked_add(row)
}

/// Same as `packed_bgra`, but writes into a buffer owned by the caller. The
/// capture tick runs at 4 Hz, so reusing the buffer avoids an allocation per tick.
pub fn packed_bgra_into(
    out: &mut Vec<u8>,
    bytes: &[u8],
    width: usize,
    height: usize,
    stride: usize,
) -> Option<()> {
    let row = width.checked_mul(4)?;
    let needed = bgra_span_len(width, height, stride)?;
    if bytes.len() < needed {
        return None;
    }
    out.clear();
    out.reserve(row.checked_mul(height)?);
    for y in 0..height {
        out.extend_from_slice(&bytes[y * stride..y * stride + row]);
    }
    Some(())
}

fn text_key(text: &str) -> String {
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

// Candidate geometry only, no augment classification yet. Only connected frames
// are measured. The caller checks card names and overlapping dialogs.

/// Brightness (luma) of one BGRA pixel's first three channels, on a 0-1000
/// scale. The card mask and the title signature share this one formula; the
/// OpenCV-style copy in the jungle capture is deliberately separate.
fn brightness(pixel: &[u8]) -> u32 {
    (u32::from(pixel[0]) * 114 + u32::from(pixel[1]) * 587 + u32::from(pixel[2]) * 299) / 1000
}

/// Reusable scan buffers: the mask (one bool per pixel) and the flood-fill stack
/// stay allocated across ticks instead of being rebuilt every 250 ms.
pub struct CardScanner {
    mask: Vec<bool>,
    candidates: Vec<Rect>,
    stack: Vec<usize>,
}

impl Default for CardScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl CardScanner {
    pub fn new() -> Self {
        Self {
            mask: Vec::new(),
            candidates: Vec::new(),
            stack: Vec::new(),
        }
    }

    pub fn frames(
        &mut self,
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
        // Refill the whole mask. The previous tick's flood fills reset visited
        // entries, and this loop overwrites every entry again. resize keeps the
        // allocation across ticks.
        self.mask.clear();
        self.mask.resize(total, false);
        for y in 0..height {
            for x in 0..width {
                let p = &bytes[y * stride + x * 4..y * stride + x * 4 + 3];
                self.mask[y * width + x] = brightness(p) > 135;
            }
        }
        self.candidates.clear();
        self.stack.clear();
        for index in 0..total {
            if !self.mask[index] {
                continue;
            }
            self.mask[index] = false;
            self.stack.push(index);
            let (mut left, mut right, mut top, mut bottom) =
                (index % width, index % width, index / width, index / width);
            let mut area = 0;
            while let Some(i) = self.stack.pop() {
                let (x, y) = (i % width, i / width);
                area += 1;
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
                for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                        let j = ny * width + nx;
                        if self.mask[j] {
                            self.mask[j] = false;
                            self.stack.push(j);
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
            self.candidates.push(Rect {
                x: left as i32,
                y: top as i32,
                width: w as u32,
                height: h as u32,
            });
        }
        self.candidates
            .sort_by_key(|r| std::cmp::Reverse(r.width * r.height));
        let mut cards: Vec<Rect> = Vec::new();
        for r in &self.candidates {
            if cards.iter().any(|a| {
                r.x < a.x + a.width as i32
                    && r.x + r.width as i32 > a.x
                    && r.y < a.y + a.height as i32
                    && r.y + r.height as i32 > a.y
            }) {
                continue;
            }
            cards.push(*r);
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
}

#[cfg(test)]
pub fn card_frames(
    bytes: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    client_height: usize,
) -> Vec<Rect> {
    CardScanner::new().frames(bytes, width, height, stride, client_height)
}

/// Name band of a card. Arena and Mayhem cards place the title between 38% and
/// 62% of the card height (measured on two recordings from 2026-09-23).
pub fn title_rect(card: Rect) -> Rect {
    Rect {
        x: card.x + (card.width / 20) as i32,
        y: card.y + (card.height * 38 / 100) as i32,
        width: card.width * 90 / 100,
        height: card.height * 24 / 100,
    }
}

/// Small titles are scaled up more so local OCR can read them.
pub fn title_scale(title: Rect) -> usize {
    if title.height < 100 {
        3
    } else {
        2
    }
}

const SIGNATURE_COLUMNS: usize = 16;
const SIGNATURE_ROWS: usize = 4;

/// Coarse brightness profile of the name band. When it changes, the card shows
/// something new (a reroll or a new selection), and only then does the costly OCR run again.
pub fn title_signature(bytes: &[u8], width: usize, height: usize, card: Rect) -> Option<Vec<u8>> {
    let title = title_rect(card);
    if title.x < 0
        || title.y < 0
        || title.width < SIGNATURE_COLUMNS as u32
        || title.height < SIGNATURE_ROWS as u32
        || title.x as usize + title.width as usize > width
        || title.y as usize + title.height as usize > height
        || bytes.len() < width.checked_mul(height)?.checked_mul(4)?
    {
        return None;
    }
    let (tx, ty) = (title.x as usize, title.y as usize);
    let (tw, th) = (title.width as usize, title.height as usize);
    let mut cells = Vec::with_capacity(SIGNATURE_COLUMNS * SIGNATURE_ROWS);
    for row in 0..SIGNATURE_ROWS {
        for column in 0..SIGNATURE_COLUMNS {
            let (x0, x1) = (
                tx + column * tw / SIGNATURE_COLUMNS,
                tx + (column + 1) * tw / SIGNATURE_COLUMNS,
            );
            let (y0, y1) = (
                ty + row * th / SIGNATURE_ROWS,
                ty + (row + 1) * th / SIGNATURE_ROWS,
            );
            let (mut sum, mut count) = (0u64, 0u64);
            for y in (y0..y1).step_by(2) {
                for x in (x0..x1).step_by(2) {
                    let p = &bytes[(y * width + x) * 4..(y * width + x) * 4 + 3];
                    sum += u64::from(brightness(p));
                    count += 1;
                }
            }
            cells.push(u8::try_from(sum / count.max(1)).unwrap_or(u8::MAX));
        }
    }
    Some(cells)
}

pub fn signature_changed(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return true;
    }
    let total: u32 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u32::from(x.abs_diff(*y)))
        .sum();
    total / a.len() as u32 > 10
}

/// Do the new measurements show the same three card slots? Hovering enlarges a
/// card around its center, while a new dialog shifts the centers clearly.
pub fn same_layout(a: &[Rect], b: &[Rect]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.center_x().abs_diff(y.center_x()) <= u64::from(x.width / 4))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogName {
    pub id: i64,
    pub key: String,
    pub name: String,
}

/// This catalog is already bound to explicit mode and patch metadata. There is no
/// ID cutoff, because current Arena augments can also have IDs from 1000 on.
pub fn catalog_from_mode_metadata(
    entries: impl IntoIterator<Item = (i64, String)>,
) -> Vec<CatalogName> {
    entries
        .into_iter()
        .filter(|(id, name)| *id > 0 && !name.trim().is_empty())
        .map(|(id, name)| CatalogName {
            id,
            key: text_key(&name),
            name,
        })
        .collect()
}

/// Exact name match against OCR output. Long names can wrap, so two adjacent
/// lines are also joined. There is no fuzzy matching: a match must resolve to
/// exactly one catalog ID, otherwise the card stays open.
pub fn match_card<'a>(lines: &[String], names: &'a [CatalogName]) -> Option<&'a CatalogName> {
    let keys: Vec<String> = lines.iter().map(|line| text_key(line)).collect();
    let mut candidates: Vec<String> = keys.clone();
    candidates.extend(
        keys.windows(2)
            .map(|pair| format!("{} {}", pair[0], pair[1])),
    );
    let mut found: Option<&CatalogName> = None;
    for key in candidates.iter().filter(|key| !key.is_empty()) {
        for entry in names.iter().filter(|entry| &entry.key == key) {
            match found {
                Some(existing) if existing.id != entry.id => return None,
                _ => found = Some(entry),
            }
        }
    }
    found
}

/// Key for tier lists. Providers write apostrophes and punctuation
/// inconsistently ("It's Critical" / "Its Critical").
pub fn tier_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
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

    /// The mapped capture buffer is sliced to this length, so it must not
    /// count the last row's padding, which the GPU mapping does not promise.
    #[test]
    fn bgra_span_stops_at_the_last_pixel_of_the_last_row() {
        // Two rows of one pixel at an 8-byte pitch: 8 + 4, not 2 * 8.
        assert_eq!(bgra_span_len(1, 2, 8), Some(12));
        assert_eq!(bgra_span_len(3, 1, 64), Some(12));
        assert_eq!(bgra_span_len(2, 3, 8), Some(24));
        // Exactly the span is enough for the packer.
        assert_eq!(
            packed_bgra(&[1, 2, 3, 4, 99, 99, 99, 99, 5, 6, 7, 8], 1, 2, 8),
            Some(vec![1, 2, 3, 4, 5, 6, 7, 8])
        );
        assert_eq!(bgra_span_len(0, 2, 8), None);
        assert_eq!(bgra_span_len(1, 0, 8), None);
        assert_eq!(bgra_span_len(2, 2, 4), None, "pitch shorter than a row");
        assert_eq!(bgra_span_len(usize::MAX, 1, usize::MAX), None);
        assert_eq!(bgra_span_len(1, usize::MAX, usize::MAX), None);
    }

    /// The shared three-card frame: 800x450 BGRA with three closed bright
    /// rectangles at x = 180, 325, 470.
    fn three_card_pixels() -> Vec<u8> {
        let (w, h) = (800, 450);
        let mut pixels = vec![0u8; w * h * 4];
        for left in [180, 325, 470] {
            for y in 80..310 {
                for x in left..left + 125 {
                    if !(left + 5..left + 120).contains(&x) || !(85..305).contains(&y) {
                        pixels[(y * w + x) * 4..(y * w + x) * 4 + 3].fill(210);
                    }
                }
            }
        }
        pixels
    }

    #[test]
    fn card_frames_require_three_aligned_closed_regions() {
        let (w, h) = (800, 450);
        let mut pixels = three_card_pixels();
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
    fn card_scanner_reuse_matches_fresh_scanner() {
        // Reuse must not depend on leftover mask or stack state. The flood fills
        // reset entries, and the next tick refills the whole mask. So a reused
        // scanner returns the same result as a fresh one after a tick with cards.
        let (w, h) = (800, 450);
        let mut pixels = three_card_pixels();
        let mut reused = CardScanner::new();
        let first = reused.frames(&pixels, w, h, w * 4, h);
        assert_eq!(first.len(), 3);
        assert_eq!(reused.frames(&pixels, w, h, w * 4, h), first);
        pixels.fill(0);
        assert!(reused.frames(&pixels, w, h, w * 4, h).is_empty());
        assert!(CardScanner::new()
            .frames(&pixels, w, h, w * 4, h)
            .is_empty());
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

    fn catalog() -> Vec<(i64, String)> {
        vec![
            (41, "Goliath".into()),
            (1041, "Goliath".into()),
            (171, "Dematerialize".into()),
            (2139, "Porcupine".into()),
            (1038, "From Beginning To End".into()),
        ]
    }

    #[test]
    fn wrapped_titles_match_across_two_lines_but_noise_does_not() {
        let names = catalog_from_mode_metadata(catalog());
        let wrapped = vec!["From Beginning".to_string(), "To End".to_string()];
        assert_eq!(match_card(&wrapped, &names).map(|e| e.id), Some(1038));
        assert!(match_card(&["Stacking Health".to_string()], &names).is_none());
        assert!(match_card(&[], &names).is_none());
    }

    #[test]
    fn two_different_ids_for_one_card_stay_unresolved() {
        let names = catalog_from_mode_metadata(vec![(5, "Twin".into()), (6, "Twin".into())]);
        assert!(match_card(&["Twin".to_string()], &names).is_none());
    }

    #[test]
    fn tier_keys_ignore_provider_punctuation() {
        assert_eq!(tier_key("It's Critical"), tier_key("Its Critical"));
        assert_eq!(tier_key("ADAPt"), "adapt");
        assert_ne!(tier_key("Scopier Weapons"), tier_key("Scopiest Weapons"));
    }

    #[test]
    fn title_scale_grows_small_titles_more() {
        let small = Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 99,
        };
        let tall = Rect {
            height: 100,
            ..small
        };
        assert_eq!(title_scale(small), 3);
        assert_eq!(title_scale(tall), 2);
    }

    fn band(width: usize, height: usize, card: Rect, value: u8) -> Vec<u8> {
        let mut pixels = vec![0u8; width * height * 4];
        let title = title_rect(card);
        for y in title.y as usize..(title.y as u32 + title.height) as usize {
            for x in title.x as usize..(title.x as u32 + title.width) as usize {
                pixels[(y * width + x) * 4..(y * width + x) * 4 + 3].fill(value);
            }
        }
        pixels
    }

    #[test]
    fn signature_detects_new_card_text_not_identical_frames() {
        let card = Rect {
            x: 10,
            y: 10,
            width: 200,
            height: 300,
        };
        let first = title_signature(&band(240, 340, card, 40), 240, 340, card).unwrap();
        let same = title_signature(&band(240, 340, card, 40), 240, 340, card).unwrap();
        let other = title_signature(&band(240, 340, card, 200), 240, 340, card).unwrap();
        assert!(!signature_changed(&first, &same));
        assert!(signature_changed(&first, &other));
        assert!(title_signature(&band(240, 340, card, 40), 100, 100, card).is_none());
    }

    #[test]
    fn hover_growth_keeps_layout_but_a_new_dialog_does_not() {
        let cards = [
            Rect {
                x: 592,
                y: 240,
                width: 430,
                height: 706,
            },
            Rect {
                x: 1063,
                y: 240,
                width: 431,
                height: 720,
            },
            Rect {
                x: 1538,
                y: 238,
                width: 430,
                height: 707,
            },
        ];
        let hovered = [
            cards[0],
            Rect {
                x: 1049,
                y: 242,
                width: 480,
                height: 735,
            },
            cards[2],
        ];
        let shifted = [Rect { x: 300, ..cards[0] }, cards[1], cards[2]];
        assert!(same_layout(&cards, &hovered));
        assert!(!same_layout(&cards, &shifted));
        assert!(!same_layout(&cards, &cards[..2]));
    }
}
