//! Hangul and Latin fonts for tests, built in memory.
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
#![allow(dead_code, unused_imports)]

use std::path::PathBuf;

use companion_overlay::system_fonts::FaceLocation;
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

/// Unicode ranges of the Hangul font: Hangul Jamo, Hangul Compatibility Jamo
/// and the Hangul Syllables block.
const HANGUL_RANGES: [(u16, u16); 3] = [(0x1100, 0x11FF), (0x3130, 0x318F), (0xAC00, 0xD7A3)];
/// Unicode range of the Latin font: printable ASCII.
const LATIN_RANGES: [(u16, u16); 1] = [(0x0020, 0x007E)];

const UNITS_PER_EM: u16 = 1000;
const ASCENT: i16 = 880;
const DESCENT: i16 = -120;
/// Glyph 0 (`.notdef`, empty) and glyph 1 (the box every character maps to).
const GLYPH_COUNT: u16 = 2;

/// What is wrong with a font that keeps a valid table directory and the four
/// header tables (`head`, `maxp`, `hhea`, `cmap`), so that it opens and maps
/// its characters and only fails when it is asked to draw one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    /// Nothing: a healthy font.
    None,
    /// No `hmtx` table.
    NoHmtx,
    /// `hmtx` present with an advance of zero for every glyph.
    ZeroAdvance,
    /// No `loca` table.
    NoLoca,
    /// No `glyf` table.
    NoGlyf,
    /// `loca` gives every glyph no data: the box is an empty outline.
    EmptyOutline,
    /// `glyf` filled with 0xFF bytes: a composite glyph whose parts are junk.
    CorruptGlyf,
    /// An OpenType/CFF font (`OTTO`) whose `CFF ` table is junk.
    CorruptCff,
}

/// Every way to damage a font.
pub const ALL_DAMAGE: [Damage; 7] = [
    Damage::NoHmtx,
    Damage::ZeroAdvance,
    Damage::NoLoca,
    Damage::NoGlyf,
    Damage::EmptyOutline,
    Damage::CorruptGlyf,
    Damage::CorruptCff,
];

/// How a test font is built.
#[derive(Clone, Copy, Debug)]
struct Spec {
    ranges: &'static [(u16, u16)],
    damage: Damage,
    variable: bool,
}

fn spec(ranges: &'static [(u16, u16)], damage: Damage) -> Spec {
    Spec {
        ranges,
        damage,
        variable: false,
    }
}

/// The Hangul font: a TrueType font whose every Hangul character is a hollow
/// box one em wide.
pub fn hangul_test_font() -> Vec<u8> {
    build(0, spec(&HANGUL_RANGES, Damage::None))
}

/// The same box for printable ASCII: a face that passes for Consolas, Roboto or
/// Arial where a test wants a Latin system face.
pub fn latin_test_font() -> Vec<u8> {
    build(0, spec(&LATIN_RANGES, Damage::None))
}

/// The Hangul font with `damage`.
pub fn damaged_hangul_font(damage: Damage) -> Vec<u8> {
    build(0, spec(&HANGUL_RANGES, damage))
}

/// The Latin font with `damage`.
pub fn damaged_latin_font(damage: Damage) -> Vec<u8> {
    build(0, spec(&LATIN_RANGES, damage))
}

/// The Hangul font as a variable font with one axis, `wght` from 100 to 900
/// (default 400). At 900 the ring of the box is twice as thick as at 400 and
/// below, so a render tells which instance was drawn.
pub fn variable_hangul_font() -> Vec<u8> {
    let mut spec = spec(&HANGUL_RANGES, Damage::None);
    spec.variable = true;
    build(0, spec)
}

/// A font collection (`.ttc`) of two of the Hangul fonts: face 0 and face 1 are
/// the same font, so only the face index tells a reader that it was honoured,
/// and an index past 1 does not parse.
pub fn hangul_test_collection() -> Vec<u8> {
    let first = 12 + 4 * 2;
    let second = first + hangul_test_font().len();
    let mut out = b"ttcf".to_vec();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&2u32.to_be_bytes());
    out.extend_from_slice(&(first as u32).to_be_bytes());
    out.extend_from_slice(&(second as u32).to_be_bytes());
    out.extend(build(first, spec(&HANGUL_RANGES, Damage::None)));
    out.extend(build(second, spec(&HANGUL_RANGES, Damage::None)));
    out
}

