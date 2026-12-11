//! The minimap layer (`#minimap-timers`, `#inhibitor-timers`,
//! `#aram-heal-timers`) against the real page in the oracle: the markers
//! with their texts, sources, titles and positions, both observed layers
//! with their hosts, labels, sizes, colours and shadows, after every op.
//! Then the egui side: the shell paints exactly those labels where the model
//! puts them, on Map 11 and Map 12, with and without a saved frame, and the
//! layer's colours and measures are the page's.

mod common;
mod minimap_replay;

use common::overlay_element;
use companion_core::overlay::minimap_layer::LayerView;
use companion_core::overlay::relics;
use companion_overlay::minimap::{self, Origin};
use companion_overlay::panels::minimap_layer::{self as layer, MARKER_BORDER, MARKER_FONT};
use companion_overlay::panels::PanelCtx;
use companion_overlay::theme::{
    css_color, install_fonts_and_faces, install_overlay_fonts, install_overlay_fonts_from,
    read_system_faces, read_system_faces_from, read_system_mono, system_face_paths, FontFiles,
    SystemFaces, Theme, CSS_MONO_BOLD_FAMILY, CSS_MONO_FAMILY, CSS_SANS_BOLD_FAMILY,
};
use egui_kittest::Harness;
use minimap_replay::hangul_font;
use minimap_replay::{
    assert_close, case, install_test_fonts, layer_json, replay_all, repo_root, Replay, ShellRig,
};
use serde_json::json;

#[test]
fn the_layers_reproduce_the_js_golden() {
    let theme = Theme::overlay();
    let checked = replay_all(|case, index, replay, snapshot| {
        let actual = layer_json(&replay.layer(), &theme);
        for key in ["markers", "inhibitors", "heals"] {
            assert_close(
                &actual[key],
                &snapshot[key],
                &format!("{} op {index} {key}", case.id),
            );
        }
    });
    assert!(checked > 200, "the golden replays {checked} snapshots");
}

/// The layer after the first `count` ops of a golden case, seen from a
/// window at `origin` (scale 1) so the minimap sits in a small canvas.
fn view_after(id: &str, count: usize, origin: (f64, f64)) -> LayerView {
    let golden = case(id);
    let mut replay = Replay::new(&golden.setup);
    for op in &golden.ops[..count] {
        replay.apply(op);
    }
    minimap::layer_view(
        &replay.state,
        replay.now(),
        Some(Origin {
            x: origin.0,
            y: origin.1,
            scale: 1.0,
        }),
    )
}

fn snapshot(name: &str, view: LayerView, size: f32) {
    let theme = Theme::overlay();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size, size))
        .with_context_setup(install_test_fonts)
        .build_ui(move |ui| {
            theme.apply(ui.ctx());
            // The game's minimap under the layer: a dark square, so the
            // labels show as they would over the map.
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, css_color("#1d2a24"));
            let ctx = PanelCtx {
                theme: &theme,
                language: "en",
                scale: 1.0,
            };
            layer::paint(ui, &view, &ctx);
        });
    harness.run();
    harness.snapshot(name);
}

#[test]
fn snapshot_map11_uncalibrated() {
    // The formula places the observed inhibitor boxes; no legacy marker.
    let view = view_after("markers-map11-uncalibrated-formula", 1, (1600.0, 760.0));
    assert!(view.markers.is_empty());
    assert_eq!(view.inhibitors.as_ref().map(|l| l.spans.len()), Some(2));
    snapshot("minimap_map11-uncalibrated", view, 360.0);
}

#[test]
fn snapshot_map11_calibrated() {
    // A saved frame with points: dragon on its point, baron on its pit, an
    // inhibitor on its point and one in its 280-unit box.
    let view = view_after("markers-map11-point-anchors", 1, (1560.0, 720.0));
    assert_eq!(view.markers.len(), 2);
    snapshot("minimap_map11-calibrated", view, 380.0);
}

#[test]
fn snapshot_map11_manual_camp() {
    let view = view_after("manual-camp-start-and-session", 7, (1600.0, 760.0));
    assert_eq!(
        view.markers
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["4:10", "M 1:20"]
    );
    snapshot("minimap_map11-manual-camp", view, 360.0);
}

