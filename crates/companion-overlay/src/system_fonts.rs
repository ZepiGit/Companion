//! Fonts the overlay reads from the machine at run time: which files are fit
//! to install, and where Windows keeps the Hangul fallback.
//!
//! epaint parses every face of a family the first time the family is used and
//! panics when one does not parse, whatever text is being drawn. And a face
//! that parses but cannot draw is worse than none: epaint picks the face of a
//! character by its `cmap` alone, so a face that maps a character and then
//! rasterizes nothing hides the character although a healthy face behind it
//! has the glyph. A system file the user can damage or replace must therefore
//! be checked before it is registered, by loading and drawing a probe glyph
//! with the parser epaint itself uses.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Variation coordinates: axis tag (`wght`) and value in the axis's own units.
pub type Coords = Vec<([u8; 4], f32)>;

/// A font file, the index of the face to use in it (`0` unless the file is a
/// collection, `.ttc`) and, for an instance of a variable font, the axis
/// values that select it. The bytes are shared so that two instances of one
/// file (regular and bold of a variable font) are read and held once.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceFile {
    pub bytes: Arc<Vec<u8>>,
    pub index: u32,
    pub coords: Coords,
}

// Test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
impl From<Vec<u8>> for FaceFile {
    fn from(bytes: Vec<u8>) -> Self {
        Self {
            bytes: Arc::new(bytes),
            index: 0,
            coords: Coords::new(),
        }
    }
}

/// The characters a face must draw to be of any use for a kind of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    /// The text of every panel: digits and Latin letters.
    Latin,
    /// Hangul syllables, the Hangul fallback.
    Hangul,
}

impl Script {
    fn probes(self) -> &'static [char] {
        match self {
            Self::Latin => &['A', '0'],
            Self::Hangul => &['\u{ac00}'],
        }
    }
}

/// Collects the extent of a drawn outline.
#[derive(Default)]
struct ExtentPen {
    commands: usize,
    bounds: Option<[f32; 4]>,
}

impl ExtentPen {
    fn point(&mut self, x: f32, y: f32) {
        let [x0, y0, x1, y1] = self.bounds.unwrap_or([x, y, x, y]);
        self.bounds = Some([x0.min(x), y0.min(y), x1.max(x), y1.max(y)]);
    }

    /// Whether the path has something to fill: commands and an extent in both
    /// directions.
    fn has_ink(&self) -> bool {
        self.commands > 0
            && self
                .bounds
                .is_some_and(|[x0, y0, x1, y1]| x1 > x0 && y1 > y0)
    }
}

