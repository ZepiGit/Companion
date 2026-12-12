//! Unit oracle for the shell view models: tab/mode routing from
//! `ui/tab-router.js`, the second banner line from `main.js
//! applyBannerSecondLine`, and the autoscale formula from the inline script in
//! `ui/index.html:18-46`. The 1.07 golden case is the value
//! tests/preview/next/settings.spec.js ("Terminal is the fixed design and
//! the autoscale switch toggles from Settings") pins for the 1280×720
//! Playwright viewport.

use companion_core::shell::{
    anim_enabled, autoscale_enabled, autoscale_zoom, badge_is_on, banner_line, digit_target,
    normalize_mode, roving_next, BannerLine, Mode, RovingKey, MAIN_TABS,
};

#[test]
fn normalize_mode_falls_back_to_rift() {
    // ui/tab-router.js normalizeMode: "alt" is the two-level selector's parent
    // group and selects ARAM, every unknown value falls back to rift.
    assert_eq!(normalize_mode(None), Mode::Rift);
    assert_eq!(normalize_mode(Some("")), Mode::Rift);
    assert_eq!(normalize_mode(Some("rift")), Mode::Rift);
    assert_eq!(normalize_mode(Some("alt")), Mode::Aram);
    assert_eq!(normalize_mode(Some("aram")), Mode::Aram);
    assert_eq!(normalize_mode(Some("mayhem")), Mode::Mayhem);
    assert_eq!(normalize_mode(Some("arena")), Mode::Arena);
    assert_eq!(normalize_mode(Some("not-a-mode")), Mode::Rift);
}

#[test]
fn main_tabs_are_the_six_rail_entries_in_dom_order() {
    let names: Vec<&str> = MAIN_TABS.iter().map(|tab| tab.as_str()).collect();
    assert_eq!(
        names,
        ["live", "recs", "builds", "patch", "profile", "settings"]
    );
}

#[test]
fn roving_focus_wraps_like_the_rail_keydown() {
    // ArrowUp/ArrowLeft move up with wraparound, ArrowDown/ArrowRight down.
    assert_eq!(roving_next(RovingKey::ArrowDown, 0, 6), Some(1));
    assert_eq!(roving_next(RovingKey::ArrowUp, 0, 6), Some(5));
    assert_eq!(roving_next(RovingKey::ArrowRight, 5, 6), Some(0));
    assert_eq!(roving_next(RovingKey::ArrowLeft, 0, 6), Some(5));
    assert_eq!(roving_next(RovingKey::Home, 3, 6), Some(0));
    assert_eq!(roving_next(RovingKey::End, 3, 6), Some(5));
    // No tabs to move within: no target.
    assert_eq!(roving_next(RovingKey::ArrowDown, 0, 0), None);
    assert_eq!(roving_next(RovingKey::Home, 0, 0), None);
}

#[test]
fn digit_shortcuts_select_visible_tabs() {
    // Digits 1..N map onto the visible tabs; a digit past the last tab is no-op.
    assert_eq!(digit_target(1, 6), Some(0));
    assert_eq!(digit_target(4, 6), Some(3));
    assert_eq!(digit_target(6, 6), Some(5));
    assert_eq!(digit_target(7, 6), None);
    assert_eq!(digit_target(0, 6), None);
}

#[test]
fn banner_line_prefers_the_whitelisted_phase_over_the_mode_map() {
    // main.js BANNER_PHASE_KEYS: only these three phases are shown, localized.
    assert_eq!(
        banner_line("ChampSelect", Mode::Rift),
        BannerLine::Phase("banner.phase.ChampSelect")
    );
    assert_eq!(
        banner_line("InProgress", Mode::Aram),
        BannerLine::Phase("banner.phase.InProgress")
    );
    assert_eq!(
        banner_line("GameComplete", Mode::Arena),
        BannerLine::Phase("banner.phase.GameComplete")
    );
    // Outside a match the line shows the map label of the selected mode — as
    // literal strings in main.js, never the raw phase ("None", "Lobby").
    assert_eq!(
        banner_line("None", Mode::Rift),
        BannerLine::ModeMap("Summoner's Rift")
    );
    assert_eq!(
        banner_line("", Mode::Rift),
        BannerLine::ModeMap("Summoner's Rift")
    );
    assert_eq!(
        banner_line("Lobby", Mode::Aram),
        BannerLine::ModeMap("Howling Abyss")
    );
    assert_eq!(
        banner_line("None", Mode::Mayhem),
        BannerLine::ModeMap("Howling Abyss")
    );
    assert_eq!(
        banner_line("None", Mode::Arena),
        BannerLine::ModeMap("Rings of Wrath")
    );
}

#[test]
fn autoscale_zoom_golden_cases() {
    // The formula of ui/index.html: z = 0.4·w/1080 + 0.6·h/720,
    // zoom = max(1, round(100 · min(2, w/1080, z)) / 100).
    assert_eq!(autoscale_zoom(1280.0, 720.0), 1.07);
    assert_eq!(autoscale_zoom(1080.0, 720.0), 1.0);
    assert_eq!(autoscale_zoom(2160.0, 1440.0), 2.0);
    // Cap D-48: the effective width never drops below the 1080 px design base,
    // so a tall narrow window does not squeeze the layout (w/1080 = 1 wins).
    assert_eq!(autoscale_zoom(1080.0, 1400.0), 1.0);
    // Below the minimum window the zoom stays 1.
    assert_eq!(autoscale_zoom(864.0, 648.0), 1.0);
    // Width cap: an ultrawide window is capped at 2 even when z allows more.
    assert_eq!(autoscale_zoom(4320.0, 720.0), 2.0);
    // Rounded to two decimals, not truncated.
    assert_eq!(autoscale_zoom(1200.0, 720.0), 1.04);
}

#[test]
fn animation_and_autoscale_defaults_match_theme_js() {
    // ui/theme.js: absent or "1" keeps the feature on, only "0" turns it off.
    assert!(anim_enabled(None));
    assert!(anim_enabled(Some("1")));
    assert!(!anim_enabled(Some("0")));
    // The ?scale=0|1 query flag overrides the stored setting.
    assert!(autoscale_enabled(None, None));
    assert!(autoscale_enabled(None, Some("1")));
    assert!(!autoscale_enabled(None, Some("0")));
    assert!(!autoscale_enabled(Some(false), Some("1")));
    assert!(autoscale_enabled(Some(true), Some("0")));
}

#[test]
fn lcu_badge_is_on_only_when_connected() {
    // main.js listen("status"): badge-lcu toggles "on" for source lcu when the
    // state is "connected".
    assert!(badge_is_on("connected"));
    assert!(!badge_is_on("disconnected"));
    assert!(!badge_is_on(""));
}