/// Map 12 without a saved frame: the measured profile carries the middle
/// inhibitors and the four relic points.
fn map12_measured() -> LayerView {
    let heals = case("heals-map12-measured");
    let inhibitors = case("inhibitors-map12-measured");
    let mut replay = Replay::new(&heals.setup);
    let mut live = heals.ops[0].clone();
    live["payload"]["events"] = inhibitors.ops[0]["payload"]["events"].clone();
    let mut hold = json!({ "op": "storage", "key": "overlayHold_v1" });
    hold["value"] = json!(json!({
        "timers": { "mode": "always", "key": "Tab" },
        "inhibitors": { "mode": "always", "key": "Tab" },
    })
    .to_string());
    replay.apply(&hold);
    replay.apply(&live);
    replay.apply(&heals.ops[1]);
    minimap::layer_view(
        &replay.state,
        replay.now(),
        Some(Origin {
            x: 2124.0,
            y: 1002.0,
            scale: 1.0,
        }),
    )
}

#[test]
fn snapshot_map12_measured() {
    let view = map12_measured();
    assert_eq!(view.inhibitors.as_ref().map(|l| l.spans.len()), Some(1));
    assert_eq!(view.heals.as_ref().map(|l| l.spans.len()), Some(2));
    snapshot("minimap_map12-measured", view, 460.0);
}

#[test]
fn snapshot_map12_calibrated() {
    // tests/preview/minimap-timers.spec.js:99 — the inhibitor on the point
    // picked inside a saved frame of this HUD.
    let view = view_after("tool-map12-user-inhibitor-anchor", 14, (1980.0, 980.0));
    assert_eq!(view.inhibitors.as_ref().map(|l| l.spans.len()), Some(1));
    snapshot("minimap_map12-calibrated", view, 440.0);
}

/// The shell on a case after `count` ops, in a window that covers the
/// game client.
fn shell_after(id: &str, count: usize, size: (f32, f32)) -> ShellRig {
    let golden = case(id);
    let mut rig = ShellRig::new(&golden.setup, egui::vec2(size.0, size.1));
    rig.play_case(&golden, count);
    rig
}

fn assert_at(rig: &ShellRig, label: &str, at: (f64, f64)) {
    let centre = rig.centre_of(label);
    assert!(
        (f64::from(centre.x) - at.0).abs() < 0.5 && (f64::from(centre.y) - at.1).abs() < 0.5,
        "{label} sits at {centre:?}, the page puts it at {at:?}"
    );
}

#[test]
fn map11_without_a_frame_shows_the_inhibitors_and_no_legacy_marker() {
    let mut rig = shell_after("markers-map11-uncalibrated-formula", 1, (1920.0, 1080.0));
    assert!(rig.painted("0:50"), "ORDER bot");
    assert!(rig.painted("1:40"), "CHAOS top");
    assert!(!rig.painted("4:20"), "the formula unlocks no baron marker");
    // The 280-unit box hangs from its top edge and is centred on its x.
    let golden = case("markers-map11-uncalibrated-formula");
    let span = &golden.snapshots[0]["inhibitors"]["spans"][0];
    let centre = rig.centre_of("0:50");
    assert!((f64::from(centre.x) - span["left"].as_f64().unwrap()).abs() < 0.5);
    assert!(f64::from(centre.y) > span["top"].as_f64().unwrap());
}

#[test]
fn map11_with_a_frame_shows_dragon_and_baron_on_their_pits() {
    let mut rig = shell_after("markers-map11-calibrated", 1, (1920.0, 1080.0));
    assert!(rig.painted("1:40"));
    assert!(rig.painted("4:20"));
    let golden = case("markers-map11-calibrated");
    for marker in golden.snapshots[0]["markers"].as_array().unwrap() {
        let at = (
            marker["left"].as_f64().unwrap(),
            marker["top"].as_f64().unwrap(),
        );
        assert_at(&rig, marker["text"].as_str().unwrap(), at);
    }
}

#[test]
fn map12_without_a_frame_uses_the_measured_profile() {
    let mut rig = shell_after("heals-map12-measured", 2, (2560.0, 1440.0));
    assert!(rig.painted("53"));
    assert!(rig.painted("23"));
    assert_at(&rig, "53", (2306.0, 1304.0));
    // The game clock moves: 30 then gold 29, and the expired relic is gone.
    let golden = case("heals-map12-measured");
    rig.play(&golden.ops[2]);
    assert!(rig.painted("30"));
    assert!(!rig.painted("23"));
    // Another HUD layout has no measured profile and no formula: nothing.
    let mut other = golden.ops[3].clone();
    other["payload"]["hud"]["minimapScaleMilli"] = json!(1000);
    rig.play(&other);
    assert!(!rig.painted("29"));
}

