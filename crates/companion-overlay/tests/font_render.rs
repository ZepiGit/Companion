//! What the installed system faces put on the screen. Widths and family lists
//! say which face was chosen; only pixels say whether anything was drawn. A
//! face that maps a character and rasterizes nothing leaves the character
//! invisible, so these render and count the pixels that differ from the
//! background.

#[path = "common/hangul_font.rs"]
mod hangul_font;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use companion_overlay::system_fonts::{read_hangul, FaceLocation, FamilyFiles};
use companion_overlay::theme::{
    install_overlay_fonts_from, FaceFile, SystemFaces, BOLD_FAMILY, CSS_MONO_BOLD_FAMILY,
    CSS_MONO_FAMILY, CSS_SANS_BOLD_FAMILY,
};
use egui::{Color32, FontFamily, FontId};
use egui_kittest::Harness;
use hangul_font::{
    damaged_hangul_font, damaged_latin_font, hangul_test_font, latin_test_font,
    variable_hangul_font, ALL_DAMAGE,
};

const SIZE: f32 = 48.0;

/// Keeps one wgpu device alive at a time in this binary.
///
/// libtest runs the four tests in parallel threads and every measurement builds
/// its own harness, so without the guard up to four wgpu instances and dozens
/// of devices exist at once. The software Vulkan driver of the CI runner
/// (lavapipe 26.0.8) is not safe for that: it dies with SIGSEGV inside the
/// Vulkan loader, in `vkCreateComputePipelines` when a device is created and in
/// `vkSetDebugUtilsObjectNameEXT` of `create_buffer`, before the first test
/// prints a result. One device at a time is what the driver survives, and it
/// costs no time here: the measurements are CPU bound and creating a device
/// takes longer than a render.
static ONE_DEVICE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The number of pixels of `text` in `family` that differ from the background,
/// after `install` set the fonts.
fn ink(install: impl FnOnce(&egui::Context) + 'static, text: &str, family: FontFamily) -> usize {
    // A poisoned lock means another test panicked while it held the device;
    // this one still runs and reports its own result.
    let _one_device = ONE_DEVICE_AT_A_TIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut install = Some(install);
    let text = text.to_owned();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(240.0, 120.0))
        .allow_missing_glyphs()
        .build_ui(move |ui| {
            if let Some(install) = install.take() {
                install(ui.ctx());
                return;
            }
            ui.painter().text(
                egui::pos2(10.0, 10.0),
                egui::Align2::LEFT_TOP,
                &text,
                FontId::new(SIZE, family.clone()),
                Color32::WHITE,
            );
        });
    harness.run();
    let image = harness.render().expect("the harness renders");
    let background = *image.get_pixel(0, 0);
    image.pixels().filter(|pixel| **pixel != background).count()
}

fn ink_with(faces: SystemFaces, system_mono: Option<Vec<u8>>, text: &str, family: &str) -> usize {
    ink(
        move |ctx| install_overlay_fonts_from(ctx, system_mono, faces),
        text,
        FontFamily::Name(family.into()),
    )
}