impl skrifa::outline::OutlinePen for ExtentPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands += 1;
        self.point(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands += 1;
        self.point(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.commands += 1;
        self.point(cx0, cy0);
        self.point(x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.commands += 1;
        self.point(cx0, cy0);
        self.point(cx1, cy1);
        self.point(x, y);
    }

    fn close(&mut self) {}
}

/// Whether epaint can install this face and the face can draw `script`.
///
/// The parse is the one `epaint::FontFace::new` begins with (the one step of it
/// that can fail, and the one epaint panics on). Then the face is asked for
/// what epaint asks for when it draws: the header tables, `hmtx` with
/// an advance above zero for each probe glyph (`skrifa` reads tables lazily,
/// so a file cut short opens fine and only shows its damage when a table is
/// asked for), the glyph through the `cmap`, and its outline through
/// the `loca`/`glyf` or CFF source drawn at the instance `coords` select. An
/// empty or degenerate outline fails: epaint caches the empty result, and the
/// character stays invisible.
pub fn is_usable(bytes: &[u8], index: u32, coords: &[([u8; 4], f32)], script: Script) -> bool {
    use skrifa::instance::Size;
    use skrifa::outline::DrawSettings;
    use skrifa::raw::TableProvider as _;
    use skrifa::MetadataProvider as _;

    let Ok(font) = skrifa::FontRef::from_index(bytes, index) else {
        return false;
    };
    let headers = font.head().is_ok_and(|head| head.units_per_em() > 0)
        && font.maxp().is_ok_and(|maxp| maxp.num_glyphs() > 0)
        && font.hhea().is_ok_and(|hhea| hhea.number_of_h_metrics() > 0)
        && font.hmtx().is_ok()
        && font.cmap().is_ok();
    if !headers {
        return false;
    }
    let location = font.axes().location(skrifa_coords(coords));
    let metrics = font.glyph_metrics(Size::unscaled(), &location);
    let outlines = font.outline_glyphs();
    let charmap = font.charmap();
    script.probes().iter().all(|probe| {
        let Some(glyph) = charmap.map(*probe) else {
            return false;
        };
        if !metrics
            .advance_width(glyph)
            .is_some_and(|advance| advance > 0.0)
        {
            return false;
        }
        let Some(outline) = outlines.get(glyph) else {
            return false;
        };
        let mut pen = ExtentPen::default();
        outline
            .draw(
                DrawSettings::unhinted(Size::unscaled(), &location),
                &mut pen,
            )
            .is_ok()
            && pen.has_ink()
    })
}

/// `bytes` when they are a font file epaint can install and that draws
/// `script`, else nothing.
pub fn usable(bytes: Option<Vec<u8>>, script: Script) -> Option<Vec<u8>> {
    bytes.filter(|bytes| is_usable(bytes, 0, &[], script))
}

/// `face` when epaint can install it and it draws `script`, else nothing.
pub fn usable_face(face: Option<FaceFile>, script: Script) -> Option<FaceFile> {
    face.filter(|face| is_usable(&face.bytes, face.index, &face.coords, script))
}

/// The variation coordinates `coords` select, as skrifa tags: a tag that is
/// no valid OpenType tag is dropped, exactly as [`coords_from_axis_values`]
/// drops the ones DirectWrite reports.
pub(crate) fn skrifa_coords(coords: &[([u8; 4], f32)]) -> Vec<(skrifa::Tag, f32)> {
    coords
        .iter()
        .filter_map(|(tag, value)| Some((skrifa::Tag::new_checked(tag).ok()?, *value)))
        .collect()
}

/// Axis tags and values as DirectWrite reports them to variation coordinates:
/// a DirectWrite tag is the four characters packed first character lowest
/// (`wght` is `0x7468_6777`). A tag that is no valid OpenType tag, and a value
/// that is no number, would make epaint panic or draw nonsense, so they are
/// dropped.
pub fn coords_from_axis_values(values: impl IntoIterator<Item = (u32, f32)>) -> Coords {
    values
        .into_iter()
        .filter(|(_, value)| value.is_finite())
        .filter_map(|(tag, value)| {
            let tag = tag.to_le_bytes();
            skrifa::Tag::new_checked(&tag).ok()?;
            Some((tag, value))
        })
        .collect()
}

/// The families Chromium tries for Hangul on Windows, in its order
/// (`InitializeScriptFontMap`, `kHangulFonts`, font_fallback_win.cc): the
/// webview takes the first one that is installed.
pub const HANGUL_FAMILIES: [&str; 4] =
    ["Noto Sans KR", "Noto Sans CJK KR", "Malgun Gothic", "Gulim"];

/// The first of `candidates` that `resolve` can make something of, with what
/// it made. Order is precedence; a candidate that resolves to nothing (not
/// installed, file unreadable or damaged) falls through to the next.
pub fn first_available<'a, T>(
    candidates: &[&'a str],
    mut resolve: impl FnMut(&str) -> Option<T>,
) -> Option<(&'a str, T)> {
    candidates
        .iter()
        .find_map(|name| resolve(name).map(|found| (*name, found)))
}

/// Where one face lives: the file, the face in it and, for an instance of a
/// variable font, the axis values that select the instance. Two locations are
/// the same face only when all three agree.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceLocation {
    pub path: PathBuf,
    pub index: u32,
    pub coords: Coords,
}

