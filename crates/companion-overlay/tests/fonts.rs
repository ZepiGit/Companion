//! The overlay draws with JetBrains Mono on a machine that only has the
//! executable. These tests touch nothing under `crates/companion-app/assets/fonts` at run time:
//! the faces are compiled in, so they pass with the folder gone, and a read
//! from the source tree sneaking back in fails the source guard below even
//! when the folder is present.

mod common;

use std::path::PathBuf;

use common::hangul_font::{
    damaged_hangul_font, damaged_latin_font, hangul_test_collection, hangul_test_font,
    latin_test_font, ALL_DAMAGE,
};
use common::repo_root;
use companion_overlay::theme::{
    bundled_font_files, has_bold, install_fonts_and_faces, install_overlay_fonts,
    install_overlay_fonts_from, read_system_faces, read_system_faces_from, read_system_mono,
    system_face_paths, FaceFile, FontFiles, SystemFaces, BOLD_FAMILY, CSS_MONO_BOLD_FAMILY,
    CSS_MONO_FAMILY, CSS_SANS_BOLD_FAMILY, FONT_LICENSE,
};
use egui::FontFamily;
use egui_kittest::Harness;

/// TrueType outlines start with the sfnt version 1.0.
const TRUETYPE_MAGIC: [u8; 4] = [0x00, 0x01, 0x00, 0x00];

#[test]
fn the_bundled_faces_are_the_two_weights_the_old_ui_ships() {
    let files = bundled_font_files(None);
    for (weight, face) in [("regular", &files.regular), ("bold", &files.bold)] {
        let bytes = face
            .as_ref()
            .unwrap_or_else(|| panic!("{weight} is bundled"));
        assert!(
            bytes.starts_with(&TRUETYPE_MAGIC) && bytes.len() > 50_000,
            "{weight} is a TrueType file"
        );
    }
    assert_ne!(files.regular, files.bold, "two different faces");
    assert!(files.system_mono.is_none(), "nothing else is bundled");
}

#[test]
fn the_system_face_is_taken_from_the_caller_and_an_empty_file_is_no_face() {
    let files = bundled_font_files(Some(vec![1, 2, 3]));
    assert_eq!(files.system_mono, Some(vec![1, 2, 3]));
    assert!(bundled_font_files(Some(Vec::new())).system_mono.is_none());
}

#[test]
fn the_install_registers_jetbrains_mono_without_reading_any_file() {
    // No system face: what the machine running the test keeps in its font
    // folder is not part of what this test asks.
    let definitions = definitions_after(|ctx| {
        install_overlay_fonts_from(ctx, None, SystemFaces::default());
    });

    let regular = definitions
        .font_data
        .get("JetBrainsMono")
        .expect("JetBrains Mono regular is registered");
    assert!(AsRef::<[u8]>::as_ref(&*regular.font).starts_with(&TRUETYPE_MAGIC));
    let bold = definitions
        .font_data
        .get("JetBrainsMono-Bold")
        .expect("JetBrains Mono bold is registered");
    assert!(AsRef::<[u8]>::as_ref(&*bold.font).starts_with(&TRUETYPE_MAGIC));

    for family in [FontFamily::Monospace, FontFamily::Proportional] {
        assert_eq!(
            definitions.families[&family].first().map(String::as_str),
            Some("JetBrainsMono"),
            "{family:?} leads with JetBrains Mono"
        );
    }
    assert_eq!(
        definitions.families[&FontFamily::Name(BOLD_FAMILY.into())],
        vec!["JetBrainsMono-Bold".to_owned()]
    );
    // Consolas (Windows only) leads this family; off Windows it is egui's.
    assert!(definitions
        .families
        .contains_key(&FontFamily::Name(CSS_MONO_FAMILY.into())));
}

#[test]
fn the_bold_family_exists_after_the_install() {
    let seen = std::rc::Rc::new(std::cell::Cell::new(false));
    let out = std::rc::Rc::clone(&seen);
    let mut done = false;
    let mut harness = Harness::builder().build_ui(move |ui| {
        if !done {
            install_overlay_fonts(ui.ctx());
            done = true;
        }
        out.set(has_bold(ui.ctx()));
    });
    harness.run();
    assert!(seen.get());
}

/// The font definitions a context holds after `install` ran and a frame
/// followed.
fn definitions_after(install: impl FnOnce(&egui::Context) + 'static) -> egui::FontDefinitions {
    installed_after(install).definitions
}

#[test]
fn the_production_install_puts_the_hangul_face_of_this_machine_behind_the_bold_family() {
    // The process's own install, on whatever machine runs the test: on
    // Windows the face the loader finds (Malgun Gothic or a Noto Sans KR),
    // elsewhere none.
    let faces = read_system_faces();
    let definitions = definitions_after(install_overlay_fonts);
    let mut expected = vec!["JetBrainsMono-Bold".to_owned()];
    if faces.hangul_bold.is_some() {
        expected.push("SystemHangulBold".to_owned());
    } else if faces.hangul.is_some() {
        // No bold file: the regular face stands in.
        expected.push("SystemHangul".to_owned());
    }
    assert_eq!(
        definitions.families[&FontFamily::Name(BOLD_FAMILY.into())],
        expected
    );
}

