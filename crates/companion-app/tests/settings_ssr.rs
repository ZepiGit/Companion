//! SSR oracle for the settings tab and the first-start dialog.
//!
//! The ids, roles and `aria-*` attributes are the contract with the old UI
//! (ui/index.html `#tab-settings`, ui/onboarding.js) and with the Live Suite
//! specs that key on them. The card-text test pins the search: what a card's
//! searchable text says must be what the card renders.

#[path = "common/dom_lines.rs"]
mod dom_lines;

#[path = "common/ssr_render.rs"]
mod ssr_render;

use companion_app::onboarding::OnboardingDialog;
use companion_app::settings::app::{AboutCard, AppPanel, StartupCard};
use companion_app::settings::appearance::AppearancePanel;
use companion_app::settings::log::provide_diagnostic_log;
use companion_app::settings::search::SearchBar;
use companion_app::settings::{app, appearance, CardCtx, SettingsSignals, SettingsTab};
use companion_app::theme::ScaleOverride;
use companion_app::{App, AppState};
use companion_core::i18n::Lang;
use companion_core::prefs::PrefStore;
use dioxus::prelude::*;
use ssr_render::render;

/// The app context the tab components read: the state (optionally seeded with
/// stored values), the log and the settings signals.
fn with_context<F>(entries: Vec<(&'static str, &'static str)>, body: F) -> String
where
    F: Fn() -> Element + Clone + 'static,
{
    with_scale_flag(None, entries, body)
}

/// [`with_context`] with the `?scale=0|1` flag of the page already read.
fn with_scale_flag<F>(
    flag: Option<bool>,
    entries: Vec<(&'static str, &'static str)>,
    body: F,
) -> String
where
    F: Fn() -> Element + Clone + 'static,
{
    render(move || {
        let state = use_hook(AppState::new);
        {
            let mut prefs = state.prefs();
            prefs.set(PrefStore::with_snapshot("main", entries.clone()));
        }
        use_context_provider(|| state.clone());
        use_context_provider(|| ScaleOverride::read(flag));
        provide_diagnostic_log();
        use_context_provider(SettingsSignals::new);
        body()
    })
}

fn text_of(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => text.push(c),
            _ => {}
        }
    }
    // One pass only: a chained replace would decode the `&` it just produced
    // a second time (`&amp;lt;` must stay `&lt;`, not become `<`).
    dom_lines::decode(&text)
}

#[test]
fn text_of_decodes_entities_in_a_single_pass() {
    assert_eq!(text_of("&amp;lt;"), "&lt;");
    assert_eq!(text_of("&#38;#60;"), "&#60;");
    assert_eq!(text_of("&lt;"), "<");
    assert_eq!(text_of("a &amp; b"), "a & b");
}

fn squash(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The `section.card` elements of a rendered panel, as their inner HTML.
fn cards(html: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<section class=\"card\"") {
        let after = &rest[start..];
        let open_end = after.find('>').expect("the card tag closes");
        let end = after.find("</section>").expect("the card ends");
        found.push(&after[open_end + 1..end]);
        rest = &after[end..];
    }
    found
}

#[test]
fn the_settings_tab_renders_search_subtabs_and_three_panels() {
    let html = render(|| rsx! { App {} });
    let tab = html
        .split("id=\"tab-settings\"")
        .nth(1)
        .expect("the settings panel renders");

    for id in [
        "settings-search",
        "settings-search-clear",
        "settings-search-status",
        "settings-subtabs",
        "subtab-btn-overlay",
        "subtab-btn-appear",
        "subtab-btn-app",
        "subtab-overlay",
        "subtab-appear",
        "subtab-app",
        "overlay-cards-host",
    ] {
        assert!(
            tab.contains(&format!("id=\"{id}\"")),
            "missing #{id} in the settings tab"
        );
    }
    assert!(tab.contains("role=\"tablist\""));
    // Overlay is the start tab: selected, in the tab order, its panel shown.
    assert!(tab.contains(
        "role=\"tab\" id=\"subtab-btn-overlay\" data-subtab=\"overlay\" aria-selected=\"true\" aria-controls=\"subtab-overlay\" tabindex=0"
    ), "{tab}");
    for name in ["appear", "app"] {
        assert!(
            tab.contains(&format!(
                "data-subtab=\"{name}\" aria-selected=\"false\" aria-controls=\"subtab-{name}\" tabindex=-1"
            )),
            "the {name} tab is out of the tab order until selected"
        );
    }
    assert!(tab.contains("class=\"subtab active\""));
    assert!(tab.contains("class=\"subtab-panel active\" id=\"subtab-overlay\""));
    assert!(tab.contains(
        "id=\"subtab-appear\" role=\"tabpanel\" aria-labelledby=\"subtab-btn-appear\" hidden=true"
    ));
    assert!(tab
        .contains("aria-label=\"Settings sections\" data-i18n-aria=\"settings.subtab.ariaLabel\""));
    // The tab labels come from the dictionary.
    assert!(
        tab.contains(">Overlay</button>")
            && tab.contains(">Appearance</button>")
            && tab.contains(">App</button>")
    );
    // The unfiltered search shows no clear button and an empty status line.
    assert!(tab.contains("id=\"settings-search-clear\" class=\"mini\" hidden=true"));
}

