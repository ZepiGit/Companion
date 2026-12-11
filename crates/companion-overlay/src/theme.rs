//! Colours and measures the overlay paints with.
//!
//! The values are the ones the overlay window computes: the tokens of
//! `ui/tokens.css` with the page's own `:root` overrides, plus the overlay plate
//! from the inline style in `ui/overlay.html`. `tests/theme.rs` compares every
//! adopted colour with `tests/golden/overlay_theme.json`, recorded from the
//! page in Chromium, so a drifted hex fails there instead of in a screenshot.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, Style, TextStyle, Visuals};

pub use crate::system_fonts::FaceFile;
use crate::system_fonts::{usable, usable_face, Script};

/// The frozen colours of the legacy overlay page (`tests/fixtures/
/// legacy-overlay.css`) that the panels' `Colors::css()` tables share: the
/// values stay pinned by the panel tests, only the spelling is written once.
pub(crate) const CSS_PLATE_BORDER: &str = "#262626";
/// Muted text and rules of the legacy plates.
pub(crate) const CSS_MUTED_TEXT: &str = "#8c8c8c";
/// Icon, key and row borders of the legacy plates.
pub(crate) const CSS_ICON_BORDER: &str = "#2A2A2A";
/// The brightest legacy text (and the borders drawn in it).
pub(crate) const CSS_BRIGHT_TEXT: &str = "#ffffff";
/// The softer legacy text of ready rows and bars.
pub(crate) const CSS_SOFT_TEXT: &str = "#e6e6e6";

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
/// `tests/theme.rs` compares every field with `tests/golden/overlay_theme.json`.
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
    /// The minimap layer and its calibration tool.
    pub minimap: MinimapPalette,
    /// The static jungle route: its list and its path on the minimap.
    pub jungle_route: JungleRoutePalette,
    /// The enemy jungler: its status card and the layer over the minimap.
    pub jungler: JunglerPalette,
}

/// One level of the status card (`.ov-jungler--<level>`): its border, the
/// vertical gradient that tints its top, and its chip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JunglerLevelPalette {
    pub border: Color32,
    /// `linear-gradient(top, bottom)`; the bottom is the card's own
    /// background.
    pub top: Color32,
    pub bottom: Color32,
    pub chip: Color32,
    pub chip_border: Color32,
}

/// The colours of `ui/jungle-tracker.css` as the overlay document computes
/// them (`tests/golden/overlay_theme.json`, the `jungler.*` elements): the
/// plate, the card in each level, the strip, the notes and the layer's tag and
/// respawn chip. Levels that name a theme colour (`var(--warn)`) carry its
/// value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JunglerPalette {
    /// `#jungler`'s border; the plate itself is [`Theme::plate`].
    pub plate_border: Color32,
    /// `.op-title` and the rule under it.
    pub title: Color32,
    pub title_rule: Color32,
    /// `.ov-jungler__icon`'s border.
    pub icon_border: Color32,
    pub name: Color32,
    /// `.ov-jungler__detail`, `.ov-jungler__none` and the estimate note.
    pub detail: Color32,
    pub none: Color32,
    pub note: Color32,
    /// `.ov-jungler__note--error`.
    pub note_error: Color32,
    /// `.gank-sighting`: its rule, its text and the age at its end.
    pub strip_rule: Color32,
    pub strip: Color32,
    pub strip_ago: Color32,
    pub warning: JunglerLevelPalette,
    pub danger: JunglerLevelPalette,
    pub info: JunglerLevelPalette,
    pub safe: JunglerLevelPalette,
    /// `.ov-jungler` without a level tint, and `--muted`'s text.
    pub muted_border: Color32,
    pub muted_background: Color32,
    pub muted_text: Color32,
    /// The glow of a danger card (`box-shadow` of its `::after`), at full
    /// opacity of the animation.
    pub glow: Color32,
    /// The strip's pulse at its brightest, `rgba(245, 196, 81, .18)`.
    pub strip_pulse: Color32,
    /// `.ov-jungler-heatmap__tag` and `__respawn-chip`: fill and text.
    pub heat_tag_fill: Color32,
    pub heat_tag: Color32,
    pub heat_chip_fill: Color32,
    pub heat_chip: Color32,
}