/// The families that draw plain text and those that draw bold text; Hangul
/// follows each group's own face.
const REGULAR_FAMILIES: [&str; 3] = ["Monospace", "Proportional", CSS_MONO_FAMILY];
const BOLD_FAMILIES: [&str; 3] = [BOLD_FAMILY, CSS_MONO_BOLD_FAMILY, CSS_SANS_BOLD_FAMILY];

fn family_of(name: &str) -> FontFamily {
    match name {
        "Monospace" => FontFamily::Monospace,
        "Proportional" => FontFamily::Proportional,
        other => FontFamily::Name(other.into()),
    }
}

/// What an install left in a context: the definitions and, measured by laying
/// text out in every family after the install, the width of one Hangul
/// syllable and of a digit string.
struct Installed {
    definitions: egui::FontDefinitions,
    hangul_widths: Vec<(&'static str, f32)>,
    digit_widths: Vec<(&'static str, f32)>,
}

fn installed_after(install: impl FnOnce(&egui::Context) + 'static) -> Installed {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(None));
    let out = std::rc::Rc::clone(&seen);
    let mut install = Some(install);
    // The harness panics on a character no face can draw; the process itself
    // draws a box for it (the context's default policy), which is what the
    // machines without a Hangul face get and what the widths below measure.
    let mut harness = Harness::builder()
        .allow_missing_glyphs()
        .build_ui(move |ui| {
            if let Some(install) = install.take() {
                install(ui.ctx());
                return;
            }
            // epaint parses the faces of a family the first time the family
            // is used, and panics on one that does not parse: laying text out
            // in every family is what proves the install left none of those.
            let measure = |text: &str, name: &str| {
                ui.painter()
                    .layout_no_wrap(
                        text.to_owned(),
                        egui::FontId::new(18.0, family_of(name)),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            };
            let names: Vec<&'static str> =
                REGULAR_FAMILIES.into_iter().chain(BOLD_FAMILIES).collect();
            *out.borrow_mut() = Some(Installed {
                definitions: ui.ctx().fonts(|fonts| fonts.definitions().clone()),
                hangul_widths: names.iter().map(|n| (*n, measure("적", n))).collect(),
                digit_widths: names.iter().map(|n| (*n, measure("16200", n))).collect(),
            });
        });
    harness.run();
    let installed = seen.borrow_mut().take();
    installed.expect("a frame ran after the install")
}

fn installed_with(faces: SystemFaces) -> Installed {
    installed_with_mono(None, faces)
}

fn installed_with_mono(system_mono: Option<Vec<u8>>, faces: SystemFaces) -> Installed {
    installed_after(move |ctx| install_overlay_fonts_from(ctx, system_mono, faces))
}

fn fonts_of<'a>(installed: &'a Installed, name: &str) -> &'a [String] {
    &installed.definitions.families[&family_of(name)]
}

/// Whether a Hangul syllable was drawn from the test face (one em wide) in
/// `name`, as against a box.
fn paints_hangul(installed: &Installed, name: &str) -> bool {
    let width = installed
        .hangul_widths
        .iter()
        .find(|(family, _)| *family == name)
        .map(|(_, width)| *width)
        .unwrap_or_else(|| panic!("{name} was measured"));
    (width - 18.0).abs() < 0.01
}

#[test]
fn the_hangul_face_is_appended_behind_every_family() {
    let baseline = installed_with(SystemFaces::default());
    // A trailing byte tells the bold face from the regular one; a TrueType
    // reader ignores what lies behind its tables.
    let mut bold = hangul_test_font();
    bold.push(0);
    let with = installed_with(SystemFaces {
        hangul: Some(hangul_test_font().into()),
        hangul_bold: Some(bold.clone().into()),
        ..SystemFaces::default()
    });
    for (names, face) in [
        (REGULAR_FAMILIES, "SystemHangul"),
        (BOLD_FAMILIES, "SystemHangulBold"),
    ] {
        for name in names {
            let mut expected = fonts_of(&baseline, name).to_vec();
            expected.push(face.to_owned());
            assert_eq!(fonts_of(&with, name), expected, "{name}: behind the rest");
        }
    }
    let bytes =
        |name: &str| AsRef::<[u8]>::as_ref(&*with.definitions.font_data[name].font).to_vec();
    assert_eq!(bytes("SystemHangul"), hangul_test_font());
    assert_eq!(bytes("SystemHangulBold"), bold);
    // Whatever a family drew before it still draws: the face only answers
    // for characters nothing ahead of it has.
    assert_eq!(with.digit_widths, baseline.digit_widths);
}

#[test]
fn every_family_paints_hangul_through_the_face_and_one_without_it_does_not() {
    let with = installed_with(SystemFaces {
        hangul: Some(hangul_test_font().into()),
        ..SystemFaces::default()
    });
    for name in REGULAR_FAMILIES.into_iter().chain(BOLD_FAMILIES) {
        assert!(paints_hangul(&with, name), "{name}");
    }
    let without = installed_with(SystemFaces::default());
    for name in REGULAR_FAMILIES.into_iter().chain(BOLD_FAMILIES) {
        assert!(!paints_hangul(&without, name), "{name}");
    }
}

#[test]
fn without_a_bold_hangul_face_the_regular_one_stands_in_for_bold() {
    // A browser emboldens the regular face where there is no bold one; egui
    // cannot, so the bold families take the regular file (the same
    // degradation as Consolas Bold).
    let baseline = installed_with(SystemFaces::default());
    let with = installed_with(SystemFaces {
        hangul: Some(hangul_test_font().into()),
        ..SystemFaces::default()
    });
    for name in BOLD_FAMILIES {
        let mut expected = fonts_of(&baseline, name).to_vec();
        expected.push("SystemHangul".to_owned());
        assert_eq!(fonts_of(&with, name), expected, "{name}");
    }
    assert!(!with.definitions.font_data.contains_key("SystemHangulBold"));
}

#[test]
fn without_any_hangul_face_the_families_stay_as_they_were_and_nothing_panics() {
    // Every machine but Windows, and a Windows without a Hangul font: the
    // install finishes and the families hold no Hangul face.
    for faces in [
        SystemFaces::default(),
        SystemFaces {
            hangul: Some(Vec::new().into()),
            hangul_bold: Some(Vec::new().into()),
            ..SystemFaces::default()
        },
    ] {
        let installed = installed_with(faces);
        for name in REGULAR_FAMILIES.into_iter().chain(BOLD_FAMILIES) {
            assert!(
                !fonts_of(&installed, name)
                    .iter()
                    .any(|font| font.contains("Hangul")),
                "{name}"
            );
        }
        assert!(!installed.definitions.font_data.contains_key("SystemHangul"));
    }
}

/// Non-empty files that are no font, as a damaged or replaced system file
/// would be: text, a Windows executable's start, a valid font cut short, a
/// valid header over nothing, and a long run of zeros.
fn junk_files() -> Vec<Vec<u8>> {
    let font = hangul_test_font();
    vec![
        b"this is not a font".to_vec(),
        b"MZ\x90\x00\x03\x00\x00\x00\x04\x00".to_vec(),
        font[..40].to_vec(),
        font[..12].to_vec(),
        vec![0; 4096],
    ]
}

/// Hangul faces that are no good: the junk, and fonts that keep their
/// directory and header tables and map the characters but cannot draw them.
fn damaged_hangul() -> Vec<Vec<u8>> {
    let mut files = junk_files();
    files.extend(ALL_DAMAGE.map(damaged_hangul_font));
    files
}

/// The same for Latin faces.
fn damaged_latin() -> Vec<Vec<u8>> {
    let mut files = junk_files();
    files.extend(ALL_DAMAGE.map(damaged_latin_font));
    files
}

#[test]
fn a_damaged_latin_system_face_is_left_out_and_the_overlay_still_draws() {
    // epaint panics on first use of a family whose face does not parse, for
    // Latin text as well. Every face read from the machine is checked before
    // it is registered; a bad one is as good as absent, and text in every
    // family still lays out.
    for damaged in damaged_latin() {
        let installed = installed_with_mono(
            Some(damaged.clone()),
            SystemFaces {
                mono_bold: Some(damaged.clone()),
                sans_bold: Some(damaged),
                ..SystemFaces::default()
            },
        );
        for name in ["SystemMono", "SystemMonoBold", "SystemSansBold"] {
            assert!(
                !installed.definitions.font_data.contains_key(name),
                "{name}"
            );
        }
        for name in REGULAR_FAMILIES.into_iter().chain(BOLD_FAMILIES) {
            assert!(
                !fonts_of(&installed, name)
                    .iter()
                    .any(|font| font.starts_with("System")),
                "{name}"
            );
        }
        // The text was laid out in all six families after the install.
        assert_eq!(installed.digit_widths.len(), 6);
    }
    // A good Latin face is registered, and the Hangul face of a Latin face
    // is not: it cannot draw the probe letters.
    let installed = installed_with_mono(
        Some(latin_test_font()),
        SystemFaces {
            sans_bold: Some(hangul_test_font()),
            ..SystemFaces::default()
        },
    );
    assert!(installed.definitions.font_data.contains_key("SystemMono"));
    assert!(!installed
        .definitions
        .font_data
        .contains_key("SystemSansBold"));
    // The JetBrains faces of the process are checked the same way.
    let installed = installed_after(|ctx| {
        install_fonts_and_faces(
            ctx,
            FontFiles {
                regular: Some(b"junk".to_vec()),
                bold: Some(b"junk".to_vec()),
                system_mono: None,
            },
            SystemFaces::default(),
        );
    });
    assert!(!installed
        .definitions
        .font_data
        .contains_key("JetBrainsMono"));
    assert_eq!(installed.digit_widths.len(), 6);
}

#[test]
fn a_damaged_regular_hangul_face_leaves_the_bold_one_for_the_bold_families() {
    let baseline = installed_with(SystemFaces::default());
    for damaged in damaged_hangul() {
        let installed = installed_with(SystemFaces {
            hangul: Some(damaged.into()),
            hangul_bold: Some(hangul_test_font().into()),
            ..SystemFaces::default()
        });
        for name in REGULAR_FAMILIES {
            assert_eq!(fonts_of(&installed, name), fonts_of(&baseline, name));
            assert!(!paints_hangul(&installed, name), "{name}");
        }
        for name in BOLD_FAMILIES {
            let mut expected = fonts_of(&baseline, name).to_vec();
            expected.push("SystemHangulBold".to_owned());
            assert_eq!(fonts_of(&installed, name), expected, "{name}");
            assert!(paints_hangul(&installed, name), "{name}");
        }
        assert!(!installed.definitions.font_data.contains_key("SystemHangul"));
    }
}

#[test]
fn a_valid_regular_hangul_face_stands_in_for_a_damaged_bold_one() {
    for damaged in damaged_hangul() {
        let installed = installed_with(SystemFaces {
            hangul: Some(hangul_test_font().into()),
            hangul_bold: Some(damaged.into()),
            ..SystemFaces::default()
        });
        for name in REGULAR_FAMILIES.into_iter().chain(BOLD_FAMILIES) {
            assert!(paints_hangul(&installed, name), "{name}");
        }
        for name in BOLD_FAMILIES {
            assert_eq!(
                fonts_of(&installed, name).last().map(String::as_str),
                Some("SystemHangul"),
                "{name}"
            );
        }
        assert!(!installed
            .definitions
            .font_data
            .contains_key("SystemHangulBold"));
    }
}

#[test]
fn two_damaged_hangul_faces_leave_the_families_as_they_were() {
    let baseline = installed_with(SystemFaces::default());
    for damaged in damaged_hangul() {
        let installed = installed_with(SystemFaces {
            hangul: Some(damaged.clone().into()),
            hangul_bold: Some(damaged.into()),
            ..SystemFaces::default()
        });
        for name in REGULAR_FAMILIES.into_iter().chain(BOLD_FAMILIES) {
            assert_eq!(fonts_of(&installed, name), fonts_of(&baseline, name));
        }
        assert_eq!(installed.digit_widths, baseline.digit_widths);
    }
}

#[test]
fn a_face_of_a_collection_is_installed_by_its_index() {
    // Noto Sans CJK KR and Gulim are `.ttc` files: the face index picks the
    // font inside, and one the collection does not have does not parse.
    let collection = hangul_test_collection();
    for index in [0, 1] {
        let installed = installed_with(SystemFaces {
            hangul: Some(FaceFile {
                index,
                ..FaceFile::from(collection.clone())
            }),
            ..SystemFaces::default()
        });
        assert!(paints_hangul(&installed, "Monospace"), "face {index}");
        assert_eq!(installed.definitions.font_data["SystemHangul"].index, index);
    }
    let installed = installed_with(SystemFaces {
        hangul: Some(FaceFile {
            index: 2,
            ..FaceFile::from(collection)
        }),
        ..SystemFaces::default()
    });
    assert!(!installed.definitions.font_data.contains_key("SystemHangul"));
    assert!(!paints_hangul(&installed, "Monospace"));
}

#[test]
fn the_license_of_the_font_ships_inside_the_binary() {
    assert!(FONT_LICENSE.contains("SIL OPEN FONT LICENSE Version 1.1"));
    assert!(FONT_LICENSE.contains("The JetBrains Mono Project Authors"));

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_companion-overlay"))
        .arg("--licenses")
        .current_dir(std::env::temp_dir())
        .output()
        .expect("the overlay binary starts");
    assert!(output.status.success(), "{:?}", output.status);
    let printed = String::from_utf8(output.stdout).expect("UTF-8 text");
    assert!(
        printed.contains("SIL OPEN FONT LICENSE Version 1.1"),
        "{printed}"
    );
}

/// A string literal of the source: where its content starts and ends (char
/// indices) and what it says, escapes unprocessed.
struct Literal {
    start: usize,
    end: usize,
}

/// The source as chars, with comments and the inside of string and char
/// literals blanked out (newlines kept, so indices and lines hold), plus the
/// string literals found. Only the blanked text is searched for macro names
/// and brackets, so neither a comment nor a string such as `"include_bytes!("`
/// can pose as syntax.
fn skeleton(source: &str) -> (Vec<char>, Vec<Literal>) {
    let chars: Vec<char> = source.chars().collect();
    let mut out = chars.clone();
    let mut literals = Vec::new();
    let blank = |out: &mut Vec<char>, from: usize, to: usize| {
        for slot in &mut out[from..to] {
            if *slot != '\n' {
                *slot = ' ';
            }
        }
    };
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        // Comments.
        if c == '/' && next == Some('/') {
            let end = chars[i..]
                .iter()
                .position(|&x| x == '\n')
                .map_or(chars.len(), |p| i + p);
            blank(&mut out, i, end);
            i = end;
            continue;
        }
        if c == '/' && next == Some('*') {
            let mut depth = 1;
            let mut j = i + 2;
            while j < chars.len() && depth > 0 {
                if chars[j] == '/' && chars.get(j + 1) == Some(&'*') {
                    depth += 1;
                    j += 2;
                } else if chars[j] == '*' && chars.get(j + 1) == Some(&'/') {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            blank(&mut out, i, j);
            i = j;
            continue;
        }
        // Raw strings: `r"…"`, `r#"…"#`, `br#"…"#`.
        let prefix = if c == 'b' && next == Some('r') {
            2
        } else {
            usize::from(c == 'r')
        };
        if prefix > 0 && (i == 0 || !is_ident(chars[i - 1])) {
            let mut j = i + prefix;
            let mut hashes = 0;
            while chars.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if chars.get(j) == Some(&'"') {
                let body = j + 1;
                let mut k = body;
                while k < chars.len() {
                    if chars[k] == '"'
                        && chars[k + 1..]
                            .iter()
                            .take(hashes)
                            .filter(|&&x| x == '#')
                            .count()
                            == hashes
                    {
                        break;
                    }
                    k += 1;
                }
                let k = k.min(chars.len());
                literals.push(Literal {
                    start: body,
                    end: k,
                });
                blank(&mut out, body, k);
                i = (k + 1 + hashes).min(chars.len());
                continue;
            }
        }
        // Ordinary and byte strings.
        if c == '"' {
            let body = i + 1;
            let mut k = body;
            while k < chars.len() && chars[k] != '"' {
                k += if chars[k] == '\\' { 2 } else { 1 };
            }
            let k = k.min(chars.len());
            literals.push(Literal {
                start: body,
                end: k,
            });
            blank(&mut out, body, k);
            i = (k + 1).min(chars.len());
            continue;
        }
        // Char literals; a lifetime has no closing quote right behind it.
        if c == '\'' {
            let close = if next == Some('\\') {
                chars[i + 2..]
                    .iter()
                    .position(|&x| x == '\'')
                    .map(|p| i + 2 + p)
            } else if chars.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            if let Some(close) = close {
                blank(&mut out, i + 1, close);
                i = close + 1;
                continue;
            }
        }
        i += 1;
    }
    (out, literals)
}

/// Whether `code[..open]` ends in the name of an `include_bytes!` or
/// `include_str!` invocation, whitespace allowed.
fn opens_an_include(code: &[char], open: usize) -> bool {
    let before: String = code[..open].iter().collect();
    let Some(name) = before.trim_end().strip_suffix('!') else {
        return false;
    };
    ["include_bytes", "include_str"].iter().any(|macro_name| {
        name.strip_suffix(macro_name)
            .is_some_and(|rest| !rest.ends_with(|c: char| c.is_alphanumeric() || c == '_'))
    })
}

/// The 1-based lines on which a string literal of `source` names the font
/// folder without being an argument of an `include_bytes!`/`include_str!`
/// invocation, however many lines that invocation spans.
fn font_folder_reads(source: &str) -> Vec<usize> {
    let (code, literals) = skeleton(source);
    let chars: Vec<char> = source.chars().collect();
    // The folder as a path spells it: forward slashes, a raw backslash, or the
    // escaped backslash of an ordinary string literal.
    let spellings = ["assets/fonts", "assets\\fonts", "assets\\\\fonts"];
    let mut offending = Vec::new();
    for literal in &literals {
        let text: String = chars[literal.start..literal.end].iter().collect();
        let Some(found) = spellings
            .iter()
            .filter_map(|needle| text.find(needle))
            .min()
        else {
            continue;
        };
        // Walk outwards through the brackets around the literal; the path is
        // embedded when one of them belongs to an include macro.
        let mut depth = 0usize;
        let mut embedded = false;
        for index in (0..literal.start).rev() {
            match code[index] {
                ')' | ']' | '}' => depth += 1,
                '(' | '[' | '{' if depth > 0 => depth -= 1,
                '(' | '[' | '{' if opens_an_include(&code, index) => {
                    embedded = true;
                    break;
                }
                _ => {}
            }
        }
        if !embedded {
            let at = literal.start + text[..found].chars().count();
            offending.push(chars[..at].iter().filter(|&&c| c == '\n').count() + 1);
        }
    }
    offending.sort_unstable();
    offending.dedup();
    offending
}

#[test]
fn the_guard_accepts_an_include_however_it_is_laid_out() {
    let one_line = r#"const A: &[u8] = include_bytes!("../../../crates/companion-app/assets/fonts/JetBrainsMono-Regular.ttf");"#;
    let wrapped = "const A: &[u8] = include_bytes!(\n    \"../../../crates/companion-app/assets/fonts/JetBrainsMono-Regular.ttf\"\n);\n";
    let spaced =
        "const L: &str = include_str! (\n  // the licence\n  \"../crates/companion-app/assets/fonts/OFL.txt\",\n);\n";
    for (name, source) in [
        ("one line", one_line),
        ("wrapped", wrapped),
        ("spaced", spaced),
    ] {
        assert_eq!(font_folder_reads(source), Vec::<usize>::new(), "{name}");
    }
}

#[test]
fn the_guard_ignores_comments_but_not_strings_that_look_like_them() {
    let source = "// reads crates/companion-app/assets/fonts at build time\n/* crates/companion-app/assets/fonts,\n   ui\\assets\\fonts */\nfn f() {}\n";
    assert_eq!(font_folder_reads(source), Vec::<usize>::new());
    // A `//` inside a string literal starts no comment, so the path after it
    // is code.
    let in_string = "fn f() { let _ = std::fs::read(\"http://x/../crates/companion-app/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(in_string), vec![1]);
}

#[test]
fn the_guard_rejects_the_old_runtime_reader() {
    let one_line = "fn install_fonts() {\n    let regular = std::fs::read(PathBuf::from(env!(\"CARGO_MANIFEST_DIR\")).join(\"../../crates/companion-app/assets/fonts/JetBrainsMono-Regular.ttf\"));\n}\n";
    let wrapped = "fn install_fonts() {\n    let dir = PathBuf::from(env!(\"CARGO_MANIFEST_DIR\"))\n        .join(\"../../crates/companion-app/assets/fonts\");\n    let bytes = std::fs::read(\n        dir.join(\"JetBrainsMono-Regular.ttf\"),\n    );\n}\n";
    assert_eq!(font_folder_reads(one_line), vec![2]);
    assert_eq!(font_folder_reads(wrapped), vec![3]);

    // Windows spellings: the escaped backslashes of an ordinary literal and
    // the single ones of a raw literal.
    let escaped = "fn f() { let _ = std::fs::read(\"..\\\\ui\\\\assets\\\\fonts\\\\a.ttf\"); }\n";
    let raw = "fn f() { let _ = std::fs::read(r\"..\\ui\\assets\\fonts\\a.ttf\"); }\n";
    assert_eq!(font_folder_reads(escaped), vec![1]);
    assert_eq!(font_folder_reads(raw), vec![1]);

    // Embedding one file does not excuse a run-time call elsewhere in the file.
    let both = "const A: &[u8] = include_bytes!(\"../crates/companion-app/assets/fonts/a.ttf\");\nfn f() { let _ = std::fs::read(\"../crates/companion-app/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(both), vec![2]);
}

#[test]
fn the_guard_reads_strings_as_strings() {
    // A macro name and a bracket inside a string literal are text, not syntax.
    let hidden_include = "const LABEL: &str = \"include_bytes!(\";\nfn f() { let _ = std::fs::read(\"../crates/companion-app/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(hidden_include), vec![2]);
    let raw_label = "const LABEL: &str = r#\"include_str!(\"#;\nfn f() { let _ = std::fs::read(\"../crates/companion-app/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(raw_label), vec![2]);
    let escaped_quote = "const LABEL: &str = \"say \\\"include_bytes!(\\\" now\";\nfn f() { let _ = std::fs::read(\"../crates/companion-app/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(escaped_quote), vec![2]);

    // A raw literal that names the folder is checked like any other.
    let raw_path =
        "fn f() { let _ = std::fs::read(r#\"../crates/companion-app/assets/fonts/a.ttf\"#); }\n";
    assert_eq!(font_folder_reads(raw_path), vec![1]);

    // A `\"` char literal or a lifetime does not open a string, so a real
    // include behind them still counts as one.
    let quote_char =
        "const Q: char = '\"';\nconst A: &[u8] = include_bytes!(\"../crates/companion-app/assets/fonts/a.ttf\");\n";
    assert_eq!(font_folder_reads(quote_char), Vec::<usize>::new());
    let lifetime =
        "fn f<'a>(x: &'a str) -> &'a [u8] { include_bytes!(\"../crates/companion-app/assets/fonts/a.ttf\") }\n";
    assert_eq!(font_folder_reads(lifetime), Vec::<usize>::new());

    // The macro name must be the whole name.
    let lookalike =
        "fn f() { let _ = my_include_bytes!(\"../crates/companion-app/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(lookalike), vec![1]);
}

/// Behaviour cannot tell an embedded face from one read through the manifest
/// dir while the source tree is there, so the sources are checked instead: the
/// font folder may only be named in a comment or inside an `include_*!`
/// invocation (see [`font_folder_reads`]).
#[test]
fn no_source_reads_the_font_folder_at_run_time() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut checked = 0;
    let mut pending = vec![src];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).expect("src folder") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("source file");
            let lines = font_folder_reads(&text);
            assert!(
                lines.is_empty(),
                "{} reads the font folder at run time on line(s) {lines:?}",
                path.display()
            );
            checked += 1;
        }
    }
    assert!(checked > 5, "the guard saw the sources: {checked}");
}

