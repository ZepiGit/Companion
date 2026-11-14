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

#[test]
fn the_guard_reads_strings_as_strings() {
    // A macro name and a bracket inside a string literal are text, not syntax.
    let hidden_include = "const LABEL: &str = \"include_bytes!(\";\nfn f() { let _ = std::fs::read(\"../ui/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(hidden_include), vec![2]);
    let raw_label = "const LABEL: &str = r#\"include_str!(\"#;\nfn f() { let _ = std::fs::read(\"../ui/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(raw_label), vec![2]);
    let escaped_quote = "const LABEL: &str = \"say \\\"include_bytes!(\\\" now\";\nfn f() { let _ = std::fs::read(\"../ui/assets/fonts/a.ttf\"); }\n";
    assert_eq!(font_folder_reads(escaped_quote), vec![2]);

    // A raw literal that names the folder is checked like any other.
    let raw_path = "fn f() { let _ = std::fs::read(r#\"../ui/assets/fonts/a.ttf\"#); }\n";
    assert_eq!(font_folder_reads(raw_path), vec![1]);

    // A `\"` char literal or a lifetime does not open a string, so a real
    // include behind them still counts as one.
    let quote_char =
        "const Q: char = '\"';\nconst A: &[u8] = include_bytes!(\"../ui/assets/fonts/a.ttf\");\n";
    assert_eq!(font_folder_reads(quote_char), Vec::<usize>::new());
    let lifetime =
        "fn f<'a>(x: &'a str) -> &'a [u8] { include_bytes!(\"../ui/assets/fonts/a.ttf\") }\n";
    assert_eq!(font_folder_reads(lifetime), Vec::<usize>::new());

    // The macro name must be the whole name.
    let lookalike = "fn f() { let _ = my_include_bytes!(\"../ui/assets/fonts/a.ttf\"); }\n";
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
