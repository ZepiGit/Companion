//! Which Hangul family the overlay takes, and which files it accepts. The
//! DirectWrite lookup itself only exists on Windows (the win gate compiles
//! it); what it feeds is plain functions, tested here with the lookup played
//! by a table.

#[path = "common/hangul_font.rs"]
mod hangul_font;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use companion_overlay::system_fonts::{
    first_available, is_usable, read_hangul, FaceFile, FaceLocation, FamilyFiles, HANGUL_FAMILIES,
};
use hangul_font::{hangul_test_collection, hangul_test_font};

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
        FaceLocation {
            path: self.put(file, &tagged(tag)),
            index: 0,
        }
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
fn a_bold_that_is_the_regular_face_is_read_once_and_left_out() {
    // A variable font lists its bold instance in the file of the regular one;
    // egui draws the file's default instance either way.
    let folder = Folder::new("variable");
    let stock = stock(&folder);
    let both = folder.font("NotoSansKR[wght].ttf", "variable");
    let table = BTreeMap::from([(
        "Noto Sans KR",
        FamilyFiles {
            regular: both.clone(),
            bold: Some(both),
        },
    )]);
    let (regular, bold) = read(&table, &mut Vec::new(), &stock);
    assert_eq!(regular, Some(face("variable")));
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
                regular: FaceLocation {
                    path: folder.put("broken.otf", b"not a font"),
                    index: 0,
                },
                bold: None,
            },
        ),
        (
            // Installed, but the file is gone.
            "Noto Sans CJK KR",
            FamilyFiles {
                regular: FaceLocation {
                    path: folder.path("gone.ttc"),
                    index: 0,
                },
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
fn a_damaged_bold_leaves_the_family_with_its_regular_face_alone() {
    let folder = Folder::new("badbold");
    let stock = stock(&folder);
    let table = BTreeMap::from([(
        "Noto Sans KR",
        FamilyFiles {
            regular: folder.font("regular.otf", "regular"),
            bold: Some(FaceLocation {
                path: folder.put("bold.otf", b"MZ junk"),
                index: 0,
            }),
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
            regular: FaceLocation {
                path: collection.clone(),
                index: 1,
            },
            bold: None,
        },
    )]);
    let (regular, _) = read(&table, &mut Vec::new(), &stock);
    assert_eq!(
        regular,
        Some(FaceFile {
            bytes: hangul_test_collection(),
            index: 1
        })
    );
    // A face index past the end of the collection is no face: the next
    // candidate (here the stock files) takes over.
    let table = BTreeMap::from([(
        "Noto Sans CJK KR",
        FamilyFiles {
            regular: FaceLocation {
                path: collection,
                index: 9,
            },
            bold: None,
        },
    )]);
    let (regular, _) = read(&table, &mut Vec::new(), &stock);
    assert_eq!(regular, Some(face("stock regular")));
}

#[test]
fn the_check_is_the_parse_of_epaint_and_the_tables_a_face_needs() {
    let font = hangul_test_font();
    assert!(is_usable(&font, 0));
    assert!(!is_usable(&font, 1), "a plain font has no second face");
    assert!(is_usable(&hangul_test_collection(), 1));
    assert!(!is_usable(&hangul_test_collection(), 2));
    assert!(!is_usable(&[], 0));
    assert!(!is_usable(b"not a font", 0));
    assert!(!is_usable(&font[..40], 0), "a font cut short");
}
