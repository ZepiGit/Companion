//! Which Hangul family the overlay takes, and which files it accepts. The
//! DirectWrite lookup itself only exists on Windows (the win gate compiles
//! it); what it feeds is plain functions, tested here with the lookup played
//! by a table.

#[path = "common/hangul_font.rs"]
mod hangul_font;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use companion_overlay::system_fonts::{
    coords_from_axis_values, first_available, is_usable, read_hangul, FaceFile, FaceLocation,
    FamilyFiles, Script, HANGUL_FAMILIES,
};
use hangul_font::{
    damaged_hangul_font, damaged_latin_font, hangul_test_collection, hangul_test_font,
    latin_test_font, variable_hangul_font, Damage, ALL_DAMAGE,
};

#[test]
fn the_candidates_are_chromiums_in_its_order() {
    assert_eq!(
        HANGUL_FAMILIES,
        ["Noto Sans KR", "Noto Sans CJK KR", "Malgun Gothic", "Gulim"]
    );
}

/// The family chosen when exactly `installed` are there.
fn chosen(installed: &[&str]) -> Option<&'static str> {
    first_available(&HANGUL_FAMILIES, |name| {
        installed.contains(&name).then_some(())
    })
    .map(|(n, _)| n)
}

#[test]
fn the_first_installed_family_wins() {
    assert_eq!(
        chosen(&["Gulim", "Malgun Gothic", "Noto Sans CJK KR", "Noto Sans KR"]),
        Some("Noto Sans KR")
    );
    assert_eq!(
        chosen(&["Gulim", "Malgun Gothic", "Noto Sans CJK KR"]),
        Some("Noto Sans CJK KR")
    );
    assert_eq!(chosen(&["Gulim", "Malgun Gothic"]), Some("Malgun Gothic"));
    // The order is Chromium's, not the order the system lists its fonts in.
    assert_eq!(
        chosen(&["Malgun Gothic", "Noto Sans KR"]),
        Some("Noto Sans KR")
    );
}

#[test]
fn a_missing_family_falls_through_and_none_installed_chooses_nothing() {
    assert_eq!(chosen(&["Gulim"]), Some("Gulim"));
    assert_eq!(chosen(&["Arial", "Segoe UI"]), None);
    assert_eq!(chosen(&[]), None);
}

#[test]
fn the_search_stops_at_the_first_family_it_can_use() {
    let mut asked = Vec::new();
    let found = first_available(&HANGUL_FAMILIES, |name| {
        asked.push(name.to_owned());
        (name == "Noto Sans CJK KR").then_some(7)
    });
    assert_eq!(found, Some(("Noto Sans CJK KR", 7)));
    assert_eq!(asked, ["Noto Sans KR", "Noto Sans CJK KR"]);
}

/// A folder of font files with a tag behind the tables, so that every file is a
/// font and no two are alike.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("overlay-hangul-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp folder");
        Self(path)
    }

    fn put(&self, file: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(file);
        std::fs::write(&path, bytes).expect("write");
        path
    }

    fn font(&self, file: &str, tag: &str) -> FaceLocation {
        FaceLocation::new(self.put(file, &tagged(tag)), 0)
    }

    fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tagged(tag: &str) -> Vec<u8> {
    [hangul_test_font(), tag.as_bytes().to_vec()].concat()
}

fn face(tag: &str) -> FaceFile {
    tagged(tag).into()
}

/// The two stock Malgun Gothic files a lookup falls back to.
fn stock(folder: &Folder) -> (PathBuf, PathBuf) {
    folder.font("malgun.ttf", "stock regular");
    folder.font("malgunbd.ttf", "stock bold");
    (folder.path("malgun.ttf"), folder.path("malgunbd.ttf"))
}

fn read(
    table: &BTreeMap<&str, FamilyFiles>,
    asked: &mut Vec<String>,
    stock: &(PathBuf, PathBuf),
) -> (Option<FaceFile>, Option<FaceFile>) {
    read_hangul(
        |name| {
            asked.push(name.to_owned());
            table.get(name).cloned()
        },
        &stock.0,
        &stock.1,
    )
}

#[test]
fn an_installed_noto_family_beats_malgun_gothic_with_its_real_bold() {
    let folder = Folder::new("noto");
    let stock = stock(&folder);
    let table = BTreeMap::from([
        (
            "Noto Sans KR",
            FamilyFiles {
                regular: folder.font("NotoSansKR-Regular.otf", "noto regular"),
                bold: Some(folder.font("NotoSansKR-Bold.otf", "noto bold")),
            },
        ),
        (
            "Malgun Gothic",
            FamilyFiles {
                regular: folder.font("other.ttf", "malgun"),
                bold: None,
            },
        ),
    ]);
    let mut asked = Vec::new();
    let (regular, bold) = read(&table, &mut asked, &stock);
    assert_eq!(regular, Some(face("noto regular")));
    assert_eq!(bold, Some(face("noto bold")));
    assert_eq!(
        asked,
        ["Noto Sans KR"],
        "nothing after the first hit is asked"
    );
}