impl FaceLocation {
    /// A face at the default instance of a file.
    pub fn new(path: PathBuf, index: u32) -> Self {
        Self {
            path,
            index,
            coords: Coords::new(),
        }
    }
}

/// The faces an installed family offers: the regular one and, when the family
/// has a real bold one (weight 600 and up), that.
#[derive(Clone, Debug, PartialEq)]
pub struct FamilyFiles {
    pub regular: FaceLocation,
    pub bold: Option<FaceLocation>,
}

/// The file of `location`, when it can be read and draws `script`.
fn read_face(location: &FaceLocation, script: Script) -> Option<FaceFile> {
    usable_face(
        std::fs::read(&location.path).ok().map(|bytes| FaceFile {
            bytes: Arc::new(bytes),
            index: location.index,
            coords: location.coords.clone(),
        }),
        script,
    )
}

/// The faces of a family. A bold face that is the very face of the regular one
/// adds nothing and is left out. One that only differs in its axis values (the
/// bold instance of a variable font, in the file of the regular one) shares the
/// regular face's bytes. A bold face that cannot draw leaves the regular one
/// standing in for it.
fn read_family(files: &FamilyFiles) -> Option<(FaceFile, Option<FaceFile>)> {
    let script = Script::Hangul;
    let regular = read_face(&files.regular, script)?;
    let bold = files
        .bold
        .as_ref()
        .filter(|bold| **bold != files.regular)
        .and_then(|bold| {
            if bold.path == files.regular.path && bold.index == files.regular.index {
                usable_face(
                    Some(FaceFile {
                        bytes: Arc::clone(&regular.bytes),
                        index: bold.index,
                        coords: bold.coords.clone(),
                    }),
                    script,
                )
            } else {
                read_face(bold, script)
            }
        });
    Some((regular, bold))
}

/// The Hangul fallback: the first family of [`HANGUL_FAMILIES`] that `lookup`
/// finds and whose files can be installed, else the stock Malgun Gothic files
/// (`stock_regular`, `stock_bold`), which need no lookup and are what a
/// Windows has when its font collection cannot be asked.
pub fn read_hangul(
    mut lookup: impl FnMut(&str) -> Option<FamilyFiles>,
    stock_regular: &Path,
    stock_bold: &Path,
) -> (Option<FaceFile>, Option<FaceFile>) {
    let found = first_available(&HANGUL_FAMILIES, |name| {
        lookup(name).and_then(|files| read_family(&files))
    });
    if let Some((_, (regular, bold))) = found {
        return (Some(regular), bold);
    }
    let stock = |path: &Path| read_face(&FaceLocation::new(path.to_owned(), 0), Script::Hangul);
    (stock(stock_regular), stock(stock_bold))
}

/// The installed font collection of Windows, asked for families by name.
#[cfg(windows)]
pub(crate) mod directwrite {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt as _;

    use windows::core::{Interface as _, BOOL, PCWSTR};
    use windows::Win32::Graphics::DirectWrite::{
        DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteFontFace5,
        IDWriteFontFamily, IDWriteFontFile, IDWriteLocalFontFileLoader, DWRITE_FACTORY_TYPE_SHARED,
        DWRITE_FONT_AXIS_VALUE, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL,
    };

    use super::{coords_from_axis_values, FaceLocation, FamilyFiles};

    /// The first weight DirectWrite calls bold for this purpose: what a
    /// browser would not need to synthesize.
    const REAL_BOLD: i32 = 600;

    /// The system font collection.
    pub struct Collection(IDWriteFontCollection);

    impl Collection {
        /// `None` when DirectWrite cannot be reached.
        pub fn system() -> Option<Self> {
            // SAFETY: plain COM calls on interfaces this function creates; the
            // out parameters are locals that live for the whole call.
            unsafe {
                let factory: IDWriteFactory =
                    DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
                let mut collection = None;
                factory
                    .GetSystemFontCollection(&mut collection, false)
                    .ok()?;
                collection.map(Self)
            }
        }