// -- The minimap families ---------------------------------------------------

/// A font file that stands in for a system face.
fn probe_face() -> Vec<u8> {
    std::fs::read(repo_root().join("crates/companion-app/assets/fonts/JetBrainsMono-Regular.ttf"))
        .expect("a font")
}

/// The bytes of a font in `definitions`, if it has one of that name.
fn font_bytes<'a>(definitions: &'a egui::FontDefinitions, name: &str) -> Option<&'a [u8]> {
    definitions
        .font_data
        .get(name)
        .map(|data| AsRef::<[u8]>::as_ref(&*data.font))
}

/// The fonts of a minimap family in `definitions`.
fn family<'a>(definitions: &'a egui::FontDefinitions, name: &str) -> &'a [String] {
    &definitions.families[&egui::FontFamily::Name(name.into())]
}

/// The names in `lead` whose face is there, then the generic `rest`.
fn led_by(lead: &[(&str, Option<&[u8]>)], rest: &[String]) -> Vec<String> {
    lead.iter()
        .filter(|(_, face)| face.is_some_and(|bytes| !bytes.is_empty()))
        .map(|(name, _)| (*name).to_owned())
        .chain(rest.iter().cloned())
        .collect()
}

#[test]
fn the_overlay_install_puts_the_faces_of_a_windows_machine_first() {
    // `install_overlay_fonts` on Windows, with the files handed in: three
    // real fonts with Latin glyphs stand in for Consolas, Consolas Bold and
    // Arial Bold, so their bytes tell them apart.
    let stand_in = |name: &str| {
        AsRef::<[u8]>::as_ref(&*egui::FontDefinitions::default().font_data[name].font).to_vec()
    };
    let (consolas, consolas_bold, arial_bold) = (
        stand_in("Hack"),
        stand_in("Ubuntu-Light"),
        // JetBrains Mono, which is not what the stack of the test names, still
        // tells the three apart by its bytes.
        probe_face(),
    );
    let defaults = egui::FontDefinitions::default().families;
    let generic_mono = &defaults[&egui::FontFamily::Monospace];
    let generic_sans = &defaults[&egui::FontFamily::Proportional];
    let named = |names: &[&str], rest: &[String]| {
        names
            .iter()
            .map(|name| (*name).to_owned())
            .chain(rest.iter().cloned())
            .collect::<Vec<_>>()
    };

    let faces = SystemFaces {
        mono_bold: Some(consolas_bold.clone()),
        sans_bold: Some(arial_bold.clone()),
        ..SystemFaces::default()
    };
    let system_mono = Some(consolas.clone());
    let definitions = definitions_after(move |ctx| {
        install_overlay_fonts_from(ctx, system_mono, faces);
    });
    assert_eq!(
        family(&definitions, CSS_MONO_FAMILY),
        named(&["SystemMono"], generic_mono)
    );
    assert_eq!(
        family(&definitions, CSS_MONO_BOLD_FAMILY),
        named(&["SystemMonoBold", "SystemMono"], generic_mono)
    );
    assert_eq!(
        family(&definitions, CSS_SANS_BOLD_FAMILY),
        named(&["SystemSansBold"], generic_sans)
    );
    assert_eq!(font_bytes(&definitions, "SystemMono"), Some(&consolas[..]));
    assert_eq!(
        font_bytes(&definitions, "SystemMonoBold"),
        Some(&consolas_bold[..])
    );
    assert_eq!(
        font_bytes(&definitions, "SystemSansBold"),
        Some(&arial_bold[..])
    );
    // The embedded JetBrains Mono still leads the generic families of the
    // plate panels; it replaces no system face.
    for generic in [egui::FontFamily::Monospace, egui::FontFamily::Proportional] {
        assert_eq!(
            definitions.families[&generic].first().map(String::as_str),
            Some("JetBrainsMono"),
            "{generic:?}"
        );
    }

    // Without Consolas Bold the regular face stands in for weight 600.
    let faces = SystemFaces {
        mono_bold: None,
        sans_bold: Some(arial_bold.clone()),
        ..SystemFaces::default()
    };
    let system_mono = Some(consolas.clone());
    let definitions = definitions_after(move |ctx| {
        install_overlay_fonts_from(ctx, system_mono, faces);
    });
    assert_eq!(
        family(&definitions, CSS_MONO_BOLD_FAMILY),
        named(&["SystemMono"], generic_mono)
    );
    assert_eq!(font_bytes(&definitions, "SystemMonoBold"), None);

    // Without a sans face the generic family of egui, never the JetBrains
    // Mono of the plate panels (which leads egui's proportional family here).
    let system_mono = Some(consolas.clone());
    let definitions = definitions_after(move |ctx| {
        install_overlay_fonts_from(ctx, system_mono, SystemFaces::default());
    });
    assert_eq!(
        family(&definitions, CSS_MONO_BOLD_FAMILY),
        named(&["SystemMono"], generic_mono)
    );
    assert_eq!(
        family(&definitions, CSS_SANS_BOLD_FAMILY),
        &generic_sans[..]
    );
    for name in [CSS_MONO_BOLD_FAMILY, CSS_SANS_BOLD_FAMILY] {
        assert!(
            !family(&definitions, name)
                .iter()
                .any(|font| font.starts_with("JetBrains")),
            "{name}"
        );
    }
}

