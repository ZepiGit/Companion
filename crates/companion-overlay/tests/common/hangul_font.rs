//! A Hangul-capable font for tests, built in memory.
//!
//! Malgun Gothic, which the overlay reads from the Windows font folder, is
//! proprietary and absent on the machines that run these tests; no Hangul font
//! with a licence this repository could carry is small enough to commit
//! either. So the tests build a minimal TrueType file that maps the Hangul
//! blocks to one box glyph: no third-party outline, nothing to license, and
//! deterministic everywhere. It stands in for the system face behind the seam
//! `install_overlay_fonts_from`; it proves that a Hangul string reaches a
//! face of the fallback chain and paints, not how Malgun Gothic looks.

// Every test file that includes this module uses a part of it.
#![allow(dead_code)]

use companion_overlay::theme::{install_fonts_and_faces, FontFiles, SystemFaces};

/// `install_fonts` of the panel tests: the JetBrains Mono faces and the Hangul
/// face behind every family, as `install_overlay_fonts_from` puts the system's
/// there on Windows.
pub fn install_fonts(ctx: &egui::Context, regular: Vec<u8>, bold: Vec<u8>) {
    install_files(
        ctx,
        FontFiles {
            regular: Some(regular),
            bold: Some(bold),
            system_mono: None,
        },
    );
}

/// [`install_fonts`] for any set of font files.
pub fn install_files(ctx: &egui::Context, files: FontFiles) {
    install_fonts_and_faces(
        ctx,
        files,
        SystemFaces {
            hangul: Some(hangul_test_font().into()),
            ..SystemFaces::default()
        },
    );
}

/// Unicode ranges the font covers: Hangul Jamo, Hangul Compatibility Jamo and
/// the Hangul Syllables block.
const RANGES: [(u16, u16); 3] = [(0x1100, 0x11FF), (0x3130, 0x318F), (0xAC00, 0xD7A3)];

const UNITS_PER_EM: u16 = 1000;
const ASCENT: i16 = 880;
const DESCENT: i16 = -120;
/// Glyph 0 (`.notdef`, empty) and glyph 1 (the box every character maps to).
const GLYPH_COUNT: u16 = 2;

/// The font file: a TrueType font whose every covered character is a hollow
/// box one em wide.
pub fn hangul_test_font() -> Vec<u8> {
    font_at(0)
}

/// A font collection (`.ttc`) of two of these fonts: face 0 and face 1 are the
/// same font, so only the face index tells a reader that it was honoured, and
/// an index past 1 does not parse.
pub fn hangul_test_collection() -> Vec<u8> {
    let first = 12 + 4 * 2;
    let second = first + hangul_test_font().len();
    let mut out = b"ttcf".to_vec();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&2u32.to_be_bytes());
    out.extend_from_slice(&(first as u32).to_be_bytes());
    out.extend_from_slice(&(second as u32).to_be_bytes());
    out.extend(font_at(first));
    out.extend(font_at(second));
    out
}

/// The font as it is laid out when it starts `base` bytes into a file: table
/// offsets count from the start of the file, which a collection shifts.
fn font_at(base: usize) -> Vec<u8> {
    let tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"OS/2", os2()),
        (*b"cmap", cmap()),
        (*b"glyf", glyf()),
        (*b"head", head()),
        (*b"hhea", hhea()),
        (*b"hmtx", hmtx()),
        (*b"loca", loca()),
        (*b"maxp", maxp()),
        (*b"post", post()),
    ];
    let count = tables.len() as u16;
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&count.to_be_bytes());
    // searchRange, entrySelector and rangeShift for a binary search over the
    // table records (nine of them here, so the largest power of two is eight).
    out.extend_from_slice(&128u16.to_be_bytes());
    out.extend_from_slice(&3u16.to_be_bytes());
    out.extend_from_slice(&(count * 16 - 128).to_be_bytes());
    let mut offset = base + 12 + 16 * tables.len();
    for (tag, bytes) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(bytes).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        offset += padded(bytes.len());
    }
    for (_, bytes) in &tables {
        out.extend_from_slice(bytes);
        out.resize(out.len() + padded(bytes.len()) - bytes.len(), 0);
    }
    out
}