        /// The files of the family called `name` (as the font menu spells it),
        /// `None` when it is not installed or its faces are not single local
        /// files.
        pub fn family_files(&self, name: &str) -> Option<FamilyFiles> {
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            // SAFETY: `wide` is NUL-terminated and outlives the call; the out
            // parameters are locals.
            let family = unsafe {
                let (mut index, mut exists) = (0u32, BOOL(0));
                self.0
                    .FindFamilyName(PCWSTR(wide.as_ptr()), &mut index, &mut exists)
                    .ok()?;
                if !exists.as_bool() {
                    return None;
                }
                self.0.GetFontFamily(index).ok()?
            };
            let (regular, _) = location(&family, DWRITE_FONT_WEIGHT_NORMAL)?;
            let bold = location(&family, DWRITE_FONT_WEIGHT_BOLD)
                .filter(|(_, weight)| weight.0 >= REAL_BOLD)
                .map(|(bold, _)| bold);
            Some(FamilyFiles { regular, bold })
        }
    }

    /// The face the family offers closest to `weight`, with the weight it
    /// really has, as a path and a face index.
    fn location(
        family: &IDWriteFontFamily,
        weight: DWRITE_FONT_WEIGHT,
    ) -> Option<(FaceLocation, DWRITE_FONT_WEIGHT)> {
        // SAFETY: COM calls on interfaces obtained above; the reference key
        // belongs to `file`, which stays alive until the path is read.
        unsafe {
            let font = family
                .GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)
                .ok()?;
            let face = font.CreateFontFace().ok()?;
            let mut count = 0u32;
            face.GetFiles(&mut count, None).ok()?;
            // A face spread over several files has no single path to read.
            if count != 1 {
                return None;
            }
            let mut file: Option<IDWriteFontFile> = None;
            face.GetFiles(&mut count, Some(&mut file as *mut _)).ok()?;
            let file = file?;
            let mut key: *mut c_void = std::ptr::null_mut();
            let mut size = 0u32;
            file.GetReferenceKey(&mut key, &mut size).ok()?;
            // Only fonts on disk have a path; a font a program loaded from
            // memory answers to another loader.
            let loader = file
                .GetLoader()
                .ok()?
                .cast::<IDWriteLocalFontFileLoader>()
                .ok()?;
            let length = loader.GetFilePathLengthFromKey(key, size).ok()? as usize;
            let mut buffer = vec![0u16; length + 1];
            loader.GetFilePathFromKey(key, size, &mut buffer).ok()?;
            let path = OsString::from_wide(&buffer[..length]).into();
            Some((
                FaceLocation {
                    path,
                    index: face.GetIndex(),
                    coords: axis_values(&face),
                },
                font.GetWeight(),
            ))
        }
    }

    /// The axis values of the instance a face of a variable font stands for
    /// (`wght` 700 for its bold), none for a font without variations or on a
    /// Windows too old to say: a variable font's named instances share one
    /// file, and these values are what tells them apart.
    ///
    /// # Safety
    /// `face` must be a live font face.
    unsafe fn axis_values(
        face: &windows::Win32::Graphics::DirectWrite::IDWriteFontFace,
    ) -> super::Coords {
        let Ok(face) = face.cast::<IDWriteFontFace5>() else {
            return super::Coords::new();
        };
        // SAFETY: `face` is a live IDWriteFontFace5 reference obtained from the
        // caller's live face just above; the query takes no pointers.
        if !unsafe { face.HasVariations() }.as_bool() {
            return super::Coords::new();
        }
        // SAFETY: as above, a query on the live face.
        let count = unsafe { face.GetFontAxisValueCount() } as usize;
        let mut values = vec![DWRITE_FONT_AXIS_VALUE::default(); count];
        // SAFETY: the windows crate passes `values`' pointer with its length,
        // which is the face's own axis count, so DirectWrite writes exactly
        // that many entries and no more.
        if unsafe { face.GetFontAxisValues(&mut values) }.is_err() {
            return super::Coords::new();
        }
        coords_from_axis_values(values.iter().map(|axis| (axis.axisTag.0, axis.value)))
    }
}