impl JunglerPalette {
    /// The values of ui/jungle-tracker.css.
    pub fn overlay() -> Self {
        let bottom = css_color("#0a0b0de6");
        Self {
            plate_border: css_color(CSS_PLATE_BORDER),
            title: css_color(CSS_MUTED_TEXT),
            title_rule: css_color("#1c1c1c"),
            icon_border: css_color("#3a3a3a"),
            name: css_color(CSS_BRIGHT_TEXT),
            detail: css_color("#a9a9a9"),
            none: css_color("#a9a9a9"),
            note: css_color("#a9a9a9"),
            note_error: css_color("#f5c451"),
            strip_rule: css_color(CSS_PLATE_BORDER),
            strip: css_color("#f5c451"),
            strip_ago: css_color("#a9a9a9"),
            warning: JunglerLevelPalette {
                border: css_color("#f5c451"),
                top: css_color("#ffb84d29"),
                bottom,
                chip: css_color("#f5c451"),
                chip_border: css_color("#f5c451"),
            },
            danger: JunglerLevelPalette {
                border: css_color("#ffb3b3"),
                top: css_color("#ff3b472e"),
                bottom,
                chip: css_color("#ffb3b3"),
                chip_border: css_color("#ffb3b3"),
            },
            info: JunglerLevelPalette {
                border: css_color("#6e7bff"),
                top: css_color("#38bdf81f"),
                bottom,
                chip: css_color("#9fd6ff"),
                chip_border: css_color("#6e7bff"),
            },
            safe: JunglerLevelPalette {
                border: css_color("#52e39c"),
                top: css_color("#33e0a124"),
                bottom,
                chip: css_color("#52e39c"),
                chip_border: css_color("#52e39c"),
            },
            muted_border: css_color("#2a2a2a"),
            muted_background: bottom,
            muted_text: css_color("#a9a9a9"),
            glow: css_color("#ff3b4773"),
            strip_pulse: css_color("#f5c4512e"),
            heat_tag_fill: css_color("#0a0b0d99"),
            heat_tag: css_color("#d0d0d0"),
            heat_chip_fill: css_color("#0a0b0d8c"),
            heat_chip: css_color("#f5c451"),
        }
    }
}

/// The colours of `ui/jungle-route.css` and of the shapes
/// `ui/jungle-route.js` draws that are not theme tokens: plain hex values in
/// the stylesheet and the two translucent tones of the path. The plate's
/// border and rules are `--line` ([`Theme::line`]), the notice is `--warn`
/// and the camp names are the plate's text colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JungleRoutePalette {
    /// `.jungle-route__title`.
    pub title: Color32,
    /// `.jungle-route__static`.
    pub static_line: Color32,
    /// `.jungle-route__num`.
    pub number: Color32,
    /// `.jungle-route__time`.
    pub time: Color32,
    /// `.jungle-route__meta`.
    pub meta: Color32,
    /// The first target's line, dot and ring: `rgba(255,148,23,120/255)`.
    pub first: Color32,
    /// Every other line and dot: `rgba(255,255,255,120/255)`.
    pub other: Color32,
    /// `.jungle-route__digit` fill and its outline.
    pub digit: Color32,
    pub digit_outline: Color32,
}

impl JungleRoutePalette {
    /// The values of ui/jungle-route.css and ui/jungle-route.js.
    pub fn overlay() -> Self {
        Self {
            title: css_color("#fff"),
            static_line: css_color("#c8c8c8"),
            number: css_color("#fff"),
            time: css_color("#c8c8c8"),
            meta: css_color("#a9a9a9"),
            first: Color32::from_rgba_unmultiplied(255, 148, 23, 120),
            other: Color32::from_rgba_unmultiplied(255, 255, 255, 120),
            digit: css_color("#fff"),
            digit_outline: css_color("#000"),
        }
    }
}