#[test]
fn the_saved_sub_tab_is_the_selected_one() {
    let selected = |entries: Vec<(&'static str, &'static str)>, name: &str| {
        let html = with_context(entries, || rsx! { SettingsTab {} });
        html.contains(&format!(
            "data-subtab=\"{name}\" aria-selected=\"true\" aria-controls=\"subtab-{name}\" tabindex=0"
        )) && html.contains(&format!("class=\"subtab-panel active\" id=\"subtab-{name}\""))
    };
    assert!(selected(vec![("settingsSubtab_v3", "app")], "app"));
    assert!(selected(vec![("settingsSubtab_v3", "appear")], "appear"));
    // The migration of earlier choices: v2 design became Appearance.
    assert!(selected(vec![("settingsSubtab_v2", "design")], "appear"));
    assert!(selected(vec![("settingsSubtab_v3", "bogus")], "overlay"));
    assert!(selected(vec![], "overlay"));
}

#[test]
fn the_app_section_has_the_controls_of_the_old_markup() {
    let html = with_context(vec![], || rsx! { AppPanel { hidden: vec![] } });

    for id in [
        "rec-region",
        "ui-lang",
        "check-game-config",
        "apply-borderless",
        "restore-config",
        "config-status",
        "settings-export",
        "settings-import",
        "settings-import-file",
        "settings-backup-status",
        "about-version",
        "app-log-details",
        "log",
        "layout-reset",
        "auto-start",
        "minimize-tray",
    ] {
        assert!(
            html.contains(&format!("id=\"{id}\"")),
            "missing #{id}: {html}"
        );
    }
    // Region: the 13 regions of the markup, GLOBAL selected without a stored choice.
    let region = html
        .split("id=\"rec-region\"")
        .nth(1)
        .expect("region select");
    let region = &region[..region.find("</select>").expect("select ends")];
    assert_eq!(region.matches("<option").count(), 13);
    assert!(region.contains("value=\"GLOBAL\" selected=true"));
    assert!(region.contains("Singapore (SG)"));
    // Language: the five choices, English selected by default.
    let lang = html
        .split("id=\"ui-lang\"")
        .nth(1)
        .expect("language select");
    let lang = &lang[..lang.find("</select>").expect("select ends")];
    assert_eq!(lang.matches("<option").count(), 5);
    assert!(lang.contains("value=\"en\" selected=true"));
    assert!(lang.contains("🇫🇷 Français"));
    // The config status is a polite live region and stays empty until a click.
    assert!(html.contains(
        "id=\"config-status\" class=\"status-text\" role=\"status\" aria-live=\"polite\""
    ));
    assert!(
        !html.contains("aria-busy"),
        "nothing is busy before a click"
    );
    assert!(
        !html.contains("disabled"),
        "the config buttons start enabled"
    );
    // The import file input is hidden and takes only JSON.
    assert!(html.contains("accept=\"application/json,.json\" hidden=true"));
    // The file input and the secret-free export are the only backup surface:
    // no API key field anywhere in the section.
    assert!(!html.to_lowercase().contains("riotapikey"));
}

#[test]
fn the_stored_region_and_language_are_selected() {
    let html = with_context(
        vec![("recRegion_v1", "EUW"), ("uiLang_v1", "de")],
        || rsx! { AppPanel { hidden: vec![] } },
    );
    assert!(html.contains("value=\"EUW\" selected=true"));
    assert!(!html.contains("value=\"GLOBAL\" selected=true"));
    assert!(html.contains("value=\"de\" selected=true"));
    // The stored language drives the card titles.
    assert!(html.contains(">Spielkonfiguration<"), "{html}");
    assert!(!html.contains(">Game config<"));
}