#[test]
fn map12_with_a_frame_uses_the_saved_points_only() {
    let mut rig = shell_after("heals-user-profile", 2, (2560.0, 1440.0));
    assert!(rig.painted("53"), "heal:1 on its saved point");
    assert_at(&rig, "53", (170.0, 310.0));
    assert!(
        !rig.painted("1:03"),
        "heal:2's saved point is outside the frame"
    );
    // A saved frame that is not valid blocks the measured profile too.
    let golden = case("heals-user-profile");
    rig.play(&golden.ops[2]);
    assert!(!rig.painted("53"));
    // An unreadable value is removed and the measured profile returns.
    rig.play(&golden.ops[3]);
    assert!(rig.painted("53"));
    assert!(rig.painted("1:03"));
    assert_eq!(
        rig.shared
            .lock()
            .unwrap()
            .prefs()
            .get("minimapCalibration_v1"),
        None
    );
}

#[test]
fn map12_with_a_frame_at_a_scale_of_two() {
    // Desktop pixels to points once: the origin and the scale of the window.
    let mut rig = shell_after("heals-origin-dpi", 2, (1280.0, 720.0));
    assert!(rig.painted("53"));
    assert!(rig.painted("43"));
    assert!(rig.painted("1:23"));
}

#[test]
fn move_mode_keeps_the_markers_and_takes_the_observed_numbers_away() {
    let mut rig = shell_after("markers-map11-point-anchors", 1, (1920.0, 1080.0));
    assert!(rig.painted("4:20"));
    assert!(rig.painted("0:50"));
    rig.play(&json!({ "op": "move", "on": true }));
    assert!(
        rig.painted("4:20"),
        "markers stay in move mode (holdVisible)"
    );
    assert!(!rig.painted("0:50"), "no observed numbers in move mode");
    rig.play(&json!({ "op": "master", "enabled": false, "revision": 9 }));
    assert!(!rig.painted("4:20"), "the master switch takes everything");
    assert!(!rig.painted("0:50"));
}

#[test]
fn a_hidden_window_shows_no_minimap_layer_and_no_tool() {
    // While the document is hidden the page builds the marker frame with
    // `visible: false` (ui/minimap-timers.js:308), leaves the observed layers
    // out of their `base` (ui/overlay.js:1073) and hides the calibration tool
    // (ui/minimap-timers.js:283), as every other panel stays away.
    let set_visible = |rig: &ShellRig, visible: bool| {
        rig.shared
            .lock()
            .expect("state")
            .set_window_visible(visible);
    };
    let title = companion_core::i18n::t("minimap.title", companion_core::i18n::Lang::En);
    let mut rig = shell_after("markers-map11-point-anchors", 1, (1920.0, 1080.0));
    assert!(rig.painted("4:20") && rig.painted("0:50"));
    set_visible(&rig, false);
    assert!(!rig.painted("4:20"), "no marker while hidden");
    assert!(!rig.painted("0:50"), "no inhibitor while hidden");
    // A render while hidden publishes the empty frame.
    {
        let mut state = rig.shared.lock().expect("state");
        let now = state.evidence_now();
        companion_overlay::bridge_frame::after_event(&mut state, now, &*rig.shell);
    }
    let published = rig.shell.frames.lock().expect("frames").clone();
    assert_eq!(
        published.last().map(|frame| frame["markers"].clone()),
        Some(json!([])),
        "{published:?}"
    );
    set_visible(&rig, true);
    assert!(rig.painted("4:20") && rig.painted("0:50"), "shown again");
    rig.play(&json!({ "op": "move", "on": true }));
    assert!(rig.painted(&title));
    set_visible(&rig, false);
    assert!(!rig.painted(&title), "no tool while hidden");
    set_visible(&rig, true);
    assert!(rig.painted(&title));

    let mut rig = shell_after("heals-map12-measured", 2, (2560.0, 1440.0));
    assert!(rig.painted("53"));
    set_visible(&rig, false);
    assert!(!rig.painted("53"), "no relic while hidden");
    set_visible(&rig, true);
    assert!(rig.painted("53"));
}

#[test]
fn the_layer_reads_the_ui_language() {
    let mut rig = shell_after("markers-map11-point-anchors", 1, (1920.0, 1080.0));
    rig.play(&json!({ "op": "storage", "key": "uiLang_v1", "value": "de" }));
    let state = rig.shared.lock().unwrap().clone();
    let view = minimap::layer_view(&state, state.evidence_now(), Some(rig.origin));
    assert_eq!(view.markers[0].title, "Beobachtetes Ereignis · Drache");
    assert!(rig.painted("1:40"), "the numbers keep their form");
}

