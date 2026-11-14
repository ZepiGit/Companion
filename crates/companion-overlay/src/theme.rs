//! Colours and measures the overlay paints with.
//!
//! The values are the ones the overlay window computes: the tokens of
//! `ui/tokens.css` with the page's own `:root` overrides, plus the overlay plate
//! from the inline style in `ui/overlay.html`. `tests/theme.rs` compares every
//! adopted colour with `tests/golden/overlay_theme.json`, recorded from the
//! page in Chromium, so a drifted hex fails there instead of in a screenshot.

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

/// The palette the overlay window paints with.
///
/// Field names follow the CSS custom properties, and the values are what
/// Chromium computes for `ui/overlay.html`. That page carries no `data-theme`,
/// so the terminal block of ui/themes.css does not apply there: the tokens are
/// the base values of ui/tokens.css, with `--accent2`, `--ok` and `--danger`
/// lightened by the page's own `:root` block (ui/overlay.html:16-20). The
/// main window shows the terminal block instead; that is not this palette.
/// `tests/theme.rs` compares every field with `tests/golden/overlay_theme.json`
/// (`npm run oracle`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub bg: Color32,
    /// `--bg2`, the surface of the opaque panels (the control ward counter).
    pub bg2: Color32,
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
    /// `--line-strong`, the border of the augment plates.
    pub line_strong: Color32,
    /// `--tier-s` to `--tier-d`, best first: the accent edge of an augment
    /// plate in Arena.
    pub tier: [Color32; 5],
    /// `--tier-mS` to `--tier-mD`, best first: the same edge in Mayhem.
    pub tier_mayhem: [Color32; 5],
}