/// The font as it is laid out when it starts `base` bytes into a file: table
/// offsets count from the start of the file, which a collection shifts.
fn build(base: usize, spec: Spec) -> Vec<u8> {
    let damage = spec.damage;
    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"OS/2", os2()),
        (*b"cmap", cmap(spec.ranges)),
        (*b"head", head()),
        (*b"hhea", hhea()),
        (*b"maxp", maxp()),
        (*b"post", post()),
    ];
    if damage != Damage::NoHmtx {
        let hmtx = if damage == Damage::ZeroAdvance {
            u16s(&[0, 0, 0, 50])
        } else {
            hmtx()
        };
        tables.push((*b"hmtx", hmtx));
    }
    if damage == Damage::CorruptCff {
        tables.push((*b"CFF ", vec![0x01; 64]));
    } else {
        if damage != Damage::NoLoca {
            let loca = if damage == Damage::EmptyOutline {
                [0u32; 3].iter().flat_map(|v| v.to_be_bytes()).collect()
            } else {
                loca()
            };
            tables.push((*b"loca", loca));
        }
        if damage != Damage::NoGlyf {
            let glyf = if damage == Damage::CorruptGlyf {
                vec![0xFF; glyf().len()]
            } else {
                glyf()
            };
            tables.push((*b"glyf", glyf));
        }
    }
    if spec.variable {
        tables.push((*b"fvar", fvar()));
        tables.push((*b"gvar", gvar()));
    }
    tables.sort_by_key(|(tag, _)| *tag);
    let count = tables.len() as u16;
    let mut out = Vec::new();
    let version: u32 = if damage == Damage::CorruptCff {
        0x4F54_544F
    } else {
        0x0001_0000
    };
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&count.to_be_bytes());
    // searchRange, entrySelector and rangeShift for a binary search over the
    // table records.
    let entry_selector = count.ilog2() as u16;
    let search_range = 16 * (1u16 << entry_selector);
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&(count * 16 - search_range).to_be_bytes());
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

/// The `fvar` table: one axis, `wght`, 100 to 900 with 400 as the default, and
/// no named instances.
fn fvar() -> Vec<u8> {
    let fixed = |value: u32| (value << 16).to_be_bytes();
    let mut out = u16s(&[1, 0, 16, 2, 1, 20, 0, 4]);
    out.extend(*b"wght");
    out.extend(fixed(100));
    out.extend(fixed(400));
    out.extend(fixed(900));
    out.extend(u16s(&[0, 256]));
    out
}

/// The `gvar` table: at the top of the axis (normalized 1.0) the four points of
/// the inner contour of glyph 1 move 100 units towards the middle, which
/// doubles the thickness of the ring. The four phantom points stay put.
fn gvar() -> Vec<u8> {
    // Twelve points: eight outline points and four phantom points.
    let words = |deltas: [i16; 12]| {
        let mut out = vec![0x40 | 11];
        out.extend(i16s(&deltas));
        out
    };
    let mut data = Vec::new();
    // Private point numbers: a count of zero means every point.
    data.push(0);
    data.extend(words([0, 0, 0, 0, 100, -100, -100, 100, 0, 0, 0, 0]));
    data.extend(words([0, 0, 0, 0, 100, 100, -100, -100, 0, 0, 0, 0]));
    // tupleVariationCount, dataOffset, then one tuple header: the size of its
    // data and a tuple index of 0 into the shared tuples, with private points.
    let mut glyph = u16s(&[1, 8, data.len() as u16, 0x2000]);
    glyph.extend(data);
    if glyph.len() % 2 == 1 {
        glyph.push(0);
    }
    // Header (version, axis count, shared tuple count, offset of the shared
    // tuples, glyph count, flags, offset of the glyph data), the offsets of
    // two glyphs and the end, one shared tuple of 1.0 in F2Dot14.
    let mut out = u16s(&[1, 0, 1, 1]);
    out.extend(26u32.to_be_bytes());
    out.extend(u16s(&[GLYPH_COUNT, 0]));
    out.extend(28u32.to_be_bytes());
    out.extend(u16s(&[0, 0, (glyph.len() / 2) as u16]));
    out.extend(u16s(&[0x4000]));
    out.extend(glyph);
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

/// A format 4 `cmap` (Windows, Unicode BMP): every character of `ranges`
/// maps to glyph 1 through the glyph id array.
fn cmap(ranges: &[(u16, u16)]) -> Vec<u8> {
    let segments = ranges.len() + 1;
    let mut ends = Vec::new();
    let mut starts = Vec::new();
    let mut deltas = Vec::new();
    let mut offsets = Vec::new();
    let mut glyph_ids: Vec<u16> = Vec::new();
    for (index, (start, end)) in ranges.iter().enumerate() {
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
    // searchRange, entrySelector, rangeShift for the segments.
    let selector = segments.ilog2() as u16;
    let search_range = 2 * (1u16 << selector);
    subtable.extend(u16s(&[
        search_range,
        selector,
        2 * segments as u16 - search_range,
    ]));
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

/// A folder of font files with a tag behind the tables, so that every file is
/// a font and no two are alike. Removed when dropped.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("overlay-hangul-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp folder");
        Self(path)
    }

    pub fn put(&self, file: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(file);
        std::fs::write(&path, bytes).expect("write");
        path
    }

    pub fn font(&self, file: &str, tag: &str) -> FaceLocation {
        let tagged = [hangul_test_font(), tag.as_bytes().to_vec()].concat();
        FaceLocation::new(self.put(file, &tagged), 0)
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