#[test]
fn the_overlay_install_takes_the_faces_this_machine_has() {
    // The process's own install, on whatever machine runs the test: on
    // Windows the Consolas, Consolas Bold and Roboto or Arial Bold it finds,
    // elsewhere none. Each face it has leads its family with the bytes read
    // from it; what it lacks leaves egui's generic family, never JetBrains
    // Mono.
    let system_mono = read_system_mono();
    let faces = read_system_faces();
    let definitions = definitions_after(install_overlay_fonts);
    let defaults = egui::FontDefinitions::default().families;
    let generic_mono = &defaults[&egui::FontFamily::Monospace];
    let generic_sans = &defaults[&egui::FontFamily::Proportional];
    let mono = system_mono.as_deref();
    let mono_bold = faces.mono_bold.as_deref();
    let sans_bold = faces.sans_bold.as_deref();
    let hangul = faces.hangul.as_ref().map(|face| face.bytes.as_slice());
    let hangul_bold = faces.hangul_bold.as_ref().map(|face| face.bytes.as_slice());
    // Malgun Gothic comes last, behind the generic families; the bold
    // families take the regular face where there is no bold one.
    let behind = |mut fonts: Vec<String>, tail: &[(&str, Option<&[u8]>)]| {
        fonts.extend(led_by(tail, &[]));
        fonts
    };
    let hangul_tail: &[(&str, Option<&[u8]>)] = &[("SystemHangul", hangul)];
    let hangul_bold_tail: &[(&str, Option<&[u8]>)] = if hangul_bold.is_some() {
        &[("SystemHangulBold", hangul_bold)]
    } else {
        hangul_tail
    };
    assert_eq!(
        family(&definitions, CSS_MONO_FAMILY),
        behind(led_by(&[("SystemMono", mono)], generic_mono), hangul_tail)
    );
    assert_eq!(
        family(&definitions, CSS_MONO_BOLD_FAMILY),
        behind(
            led_by(
                &[("SystemMonoBold", mono_bold), ("SystemMono", mono)],
                generic_mono
            ),
            hangul_bold_tail
        )
    );
    assert_eq!(
        family(&definitions, CSS_SANS_BOLD_FAMILY),
        behind(
            led_by(&[("SystemSansBold", sans_bold)], generic_sans),
            hangul_bold_tail
        )
    );
    for (name, face) in [
        ("SystemMono", mono),
        ("SystemMonoBold", mono_bold),
        ("SystemSansBold", sans_bold),
        ("SystemHangul", hangul),
        ("SystemHangulBold", hangul_bold),
    ] {
        assert_eq!(
            font_bytes(&definitions, name),
            face.filter(|bytes| !bytes.is_empty()),
            "{name}"
        );
    }
}