/// The declarations of the first rule whose selector starts with `selector`.
fn rule(html: &str, selector: &str) -> String {
    let start = html
        .find(&format!("{selector} {{"))
        .unwrap_or_else(|| panic!("rule {selector} is missing"));
    let body = &html[start..];
    body[..body.find('}').expect("rule ends")].to_owned()
}

#[test]
fn the_colours_are_what_the_overlay_document_computes() {
    // `tests/golden/overlay_theme.json`: the real overlay page in Chromium,
    // its own renderers drawing a baron marker, a manual camp, inhibitor
    // labels and heal relic numbers (tools/oracle/export-overlay-theme.mjs).
    let theme = Theme::overlay();
    let palette = theme.minimap;
    for (key, colour) in [
        ("minimap.marker_fill", palette.marker_fill),
        ("minimap.marker_border", palette.marker_border),
        ("minimap.marker_text", palette.marker_text),
        // `[data-source="manual"]` borders in `--state-warning`.
        ("minimap.manual_border", theme.warn),
        ("minimap.inhibitor_text", palette.inhibitor_text),
        ("minimap.inhibitor_shadow", palette.inhibitor_shadow),
        ("minimap.heal_outline", palette.heal_outline),
        // The number's colours travel with the model row.
        ("minimap.heal_normal", css_color(relics::COLOR_NORMAL)),
        ("minimap.heal_gold", css_color(relics::COLOR_GOLD)),
    ] {
        assert_eq!(colour, overlay_element(key), "{key}");
    }
}

#[test]
fn the_measures_are_the_pages() {
    // The rules of the deleted `ui/overlay.html`, frozen by Ticket 63.
    let html = std::fs::read_to_string(
        repo_root().join("crates/companion-overlay/tests/fixtures/legacy-overlay.css"),
    )
    .expect("the frozen overlay rules");
    let marker = rule(&html, ".minimap-timer");
    assert!(marker.contains("font: 600 12px/1.4"), "{marker}");
    assert!(marker.contains("padding: 1px 4px"), "{marker}");
    assert!(marker.contains("border: 1px solid"), "{marker}");
    assert_eq!(MARKER_FONT, 12.0);
    assert_eq!(MARKER_BORDER, 1.0);
}

/// Every shape one frame of the layer put on a canvas under `theme`.
fn painted_shapes(theme: &Theme, view: &LayerView) -> Vec<egui::Shape> {
    fn flatten(shape: egui::Shape, into: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.into_iter().for_each(|inner| flatten(inner, into)),
            other => into.push(other),
        }
    }
    let ctx = egui::Context::default();
    install_test_fonts(&ctx);
    let canvas = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(460.0, 460.0));
    let mut shapes = Vec::new();
    for _ in 0..2 {
        shapes.clear();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(canvas),
                ..egui::RawInput::default()
            },
            |ui| {
                let panel = PanelCtx {
                    theme,
                    language: "en",
                    scale: 1.0,
                };
                layer::paint(ui, view, &panel);
            },
        );
        let drawn = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        for clipped in drawn {
            flatten(clipped.shape, &mut shapes);
        }
    }
    shapes
}