fn hangul_ink(faces: SystemFaces, family: FontFamily) -> usize {
    ink(
        move |ctx| install_overlay_fonts_from(ctx, None, faces),
        "\u{ac00}",
        family,
    )
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("overlay-render-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp folder");
        Self(path)
    }

    fn put(&self, file: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(file);
        std::fs::write(&path, bytes).expect("write");
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_test_faces_draw_pixels() {
    let with = hangul_ink(
        SystemFaces {
            hangul: Some(hangul_test_font().into()),
            ..SystemFaces::default()
        },
        FontFamily::Monospace,
    );
    let without = hangul_ink(SystemFaces::default(), FontFamily::Monospace);
    assert!(with > 300, "a ring of the box: {with}");
    assert_ne!(
        with, without,
        "the face draws, not the box for a missing glyph"
    );
}

#[test]
fn a_family_that_maps_hangul_but_draws_nothing_does_not_hide_the_healthy_one() {
    // The first family of Chromium's list is damaged in a way that keeps its
    // directory and header tables; the second is healthy. The lookup passes
    // over the first, and the character is drawn by the second.
    let healthy = hangul_ink(
        SystemFaces {
            hangul: Some(hangul_test_font().into()),
            ..SystemFaces::default()
        },
        FontFamily::Monospace,
    );
    assert!(healthy > 300);
    for damage in ALL_DAMAGE {
        let folder = Folder::new("hangul");
        let table = BTreeMap::from([
            (
                "Noto Sans KR",
                FamilyFiles {
                    regular: FaceLocation::new(
                        folder.put("noto.otf", &damaged_hangul_font(damage)),
                        0,
                    ),
                    bold: Some(FaceLocation::new(
                        folder.put("noto-bold.otf", &damaged_hangul_font(damage)),
                        0,
                    )),
                },
            ),
            (
                "Noto Sans CJK KR",
                FamilyFiles {
                    regular: FaceLocation::new(folder.put("cjk.ttc", &hangul_test_font()), 0),
                    bold: None,
                },
            ),
        ]);
        let (hangul, hangul_bold) = read_hangul(
            |name| table.get(name).cloned(),
            &folder.0.join("no-malgun.ttf"),
            &folder.0.join("no-malgunbd.ttf"),
        );
        for family in [
            FontFamily::Monospace,
            FontFamily::Proportional,
            FontFamily::Name(BOLD_FAMILY.into()),
        ] {
            let faces = SystemFaces {
                hangul: hangul.clone(),
                hangul_bold: hangul_bold.clone(),
                ..SystemFaces::default()
            };
            assert_eq!(
                hangul_ink(faces, family.clone()),
                healthy,
                "{damage:?} {family:?}"
            );
        }
    }
}

#[test]
fn a_damaged_latin_face_does_not_hide_the_glyphs_of_the_face_behind_it() {
    // Consolas, Consolas Bold and Arial Bold lead their families. One that
    // maps 'A' and '0' and rasterizes nothing would blank the text, although
    // the face behind it draws it.
    let plain = |family: &str| ink_with(SystemFaces::default(), None, "A0", family);
    for family in [CSS_MONO_FAMILY, CSS_MONO_BOLD_FAMILY, CSS_SANS_BOLD_FAMILY] {
        assert!(plain(family) > 300, "{family}");
    }
    // A healthy Latin face of the machine does draw, and differs from egui's.
    let healthy = ink_with(
        SystemFaces::default(),
        Some(latin_test_font()),
        "A0",
        CSS_MONO_FAMILY,
    );
    assert!(healthy > 300);
    assert_ne!(healthy, plain(CSS_MONO_FAMILY));
    for damage in ALL_DAMAGE {
        let damaged = damaged_latin_font(damage);
        assert_eq!(
            ink_with(
                SystemFaces::default(),
                Some(damaged.clone()),
                "A0",
                CSS_MONO_FAMILY
            ),
            plain(CSS_MONO_FAMILY),
            "Consolas, {damage:?}"
        );
        let faces = |mono_bold: bool| SystemFaces {
            mono_bold: mono_bold.then(|| damaged.clone()),
            sans_bold: (!mono_bold).then(|| damaged.clone()),
            ..SystemFaces::default()
        };
        assert_eq!(
            ink_with(faces(true), None, "A0", CSS_MONO_BOLD_FAMILY),
            plain(CSS_MONO_BOLD_FAMILY),
            "Consolas Bold, {damage:?}"
        );
        assert_eq!(
            ink_with(faces(false), None, "A0", CSS_SANS_BOLD_FAMILY),
            plain(CSS_SANS_BOLD_FAMILY),
            "Arial Bold, {damage:?}"
        );
    }
}

#[test]
fn the_instances_of_a_variable_hangul_font_draw_at_their_own_weight() {
    // The regular and the bold of a variable font are one file; DirectWrite
    // tells them apart by their axis values, which reach epaint as the
    // `coords` of each face's tweak. At wght 900 the test font's ring is twice
    // as thick as at 400.
    let folder = Folder::new("variable");
    let path = folder.put("NotoSansKR[wght].ttf", &variable_hangul_font());
    let instance = |value: f32| FaceLocation {
        path: path.clone(),
        index: 0,
        coords: vec![(*b"wght", value)],
    };
    let table = BTreeMap::from([(
        "Noto Sans KR",
        FamilyFiles {
            regular: instance(400.0),
            bold: Some(instance(900.0)),
        },
    )]);
    let (hangul, hangul_bold) = read_hangul(
        |name| table.get(name).cloned(),
        &folder.0.join("no-malgun.ttf"),
        &folder.0.join("no-malgunbd.ttf"),
    );
    let faces = || SystemFaces {
        hangul: hangul.clone(),
        hangul_bold: hangul_bold.clone(),
        ..SystemFaces::default()
    };
    let regular = hangul_ink(faces(), FontFamily::Monospace);
    let bold = hangul_ink(faces(), FontFamily::Name(BOLD_FAMILY.into()));
    let default_instance = hangul_ink(
        SystemFaces {
            hangul: Some(variable_hangul_font().into()),
            ..SystemFaces::default()
        },
        FontFamily::Monospace,
    );
    assert_eq!(
        regular, default_instance,
        "wght 400 is the default instance"
    );
    assert!(
        bold as f32 > regular as f32 * 1.5,
        "the bold instance is the heavier one: {bold} against {regular}"
    );
    // The axis values are what makes the difference: the same bytes without
    // them draw the regular weight, wherever they are registered.
    let no_coords = SystemFaces {
        hangul: hangul.clone(),
        hangul_bold: Some(FaceFile {
            coords: Vec::new(),
            ..hangul_bold.clone().expect("a bold instance")
        }),
        ..SystemFaces::default()
    };
    assert_eq!(
        hangul_ink(no_coords, FontFamily::Name(BOLD_FAMILY.into())),
        regular
    );
}
