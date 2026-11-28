// Ticket 78, gaps 55–60: the token sheets are embedded verbatim into the
// shell (`src/app.rs`, `SHELL_CSS`), so the asset text is the product. The
// old `ui/tests/theme-tokens.test.mjs` cases died with the cutover; these
// Rust cases pin the same promises over the moved assets: alias tokens that
// components consume, the parser-flat terminal palette, WCAG AA contrast of
// the tertiary/secondary text tokens against every surface in every theme,
// and the global prefers-reduced-motion guard.

const TOKENS: &str = include_str!("../assets/tokens.css");
const THEMES: &str = include_str!("../assets/themes.css");
const STYLE: &str = include_str!("../assets/style.css");

// The shipped shell sheets in the order `src/app.rs` concatenates them; the
// consumption check reads this, because any of them may consume the aliases.
const SHELL: &str = concat!(
    include_str!("../assets/tokens.css"),
    include_str!("../assets/style.css"),
    include_str!("../assets/themes.css"),
    include_str!("../assets/variants.css"),
    include_str!("../assets/settings.css"),
    include_str!("../assets/profile.css"),
    include_str!("../assets/terminal.css"),
    include_str!("../assets/draft.css"),
    include_str!("../assets/loading-view.css"),
    include_str!("../assets/jungle-tracker.css"),
    include_str!("../assets/overlay-cards.css"),
);

/// The `:root` block of tokens.css: from its opening brace to the block's
/// closing brace (the block holds no nested braces, only parentheses).
fn root_block() -> &'static str {
    let start = TOKENS
        .find(":root {")
        .expect("tokens.css keeps its :root token block");
    let end = TOKENS[start..]
        .find('}')
        .expect("the :root token block is closed");
    &TOKENS[start..start + end]
}

/// Every `:root[data-theme="<name>"] { ... }` block of themes.css. A selector
/// list that only starts with the theme selector (`.card, ...`) is not a
/// theme block: nothing but whitespace may sit between the name and `{`.
fn theme_blocks() -> Vec<(&'static str, &'static str)> {
    let mut blocks = Vec::new();
    let mut rest = THEMES;
    while let Some(idx) = rest.find(":root[data-theme=\"") {
        let after = &rest[idx + ":root[data-theme=\"".len()..];
        let name_end = after
            .find('"')
            .expect("the theme selector name is quoted");
        let name = &after[..name_end];
        let tail = &after[name_end + 1..];
        let brace = tail.find('{').expect("a theme selector block opens");
        if tail[..brace].trim() != "]" {
            // Selector list ("… .card, .nav-rail {"): skip past its brace.
            rest = &tail[brace..];
            continue;
        }
        let body = &tail[brace + 1..];
        let close = body.find('}').expect("the theme block is closed");
        blocks.push((name, &body[..close]));
        rest = &body[close..];
    }
    blocks
}

/// The value of `name: <value>;` inside one block, like the old node test's
/// `declaredIn`: the first occurrence of the name that is followed by a
/// declaration colon, so `--bg` does not hit `--bg2:` or `--bg-rgb:`.
fn declared_in(block: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(rel) = block[from..].find(name) {
        let start = from + rel;
        let after = block[start + name.len()..].trim_start();
        if let Some(value_area) = after.strip_prefix(':') {
            let value = value_area.trim_start();
            let end = value.find(';')?;
            return Some(value[..end].trim().to_string());
        }
        from = start + name.len();
    }
    None
}

fn to_rgb(hex: &str) -> Option<[f64; 3]> {
    let raw = hex.trim().strip_prefix('#')?;
    let full;
    if raw.len() == 3 {
        let doubled: String = raw.chars().flat_map(|c| [c, c]).collect();
        full = doubled;
    } else if raw.len() == 6 {
        full = raw.to_string();
    } else {
        return None;
    }
    let value = u32::from_str_radix(&full, 16).ok()?;
    Some([
        ((value >> 16) & 0xff) as f64,
        ((value >> 8) & 0xff) as f64,
        (value & 0xff) as f64,
    ])
}

/// WCAG 2.x relative luminance of an sRGB channel triple.
fn luminance(rgb: [f64; 3]) -> f64 {
    let channel = |value: f64| {
        let c = value / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(to_rgb(a).expect("hex color")), luminance(to_rgb(b).expect("hex color")));
    (x.max(y) + 0.05) / (y.min(x) + 0.05)
}

#[test]
fn tokens_css_defines_the_state_tokens_that_components_consume() {
    let root = root_block();
    for (name, base) in [
        ("--bg-active", "--accent-dim"),
        ("--bg-hover", "--hover"),
        ("--text-secondary", "--muted"),
    ] {
        let value = declared_in(root, name)
            .unwrap_or_else(|| panic!("{name} is missing from :root — consumers would render transparent"));
        assert!(
            value.contains(&format!("var({base})")),
            "{name} must alias {base} so it follows every theme, got {value:?}"
        );
    }
    // Components read the aliases; a defined but unread token would be dead
    // weight, and an undefined one renders transparent instead of the state.
    for name in ["--bg-active", "--bg-hover", "--text-secondary"] {
        assert!(
            SHELL.contains(&format!("var({name})")),
            "no shipped sheet consumes {name}"
        );
    }
}