fn text_colours(shapes: &[egui::Shape], text: &str) -> Vec<egui::Color32> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => Some(
                shape
                    .override_text_color
                    .unwrap_or(shape.galley.job.sections[0].format.color),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn the_layer_takes_its_colours_from_the_theme_it_is_given() {
    // spec.md:155 — the layer reads the shell's theme, never a hex of its own.
    let mut theme = Theme::overlay();
    theme.warn = css_color("#102030");
    theme.minimap.marker_fill = css_color("#112233");
    theme.minimap.marker_border = css_color("#223344");
    theme.minimap.marker_text = css_color("#334455");
    theme.minimap.inhibitor_text = css_color("#445566");
    theme.minimap.inhibitor_shadow = css_color("#556677");
    theme.minimap.heal_outline = css_color("#667788");
    let markers = view_after("manual-camp-start-and-session", 7, (1600.0, 760.0));
    let shapes = painted_shapes(&theme, &markers);
    let fills: Vec<egui::Color32> = shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT => Some(rect.fill),
            _ => None,
        })
        .collect();
    let borders: Vec<egui::Color32> = shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.stroke.width > 0.0 => Some(rect.stroke.color),
            _ => None,
        })
        .collect();
    assert_eq!(fills, [theme.minimap.marker_fill; 2], "both badges");
    assert_eq!(
        borders,
        [theme.minimap.marker_border, theme.warn],
        "an observed marker, then a manual one in --state-warning"
    );
    assert_eq!(text_colours(&shapes, "4:10"), [theme.minimap.marker_text]);

    let observed = map12_measured();
    let shapes = painted_shapes(&theme, &observed);
    let inhibitor = text_colours(&shapes, "4:10");
    assert_eq!(inhibitor.len(), 9, "eight shadows and the label");
    assert_eq!(
        inhibitor
            .iter()
            .filter(|c| **c == theme.minimap.inhibitor_shadow)
            .count(),
        8
    );
    assert_eq!(inhibitor[8], theme.minimap.inhibitor_text);
    let heal = text_colours(&shapes, "53");
    assert_eq!(heal.len(), 5, "four diagonal shadows and the number");
    assert_eq!(
        heal.iter()
            .filter(|c| **c == theme.minimap.heal_outline)
            .count(),
        4
    );
    // The number keeps its model colour (normal; gold below 30 s).
    assert_eq!(heal[4], css_color("#E2E4E9"));
    assert_eq!(text_colours(&shapes, "23")[4], css_color("#F0BD69"));
}

/// The font family each painted text with this content was laid out in.
fn families_of(shapes: &[egui::Shape], text: &str) -> Vec<egui::FontFamily> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => {
                Some(shape.galley.job.sections[0].format.font_id.family.clone())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn each_label_takes_the_family_its_css_stack_resolves_to() {
    // `.minimap-timer { font: 600 … Consolas, monospace }` (ui/overlay.html),
    // the inhibitor label `bold … Roboto, sans-serif`
    // (ui/inhibitor-timers.js), the relic number `400 … Consolas, monospace`
    // (ui/aram-heal-timers.js): three stacks, three families.
    let theme = Theme::overlay();
    let mono_bold = egui::FontFamily::Name("CssMonoBold".into());
    let sans_bold = egui::FontFamily::Name("CssSansBold".into());
    let mono = egui::FontFamily::Name("CssMono".into());
    let markers = view_after("manual-camp-start-and-session", 7, (1600.0, 760.0));
    let shapes = painted_shapes(&theme, &markers);
    assert_eq!(
        families_of(&shapes, "4:10"),
        std::slice::from_ref(&mono_bold)
    );
    assert_eq!(families_of(&shapes, "M 1:20"), [mono_bold]);
    let observed = map12_measured();
    let shapes = painted_shapes(&theme, &observed);
    assert_eq!(
        families_of(&shapes, "4:10"),
        vec![sans_bold; 9],
        "label and its shadows"
    );
    assert_eq!(
        families_of(&shapes, "53"),
        vec![mono; 5],
        "number and its outline"
    );
}

/// The fonts of each minimap family after an install with `faces`.
fn families_installed(faces: SystemFaces) -> [Vec<String>; 3] {
    let ctx = egui::Context::default();
    let dir = repo_root().join("crates/companion-app/assets/fonts");
    let files = FontFiles {
        regular: std::fs::read(dir.join("JetBrainsMono-Regular.ttf")).ok(),
        bold: std::fs::read(dir.join("JetBrainsMono-Bold.ttf")).ok(),
        system_mono: Some(probe_face()),
    };
    install_fonts_and_faces(&ctx, files, faces);
    let mut seen = None;
    for _ in 0..2 {
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            seen = Some(ui.ctx().fonts(|fonts| {
                [CSS_MONO_FAMILY, CSS_MONO_BOLD_FAMILY, CSS_SANS_BOLD_FAMILY].map(|name| {
                    fonts.definitions().families[&egui::FontFamily::Name(name.into())].clone()
                })
            }));
        });
        output.drop_without_applying_deltas();
    }
    seen.expect("the frame ran")
}

/// A font file that stands in for a system face.
fn probe_face() -> Vec<u8> {
    std::fs::read(repo_root().join("crates/companion-app/assets/fonts/JetBrainsMono-Regular.ttf"))
        .expect("a font")
}