impl Theme {
    /// The palette of the overlay window, which is the only one the overlay
    /// process draws with.
    pub fn overlay() -> Self {
        Self {
            // ui/tokens.css, as the overlay page computes them.
            bg: css_color("#08080c"),
            bg2: css_color("#0f0f16"),
            card: css_color("#16161f"),
            text: css_color("#ededf2"),
            muted: css_color("#a0a0b0"),
            off: css_color("#868695"),
            accent: css_color("#6e7bff"),
            // ui/overlay.html:16-20 — the overlay window lightens these three
            // for AA contrast on the plate.
            accent2: css_color("#cfc0ff"),
            ok: css_color("#52e39c"),
            warn: css_color("#f5c451"),
            danger: css_color("#ffb3b3"),
            gold: css_color("#c8aa6e"),
            line: css_color("#25252f"),
            plate_rgb: [2, 3, 5],
            plate_text: css_color("#e6e6e6"),
            radius_sm: 6.0,
            font_size_sm: 12.0,
            plate_font_px: 12.0,
            line_strong: css_color("#2A2A2A"),
            tier: [
                css_color("#9a6cff"),
                css_color("#6e7bff"),
                css_color("#3fcf8e"),
                css_color("#a0a0b0"),
                css_color("#6c6c7c"),
            ],
            tier_mayhem: [
                css_color("#ffce47"),
                css_color("#2bc96e"),
                css_color("#3b9bf0"),
                css_color("#ff9a3c"),
                css_color("#ef5b52"),
            ],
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
    install_fonts_with(
        ctx,
        FontFiles {
            regular: Some(regular),
            bold: Some(bold),
            system_mono: None,
        },
    );
}

/// The font files the overlay process can use. Every one is optional and
/// none depends on another: a context may install the JetBrains Mono faces
/// without Consolas, or the other way round.
#[derive(Default)]
pub struct FontFiles {
    /// `JetBrainsMono-Regular.ttf`, the face of the plate panels.
    pub regular: Option<Vec<u8>>,
    /// `JetBrainsMono-Bold.ttf`, the face of `font-weight: 600`.
    pub bold: Option<Vec<u8>>,
    /// The Consolas file of Windows (see [`read_system_mono`]).
    pub system_mono: Option<Vec<u8>>,
}

/// The JetBrains Mono faces the old UI ships (`@font-face` in ui/variants.css
/// and ui/loadscreen.html declare exactly these two weights), compiled into
/// the binary. A runtime read from the source tree finds nothing on a machine
/// that only has the executable, so the bytes travel inside it.
const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../../../ui/assets/fonts/JetBrainsMono-Regular.ttf");
const JETBRAINS_MONO_BOLD: &[u8] =
    include_bytes!("../../../ui/assets/fonts/JetBrainsMono-Bold.ttf");

/// The SIL Open Font License text of JetBrains Mono. The old UI ships it next
/// to the font files inside the bundled `ui` folder; the overlay embeds it in
/// the same binary as the fonts and prints it for `--licenses`, so the notice
/// the OFL asks for travels with every copy of the font.
pub const FONT_LICENSE: &str = include_str!("../../../ui/assets/fonts/JetBrainsMono-OFL.txt");

/// The font files of the overlay process: the embedded JetBrains Mono faces
/// and `system_mono` (what [`read_system_mono`] found). Takes no path, so no
/// face can depend on the source tree.
pub fn bundled_font_files(system_mono: Option<Vec<u8>>) -> FontFiles {
    FontFiles {
        regular: Some(JETBRAINS_MONO_REGULAR.to_vec()),
        bold: Some(JETBRAINS_MONO_BOLD.to_vec()),
        system_mono: system_mono.filter(|bytes| !bytes.is_empty()),
    }
}

/// Installs every font the overlay process draws with: the embedded JetBrains
/// Mono faces and, on Windows, Consolas from the system folder.
pub fn install_overlay_fonts(ctx: &egui::Context) {
    install_fonts_with(ctx, bundled_font_files(read_system_mono()));
}

/// Name of the family the CSS `--font-mono` stack resolves to
/// (`"Fira Code", "Geist Mono", Consolas, monospace`, ui/tokens.css:100).
/// Neither Fira Code nor Geist Mono is bundled with the UI (the only
/// `@font-face` is JetBrains Mono in ui/variants.css, which the overlay page
/// does not load), so the webview draws Consolas on Windows and its own
/// generic monospace elsewhere.
pub const CSS_MONO_FAMILY: &str = "CssMono";

/// The family a panel that follows `--font-mono` draws with: [`CSS_MONO_FAMILY`]
/// once the fonts are installed, else the plain monospace family (a context
/// that never ran [`install_fonts`], like a bare test harness).
pub fn css_mono(ctx: &egui::Context) -> FontFamily {
    let family = FontFamily::Name(CSS_MONO_FAMILY.into());
    if ctx.fonts(|fonts| fonts.families().contains(&family)) {
        family
    } else {
        FontFamily::Monospace
    }
}

/// Where Windows keeps Consolas, the third name of the `--font-mono` stack
/// and the face the webview ends up with there. `windir` is the Windows
/// directory (`SystemRoot`); it falls back to `C:\Windows`.
pub fn system_mono_path(windir: Option<&std::ffi::OsStr>) -> std::path::PathBuf {
    std::path::PathBuf::from(windir.unwrap_or_else(|| std::ffi::OsStr::new("C:\\Windows")))
        .join("Fonts")
        .join("consola.ttf")
}

/// The Consolas file on Windows, `None` elsewhere or when it cannot be read.
/// `egui_system_font_provider` is no substitute: it answers for a missing
/// character only and cannot be asked for a family by name.
#[cfg(windows)]
pub fn read_system_mono() -> Option<Vec<u8>> {
    let windir = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR"));
    std::fs::read(system_mono_path(windir.as_deref())).ok()
}

/// The Consolas file on Windows, `None` elsewhere or when it cannot be read.
#[cfg(not(windows))]
pub fn read_system_mono() -> Option<Vec<u8>> {
    None
}

/// [`install_fonts`] for whatever files there are, with the system face behind
/// `--font-mono` (see [`read_system_mono`]) among them. [`CSS_MONO_FAMILY`]
/// exists in every case: without the system face it is egui's own monospace,
/// the stand-in for the generic `monospace` of the stack.
pub fn install_fonts_with(ctx: &egui::Context, files: FontFiles) {
    let FontFiles {
        regular,
        bold,
        system_mono,
    } = files;
    let mut definitions = egui::FontDefinitions::default();
    let mut css_mono = definitions
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    if let Some(bytes) = system_mono {
        definitions.font_data.insert(
            SYSTEM_MONO.to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        // First, so its glyphs win; what it lacks falls through to egui's.
        css_mono.insert(0, SYSTEM_MONO.to_owned());
    }
    definitions
        .families
        .insert(FontFamily::Name(CSS_MONO_FAMILY.into()), css_mono);
    if let Some(regular) = regular.filter(|bytes| !bytes.is_empty()) {
        definitions.font_data.insert(
            "JetBrainsMono".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(regular)),
        );
        for family in [FontFamily::Monospace, FontFamily::Proportional] {
            definitions
                .families
                .entry(family)
                .or_default()
                .insert(0, "JetBrainsMono".to_owned());
        }
    }
    if let Some(bold) = bold.filter(|bytes| !bytes.is_empty()) {
        definitions.font_data.insert(
            "JetBrainsMono-Bold".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bold)),
        );
        definitions.families.insert(
            FontFamily::Name(BOLD_FAMILY.into()),
            vec!["JetBrainsMono-Bold".to_owned()],
        );
    }
    ctx.set_fonts(definitions);
}

/// Font name of the system face inside [`CSS_MONO_FAMILY`].
const SYSTEM_MONO: &str = "SystemMono";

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
