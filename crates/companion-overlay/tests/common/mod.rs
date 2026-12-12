//! The colours the overlay windows compute, as `npm run oracle` records them
//! from `ui/overlay.html` and `ui/loadscreen.html` in Chromium, with the real
//! renderers drawing the preview scenarios (`tools/oracle/export-overlay-theme.mjs`). Tests compare the Rust colours
//! with these instead of rebuilding the CSS cascade by hand.

// Every test binary that includes this module uses a different subset of it.
#![allow(dead_code, unused_imports)]

use std::path::PathBuf;
use std::sync::OnceLock;

use companion_overlay::theme::css_color;
use egui::Color32;
use serde_json::Value;

pub mod hangul_font;
pub mod helpers;

pub use helpers::{
    edited_scenario, event, install_test_fonts, install_test_fonts_plain, manifest_like, png_of,
    preview_fixture, preview_item_db, preview_items, preview_runtime, repo_root, TestClock, GAME,
};

/// A shell that sends nothing: the trait's defaults already save and
/// relay nowhere, so the shared double needs no methods of its own.
pub struct NoShell;

impl companion_overlay::app::Shell for NoShell {}

fn golden() -> &'static Value {
    static GOLDEN: OnceLock<Value> = OnceLock::new();
    GOLDEN.get_or_init(|| {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/overlay_theme.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).expect("the golden file is JSON")
    })
}

fn colour(section: &Value, group: &str, key: &str) -> Color32 {
    let hex = section[group][key]
        .as_str()
        .unwrap_or_else(|| panic!("the golden has no {group} {key}"));
    css_color(hex)
}

/// `--name` of the overlay document, as `--bg`.
pub fn overlay_token(name: &str) -> Color32 {
    colour(&golden()["overlay"], "tokens", name)
}

/// A recorded element colour of the overlay document, as `next_buy.name`.
pub fn overlay_element(key: &str) -> Color32 {
    colour(&golden()["overlay"], "elements", key)
}

/// What Chromium does with the jungle route's ring: the `animated`, `noAnim`
/// (`uiAnim_v1 = "0"`) and `reducedMotion` runs of the real element.
pub fn ring_golden(run: &str) -> &'static Value {
    &golden()["jungleRouteRing"][run]
}

/// What Chromium does with the enemy jungler's card and layer (`jungler` of
/// the golden): the two CSS animations sampled at fixed moments (`glow`,
/// `strip`, and the `noAnim` and `reducedMotion` runs), the pixels of the
/// canvas the real renderer drew (`canvas`) and the boxes of every state
/// (`boxes`).
pub fn jungler_golden(section: &str) -> &'static Value {
    &golden()["jungler"][section]
}

/// An ink variable of the loadscreen's style scope, as `--ink`.
pub fn loadscreen_ink(name: &str) -> Color32 {
    colour(&golden()["loadscreen"], "tokens", name)
}

/// The `data-theme` the overlay document carries (`None`: no attribute).
pub fn overlay_data_theme() -> Option<String> {
    golden()["overlay"]["dataTheme"].as_str().map(str::to_owned)
}

/// What the overlay document does to its panels in move mode, one entry per
/// scene (`moveMode` of the golden): the scene's inputs and the facts of every
/// panel before, during and after the mode.
pub fn move_mode_scenes() -> &'static serde_json::Map<String, Value> {
    golden()["moveMode"]
        .as_object()
        .expect("the golden has move mode scenes")
}

/// A recorded element colour of the loadscreen document, as `role_lane`.
pub fn loadscreen_element(key: &str) -> Color32 {
    colour(&golden()["loadscreen"], "elements", key)
}