/// The colours of the minimap layer and its calibration tool: the inline
/// styles of ui/overlay.html (`.minimap-timer`, `#minimap-tool`,
/// `.minimap-calibration`, `.minimap-resize`, `.minimap-target`) and the
/// styles the two observed layers set on their labels
/// (ui/inhibitor-timers.js, ui/aram-heal-timers.js). A manual marker's
/// border is `--state-warning`, which is the theme's `warn`; a heal number's
/// colour comes with its model row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinimapPalette {
    /// `.minimap-timer` background, border and text.
    pub marker_fill: Color32,
    pub marker_border: Color32,
    pub marker_text: Color32,
    /// An inhibitor label and its eight zero-blur shadows.
    pub inhibitor_text: Color32,
    pub inhibitor_shadow: Color32,
    /// The four diagonal outline shadows of a heal countdown.
    pub heal_outline: Color32,
    /// `#minimap-tool` background, border and text.
    pub tool_fill: Color32,
    pub tool_border: Color32,
    pub tool_text: Color32,
    /// The tool's inputs, select and buttons: background and border.
    pub control_fill: Color32,
    pub control_border: Color32,
    /// `.minimap-calibration`: the dashed border and the faint fill.
    pub frame_border: Color32,
    pub frame_fill: Color32,
    /// `.minimap-resize`: the handle and its border.
    pub handle_fill: Color32,
    pub handle_border: Color32,
    /// `.minimap-target`: background, text and border.
    pub target_fill: Color32,
    pub target_text: Color32,
    pub target_border: Color32,
}

