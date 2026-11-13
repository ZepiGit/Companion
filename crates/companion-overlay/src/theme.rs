//! Colours and measures the overlay paints with.
//!
//! The values are the tokens from `ui/tokens.css`, overridden by the terminal
//! block in `ui/themes.css` where that block replaces them, plus the overlay
//! plate from the inline style in `ui/overlay.html`. `tests/theme.rs` reads
//! the CSS files and checks every adopted colour against them, so a drifted
//! hex fails there instead of in a screenshot.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, Style, TextStyle, Visuals};

/// Parses a `#rgb`, `#rrggbb` or `#rrggbbaa` colour the way the CSS files
/// spell it. Anything else is black: the theme test fails on that loudly.
pub fn css_color(hex: &str) -> Color32 {
    let digits = hex.trim().trim_start_matches('#');
    let expanded;
    let digits = if digits.len() == 3 {
        expanded = digits.chars().flat_map(|ch| [ch, ch]).collect::<String>();
        expanded.as_str()
    } else {
        digits
    };
    let Ok(value) = u32::from_str_radix(digits, 16) else {
        return Color32::BLACK;
    };
    match digits.len() {
        6 => Color32::from_rgb(
            ((value >> 16) & 0xff) as u8,
            ((value >> 8) & 0xff) as u8,
            (value & 0xff) as u8,
        ),
        8 => Color32::from_rgba_unmultiplied(
            ((value >> 24) & 0xff) as u8,
            ((value >> 16) & 0xff) as u8,
            ((value >> 8) & 0xff) as u8,
            (value & 0xff) as u8,
        ),
        _ => Color32::BLACK,
    }
}

/// The terminal palette the overlay paints on.
///
/// Field names follow the CSS custom properties. The terminal theme replaces
/// the base tokens (ui/themes.css:6-13); the overlay plate then replaces the
/// accent steps again for contrast (ui/overlay.html:16-20).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub bg: Color32,
    pub card: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub off: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub gold: Color32,
    pub line: Color32,
    /// `rgba(2, 3, 5, α)` — the plate behind every panel (ui/overlay.html:61).
    pub plate_rgb: [u8; 3],
    /// Text on the plate, `#e6e6e6` (ui/overlay.html:67).
    pub plate_text: Color32,
    /// `--r-sm`, in px.
    pub radius_sm: f32,
    /// `--fs-sm`, in px.
    pub font_size_sm: f32,
    /// Plate font size, in px (ui/overlay.html:66).
    pub plate_font_px: f32,
}

impl Theme {
    /// The terminal theme, which is the only theme the overlay ships.
    pub fn terminal() -> Self {
        Self {
            // ui/themes.css, `:root[data-theme="terminal"]`.
            bg: css_color("#000000"),
            card: css_color("#0A0A0A"),
            text: css_color("#FFFFFF"),
            // Tokens the terminal block does not override keep the base value
            // from ui/tokens.css.
            muted: css_color("#a0a0b0"),
            off: css_color("#868695"),
            accent: css_color("#FF4444"),
            // ui/overlay.html:17 — the overlay window lightens accent2 for AA.
            accent2: css_color("#cfc0ff"),
            ok: css_color("#52e39c"),
            warn: css_color("#f5c451"),
            danger: css_color("#ffb3b3"),
            gold: css_color("#c8aa6e"),
            line: css_color("#222222"),
            plate_rgb: [2, 3, 5],
            plate_text: css_color("#e6e6e6"),
            radius_sm: 6.0,
            font_size_sm: 12.0,
            plate_font_px: 12.0,
        }
    }

    /// Plate alpha for an opacity slider percent.
    ///
    /// ui/overlay.js:74 — `Math.min(0.96, Math.max(0.5, 0.55 + (pct / 100) * 0.4))`.
    /// The slider stores 0–100; the clamp still applies, so a stored value
    /// outside that range cannot push the plate to opaque or to invisible.
    pub fn plate_alpha(percent: f64) -> f32 {
        let raw = 0.55 + (percent / 100.0) * 0.4;
        raw.clamp(0.5, 0.96) as f32
    }

    /// The plate colour at `percent` opacity (`overlayOpacity_v1`).
    pub fn plate(&self, percent: f64) -> Color32 {
        let [r, g, b] = self.plate_rgb;
        let alpha = (Self::plate_alpha(percent) * 255.0).round() as u8;
        Color32::from_rgba_unmultiplied(r, g, b, alpha)
    }

    /// Installs the palette and the monospace body size on `ctx`.
    ///
    /// Fonts are registered separately (`install_fonts`): a test that only
    /// checks colours should not have to ship a font file.
    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = Visuals::dark();
        visuals.window_fill = self.bg;
        visuals.panel_fill = self.plate(55.0);
        visuals.extreme_bg_color = self.card;
        visuals.faint_bg_color = self.card;
        visuals.override_text_color = Some(self.plate_text);
        visuals.window_stroke = Stroke::new(1.0, css_color("#262626"));
        visuals.window_corner_radius = CornerRadius::from(0.0);
        let widgets = &mut visuals.widgets;
        for visual in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            visual.fg_stroke.color = self.plate_text;
            visual.bg_stroke = Stroke::new(1.0, css_color("#262626"));
            visual.corner_radius = CornerRadius::from(0.0);
        }
        widgets.noninteractive.bg_fill = self.plate(55.0);
        ctx.set_visuals(visuals);

        // egui 0.37 has no `set_style`; the dark theme is the one the overlay
        // paints with, so the type scale goes there.
        ctx.style_mut_of(egui::Theme::Dark, |style: &mut Style| {
            style.text_styles.insert(
                TextStyle::Body,
                FontId::new(self.plate_font_px, FontFamily::Monospace),
            );
            style.text_styles.insert(
                TextStyle::Monospace,
                FontId::new(self.plate_font_px, FontFamily::Monospace),
            );
            style.text_styles.insert(
                TextStyle::Small,
                FontId::new(self.font_size_sm - 1.0, FontFamily::Monospace),
            );
        });
    }
}

/// Registers the bundled JetBrains Mono files as the monospace family.
///
/// The overlay plate spells `font-family: "JetBrains Mono", …` (ui/overlay.html:65).
/// The files live in `ui/assets/fonts`; the caller passes the bytes so this
/// module does no I/O of its own.
pub fn install_fonts(ctx: &egui::Context, regular: Vec<u8>, bold: Vec<u8>) {
    let mut definitions = egui::FontDefinitions::default();
    definitions.font_data.insert(
        "JetBrainsMono".to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(regular)),
    );
    definitions.font_data.insert(
        "JetBrainsMono-Bold".to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(bold)),
    );
    definitions
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "JetBrainsMono".to_owned());
    definitions
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "JetBrainsMono".to_owned());
    definitions.families.insert(
        FontFamily::Name(BOLD_FAMILY.into()),
        vec!["JetBrainsMono-Bold".to_owned()],
    );
    ctx.set_fonts(definitions);
}

/// Name of the family that carries the bold face (`font-weight: 600`). A
/// context without the bundled fonts (tests, a missing file) has no such
/// family; `FontId`s for it must be checked with `has_bold`.
pub const BOLD_FAMILY: &str = "JetBrainsMono-Bold";

/// Whether the bold family was installed on `ctx`.
pub fn has_bold(ctx: &egui::Context) -> bool {
    ctx.fonts(|fonts| {
        fonts
            .families()
            .contains(&FontFamily::Name(BOLD_FAMILY.into()))
    })
}