#[test]
fn the_system_faces_lead_their_css_families_and_egui_stands_in_for_the_generic_ones() {
    let defaults = egui::FontDefinitions::default().families;
    let generic_mono = defaults[&egui::FontFamily::Monospace].clone();
    let generic_sans = defaults[&egui::FontFamily::Proportional].clone();
    let with = |first: &[&str], rest: &[String]| {
        first
            .iter()
            .map(|name| (*name).to_owned())
            .chain(rest.iter().cloned())
            .collect::<Vec<_>>()
    };

    // Windows: bold Consolas for weight 600, the sans face for Roboto.
    let [mono, mono_bold, sans_bold] = families_installed(SystemFaces {
        mono_bold: Some(probe_face()),
        sans_bold: Some(probe_face()),
        ..SystemFaces::default()
    });
    assert_eq!(mono, with(&["SystemMono"], &generic_mono));
    assert_eq!(
        mono_bold,
        with(&["SystemMonoBold", "SystemMono"], &generic_mono)
    );
    assert_eq!(sans_bold, with(&["SystemSansBold"], &generic_sans));

    // No system faces: the generic families of egui, never the JetBrains
    // Mono of the plate panels (which leads egui's proportional family here).
    let [_, mono_bold, sans_bold] = families_installed(SystemFaces::default());
    assert_eq!(mono_bold, with(&["SystemMono"], &generic_mono));
    assert_eq!(sans_bold, generic_sans);
    assert!(!sans_bold.iter().any(|name| name.starts_with("JetBrains")));
    assert!(!mono_bold.iter().any(|name| name.starts_with("JetBrains")));
}

/// The font definitions a context holds after `install`.
fn definitions_after(install: impl FnOnce(&egui::Context)) -> egui::FontDefinitions {
    let ctx = egui::Context::default();
    install(&ctx);
    let mut seen = None;
    for _ in 0..2 {
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            seen = Some(ui.ctx().fonts(|fonts| fonts.definitions().clone()));
        });
        output.drop_without_applying_deltas();
    }
    seen.expect("the frame ran")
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

    let definitions = definitions_after(|ctx| {
        install_overlay_fonts_from(
            ctx,
            Some(consolas.clone()),
            SystemFaces {
                mono_bold: Some(consolas_bold.clone()),
                sans_bold: Some(arial_bold.clone()),
                ..SystemFaces::default()
            },
        );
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
    let definitions = definitions_after(|ctx| {
        install_overlay_fonts_from(
            ctx,
            Some(consolas.clone()),
            SystemFaces {
                mono_bold: None,
                sans_bold: Some(arial_bold.clone()),
                ..SystemFaces::default()
            },
        );
    });
    assert_eq!(
        family(&definitions, CSS_MONO_BOLD_FAMILY),
        named(&["SystemMono"], generic_mono)
    );
    assert_eq!(font_bytes(&definitions, "SystemMonoBold"), None);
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
    let hangul = |tag: &[u8]| [hangul_font::hangul_test_font(), tag.to_vec()].concat();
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

#[test]
fn every_centred_label_is_centred_with_its_measured_size() {
    let ctx = egui::Context::default();
    install_test_fonts(&ctx);
    let view = map12_measured();
    let mut checks = Vec::new();
    for _ in 0..2 {
        checks.clear();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let inhibitors = view.inhibitors.as_ref().expect("inhibitors");
            for span in &inhibitors.spans {
                checks.push((
                    layer::inhibitor_rect(ui, &inhibitors.host, span),
                    span.left + inhibitors.host.left,
                    span.top + inhibitors.host.top,
                ));
            }
            let heals = view.heals.as_ref().expect("heals");
            for span in &heals.spans {
                checks.push((
                    layer::heal_rect(ui, &heals.host, span),
                    span.left + heals.host.left,
                    span.top + heals.host.top,
                ));
            }
        });
        output.drop_without_applying_deltas();
    }
    for (rect, left, top) in checks {
        // `translate(-50%, -50%)`: the point is the box centre. A
        // `translateX(-50%)` box hangs from its top edge instead; this view
        // carries none, so only the centred boxes are checked here.
        assert!((f64::from(rect.center().x) - left).abs() < 1e-3, "{rect:?}");
        assert!((f64::from(rect.center().y) - top).abs() < 1e-3, "{rect:?}");
        assert!(rect.width() > 0.0 && rect.height() > 0.0);
    }
}

#[test]
fn nothing_paints_without_a_window_origin() {
    // `clientToCss` and `placeMinimapHost` need the window's position.
    let golden = case("markers-map11-point-anchors");
    let mut replay = Replay::new(&golden.setup);
    replay.apply(&golden.ops[0]);
    let view = minimap::layer_view(&replay.state, replay.now(), None);
    assert_eq!(view, LayerView::default());
}