impl MinimapPalette {
    /// The values of ui/overlay.html and the two layer scripts.
    pub fn overlay() -> Self {
        Self {
            marker_fill: css_color("#050607"),
            marker_border: css_color(CSS_MUTED_TEXT),
            marker_text: css_color("#fff"),
            inhibitor_text: css_color("#fff"),
            inhibitor_shadow: css_color("#1c1c1f"),
            heal_outline: css_color("#000000"),
            tool_fill: css_color("#07090b"),
            tool_border: css_color(CSS_MUTED_TEXT),
            tool_text: css_color("#fff"),
            control_fill: css_color("#14181b"),
            control_border: css_color("#727a80"),
            frame_border: css_color("#fff"),
            // rgba(0,0,0,.08)
            frame_fill: Color32::from_rgba_unmultiplied(0, 0, 0, 20),
            handle_fill: css_color("#fff"),
            handle_border: css_color("#111"),
            target_fill: css_color("#0b1115"),
            target_text: css_color("#fff"),
            target_border: css_color(CSS_MUTED_TEXT),
        }
    }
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
            line_strong: css_color("#34343f"),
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
            minimap: MinimapPalette::overlay(),
            jungle_route: JungleRoutePalette::overlay(),
            jungler: JunglerPalette::overlay(),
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
        visuals.window_stroke = Stroke::new(1.0, css_color(CSS_PLATE_BORDER));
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
            visual.bg_stroke = Stroke::new(1.0, css_color(CSS_PLATE_BORDER));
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
/// The files live in `crates/companion-app/assets/fonts`; the caller passes the bytes so this
/// module does no I/O of its own.
// Test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn install_fonts(ctx: &egui::Context, regular: Vec<u8>, bold: Vec<u8>) {
    install_fonts_and_faces(
        ctx,
        FontFiles {
            regular: Some(regular),
            bold: Some(bold),
            system_mono: None,
        },
        SystemFaces::default(),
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

/// The JetBrains Mono faces the UI ships (`@font-face` in the app's
/// `assets/variants.css` declares exactly these two weights), compiled into
/// the binary. A runtime read from the source tree finds nothing on a machine
/// that only has the executable, so the bytes travel inside it.
const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../../../crates/companion-app/assets/fonts/JetBrainsMono-Regular.ttf");
const JETBRAINS_MONO_BOLD: &[u8] =
    include_bytes!("../../../crates/companion-app/assets/fonts/JetBrainsMono-Bold.ttf");

/// The SIL Open Font License text of JetBrains Mono. It sits next to the font
/// files in the app's `assets/fonts`; the overlay embeds it in the same binary
/// as the fonts and prints it for `--licenses`, so the notice the OFL asks for
/// travels with every copy of the font.
pub const FONT_LICENSE: &str =
    include_str!("../../../crates/companion-app/assets/fonts/JetBrainsMono-OFL.txt");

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
/// Mono faces and, on Windows, Consolas from the system folder, plus the
/// system faces of the minimap's other stacks and the Hangul fallback
/// ([`read_system_faces`]).
pub fn install_overlay_fonts(ctx: &egui::Context) {
    install_overlay_fonts_from(ctx, read_system_mono(), read_system_faces());
}

/// [`install_overlay_fonts`] with the system's faces handed in: `system_mono`
/// for `--font-mono` and `faces` for the minimap's stacks and the Hangul
/// fallback, which only Windows has, next to the embedded JetBrains Mono.
pub fn install_overlay_fonts_from(
    ctx: &egui::Context,
    system_mono: Option<Vec<u8>>,
    faces: SystemFaces,
) {
    install_fonts_and_faces(ctx, bundled_font_files(system_mono), faces);
}

/// Name of the family the CSS `--font-mono` stack resolves to
/// (`"Fira Code", "Geist Mono", Consolas, monospace`, ui/tokens.css:100).
/// Neither Fira Code nor Geist Mono is bundled with the UI (the only
/// `@font-face` is JetBrains Mono in ui/variants.css, which the overlay page
/// does not load), so the webview draws Consolas on Windows and its own
/// generic monospace elsewhere.
pub const CSS_MONO_FAMILY: &str = "CssMono";

/// Name of the family the scoreboard's values are drawn with.
pub const LEAGUE_SANS_FAMILY: &str = "LeagueSans";

/// The sans-serif family used for values inside League's scoreboard.
pub fn league_sans(ctx: &egui::Context) -> FontFamily {
    installed_or(ctx, LEAGUE_SANS_FAMILY, FontFamily::Monospace)
}

/// The family a panel that follows `--font-mono` draws with: [`CSS_MONO_FAMILY`]
/// once the fonts are installed, else the plain monospace family (a context
/// that never ran [`install_fonts`], like a bare test harness).
pub fn css_mono(ctx: &egui::Context) -> FontFamily {
    installed_or(ctx, CSS_MONO_FAMILY, FontFamily::Monospace)
}

/// The Windows directory: `windir` when given, else `C:\Windows`.
fn windows_dir(windir: Option<&std::ffi::OsStr>) -> std::path::PathBuf {
    std::path::PathBuf::from(windir.unwrap_or_else(|| std::ffi::OsStr::new(r"C:\Windows")))
}

/// The Fonts folder of the Windows directory.
fn windows_fonts_dir(windir: Option<&std::ffi::OsStr>) -> std::path::PathBuf {
    windows_dir(windir).join("Fonts")
}

/// The Windows directory the environment names (`SystemRoot`, then `WINDIR`).
#[cfg(windows)]
fn env_windir() -> Option<std::ffi::OsString> {
    std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR"))
}

/// The file at `path` when epaint can install it and it draws Latin, else
/// nothing: a damaged system file must never reach epaint.
fn read_usable(path: &std::path::Path) -> Option<Vec<u8>> {
    usable(std::fs::read(path).ok(), Script::Latin)
}

/// Where Windows keeps Consolas, the third name of the `--font-mono` stack
/// and the face the webview ends up with there. `windir` is the Windows
/// directory (`SystemRoot`); it falls back to `C:\Windows`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn system_mono_path(windir: Option<&std::ffi::OsStr>) -> std::path::PathBuf {
    windows_fonts_dir(windir).join("consola.ttf")
}

/// The Consolas file on Windows, `None` elsewhere or when it cannot be read or
/// is not a font epaint can install (a damaged file would panic the overlay).
/// `egui_system_font_provider` is no substitute: it answers for a missing
/// character only and cannot be asked for a family by name.
#[cfg(windows)]
pub fn read_system_mono() -> Option<Vec<u8>> {
    let windir = env_windir();
    read_usable(&system_mono_path(windir.as_deref()))
}

/// The Consolas file on Windows, `None` elsewhere or when it cannot be read.
#[cfg(not(windows))]
pub fn read_system_mono() -> Option<Vec<u8>> {
    None
}

/// Registers `bytes` under `name`: every face the installer puts into the
/// definitions went through the usable check in
/// [`install_fonts_and_faces`], by owned bytes.
fn register_font(definitions: &mut egui::FontDefinitions, name: &str, bytes: Vec<u8>) {
    definitions.font_data.insert(
        name.to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );
}

/// Installs `files` plus the system faces of the minimap's two other
/// stacks ([`read_system_faces`]). [`CSS_MONO_BOLD_FAMILY`] and
/// [`CSS_SANS_BOLD_FAMILY`] exist in every case, built like
/// [`CSS_MONO_FAMILY`]: the system face first, egui's own family of the
/// generic name behind it.
pub fn install_fonts_and_faces(ctx: &egui::Context, files: FontFiles, faces: SystemFaces) {
    // epaint panics on a face that does not parse, whatever text is drawn, so
    // every face is checked first and one that fails is as good as absent.
    let FontFiles {
        regular,
        bold,
        system_mono,
    } = files;
    let (regular, bold) = (usable(regular, Script::Latin), usable(bold, Script::Latin));
    let system_mono = usable(system_mono, Script::Latin);
    let faces = SystemFaces {
        mono_bold: usable(faces.mono_bold, Script::Latin),
        sans_bold: usable(faces.sans_bold, Script::Latin),
        hangul: usable_face(faces.hangul, Script::Hangul),
        hangul_bold: usable_face(faces.hangul_bold, Script::Hangul),
    };
    let mut definitions = egui::FontDefinitions::default();
    let generic = |definitions: &egui::FontDefinitions, family: FontFamily| {
        definitions
            .families
            .get(&family)
            .cloned()
            .unwrap_or_default()
    };
    let mut css_mono = generic(&definitions, FontFamily::Monospace);
    let mut css_mono_bold = css_mono.clone();
    // egui's proportional family before JetBrains Mono joins it below: the
    // stand-in for the generic `sans-serif`.
    let mut css_sans_bold = generic(&definitions, FontFamily::Proportional);
    if let Some(bytes) = system_mono {
        register_font(&mut definitions, SYSTEM_MONO, bytes);
        // First, so its glyphs win; what it lacks falls through to egui's.
        css_mono.insert(0, SYSTEM_MONO.to_owned());
        // Without a bold face the browser emboldens the regular one; egui
        // cannot, so the regular face stands in.
        css_mono_bold.insert(0, SYSTEM_MONO.to_owned());
    }
    for (name, bytes, family) in [
        (SYSTEM_MONO_BOLD, faces.mono_bold, &mut css_mono_bold),
        (SYSTEM_SANS_BOLD, faces.sans_bold, &mut css_sans_bold),
    ] {
        if let Some(bytes) = bytes {
            register_font(&mut definitions, name, bytes);
            family.insert(0, name.to_owned());
        }
    }
    definitions
        .families
        .insert(FontFamily::Name(CSS_MONO_FAMILY.into()), css_mono);
    definitions
        .families
        .insert(FontFamily::Name(CSS_MONO_BOLD_FAMILY.into()), css_mono_bold);
    definitions
        .families
        .insert(FontFamily::Name(CSS_SANS_BOLD_FAMILY.into()), css_sans_bold);
    if let Some(regular) = regular {
        register_font(&mut definitions, "JetBrainsMono", regular);
        for family in [FontFamily::Monospace, FontFamily::Proportional] {
            definitions
                .families
                .entry(family)
                .or_default()
                .insert(0, "JetBrainsMono".to_owned());
        }
    }
    if let Some(bold) = bold {
        register_font(&mut definitions, "JetBrainsMono-Bold", bold);
        definitions.families.insert(
            FontFamily::Name(BOLD_FAMILY.into()),
            vec!["JetBrainsMono-Bold".to_owned()],
        );
    }
    let mut league = vec!["JetBrainsMono-Bold".to_owned()];
    if !definitions.font_data.contains_key("JetBrainsMono-Bold") {
        league = generic(&definitions, FontFamily::Monospace);
    }
    #[cfg(windows)]
    {
        let fonts = windows_fonts_dir(env_windir().as_deref());
        for name in ["arialbd.ttf", "seguisb.ttf"] {
            if let Some(bytes) = read_usable(&fonts.join(name)) {
                register_font(&mut definitions, name, bytes);
                league.insert(0, name.to_owned());
            }
        }
    }
    definitions
        .families
        .insert(FontFamily::Name(LEAGUE_SANS_FAMILY.into()), league);
    append_hangul_fallback(&mut definitions, faces.hangul, faces.hangul_bold);
    ctx.set_fonts(definitions);
}

/// Appends the Hangul face behind every family the panels draw with, after
/// whatever each already lists. A face earlier in a family keeps every glyph
/// it has; Hangul only reaches this one. The webview does the same for every
/// UI language: its per-script fallback (Malgun Gothic on Windows) applies to
/// a Korean summoner or champion name inside an English page just as it does
/// to a Korean page, so no family is limited to the `ko` language.
///
/// The bold families get the bold face; without one the regular face stands
/// in (a browser emboldens it, egui cannot, the same degradation as Consolas
/// Bold). With neither face (any machine but Windows)
/// the families stay as they were and Hangul is left unpainted.
fn append_hangul_fallback(
    definitions: &mut egui::FontDefinitions,
    regular: Option<FaceFile>,
    bold: Option<FaceFile>,
) {
    let mut register = |name: &str, face: FaceFile| {
        let mut data = egui::FontData::from_blob(face.bytes, face.index);
        // `VariationCoords::new` panics on a tag that is no OpenType tag.
        data.tweak.coords = egui::epaint::text::VariationCoords::new(
            crate::system_fonts::skrifa_coords(&face.coords),
        );
        definitions
            .font_data
            .insert(name.to_owned(), std::sync::Arc::new(data));
        name.to_owned()
    };
    let regular_name = regular.map(|face| register(SYSTEM_HANGUL, face));
    let bold_name = bold
        .map(|face| register(SYSTEM_HANGUL_BOLD, face))
        .or_else(|| regular_name.clone());
    for (families, face) in [
        (
            [
                FontFamily::Monospace,
                FontFamily::Proportional,
                FontFamily::Name(CSS_MONO_FAMILY.into()),
            ]
            .as_slice(),
            &regular_name,
        ),
        (
            [
                FontFamily::Name(BOLD_FAMILY.into()),
                FontFamily::Name(CSS_MONO_BOLD_FAMILY.into()),
                FontFamily::Name(CSS_SANS_BOLD_FAMILY.into()),
                FontFamily::Name(LEAGUE_SANS_FAMILY.into()),
            ]
            .as_slice(),
            &bold_name,
        ),
    ] {
        let Some(face) = face else { continue };
        for family in families {
            if let Some(fonts) = definitions.families.get_mut(family) {
                fonts.push(face.clone());
            }
        }
    }
}

/// Font name of the system face inside [`CSS_MONO_FAMILY`].
const SYSTEM_MONO: &str = "SystemMono";
/// Font names of the system faces of [`SystemFaces`].
const SYSTEM_MONO_BOLD: &str = "SystemMonoBold";
const SYSTEM_SANS_BOLD: &str = "SystemSansBold";
/// Font names of the Hangul fallback faces.
const SYSTEM_HANGUL: &str = "SystemHangul";
const SYSTEM_HANGUL_BOLD: &str = "SystemHangulBold";

/// The family of `font: 600 … Consolas, monospace` (the minimap markers and
/// the calibration tool's heading): weight 600 picks the bold Consolas face,
/// and the browser emboldens the regular one where that is missing.
pub const CSS_MONO_BOLD_FAMILY: &str = "CssMonoBold";

/// The family of `font-weight: bold; font-family: Roboto, sans-serif` (the
/// inhibitor labels). Windows ships no Roboto, so the webview falls back to
/// its generic `sans-serif`, Arial; a Roboto the user installed comes first.
pub const CSS_SANS_BOLD_FAMILY: &str = "CssSansBold";

/// [`CSS_MONO_BOLD_FAMILY`] once the fonts are installed, else the plain
/// monospace family.
pub fn css_mono_bold(ctx: &egui::Context) -> FontFamily {
    installed_or(ctx, CSS_MONO_BOLD_FAMILY, FontFamily::Monospace)
}

/// [`CSS_SANS_BOLD_FAMILY`] once the fonts are installed, else the plain
/// proportional family.
pub fn css_sans_bold(ctx: &egui::Context) -> FontFamily {
    installed_or(ctx, CSS_SANS_BOLD_FAMILY, FontFamily::Proportional)
}

fn installed_or(ctx: &egui::Context, name: &str, fallback: FontFamily) -> FontFamily {
    let family = FontFamily::Name(name.into());
    if ctx.fonts(|fonts| fonts.families().contains(&family)) {
        family
    } else {
        fallback
    }
}

/// The system faces the webview reaches for on Windows, beyond the Consolas of
/// `--font-mono`: the minimap's stacks and the Hangul fallback. Each is
/// optional.
#[derive(Default)]
pub struct SystemFaces {
    /// Consolas Bold, for weight 600 on `Consolas, monospace`.
    pub mono_bold: Option<Vec<u8>>,
    /// The bold sans-serif face behind `Roboto, sans-serif`.
    pub sans_bold: Option<Vec<u8>>,
    /// The face the webview falls back to for Hangul on Windows (Malgun
    /// Gothic unless Noto Sans KR or Noto Sans CJK KR is installed, see
    /// [`crate::system_fonts::HANGUL_FAMILIES`]), appended behind every
    /// family.
    pub hangul: Option<FaceFile>,
    /// Its real bold face, behind the bold families.
    pub hangul_bold: Option<FaceFile>,
}

/// Where those faces live, in the order the webview would take them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemFacePaths {
    pub mono_bold: std::path::PathBuf,
    pub hangul: std::path::PathBuf,
    pub hangul_bold: std::path::PathBuf,
    /// Roboto Bold installed for everyone or for the user, then Arial Bold.
    pub sans_bold: Vec<std::path::PathBuf>,
}