#[test]
fn a_family_without_a_bold_face_has_no_bold_and_the_stock_bold_is_not_borrowed() {
    let folder = Folder::new("nobold");
    let stock = stock(&folder);
    let table = BTreeMap::from([(
        "Gulim",
        FamilyFiles {
            regular: folder.font("gulim.ttf", "gulim"),
            bold: None,
        },
    )]);
    let mut asked = Vec::new();
    let (regular, bold) = read(&table, &mut asked, &stock);
    assert_eq!(regular, Some(face("gulim")));
    assert_eq!(bold, None);
    assert_eq!(asked, HANGUL_FAMILIES, "the first three were not installed");
}

#[test]
fn a_bold_that_is_the_very_face_of_the_regular_one_is_left_out() {
    // The same file, face and axis values: egui would draw the same face twice.
    let folder = Folder::new("same");
    let stock = stock(&folder);
    let both = folder.font("NotoSansKR.ttf", "static");
    let table = BTreeMap::from([(
        "Noto Sans KR",
        FamilyFiles {
            regular: both.clone(),
            bold: Some(both),
        },
    )]);
    let (regular, bold) = read(&table, &mut Vec::new(), &stock);
    assert_eq!(regular, Some(face("static")));
    assert_eq!(bold, None);
}

fn wght(value: f32) -> Vec<([u8; 4], f32)> {
    vec![(*b"wght", value)]
}

#[test]
fn the_instances_of_a_variable_font_keep_their_axis_values() {
    // A variable font lists its regular and its bold in one file. They differ
    // in the axis values DirectWrite reports, and egui can draw both from the
    // one file through `FontTweak::coords`.
    let folder = Folder::new("variable");
    let stock = stock(&folder);
    let path = folder.put("NotoSansKR[wght].ttf", &variable_hangul_font());
    let instance = |value: f32| FaceLocation {
        path: path.clone(),
        index: 0,
        coords: wght(value),
    };
    let table = BTreeMap::from([(
        "Noto Sans KR",
        FamilyFiles {
            regular: instance(400.0),
            bold: Some(instance(900.0)),
        },
    )]);
    let (regular, bold) = read(&table, &mut Vec::new(), &stock);
    let (regular, bold) = (regular.expect("regular"), bold.expect("bold instance"));
    assert_eq!(regular.coords, wght(400.0));
    assert_eq!(bold.coords, wght(900.0));
    assert_eq!(bold.index, regular.index);
    assert!(
        Arc::ptr_eq(&regular.bytes, &bold.bytes),
        "one file, read once"
    );
    assert_eq!(*regular.bytes, variable_hangul_font());
}

#[test]
fn a_bold_that_cannot_draw_leaves_the_regular_one_alone() {
    // The regular face is healthy; the family's bold is another file that maps
    // Hangul and draws nothing.
    let folder = Folder::new("badinstance");
    let stock = stock(&folder);
    let table = BTreeMap::from([(
        "Noto Sans KR",
        FamilyFiles {
            regular: FaceLocation {
                coords: wght(400.0),
                ..folder.font("regular.ttf", "regular")
            },
            bold: Some(FaceLocation {
                path: folder.put("bold.ttf", &damaged_hangul_font(Damage::EmptyOutline)),
                index: 0,
                coords: wght(700.0),
            }),
        },
    )]);
    let (regular, bold) = read(&table, &mut Vec::new(), &stock);
    assert_eq!(regular.map(|r| r.coords), Some(wght(400.0)));
    assert_eq!(bold, None);
}