#[test]
fn the_search_hides_exactly_the_flagged_cards() {
    let html = with_context(vec![], || {
        rsx! { AppPanel { hidden: vec![true, false, false, false, false, false, false, true] } }
    });
    let sections: Vec<&str> = html.split("<section class=\"card\"").skip(1).collect();
    assert_eq!(sections.len(), 8, "the App section has eight cards");
    let hidden: Vec<bool> = sections
        .iter()
        .map(|section| {
            section
                .split('>')
                .next()
                .expect("the card tag")
                .contains("hidden=true data-search-hidden=\"1\"")
        })
        .collect();
    assert_eq!(
        hidden,
        [true, false, false, false, false, false, false, true]
    );
}

#[test]
fn the_search_bar_shows_the_query_the_clear_button_and_the_status() {
    let quiet = render(|| {
        rsx! { SearchBar { lang: Lang::En, query: String::new(), show_clear: false, status_text: String::new(), on_input: |_| {}, on_clear: |_| {} } }
    });
    assert!(quiet.contains("class=\"settings-search-label\" for=\"settings-search\""));
    assert!(quiet.contains("placeholder=\"Search cards in the active section…\""));
    assert!(quiet.contains("id=\"settings-search-clear\" class=\"mini\" hidden=true"));
    assert!(quiet.contains("id=\"settings-search-status\" class=\"settings-hint\" role=\"status\" aria-live=\"polite\""));

    let active = render(|| {
        rsx! { SearchBar { lang: Lang::De, query: "reg".to_owned(), show_clear: true, status_text: "1 von 8 Karten stimmen überein".to_owned(), on_input: |_| {}, on_clear: |_| {} } }
    });
    assert!(active.contains("value=\"reg\""));
    assert!(!active.contains("id=\"settings-search-clear\" class=\"mini\" hidden=true"));
    assert!(active.contains(">1 von 8 Karten stimmen überein<"));
    assert!(active.contains(">Leeren<"));
}

#[test]
fn the_search_text_of_every_card_is_what_the_card_renders() {
    for lang in [Lang::En, Lang::De, Lang::Ko] {
        let code = match lang {
            Lang::De => "de",
            Lang::Ko => "ko",
            _ => "en",
        };
        let entries = vec![("uiLang_v1", code)];
        let ctx = CardCtx::quiet(lang);

        let app_html = with_context(entries.clone(), || rsx! { AppPanel { hidden: vec![] } });
        let rendered = cards(&app_html);
        let expected = app::card_texts(&ctx);
        assert_eq!(
            rendered.len(),
            expected.len(),
            "{code}: card count of the App section"
        );
        for (index, (html, want)) in rendered.iter().zip(&expected).enumerate() {
            assert_eq!(
                squash(&text_of(html)),
                squash(want),
                "{code}: card {index} of the App section renders other text than the search sees"
            );
        }

        let appear_html = with_context(entries, || rsx! { AppearancePanel { hidden: vec![] } });
        let rendered = cards(&appear_html);
        let expected = appearance::card_texts(&ctx);
        // The pet card is a plain div after the motion section, not a
        // `section.card`: the section count plus the pet card is the card count.
        assert_eq!(
            rendered.len() + 1,
            expected.len(),
            "{code}: card count of Appearance"
        );
        for (index, (html, want)) in rendered.iter().zip(&expected).enumerate() {
            assert_eq!(
                squash(&text_of(html)),
                squash(want),
                "{code}: card {index} of Appearance renders other text than the search sees"
            );
        }
        let pet_start = appear_html
            .find("id=\"pet-settings-card\"")
            .expect("the pet card renders");
        let pet_open_end = appear_html[pet_start..]
            .find('>')
            .expect("the pet card tag closes")
            + pet_start
            + 1;
        assert_eq!(
            squash(&text_of(&appear_html[pet_open_end..])),
            squash(&expected[1]),
            "{code}: the pet card renders other text than the search sees"
        );
    }
}