/// The candidate files under the Windows directory (`SystemRoot`, falling
/// back to `C:\Windows`) and the user's local application data, where
/// Windows installs fonts for one user.
pub fn system_face_paths(
    windir: Option<&std::ffi::OsStr>,
    local_app_data: Option<&std::ffi::OsStr>,
) -> SystemFacePaths {
    let fonts = windows_fonts_dir(windir);
    let mut sans_bold = vec![fonts.join("Roboto-Bold.ttf")];
    if let Some(local) = local_app_data {
        sans_bold.push(
            std::path::PathBuf::from(local)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts")
                .join("Roboto-Bold.ttf"),
        );
    }
    sans_bold.push(fonts.join("arialbd.ttf"));
    SystemFacePaths {
        mono_bold: fonts.join("consolab.ttf"),
        hangul: fonts.join("malgun.ttf"),
        hangul_bold: fonts.join("malgunbd.ttf"),
        sans_bold,
    }
}

/// Reads the faces at `paths`: the first readable file of each that epaint can
/// install (a damaged file is skipped like a missing one, the next candidate
/// takes over). The Hangul face is the stock Malgun Gothic pair; see
/// [`read_system_faces_with`] for the lookup by family name.
pub fn read_system_faces_from(paths: &SystemFacePaths) -> SystemFaces {
    read_system_faces_with(paths, |_| None)
}

