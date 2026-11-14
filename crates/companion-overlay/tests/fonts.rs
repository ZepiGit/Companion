//! The overlay draws with JetBrains Mono on a machine that only has the
//! executable. These tests touch nothing under `ui/assets/fonts` at run time:
//! the faces are compiled in, so they pass with the folder gone, and a read
//! from the source tree sneaking back in fails the source guard below even
//! when the folder is present.

use std::path::PathBuf;

use companion_overlay::theme::{
    bundled_font_files, has_bold, install_overlay_fonts, BOLD_FAMILY, CSS_MONO_FAMILY, FONT_LICENSE,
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
    let installed = std::rc::Rc::new(std::cell::RefCell::new(None));
    let seen = std::rc::Rc::clone(&installed);
    let mut done = false;
    let mut harness = Harness::builder().build_ui(move |ui| {
        if !done {
            install_overlay_fonts(ui.ctx());
            done = true;
            return;
        }
        let definitions = ui.ctx().fonts(|fonts| fonts.definitions().clone());
        *seen.borrow_mut() = Some(definitions);
    });
    harness.run();
    let definitions = installed
        .borrow_mut()
        .take()
        .expect("a frame ran after the install");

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

/// The source with its comments blanked out (newlines kept, so offsets and
/// line numbers hold). String literals are copied as they are: a `//` inside
/// one is not a comment.
fn without_comments(source: &str) -> String {
    #[derive(PartialEq)]
    enum State {
        Code,
        Str,
        Line,
        Block,
    }
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut state = State::Code;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match state {
            State::Code => {
                if c == '/' && next == Some('/') {
                    state = State::Line;
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                if c == '/' && next == Some('*') {
                    state = State::Block;
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                if c == '"' {
                    state = State::Str;
                }
                out.push(c);
            }
            State::Str => {
                out.push(c);
                if c == '\\' {
                    if let Some(escaped) = next {
                        out.push(escaped);
                        i += 1;
                    }
                } else if c == '"' {
                    state = State::Code;
                }
            }
            State::Line => {
                if c == '\n' {
                    state = State::Code;
                    out.push('\n');
                } else {
                    out.push(' ');
                }
            }
            State::Block => {
                if c == '*' && next == Some('/') {
                    state = State::Code;
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                out.push(if c == '\n' { '\n' } else { ' ' });
            }
        }
        i += 1;
    }
    out
}

/// Whether the text before `open` (the index of a `(`) ends in the name of an
/// `include_bytes!` or `include_str!` invocation, whitespace allowed.
fn opens_an_include(code: &str, open: usize) -> bool {
    let Some(name) = code[..open].trim_end().strip_suffix('!') else {
        return false;
    };
    name.ends_with("include_bytes") || name.ends_with("include_str")
}

/// The 1-based lines on which `source` names the font folder anywhere but in a
/// comment or inside the argument list of an `include_bytes!`/`include_str!`
/// invocation, however many lines that invocation spans.
fn font_folder_reads(source: &str) -> Vec<usize> {
    let code = without_comments(source);
    // The folder as a path spells it: forward slashes, a raw backslash, or the
    // escaped backslash of an ordinary string literal.
    let spellings = ["assets/fonts", "assets\\fonts", "assets\\\\fonts"];
    let mut offending = Vec::new();
    for needle in spellings {
        for (at, _) in code.match_indices(needle) {
            // Walk outwards through the open parentheses around the match; the
            // path is embedded when one of them belongs to an include macro.
            let mut depth = 0usize;
            let mut embedded = false;
            for (index, ch) in code[..at].char_indices().rev() {
                match ch {
                    ')' => depth += 1,
                    '(' if depth > 0 => depth -= 1,
                    '(' if opens_an_include(&code, index) => {
                        embedded = true;
                        break;
                    }
                    _ => {}
                }
            }
            if !embedded {
                offending.push(code[..at].matches('\n').count() + 1);
            }
        }
    }
    offending.sort_unstable();
    offending.dedup();
    offending
}

#[test]
fn the_guard_accepts_an_include_however_it_is_laid_out() {
    let one_line =
        r#"const A: &[u8] = include_bytes!("../../../ui/assets/fonts/JetBrainsMono-Regular.ttf");"#;
    let wrapped = "const A: &[u8] = include_bytes!(\n    \"../../../ui/assets/fonts/JetBrainsMono-Regular.ttf\"\n);\n";
    let spaced =
        "const L: &str = include_str! (\n  // the licence\n  \"../ui/assets/fonts/OFL.txt\",\n);\n";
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
    let source = "// reads ui/assets/fonts at build time\n/* ui/assets/fonts,\n   ui\\assets\\fonts */\nfn f() {}\n";
    assert_eq!(font_folder_reads(source), Vec::<usize>::new());
    // A `//` inside a string literal starts no comment, so the path after it
    // is code.
    let in_string = "fn f() { let _ = std::fs::read(\"http://x/../ui/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(in_string), vec![1]);
}

#[test]
fn the_guard_rejects_the_old_runtime_reader() {
    let one_line = "fn install_fonts() {\n    let regular = std::fs::read(PathBuf::from(env!(\"CARGO_MANIFEST_DIR\")).join(\"../../ui/assets/fonts/JetBrainsMono-Regular.ttf\"));\n}\n";
    let wrapped = "fn install_fonts() {\n    let dir = PathBuf::from(env!(\"CARGO_MANIFEST_DIR\"))\n        .join(\"../../ui/assets/fonts\");\n    let bytes = std::fs::read(\n        dir.join(\"JetBrainsMono-Regular.ttf\"),\n    );\n}\n";
    assert_eq!(font_folder_reads(one_line), vec![2]);
    assert_eq!(font_folder_reads(wrapped), vec![3]);

    // Windows spellings: the escaped backslashes of an ordinary literal and
    // the single ones of a raw literal.
    let escaped = "fn f() { let _ = std::fs::read(\"..\\\\ui\\\\assets\\\\fonts\\\\a.ttf\"); }\n";
    let raw = "fn f() { let _ = std::fs::read(r\"..\\ui\\assets\\fonts\\a.ttf\"); }\n";
    assert_eq!(font_folder_reads(escaped), vec![1]);
    assert_eq!(font_folder_reads(raw), vec![1]);

    // Embedding one file does not excuse a run-time call elsewhere in the file.
    let both = "const A: &[u8] = include_bytes!(\"../ui/assets/fonts/a.ttf\");\nfn f() { let _ = std::fs::read(\"../ui/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(both), vec![2]);
}

/// Behaviour cannot tell an embedded face from one read through the manifest
/// dir while the source tree is there, so the sources are checked instead: the
/// font folder may only be named in a comment or inside an `include_*!`
/// invocation (see [`font_folder_reads`]).
#[test]
fn no_source_reads_the_font_folder_at_run_time() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut checked = 0;
    for entry in std::fs::read_dir(&src).expect("src folder") {
        let path = entry.expect("dir entry").path();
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
    assert!(checked > 5, "the guard saw the sources: {checked}");
}
