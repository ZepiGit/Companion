//! Oracle for `theme::Theme`: every colour of the palette is compared with
//! what Chromium computed for the overlay page running its own scripts
//! (`tests/golden/overlay_theme.json`, written by the oracle before Ticket 63
//! deleted the old UI). The overlay page carried no `data-theme`, so the
//! terminal block of `assets/themes.css` never applied there; the golden is the
//! only authority for which cascade is in force, and nothing here rebuilds one.

mod common;

use std::path::PathBuf;

use common::{overlay_data_theme, overlay_element, overlay_token};
use companion_overlay::theme::{css_color, Theme};
use egui::Color32;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The text the overlay page's rules lived in: the shared tokens moved to the
/// app's assets, the page's own inline block is frozen under the test
/// fixtures (Ticket 63 deleted `ui/`).
fn css(name: &str) -> String {
    let path = match name {
        "overlay.html" => {
            repo_root().join("crates/companion-overlay/tests/fixtures/legacy-overlay.css")
        }
        other => repo_root().join("crates/companion-app/assets").join(other),
    };
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()))
}

#[test]
fn the_overlay_document_has_no_theme_attribute() {
    // The reason the palette is not the terminal block. If the page ever gains
    // `data-theme`, the golden changes and the tokens below follow it.
    assert_eq!(overlay_data_theme(), None);
}

#[test]
fn every_token_of_the_theme_is_the_computed_value_of_the_overlay_document() {
    let theme = Theme::overlay();
    let tokens = [
        ("--bg", theme.bg),
        ("--bg2", theme.bg2),
        ("--card", theme.card),
        ("--text", theme.text),
        ("--muted", theme.muted),
        ("--off", theme.off),
        ("--accent", theme.accent),
        ("--accent2", theme.accent2),
        ("--ok", theme.ok),
        ("--warn", theme.warn),
        ("--danger", theme.danger),
        ("--gold", theme.gold),
        ("--line", theme.line),
    ];
    for (token, color) in tokens {
        assert_eq!(
            color,
            overlay_token(token),
            "{token} differs from the computed overlay document"
        );
    }
}

#[test]
fn the_plate_is_what_the_overlay_document_computes() {
    let theme = Theme::overlay();
    // `#panel` once ui/overlay.js has run: it sets `--ov-plate` from the
    // opacity slider (`overlayOpacity_v1`, default 55), so the computed plate
    // is `rgba(2, 3, 5, 0.77)`, not the inline fallback of the stylesheet.
    assert_eq!(theme.plate(55.0), overlay_element("plate.background"));
    assert_eq!(theme.plate_text, overlay_element("plate.text"));
    // `Theme::apply` draws every window frame with this border.
    assert_eq!(css_color("#262626"), overlay_element("plate.border"));
}

#[test]
fn the_move_chrome_uses_the_computed_accent_steps() {
    let theme = Theme::overlay();
    // `body.moving` outline: `color-mix(in srgb, var(--accent) 80%, transparent)`.
    let outline = overlay_element("move.outline");
    assert_eq!(
        Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 204),
        outline
    );
    assert_eq!(theme.accent2, overlay_element("move.hint"));
}

#[test]
fn the_plate_fallback_and_the_slider_formula_match_the_page() {
    // ui/overlay.html:61 — fallback plate before the slider runs.
    let html = css("overlay.html");
    assert!(
        html.contains("rgba(2, 3, 5, 0.82)"),
        "the plate fallback moved"
    );

    // ui/overlay.js:74 — alpha = clamp(0.55 + pct/100*0.4, 0.5, 0.96).
    assert_eq!(Theme::plate_alpha(55.0), 0.77);
    assert_eq!(Theme::plate_alpha(0.0), 0.55);
    assert_eq!(Theme::plate_alpha(100.0), 0.95);
    // The clamp is part of the formula, so a value past the slider range holds.
    assert_eq!(Theme::plate_alpha(200.0), 0.96);
}

#[test]
fn radii_and_type_scale_match_the_tokens() {
    let tokens = css("tokens.css");
    let theme = Theme::overlay();
    assert!(tokens.contains("--r-sm: 6px"));
    assert!(tokens.contains("--fs-sm: 12px"));
    assert_eq!(theme.radius_sm, 6.0);
    assert_eq!(theme.font_size_sm, 12.0);
    // ui/overlay.html:65-66 — the overlay plate paints 12px monospace in #e6e6e6.
    assert_eq!(theme.plate_font_px, 12.0);
    assert_eq!(theme.plate_text, css_color("#e6e6e6"));
}