/// A temp directory removed on drop, including a failing assert's unwind.
struct FacesDir(std::path::PathBuf);

impl Drop for FacesDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_webview_faces_are_looked_up_where_windows_keeps_them() {
    let paths = system_face_paths(
        Some(std::ffi::OsStr::new("D:\\Win")),
        Some(std::ffi::OsStr::new("C:\\Users\\me\\AppData\\Local")),
    );
    let fonts = std::path::PathBuf::from("D:\\Win").join("Fonts");
    assert_eq!(paths.mono_bold, fonts.join("consolab.ttf"));
    assert_eq!(paths.hangul, fonts.join("malgun.ttf"));
    assert_eq!(paths.hangul_bold, fonts.join("malgunbd.ttf"));
    assert_eq!(
        paths.sans_bold,
        [
            fonts.join("Roboto-Bold.ttf"),
            std::path::PathBuf::from("C:\\Users\\me\\AppData\\Local")
                .join("Microsoft")
                .join("Windows")
                .join("Fonts")
                .join("Roboto-Bold.ttf"),
            fonts.join("arialbd.ttf"),
        ]
    );
    let default = system_face_paths(None, None);
    assert_eq!(
        default.mono_bold,
        std::path::PathBuf::from("C:\\Windows")
            .join("Fonts")
            .join("consolab.ttf")
    );
    assert_eq!(
        default.sans_bold.len(),
        2,
        "no per-user folder without LOCALAPPDATA"
    );