#[test]
fn a_damaged_or_missing_family_file_falls_through_to_the_next_family() {
    let folder = Folder::new("fallthrough");
    let stock = stock(&folder);
    let table = BTreeMap::from([
        (
            // Installed, but the file is damaged.
            "Noto Sans KR",
            FamilyFiles {
                regular: FaceLocation::new(folder.put("broken.otf", b"not a font"), 0),
                bold: None,
            },
        ),
        (
            // Installed, but the file is gone.
            "Noto Sans CJK KR",
            FamilyFiles {
                regular: FaceLocation::new(folder.path("gone.ttc"), 0),
                bold: None,
            },
        ),
        (
            "Malgun Gothic",
            FamilyFiles {
                regular: folder.font("malgun-lookup.ttf", "malgun lookup"),
                bold: Some(folder.font("malgunbd-lookup.ttf", "malgun lookup bold")),
            },
        ),
    ]);
    let mut asked = Vec::new();
    let (regular, bold) = read(&table, &mut asked, &stock);
    assert_eq!(regular, Some(face("malgun lookup")));
    assert_eq!(bold, Some(face("malgun lookup bold")));
    assert_eq!(asked, ["Noto Sans KR", "Noto Sans CJK KR", "Malgun Gothic"]);
}

#[test]
fn a_family_whose_file_maps_hangul_but_cannot_draw_it_falls_through_too() {
    // Every damage keeps a valid directory and the header tables. Such a face
    // opens, maps U+AC00 and then rasterizes nothing, which is worse than no
    // face: egui would pick it by its `cmap` and hide the character from the
    // healthy family behind it.
    for damage in ALL_DAMAGE {
        let folder = Folder::new("candraw");
        let stock = stock(&folder);
        let table = BTreeMap::from([
            (
                "Noto Sans KR",
                FamilyFiles {
                    regular: FaceLocation::new(
                        folder.put("noto.otf", &damaged_hangul_font(damage)),
                        0,
                    ),
                    bold: None,
                },
            ),
            (
                "Noto Sans CJK KR",
                FamilyFiles {
                    regular: folder.font("cjk.ttc", "cjk"),
                    bold: Some(FaceLocation::new(
                        folder.put("cjk-bold.ttc", &damaged_hangul_font(damage)),
                        0,
                    )),
                },
            ),
        ]);
        let mut asked = Vec::new();
        let (regular, bold) = read(&table, &mut asked, &stock);
        assert_eq!(regular, Some(face("cjk")), "{damage:?}");
        assert_eq!(bold, None, "{damage:?}: the damaged bold is left out");
        assert_eq!(asked, ["Noto Sans KR", "Noto Sans CJK KR"], "{damage:?}");
    }
}

#[test]
fn a_damaged_bold_leaves_the_family_with_its_regular_face_alone() {
    let folder = Folder::new("badbold");
    let stock = stock(&folder);
    let table = BTreeMap::from([(
        "Noto Sans KR",
        FamilyFiles {
            regular: folder.font("regular.otf", "regular"),
            bold: Some(FaceLocation::new(folder.put("bold.otf", b"MZ junk"), 0)),
        },
    )]);
    let (regular, bold) = read(&table, &mut Vec::new(), &stock);
    assert_eq!(regular, Some(face("regular")));
    assert_eq!(bold, None, "the regular face stands in downstream");
}

#[test]
fn without_a_usable_family_the_stock_malgun_files_are_read() {
    let folder = Folder::new("stock");
    let stock = stock(&folder);
    let (regular, bold) = read(&BTreeMap::new(), &mut Vec::new(), &stock);
    assert_eq!(regular, Some(face("stock regular")));
    assert_eq!(bold, Some(face("stock bold")));
}

#[test]
fn damaged_or_missing_stock_files_are_no_faces() {
    let folder = Folder::new("nostock");
    let regular = folder.put("malgun.ttf", b"damaged");
    let bold = folder.path("malgunbd.ttf");
    let (r, b) = read_hangul(|_| None, &regular, &bold);
    assert_eq!((r, b), (None, None));
    // A missing bold file leaves the valid regular one.
    folder.put("malgun.ttf", &tagged("regular"));
    let (r, b) = read_hangul(|_| None, &regular, Path::new(&bold));
    assert_eq!((r, b), (Some(face("regular")), None));
    // Stock files that map Hangul and cannot draw it are no faces either.
    for damage in ALL_DAMAGE {
        folder.put("malgun.ttf", &damaged_hangul_font(damage));
        folder.put("malgunbd.ttf", &damaged_hangul_font(damage));
        let (r, b) = read_hangul(|_| None, &regular, &bold);
        assert_eq!((r, b), (None, None), "{damage:?}");
    }
}