/// [`read_system_faces_from`] with the Hangul face looked up by family name
/// first: Chromium takes the first installed family of
/// [`crate::system_fonts::HANGUL_FAMILIES`], and `lookup` says where a family
/// keeps its files. The Malgun Gothic files of `paths` are what is left when
/// no family can be used.
pub(crate) fn read_system_faces_with(
    paths: &SystemFacePaths,
    lookup: impl FnMut(&str) -> Option<crate::system_fonts::FamilyFiles>,
) -> SystemFaces {
    let read = |path: &std::path::Path| read_usable(path);
    let (hangul, hangul_bold) =
        crate::system_fonts::read_hangul(lookup, &paths.hangul, &paths.hangul_bold);
    SystemFaces {
        mono_bold: read(&paths.mono_bold),
        sans_bold: paths.sans_bold.iter().find_map(|path| read(path)),
        hangul,
        hangul_bold,
    }
}

/// The faces of this Windows machine, none elsewhere.
#[cfg(windows)]
pub fn read_system_faces() -> SystemFaces {
    let windir = env_windir();
    let local = std::env::var_os("LOCALAPPDATA");
    let paths = system_face_paths(windir.as_deref(), local.as_deref());
    let collection = crate::system_fonts::directwrite::Collection::system();
    read_system_faces_with(&paths, |name| collection.as_ref()?.family_files(name))
}

/// The faces of this Windows machine, none elsewhere.
#[cfg(not(windows))]
pub fn read_system_faces() -> SystemFaces {
    SystemFaces::default()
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

/// [`BOLD_FAMILY`] once the fonts are installed, else the plain monospace
/// family: the fallback a context without the bundled fonts (a bare test
/// harness) draws bold lines with.
pub fn mono_bold(ctx: &egui::Context) -> FontFamily {
    installed_or(ctx, BOLD_FAMILY, FontFamily::Monospace)
}