    // The first readable, non-empty file wins: Arial Bold without Roboto,
    // Roboto when it is installed; an empty file is no font.
    let dir = std::env::temp_dir().join(format!("overlay-faces-{}", std::process::id()));
    let _cleanup = FacesDir(dir.clone());
    std::fs::create_dir_all(dir.join("Fonts")).expect("temp folder");
    let at = |name: &str| dir.join("Fonts").join(name);
    // A real font file with a tag behind its tables, so that the files differ
    // and every one of them parses.
    let tagged = |tag: &[u8]| [probe_face(), tag.to_vec()].concat();
    std::fs::write(at("arialbd.ttf"), tagged(b"arial")).expect("write");
    std::fs::write(at("consolab.ttf"), b"").expect("write");
    let hangul = |tag: &[u8]| [hangul_test_font(), tag.to_vec()].concat();
    std::fs::write(at("malgun.ttf"), hangul(b"malgun")).expect("write");
    let paths = system_face_paths(Some(dir.as_os_str()), None);
    let faces = read_system_faces_from(&paths);
    assert_eq!(faces.sans_bold, Some(tagged(b"arial")));
    assert_eq!(faces.mono_bold, None);
    // Malgun Gothic Bold is optional on its own: the regular file alone is
    // read, the bold one is absent.
    assert_eq!(faces.hangul, Some(hangul(b"malgun").into()));
    assert_eq!(faces.hangul_bold, None);
    // A file that is no font is no face: the next candidate takes over, and
    // the rest is installed without it.
    std::fs::write(at("Roboto-Bold.ttf"), b"not a font, but not empty").expect("write");
    std::fs::write(at("consolab.ttf"), b"MZ\x90\x00 junk").expect("write");
    let faces = read_system_faces_from(&paths);
    assert_eq!(faces.sans_bold, Some(tagged(b"arial")), "damaged Roboto");
    assert_eq!(faces.mono_bold, None, "damaged Consolas Bold");
    std::fs::write(at("Roboto-Bold.ttf"), tagged(b"roboto")).expect("write");
    std::fs::write(at("consolab.ttf"), tagged(b"consolas")).expect("write");
    std::fs::write(at("malgunbd.ttf"), hangul(b"malgun bold")).expect("write");
    let faces = read_system_faces_from(&paths);
    std::fs::remove_dir_all(&dir).expect("temp folder goes");
    assert_eq!(faces.sans_bold, Some(tagged(b"roboto")));
    assert_eq!(faces.mono_bold, Some(tagged(b"consolas")));
    assert_eq!(faces.hangul_bold, Some(hangul(b"malgun bold").into()));
}