#[test]
fn the_about_card_shows_the_real_version_and_an_optional_build_number() {
    let version = env!("CARGO_PKG_VERSION");
    let plain = with_context(vec![], move || {
        rsx! { AboutCard { hidden: false, version: version.to_owned(), build_number: None } }
    });
    assert!(plain.contains(&format!("<span id=\"about-version\">{version}</span>")));
    assert!(
        !plain.contains("about-build"),
        "no build number, no build label"
    );
    assert!(!plain.contains("Build 146+"), "the fixed text is gone");
    assert!(plain.contains(
        "href=\"https://github.com/ZepiGit/LoLCompanion\" target=\"_blank\" rel=\"noreferrer\""
    ));

    let built = with_context(vec![], move || {
        rsx! { AboutCard { hidden: false, version: version.to_owned(), build_number: Some("234".to_owned()) } }
    });
    assert!(built.contains(&format!("<span id=\"about-version\">{version}</span>")));
    assert!(built.contains("id=\"about-build\""));
    assert!(text_of(&built).contains("Build 234"));
    // The build's own number comes from the build environment, never from a literal.
    assert_eq!(app::VERSION, version);
}

#[test]
fn the_desktop_switches_default_off_and_the_start_switch_is_disabled_on_the_web() {
    let desktop = with_context(vec![], || {
        rsx! { StartupCard { hidden: false, autostart_available: true } }
    });
    let web = with_context(vec![], || {
        rsx! { StartupCard { hidden: false, autostart_available: false } }
    });
    for html in [&desktop, &web] {
        assert!(html.contains("id=\"minimize-tray\""));
        assert!(html.contains("id=\"auto-start\""));
        assert!(
            !html.contains("checked=true"),
            "both switches default to off"
        );
        assert_eq!(html.matches("role=\"switch\"").count(), 2);
    }
    assert!(!desktop.contains("disabled=true"));
    let start = web.split("id=\"auto-start\"").nth(1).expect("auto-start");
    assert!(
        start[..start.find('>').unwrap()].contains("disabled=true"),
        "{web}"
    );
    let tray = web
        .split("id=\"minimize-tray\"")
        .nth(1)
        .expect("minimize-tray");
    assert!(!tray[..tray.find('>').unwrap()].contains("disabled"));
    assert!(text_of(&web).contains("Not available in the browser build."));

    // Stored on: the switches read their prefs.
    let on = with_context(
        vec![("minimizeTray_v1", "1"), ("autoStart_v1", "1")],
        || {
            rsx! { StartupCard { hidden: false, autostart_available: true } }
        },
    );
    assert_eq!(on.matches("checked=true").count(), 2);
}

#[test]
fn the_motion_card_switches_read_the_stored_defaults() {
    let html = with_context(vec![], || rsx! { AppearancePanel { hidden: vec![] } });
    for id in ["anim-toggle", "autoscale-toggle"] {
        assert!(html.contains(&format!("id=\"{id}\"")));
    }
    // Motion keeps its two switches. The pet card adds its own eight.
    assert_eq!(html.matches("role=\"switch\"").count(), 10);
    assert!(html.contains("id=\"pet-settings-card\""));
    assert!(html.contains("name=\"petfreq\""));
    let mut switches_on = 0;
    let mut switches_off = 0;
    for chunk in html.split("role=\"switch\"").skip(1) {
        let tag = &chunk[..chunk.find('>').unwrap_or(chunk.len())];
        if tag.contains("checked=true") {
            switches_on += 1;
        } else {
            switches_off += 1;
        }
    }
    assert_eq!(
        switches_on, 9,
        "motion and the pet default on; reduce stays off in SSR"
    );
    assert_eq!(switches_off, 1, "pet-reduce");
    assert!(html.contains("label class=\"switch-row settings-control-block\""));
    let off = with_context(vec![("uiAnim_v1", "0"), ("uiAutoscale_v1", "0")], || {
        rsx! { AppearancePanel { hidden: vec![] } }
    });
    for id in ["anim-toggle", "autoscale-toggle"] {
        let input = off.split(&format!("id=\"{id}\"")).nth(1).expect(id);
        assert!(
            !input[..input.find('>').unwrap()].contains("checked=true"),
            "{id}"
        );
    }
}

/// The autoscale switch shows what the theme applies: the `?scale` override of
/// the page wins over the stored choice, in both directions (`autoscaleOn()`
/// feeds the switch and the theme alike in the old UI).
#[test]
fn the_autoscale_switch_follows_the_effective_value_not_the_stored_one() {
    let autoscale_on = |flag: Option<bool>, stored: &'static str| {
        let html = with_scale_flag(flag, vec![("uiAutoscale_v1", stored)], || {
            rsx! { AppearancePanel { hidden: vec![] } }
        });
        let input = html
            .split("id=\"autoscale-toggle\"")
            .nth(1)
            .and_then(|rest| rest.split('>').next())
            .expect("the autoscale switch renders")
            .to_owned();
        input.contains("checked=true")
    };
    // Override on beats a stored off; override off beats a stored on.
    assert!(autoscale_on(Some(true), "0"), "?scale=1 over a stored 0");
    assert!(!autoscale_on(Some(false), "1"), "?scale=0 over a stored 1");
    // Without an override the stored choice decides.
    assert!(autoscale_on(None, "1"));
    assert!(!autoscale_on(None, "0"));
}

