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

/// Behaviour cannot tell an embedded face from one read through the manifest
/// dir while the source tree is there, so the sources are checked instead: a
/// line that names the font folder may only be a comment or an `include_*!`.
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
        for (number, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            let font_path = code.contains("assets/fonts") || code.contains("assets\\fonts");
            let embedded = code.contains("include_bytes!") || code.contains("include_str!");
            assert!(
                !font_path || embedded,
                "{}:{} reads the font folder at run time: {code}",
                path.display(),
                number + 1
            );
        }
        checked += 1;
    }
    assert!(checked > 5, "the guard saw the sources: {checked}");
}
