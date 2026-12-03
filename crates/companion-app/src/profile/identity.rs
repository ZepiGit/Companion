//! The identity header of a profile: the hero with the background the player
//! picked, the icon, name, level, the favorite toggle, the search trigger and
//! the season stripe (`renderProfile` in ui/main.js:968-1058). The header
//! comes before the ranks and the tabs, and every card keeps to its own
//! bounds — the order and the enclosure `profile-repair.spec.js` checks.

use companion_core::i18n::Lang;
use companion_core::profile_overview::ranks::{season_stripe, SeasonRank};
use companion_core::profile_overview::replace_tokens;
use companion_ipc::ProfilePayload;
use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::accounts::FavoriteToggle;
use crate::profile::local_time::use_local_year;
use crate::profile::ranks::SeasonStripe;
use crate::profile::search::SearchRow;
use crate::profile::use_snapshot_assets;

/// `.profile-hero`: background, head and season stripe of the shown profile.
#[component]
pub fn Hero(data: ProfilePayload, lang: Lang) -> Element {
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let mut search_open = use_signal(|| false);
    // The splash whose load has been reported: a new background starts without
    // it, and a failed load takes it away again.
    let mut loaded_background = use_signal(|| None::<String>);
    let background = data
        .background_skin_id
        .and_then(|id| assets.profile_background_url(id));
    let (icon, icon_fallback) = match data.profile_icon_id {
        Some(id) => (
            assets.profile_icon_url(id),
            assets.profile_icon_fallback_url(id),
        ),
        None => (None, None),
    };
    let game_name = data.game_name.clone().filter(|name| !name.is_empty());
    let name = game_name.clone().unwrap_or_else(|| "?".to_owned());
    let tag = format!(
        "#{}",
        data.tag_line
            .clone()
            .filter(|tag| !tag.is_empty())
            .unwrap_or_else(|| "?".to_owned())
    );
    let hero_class = match background.as_deref() {
        None => "profile-hero plain",
        Some(url) if loaded_background.read().as_deref() == Some(url) => "profile-hero has-bg",
        Some(_) => "profile-hero",
    };
    let expanded = *search_open.read();
    let season_rows =
        SeasonRank::parse_rows(&Value::Array(data.season_ranks.clone().unwrap_or_default()));
    let current_year = use_local_year();
    let has_stripe = current_year.is_some_and(|year| !season_stripe(&season_rows, year).is_empty());
    let toggle_search = move || {
        let next = !*search_open.peek();
        search_open.set(next);
    };
    let mut toggle_click = toggle_search;
    let mut toggle_key = toggle_search;
    let close_search = use_callback(move |_: ()| {
        search_open.set(false);
        // Return the focus to the name line.
        spawn(async move {
            let _ =
                dioxus::document::eval("document.querySelector('.profile-name-search')?.focus();")
                    .await;
        });
    });
    let identity = data.identity();
    rsx! {
        div { class: "{hero_class}", role: "presentation",
            if let Some(url) = background.clone() {
                // Opacity stays 0 until `.has-bg` is set.
                FallbackImg {
                    class: "profile-hero-bg".to_owned(),
                    title: String::new(),
                    primary: Some(url.clone()),
                    on_load: move |_| loaded_background.set(Some(url.clone())),
                    on_error: move |_| loaded_background.set(None),
                }
            }
            div { class: "profile-hero-content",
                div { class: "profile-head",
                    FallbackImg {
                        class: "profile-head-icon".to_owned(),
                        title: game_name.clone().unwrap_or_default(),
                        primary: icon,
                        fallback: icon_fallback,
                    }
                    div { class: "profile-head-info",
                        div {
                            class: "profile-head-name profile-name-search",
                            tabindex: "0",
                            role: "button",
                            aria_expanded: if expanded { "true" } else { "false" },
                            aria_controls: "profile-search-row",
                            title: t("profile.search.toggleTitle"),
                            onclick: move |_| toggle_click(),
                            onkeydown: move |event| {
                                if event.is_auto_repeating() {
                                    return;
                                }
                                if matches!(event.key(), dioxus::html::Key::Enter) || event.key() == dioxus::html::Key::Character(" ".to_owned()) {
                                    event.prevent_default();
                                    toggle_key();
                                }
                            },
                            span { class: "profile-name", "{name}" }
                            span { class: "profile-tag", "{tag}" }
                            span { class: "profile-name-searchicon", aria_hidden: "true", "\u{1f50d}" }
                        }
                        if let Some(level) = data.level {
                            div { class: "profile-head-level", {replace_tokens(&t("profile.level"), &[("n", level.to_string())])} }
                        }
                        FavoriteToggle { identity, lang }
                    }
                }
                SearchRow { open: expanded, lang, on_escape: close_search }
                div { class: "profile-season-content", hidden: !has_stripe,
                    if let Some(current_year) = current_year {
                        SeasonStripe { rows: season_rows, current_year, lang }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use companion_core::assets_url::{Assets, ChampionAsset};
    use serde_json::json;

    use super::*;
    use crate::builds::Shared;
    use crate::dom_tests::Page;
    use crate::profile::local_time::{LocalZone, PinnedClock, PinnedYear};
    use crate::profile::AssetsMemo;
    use crate::state::AppState;

    type Skin = Rc<Cell<Option<Signal<i64>>>>;

    fn champion(slug: &str) -> ChampionAsset {
        ChampionAsset {
            slug: slug.to_owned(),
            name: slug.to_owned(),
            title: String::new(),
            abilities: BTreeMap::new(),
        }
    }

    /// The hero of a profile whose background skin the test can change.
    fn hero_page(first_skin: i64) -> (Page, Skin) {
        let handle: Skin = Rc::default();
        let page = Page::new({
            let handle = handle.clone();
            move || {
                let state = use_hook(AppState::new);
                use_context_provider(|| state.clone());
                use_context_provider(|| PinnedYear(2026));
                let assets: AssetsMemo = use_memo(|| {
                    Shared(Rc::new(Assets {
                        champs: Some(BTreeMap::from([
                            (11, champion("MasterYi")),
                            (22, champion("Ashe")),
                        ])),
                        ..Assets::default()
                    }))
                });
                use_context_provider(|| assets);
                let skin = use_signal(|| first_skin);
                handle.set(Some(skin));
                let data: ProfilePayload = serde_json::from_value(json!({
                    "gameName": "Zeptarus", "tagLine": "EUW", "level": 215,
                    "backgroundSkinId": skin(),
                }))
                .expect("the fixture is a profile");
                rsx! { Hero { data, lang: Lang::En } }
            }
        });
        (page, handle)
    }

    /// The icon's listeners are created with the static template, the
    /// splash's (a dynamic node) after them.
    const SPLASH: usize = 1;

    fn has_background(html: &str) -> bool {
        html.contains(r#"class="profile-hero has-bg""#)
    }

    #[test]
    fn a_splash_that_fails_once_shows_after_its_retry_loads() {
        let (mut page, _) = hero_page(11_001);
        let html = page.html();
        assert!(html.contains("MasterYi_1.jpg"), "{html}");
        assert!(!has_background(&html), "the splash has not loaded yet");

        page.fire_image("error", SPLASH);
        let retried = page.html();
        assert!(
            retried.contains("MasterYi_1.jpg?_lolc_retry=1"),
            "the splash is retried with the cache-buster like every image: {retried}"
        );
        assert!(!has_background(&retried), "{retried}");

        page.fire_image("load", SPLASH);
        assert!(has_background(&page.html()), "{}", page.html());
    }

    #[test]
    fn a_splash_that_fails_after_loading_takes_the_background_away() {
        let (mut page, _) = hero_page(11_001);
        page.fire_image("load", SPLASH);
        assert!(has_background(&page.html()));
        page.fire_image("error", SPLASH);
        assert!(!has_background(&page.html()), "{}", page.html());
    }

    #[test]
    fn a_new_background_waits_for_its_own_load() {
        let (mut page, skin) = hero_page(11_001);
        page.fire_image("load", SPLASH);
        assert!(has_background(&page.html()));

        let mut skin = skin.get().expect("the page rendered once");
        page.update(|| skin.set(22_000));
        let html = page.html();
        assert!(html.contains("Ashe_0.jpg"), "{html}");
        assert!(
            !has_background(&html),
            "the earlier splash's load does not carry over: {html}"
        );
        page.fire_image("load", SPLASH);
        assert!(has_background(&page.html()));
    }

    /// 2026-01-01 00:30 UTC: still 31 December 2025 in Los Angeles.
    const NEW_YEAR_UTC_MS: i64 = 1_767_227_400_000;
    const LOS_ANGELES: i32 = -8 * 60;

    type Zone = Rc<Cell<Option<Signal<Option<i32>>>>>;

    /// The hero of a profile with finished seasons 2025 and 2024, at a pinned
    /// instant, while the zone offset is whatever the test makes of it.
    fn stripe_page(zone: Option<i32>) -> (Page, Zone) {
        let handle: Zone = Rc::default();
        let page = Page::new({
            let handle = handle.clone();
            move || {
                let state = use_hook(AppState::new);
                use_context_provider(|| state.clone());
                use_context_provider(|| PinnedClock(NEW_YEAR_UTC_MS));
                let zone = use_signal(|| zone);
                handle.set(Some(zone));
                use_context_provider(|| LocalZone(zone));
                let assets: AssetsMemo = use_memo(|| Shared(Rc::new(Assets::default())));
                use_context_provider(|| assets);
                let data: ProfilePayload = serde_json::from_value(json!({
                    "gameName": "Zeptarus", "tagLine": "EUW", "level": 215,
                    "seasonRanks": [
                        { "queue": "solo", "season": "2026", "tier": "PLATINUM", "division": "IV", "current": true },
                        { "queue": "solo", "season": "2025", "tier": "GOLD", "division": "I", "current": false },
                        { "queue": "solo", "season": "2024", "tier": "GOLD", "division": "III", "current": false },
                    ],
                }))
                .expect("the fixture is a profile");
                rsx! { Hero { data, lang: Lang::En } }
            }
        });
        (page, handle)
    }

    fn badge_years(html: &str) -> Vec<String> {
        html.split(r#"class="season-year">"#)
            .skip(1)
            .map(|rest| rest[..4].to_owned())
            .collect()
    }

    #[test]
    fn the_stripe_waits_for_the_zone_instead_of_showing_a_utc_year() {
        let (mut page, zone) = stripe_page(None);
        let pending = page.html();
        assert!(
            badge_years(&pending).is_empty(),
            "no year-dependent row before the zone is known: {pending}"
        );
        assert!(
            pending.contains(r#"class="profile-season-content" hidden=true"#),
            "{pending}"
        );

        let mut zone = zone.get().expect("the page rendered once");
        page.update(|| zone.set(Some(LOS_ANGELES)));
        assert_eq!(
            badge_years(&page.html()),
            ["2024"],
            "it is still 2025 in Los Angeles: 2025 is not finished"
        );
    }

    #[test]
    fn a_known_zone_shows_the_stripe_of_its_own_year() {
        let (mut page, zone) = stripe_page(Some(0));
        assert_eq!(badge_years(&page.html()), ["2025", "2024"]);
        let mut zone = zone.get().expect("the page rendered once");
        page.update(|| zone.set(Some(LOS_ANGELES)));
        assert_eq!(badge_years(&page.html()), ["2024"]);
    }
}
