//! Oracle for `theme::Theme`: every colour the overlay adopts is checked
//! against the CSS file it comes from. The test reads the files; a drifted
//! hex in Rust fails here instead of in a screenshot.

use std::path::PathBuf;

use companion_overlay::theme::{css_color, Theme};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn css(name: &str) -> String {
    let path = repo_root().join("ui").join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()))
}

/// `--token: #rrggbb` inside a `:root` block, the spelling tokens.css uses.
fn token_hex(css: &str, token: &str) -> String {
    let needle = format!("--{token}:");
    let start = css
        .find(&needle)
        .unwrap_or_else(|| panic!("token --{token} is missing"));
    let rest = &css[start + needle.len()..];
    let hex = rest
        .split(|ch: char| ch.is_whitespace() || ch == ';')
        .find(|part| part.starts_with('#'))
        .unwrap_or_else(|| panic!("token --{token} has no hex value"));
    hex.to_owned()
}

#[test]
fn every_adopted_token_matches_the_css_file() {
    let tokens = css("tokens.css");
    let theme = Theme::terminal();

    // Tokens the terminal block does not replace. The ones it does replace
    // (`bg`, `bg2`, `card`, `text`, `muted`, `line`, `accent`, `gold`) are
    // checked against themes.css below.
    let adopted = [("off", theme.off), ("warn", theme.warn)];
    for (token, color) in adopted {
        let hex = token_hex(&tokens, token);
        assert_eq!(color, css_color(&hex), "--{token} drifted from tokens.css");
    }
}

#[test]
fn the_terminal_theme_overrides_the_base_tokens() {
    // ui/themes.css:6-13 — the terminal block replaces the base palette.
    let themes = css("themes.css");
    let block_start = themes
        .find(":root[data-theme=\"terminal\"]")
        .expect("the terminal theme block");
    let block = &themes[block_start..];
    let theme = Theme::terminal();

    let overridden = [
        ("bg", theme.bg),
        ("bg2", theme.bg2),
        ("card", theme.card),
        ("text", theme.text),
        ("muted", theme.muted),
        ("line", theme.line),
        ("accent", theme.accent),
        ("gold", theme.gold),
    ];
    for (token, color) in overridden {
        let hex = token_hex(block, token);
        assert_eq!(
            color,
            css_color(&hex),
            "terminal --{token} drifted from themes.css"
        );
    }
}

#[test]
fn the_overlay_plate_uses_the_inline_fallback_and_the_slider_formula() {
    // ui/overlay.html:61 — fallback plate before the slider runs.
    let html = css("overlay.html");
    assert!(
        html.contains("rgba(2, 3, 5, 0.82)"),
        "the plate fallback moved"
    );
    let theme = Theme::terminal();
    assert_eq!(theme.plate_rgb, [2, 3, 5]);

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
    let theme = Theme::terminal();
    assert!(tokens.contains("--r-sm: 6px"));
    assert!(tokens.contains("--fs-sm: 12px"));
    assert_eq!(theme.radius_sm, 6.0);
    assert_eq!(theme.font_size_sm, 12.0);
    // ui/overlay.html:65-66 — the overlay plate paints 12px monospace in #e6e6e6.
    assert_eq!(theme.plate_font_px, 12.0);
    assert_eq!(theme.plate_text, css_color("#e6e6e6"));
}