fn dialog(lang: Lang, region: &'static str) -> String {
    render(move || {
        rsx! { OnboardingDialog { lang, region: region.to_owned(), on_lang: |_| {}, on_region: |_| {}, on_close: |_| {} } }
    })
}

#[test]
fn the_onboarding_dialog_is_a_modal_with_two_labelled_selects_and_two_exits() {
    let html = dialog(Lang::En, "GLOBAL");
    assert!(html.contains("class=\"onboarding-overlay\" id=\"onboarding-overlay\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"onboarding-title\""));
    assert!(html.contains("id=\"onboarding-title\""));
    // Both selects name themselves through an existing block title (WCAG 4.1.2).
    for (select, title) in [
        ("onboarding-lang", "onboarding-lang-title"),
        ("onboarding-region", "onboarding-region-title"),
    ] {
        assert!(html.contains(&format!(
            "id=\"{select}\" class=\"lang-select\" aria-labelledby=\"{title}\""
        )));
        assert!(html.contains(&format!("class=\"onboarding-block-title\" id=\"{title}\"")));
    }
    // The terminal design needs no theme choice.
    assert!(!html.contains("onboarding-theme"));
    // The focus stops come in DOM order: language, region, skip, done.
    let order: Vec<usize> = [
        "id=\"onboarding-lang\" ",
        "id=\"onboarding-region\" ",
        "id=\"onboarding-skip\" ",
        "id=\"onboarding-done\" ",
    ]
    .iter()
    .map(|marker| html.find(marker).expect("stop renders"))
    .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
    // The texts come from the dictionary; the skip button is secondary, done primary.
    assert!(html.contains(">Welcome to LoL Companion<"));
    assert!(html.contains("id=\"onboarding-skip\" class=\"btn secondary\""));
    assert!(html.contains("id=\"onboarding-done\" class=\"btn primary\""));
    let text = text_of(&html);
    assert!(text.contains("Skip") && text.contains("Let's go"), "{text}");
    // The overlay itself takes the focus of a click on its backdrop.
    assert!(html.contains("tabindex=-1"));
}

#[test]
fn the_onboarding_region_choices_are_the_settings_regions_in_one_source() {
    let html = dialog(Lang::En, "EUW");
    let region = html
        .split("id=\"onboarding-region\"")
        .nth(1)
        .expect("region select");
    let region = &region[..region.find("</select>").expect("select ends")];
    assert_eq!(region.matches("<option").count(), 13);
    assert!(region.contains("value=\"EUW\" selected=true"));
    for (value, label) in companion_core::settings_model::REGIONS {
        assert!(region.contains(&format!("value=\"{value}\"")));
        assert!(text_of(region).contains(label), "{label}");
    }
    // The settings picker lists the same labels.
    let settings = with_context(vec![], || rsx! { AppPanel { hidden: vec![] } });
    let picker = settings.split("id=\"rec-region\"").nth(1).expect("picker");
    for (_, label) in companion_core::settings_model::REGIONS {
        assert!(text_of(&picker[..picker.find("</select>").unwrap()]).contains(label));
    }
}

#[test]
fn a_language_change_retranslates_the_whole_dialog() {
    let en = dialog(Lang::En, "GLOBAL");
    let de = dialog(Lang::De, "GLOBAL");
    assert!(en.contains(">Skip<"));
    assert!(de.contains(">Überspringen<"), "{de}");
    assert!(de.contains(">Willkommen bei LoL Companion<"));
    assert!(de.contains("value=\"de\" selected=true"));
    assert!(en.contains("value=\"en\" selected=true"));
    assert_ne!(text_of(&en), text_of(&de));
}

#[test]
fn the_dialog_stays_closed_until_the_storage_snapshot_arrived() {
    // SSR renders the boot state (no snapshot yet): the shell shows no dialog.
    let html = render(|| rsx! { App {} });
    assert!(!html.contains("id=\"onboarding-overlay\""));
}