#[test]
fn the_face_index_of_a_collection_is_carried_to_the_face() {
    // Noto Sans CJK KR and Gulim ship as `.ttc`; DirectWrite says which face.
    let folder = Folder::new("ttc");
    let stock = stock(&folder);
    let collection = folder.put("NotoSansCJK-Regular.ttc", &hangul_test_collection());
    let table = BTreeMap::from([(
        "Noto Sans CJK KR",
        FamilyFiles {
            regular: FaceLocation::new(collection.clone(), 1),
            bold: None,
        },
    )]);
    let (regular, _) = read(&table, &mut Vec::new(), &stock);
    assert_eq!(
        regular,
        Some(FaceFile {
            index: 1,
            ..FaceFile::from(hangul_test_collection())
        })
    );
    // A face index past the end of the collection is no face: the next
    // candidate (here the stock files) takes over.
    let table = BTreeMap::from([(
        "Noto Sans CJK KR",
        FamilyFiles {
            regular: FaceLocation::new(collection, 9),
            bold: None,
        },
    )]);
    let (regular, _) = read(&table, &mut Vec::new(), &stock);
    assert_eq!(regular, Some(face("stock regular")));
}

#[test]
fn the_check_is_the_parse_of_epaint_and_what_it_takes_to_draw() {
    let font = hangul_test_font();
    let usable = |bytes: &[u8], index: u32, script: Script| is_usable(bytes, index, &[], script);
    assert!(usable(&font, 0, Script::Hangul));
    assert!(
        !usable(&font, 1, Script::Hangul),
        "a plain font has no second face"
    );
    assert!(usable(&hangul_test_collection(), 1, Script::Hangul));
    assert!(!usable(&hangul_test_collection(), 2, Script::Hangul));
    assert!(!usable(&[], 0, Script::Hangul));
    assert!(!usable(b"not a font", 0, Script::Hangul));
    assert!(!usable(&font[..40], 0, Script::Hangul), "a font cut short");
    // The probe glyphs are those of the script: a face has to draw the
    // characters it will be asked for.
    assert!(!usable(&font, 0, Script::Latin), "no 'A' in a Hangul face");
    assert!(!usable(&latin_test_font(), 0, Script::Hangul), "no U+AC00");
    assert!(usable(&latin_test_font(), 0, Script::Latin));
}

#[test]
fn a_face_that_maps_a_character_but_cannot_draw_it_is_not_usable() {
    // A valid directory and the four header tables; the damage is in what
    // drawing needs. `skrifa` opens such a font and finds the glyph in the
    // `cmap`, and so would epaint.
    for damage in ALL_DAMAGE {
        assert!(
            !is_usable(&damaged_hangul_font(damage), 0, &[], Script::Hangul),
            "Hangul face, {damage:?}"
        );
        assert!(
            !is_usable(&damaged_latin_font(damage), 0, &[], Script::Latin),
            "Latin face, {damage:?}"
        );
    }
    // The damage is the only difference: the same fonts undamaged pass.
    assert!(is_usable(&hangul_test_font(), 0, &[], Script::Hangul));
    assert!(is_usable(&latin_test_font(), 0, &[], Script::Latin));
}

#[test]
fn an_instance_of_a_variable_font_is_checked_at_its_own_axis_values() {
    let font = variable_hangul_font();
    for value in [100.0, 400.0, 900.0, 5000.0, f32::MAX] {
        assert!(is_usable(&font, 0, &wght(value), Script::Hangul), "{value}");
    }
    // An axis the font does not have, or no axes at all, is ignored.
    assert!(is_usable(&font, 0, &[(*b"wdth", 80.0)], Script::Hangul));
    assert!(is_usable(
        &hangul_test_font(),
        0,
        &wght(900.0),
        Script::Hangul
    ));
}

#[test]
fn directwrite_axis_tags_become_variation_coordinates() {
    // DirectWrite packs the four characters of a tag with the first one in
    // the lowest byte: `wght` is 0x7468_6777.
    let packed = |tag: &[u8; 4]| u32::from_le_bytes(*tag);
    assert_eq!(packed(b"wght"), 0x7468_6777);
    assert_eq!(
        coords_from_axis_values([
            (packed(b"wght"), 700.0),
            (packed(b"wdth"), 100.0),
            (packed(b"opsz"), 14.0)
        ]),
        [(*b"wght", 700.0), (*b"wdth", 100.0), (*b"opsz", 14.0)]
    );
    // What would make epaint panic or draw nonsense is dropped: a tag with a
    // control character or a non-ASCII byte, and a value that is no number.
    assert_eq!(
        coords_from_axis_values([
            (0x0000_0000, 1.0),
            (u32::from_le_bytes([b'w', 0x01, b'h', b't']), 1.0),
            (u32::from_le_bytes([b'w', 0xFF, b'h', b't']), 1.0),
            (packed(b"wght"), f32::NAN),
            (packed(b"wdth"), f32::INFINITY),
            (packed(b"ital"), 1.0),
        ]),
        [(*b"ital", 1.0)]
    );
    assert!(coords_from_axis_values([]).is_empty());
}
