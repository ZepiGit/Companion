//! Fonts the overlay reads from the machine at run time: which files are fit
//! to install, and where Windows keeps the Hangul fallback.
//!
//! epaint parses every face of a family the first time the family is used and
//! panics when one does not parse, whatever text is being drawn. A system file
//! the user can damage or replace must therefore be checked before it is
//! registered, with the parser epaint itself uses.

use std::path::{Path, PathBuf};

/// A font file and the index of the face to use in it (`0` unless the file is
/// a collection, `.ttc`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceFile {
    pub bytes: Vec<u8>,
    pub index: u32,
}

impl From<Vec<u8>> for FaceFile {
    fn from(bytes: Vec<u8>) -> Self {
        Self { bytes, index: 0 }
    }
}

/// Whether epaint can install this face and the face can draw: the `skrifa`
/// parse `epaint::FontFace::new` begins with (the one step of it that can
/// fail, and the one epaint panics on), and then the tables every face needs
/// to lay out and draw text. `skrifa` reads tables lazily, so a file cut short
/// opens fine and only shows its damage when a table is asked for. Empty bytes
/// never parse.
pub fn is_usable(bytes: &[u8], index: u32) -> bool {
    use skrifa::raw::TableProvider as _;

    let Ok(font) = skrifa::FontRef::from_index(bytes, index) else {
        return false;
    };
    font.head().is_ok() && font.maxp().is_ok() && font.hhea().is_ok() && font.cmap().is_ok()
}

/// `bytes` when they are a font file epaint can install, else nothing.
pub fn usable(bytes: Option<Vec<u8>>) -> Option<Vec<u8>> {
    bytes.filter(|bytes| is_usable(bytes, 0))
}

/// `face` when epaint can install it, else nothing.
pub fn usable_face(face: Option<FaceFile>) -> Option<FaceFile> {
    face.filter(|face| is_usable(&face.bytes, face.index))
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

/// Where one face lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceLocation {
    pub path: PathBuf,
    pub index: u32,
}

/// The faces an installed family offers: the regular one and, when the family
/// has a real bold one (weight 600 and up), that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FamilyFiles {
    pub regular: FaceLocation,
    pub bold: Option<FaceLocation>,
}

/// The file of `location`, when it can be read and installed.
pub fn read_face(location: &FaceLocation) -> Option<FaceFile> {
    usable_face(std::fs::read(&location.path).ok().map(|bytes| FaceFile {
        bytes,
        index: location.index,
    }))
}

/// The faces of a family. A bold face that is the very face of the regular one
/// (a variable font lists its instances in one file) adds nothing egui could
/// draw, so it is left out instead of being read twice; a bold file that cannot
/// be installed leaves the regular one standing in for it.
fn read_family(files: &FamilyFiles) -> Option<(FaceFile, Option<FaceFile>)> {
    let regular = read_face(&files.regular)?;
    let bold = files
        .bold
        .as_ref()
        .filter(|bold| **bold != files.regular)
        .and_then(read_face);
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
    let stock = |path: &Path| {
        read_face(&FaceLocation {
            path: path.to_owned(),
            index: 0,
        })
    };
    (stock(stock_regular), stock(stock_bold))
}

/// The installed font collection of Windows, asked for families by name.
#[cfg(windows)]
pub mod directwrite {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt as _;

    use windows::core::{Interface as _, BOOL, PCWSTR};
    use windows::Win32::Graphics::DirectWrite::{
        DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteFontFamily,
        IDWriteFontFile, IDWriteLocalFontFileLoader, DWRITE_FACTORY_TYPE_SHARED,
        DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
        DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL,
    };

    use super::{FaceLocation, FamilyFiles};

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
                },
                font.GetWeight(),
            ))
        }
    }
}