fn padded(len: usize) -> usize {
    len.div_ceil(4) * 4
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn u16s(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn i16s(values: &[i16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// Two contours: an outer box clockwise and an inner one counter-clockwise,
/// so the box is hollow and a painted glyph shows as a ring.
fn glyf() -> Vec<u8> {
    let mut out = i16s(&[2, 50, -70, 950, 830]);
    out.extend(u16s(&[3, 7, 0]));
    // Eight on-curve points with 16-bit deltas.
    out.extend([0x01; 8]);
    out.extend(i16s(&[50, 0, 900, 0, -800, 700, 0, -700]));
    out.extend(i16s(&[-70, 900, 0, -900, 100, 0, 700, 0]));
    out.resize(padded(out.len()), 0);
    out
}

fn loca() -> Vec<u8> {
    let glyph = glyf().len() as u32;
    [0u32, 0, glyph]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect()
}

fn head() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(0x0001_0000u32.to_be_bytes());
    out.extend(0x0001_0000u32.to_be_bytes());
    out.extend(0u32.to_be_bytes());
    out.extend(0x5F0F_3CF5u32.to_be_bytes());
    out.extend(u16s(&[1, UNITS_PER_EM]));
    out.extend([0u8; 16]);
    out.extend(i16s(&[50, -70, 950, 830]));
    // macStyle, lowestRecPPEM, fontDirectionHint, indexToLocFormat (long),
    // glyphDataFormat.
    out.extend(i16s(&[0, 8, 2, 1, 0]));
    out
}

fn hhea() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(0x0001_0000u32.to_be_bytes());
    out.extend(i16s(&[ASCENT, DESCENT, 0]));
    out.extend(u16s(&[UNITS_PER_EM]));
    out.extend(i16s(&[0, 0, 950, 1, 0, 0, 0, 0, 0, 0, 0]));
    out.extend(u16s(&[GLYPH_COUNT]));
    out
}

fn hmtx() -> Vec<u8> {
    u16s(&[UNITS_PER_EM, 0, UNITS_PER_EM, 50])
}

fn maxp() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(0x0001_0000u32.to_be_bytes());
    out.extend(u16s(&[GLYPH_COUNT, 8, 2, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]));
    out
}

fn post() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(0x0003_0000u32.to_be_bytes());
    out.extend(0u32.to_be_bytes());
    out.extend(i16s(&[-100, 50]));
    out.extend(1u32.to_be_bytes());
    out.extend([0u8; 16]);
    out
}

fn os2() -> Vec<u8> {
    let mut out = Vec::new();
    // version 0, xAvgCharWidth, weight 400, width 5, fsType 0.
    out.extend(u16s(&[0, UNITS_PER_EM, 400, 5, 0]));
    // Sub- and superscript sizes and offsets, strikeout size and position.
    out.extend(i16s(&[0; 10]));
    // sFamilyClass and the ten panose bytes.
    out.extend([0u8; 12]);
    // The four Unicode-range words and the vendor id.
    out.extend([0u8; 16]);
    out.extend(*b"NONE");
    // fsSelection (regular), first and last character, typographic and
    // Windows metrics.
    out.extend(u16s(&[0x40, 0x1100, 0xFFFF]));
    out.extend(i16s(&[ASCENT, DESCENT, 0]));
    out.extend(u16s(&[ASCENT as u16, DESCENT.unsigned_abs()]));
    out
}

/// A format 4 `cmap` (Windows, Unicode BMP): every character of [`RANGES`]
/// maps to glyph 1 through the glyph id array.
fn cmap() -> Vec<u8> {
    let segments = RANGES.len() + 1;
    let mut ends = Vec::new();
    let mut starts = Vec::new();
    let mut deltas = Vec::new();
    let mut offsets = Vec::new();
    let mut glyph_ids: Vec<u16> = Vec::new();
    for (index, (start, end)) in RANGES.iter().enumerate() {
        starts.push(*start);
        ends.push(*end);
        deltas.push(0u16);
        // Bytes from this segment's own offset slot to its first glyph id.
        offsets.push(2 * (segments - index + glyph_ids.len()) as u16);
        glyph_ids.extend(std::iter::repeat_n(1u16, usize::from(end - start) + 1));
    }
    // The mandatory closing segment, which maps 0xFFFF to glyph 0.
    starts.push(0xFFFF);
    ends.push(0xFFFF);
    deltas.push(1);
    offsets.push(0);

    let length = 16 + 8 * segments + 2 * glyph_ids.len();
    let mut subtable = u16s(&[4, length as u16, 0, 2 * segments as u16]);
    // searchRange, entrySelector, rangeShift for four segments.
    subtable.extend(u16s(&[8, 2, 0]));
    subtable.extend(u16s(&ends));
    subtable.extend(u16s(&[0]));
    subtable.extend(u16s(&starts));
    subtable.extend(u16s(&deltas));
    subtable.extend(u16s(&offsets));
    subtable.extend(u16s(&glyph_ids));
    debug_assert_eq!(subtable.len(), length);

    let mut out = u16s(&[0, 1, 3, 1]);
    out.extend(12u32.to_be_bytes());
    out.extend(subtable);
    out
}