#[test]
fn every_theme_that_overrides_the_state_bases_supplies_all_of_them() {
    let blocks = theme_blocks();
    assert!(!blocks.is_empty(), "themes.css lost its theme blocks");
    for (name, block) in &blocks {
        for base in ["--accent-dim", "--hover", "--muted"] {
            assert!(
                declared_in(block, base).is_some(),
                "theme {name:?} does not override {base} — the state aliases would not follow it"
            );
        }
    }
}

#[test]
fn the_terminal_theme_keeps_the_parser_flat_red_palette() {
    let block = theme_blocks()
        .into_iter()
        .find(|(name, _)| *name == "terminal")
        .map(|(_, block)| block)
        .expect("theme terminal is missing or its first token block is not parser-flat");
    // The 16 palette values of the first, deliberately parser-flat block.
    let expected: [(&str, &str); 16] = [
        ("--bg", "#000000"),
        ("--bg2", "#000000"),
        ("--card", "#0A0A0A"),
        ("--card-hi", "#111111"),
        ("--line", "#222222"),
        ("--line-soft", "#181818"),
        ("--line-strong", "#2A2A2A"),
        ("--text", "#FFFFFF"),
        ("--muted", "#8c8c8c"),
        ("--off", "#848484"),
        ("--accent", "#FF4444"),
        ("--accent2", "#FF6B6B"),
        ("--accent2-strong", "#FFB0B0"),
        ("--on-accent", "#0A0A0A"),
        ("--accent-grad", "linear-gradient(#FF4444, #AA2222)"),
        ("--danger", "#f06d6d"),
    ];
    for (name, value) in expected {
        assert_eq!(
            declared_in(block, name).as_deref(),
            Some(value),
            "terminal {name}"
        );
    }
}

/// `--off` (tertiary text: placeholders, empty states, rank labels) meets the
/// WCAG AA minimum of 4.5:1 against the surface it sits on, in every theme —
/// including the darkest card. Glass surfaces composite rgba() over `--bg`
/// and cannot be measured statically, so non-hex values are skipped.
#[test]
fn off_meets_wcag_aa_on_every_surface_in_every_theme() {
    let surfaces = ["--bg", "--bg2", "--card", "--card-hi"];
    let mut blocks: Vec<(&str, &str)> = vec![("default", root_block())];
    blocks.extend(theme_blocks());
    for (name, block) in blocks {
        let off = declared_in(block, "--off")
            .unwrap_or_else(|| panic!("theme {name:?} does not define --off"));
        for surface in surfaces {
            let Some(value) = declared_in(block, surface) else {
                panic!("theme {name:?} does not define {surface}");
            };
            let Some(_) = to_rgb(&value) else {
                continue; // glass surface composited over --bg: not statically measurable
            };
            let ratio = contrast(&off, &value);
            assert!(
                ratio >= 4.5,
                "theme {name:?}: --off {off} on {surface} {value} = {ratio:.2}:1 (<4.5:1)"
            );
        }
    }
}

#[test]
fn muted_meets_wcag_aa_on_every_surface_in_every_theme() {
    let surfaces = ["--bg", "--bg2", "--card", "--card-hi"];
    let mut blocks: Vec<(&str, &str)> = vec![("default", root_block())];
    blocks.extend(theme_blocks());
    for (name, block) in blocks {
        let muted = declared_in(block, "--muted")
            .unwrap_or_else(|| panic!("theme {name:?} does not define --muted"));
        for surface in surfaces {
            let Some(value) = declared_in(block, surface) else {
                panic!("theme {name:?} does not define {surface}");
            };
            let Some(_) = to_rgb(&value) else {
                continue; // glass surface composited over --bg: not statically measurable
            };
            let ratio = contrast(&muted, &value);
            assert!(
                ratio >= 4.5,
                "theme {name:?}: --muted {muted} on {surface} {value} = {ratio:.2}:1 (<4.5:1)"
            );
        }
    }
}

#[test]
fn prefers_reduced_motion_switches_durations_off_globally() {
    let at = TOKENS
        .find("@media (prefers-reduced-motion: reduce)")
        .expect("tokens.css lost the global reduced-motion guard");
    let guard = &TOKENS[at..];
    for property in ["animation-duration", "transition-duration", "scroll-behavior"] {
        let prop_at = guard
            .find(property)
            .unwrap_or_else(|| panic!("the reduced-motion guard does not set {property}"));
        let end = guard[prop_at..]
            .find(';')
            .expect("the declaration ends with a semicolon");
        let declaration = &guard[prop_at..prop_at + end];
        assert!(
            declaration.contains("!important"),
            "{property} is not forced off with !important: {declaration:?}"
        );
    }
    // style.css keeps its targeted reduced-motion downgrades next to the
    // global guard; they must not disappear unnoticed.
    assert!(
        STYLE.matches("@media (prefers-reduced-motion: reduce)").count() >= 4,
        "style.css lost its component-specific reduced-motion blocks"
    );
}
