//! SSR oracle of the profile tab: the DOM the old UI builds (ids, classes,
//! roles, ARIA, the order of the header before the ranks and the tabs) for
//! the states the tab can be in. The expectations come from
//! ui/profile-view.js, tests/preview/profile-v2-contract.spec.js and
//! profile-repair.spec.js; the web-level counterpart is
//! tests/preview/next/profile.spec.js.

use companion_core::assets_url::StaticMeta;
use companion_core::prefs::PrefStore;
use companion_core::profile::{LpHistory, LpPoint};
use companion_ipc::{ProfilePayload, ProfileStatsPayload};
use dioxus::prelude::*;
use serde_json::json;

use super::local_time::PinnedYear;
use super::state::{Aggregates, Body, Displayed, ProfileChip, ProfileState, ProfileView, Subtab};
use super::ProfilePanel;
use crate::data::static_data::CatalogState;
use crate::router::TabRail;
use crate::state::AppState;

fn render<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let mut dom = VirtualDom::new_with_props(move |_| component(), ());
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// The calendar year the user's clock shows in the headless renders: the
/// stripe must not depend on the day the test runs.
const LOCAL_YEAR: i32 = 2026;

/// Renders the panel with a seeded tab state and storage.
fn render_panel(seed: impl Fn(&mut ProfileState, &mut PrefStore) + Clone + 'static) -> String {
    render_panel_in_year(LOCAL_YEAR, seed)
}

fn render_panel_in_year(
    year: i32,
    seed: impl Fn(&mut ProfileState, &mut PrefStore) + Clone + 'static,
) -> String {
    render(move || {
        let seed = seed.clone();
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_context_provider(|| PinnedYear(year));
        use_hook(|| {
            let (mut profile, mut prefs) = (state.profile.state, state.prefs());
            seed(&mut profile.write(), &mut prefs.write());
        });
        rsx! { ProfilePanel {} }
    })
}

fn own_profile() -> ProfilePayload {
    let game = |id: i64, champion: i64, queue: i64, win: bool| {
        json!({
            "gameId": 9_000_000 + id, "championId": champion, "queueId": queue,
            "gameMode": if queue == 450 { "ARAM" } else { "CLASSIC" }, "win": win,
            "kills": 8, "deaths": 3, "assists": 7, "durationSec": 1860, "cs": 210,
        })
    };
    serde_json::from_value(json!({
        "puuid": "preview-own-puuid", "gameName": "Zeptarus", "tagLine": "EUW", "level": 215, "profileIconId": 4568,
        "ranked": {
            "solo": { "tier": "PLATINUM", "division": "IV", "lp": 73, "wins": 254, "losses": 252 },
            "flex": { "tier": "EMERALD", "division": "IV", "lp": 0, "wins": 64, "losses": 68 },
        },
        "matches": [
            game(0, 40, 450, true), game(1, 222, 420, true), game(2, 222, 420, false), game(3, 15, 420, true),
            game(4, 51, 420, true), game(5, 222, 420, true), game(6, 15, 440, true), game(7, 15, 440, false),
        ],
        "seasonRanks": [
            { "queue": "solo", "season": "2026", "tier": "PLATINUM", "division": "IV", "current": true },
            { "queue": "solo", "season": "2025", "tier": "GOLD", "division": "I", "current": false },
            { "queue": "flex", "season": "2025", "tier": "SILVER", "division": "II", "current": false },
            { "queue": "solo", "season": "2024", "tier": "GOLD", "division": "III", "current": false },
        ],
    }))
    .expect("the fixture is a profile")
}

fn stats() -> ProfileStatsPayload {
    serde_json::from_value(json!({
        "championPerformance": [],
        "recentlyPlayedWith": [
            { "name": "Nebula", "tagLine": "EUW", "profileIconId": 29, "puuid": "preview-nebula", "games": 8, "wins": 6 },
            { "name": "MewTwo", "tagLine": "EUW", "profileIconId": 10, "puuid": "preview-mewtwo", "games": 6, "wins": 3 },
            { "name": "KassadinMain", "tagLine": "EUNE", "profileIconId": 7, "puuid": "preview-kassadinmain", "games": 4, "wins": 1 },
        ],
        "teammateWindow": { "limit": 100, "games": 8 },
        "queueRecords": [],
        "recentByQueue": {},
    }))
    .expect("the fixture is a stats payload")
}

fn history() -> LpHistory {
    let points: Vec<LpPoint> = [42.0, 55.0, 48.0, 63.0, 58.0, 71.0, 66.0, 79.0, 74.0, 83.0]
        .iter()
        .enumerate()
        .map(|(index, lp)| LpPoint {
            tier: "PLATINUM".to_owned(),
            division: Some("IV".to_owned()),
            lp: Some(*lp),
            wins: None,
            losses: None,
            captured_at: Some(1_750_000_000 + index as i64 * 86_400),
        })
        .collect();
    LpHistory {
        solo: points,
        flex: Vec::new(),
    }
}

/// The own live profile with its aggregates loaded.
fn own_overview(state: &mut ProfileState, _: &mut PrefStore) {
    state.view = ProfileView::Own;
    state.show_profile(own_profile(), false, false);
    state.aggregates = Aggregates::Loaded {
        stats: Some(Box::new(stats())),
        history: history(),
    };
}

fn count(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

fn position(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is rendered: {html}"))
}

/// The start tag that carries `needle`.
fn element_of<'a>(html: &'a str, needle: &str) -> &'a str {
    let at = position(html, needle);
    let start = html[..at].rfind('<').unwrap_or(0);
    let end = html[at..].find('>').map_or(html.len(), |end| at + end + 1);
    &html[start..end]
}

#[test]
fn the_overview_renders_the_header_before_the_ranks_and_the_tabs() {
    let html = render_panel(own_overview);
    assert!(html.contains(r#"id="profile-body""#));
    // profile-repair.spec.js: identity actions precede historical ranks, the
    // tabs, the favorites and the content.
    let head = position(&html, r#"class="profile-head""#);
    let season = position(&html, r#"class="profile-season-content""#);
    let tabs = position(&html, r#"class="profile-subtabs""#);
    let favorites = position(&html, r#"class="profile-favorites""#);
    let content = position(&html, r#"class="profile-subview""#);
    assert!(
        head < season && season < tabs && tabs < favorites && favorites < content,
        "{html}"
    );
    // The hero holds the head, the search row and the season stripe.
    let hero = position(&html, r#"class="profile-hero plain""#);
    let hero_content = position(&html, r#"class="profile-hero-content""#);
    assert!(hero < hero_content && hero_content < head);
    let row = position(&html, r#"id="profile-search-row""#);
    assert!(row > head && row < season);
    for hook in [
        "profile-name",
        "profile-tag",
        "profile-head-icon",
        "profile-favorite-toggle",
        "profile-head-level",
    ] {
        assert!(html.contains(hook), "missing {hook}");
    }
}

#[test]
fn the_name_line_is_the_accessible_search_trigger() {
    let html = render_panel(own_overview);
    assert_eq!(
        count(&html, "profile-head-name profile-name-search"),
        1,
        "{html}"
    );
    assert_eq!(count(&html, r#"role="button""#), 1);
    assert!(html.contains(r#"aria-expanded="false""#));
    assert!(html.contains(r#"aria-controls="profile-search-row""#));
    assert!(html.contains(r#"tabindex="0""#));
    assert!(
        html.contains(">Zeptarus<") && html.contains(">#EUW<"),
        "name and tag are separate spans"
    );
    // The search bar starts closed, with its input, button and live note.
    let row = position(&html, r#"id="profile-search-row""#);
    assert!(
        html[row..].starts_with(r#"id="profile-search-row" class="profile-search" hidden"#),
        "{}",
        &html[row..row + 120]
    );
    assert!(html.contains("profile-search-input") && html.contains("profile-search-go"));
    assert!(html.contains(r#"aria-live="polite""#));
}

#[test]
fn the_subtabs_keep_the_old_ids_and_the_roving_tablist() {
    let html = render_panel(own_overview);
    for tab in ["overview", "pool", "collection"] {
        assert!(
            html.contains(&format!(r#"id="profile-subtab-btn-{tab}""#)),
            "missing the {tab} tab"
        );
    }
    assert_eq!(count(&html, r#"data-i18n="profile.tabs."#), 3);
    assert_eq!(count(&html, "profile-subtab active"), 1);
    assert_eq!(
        count(&html, r#"role="tab""#),
        3 + 2,
        "three sub-tabs and the two queue tabs"
    );
    let overview = position(&html, r#"id="profile-subtab-btn-overview""#);
    assert!(html[overview..overview + 400].contains(r#"aria-selected="true""#));
}

#[test]
fn the_sidebar_counts_match_the_preview_fixture() {
    let html = render_panel(own_overview);
    // profile-v2-contract.spec.js "overview v2 classifies every touchpoint".
    assert_eq!(count(&html, r#"class="rank-card""#), 2);
    assert_eq!(
        count(&html, "rank-card-spark"),
        1,
        "only the solo queue has a history"
    );
    assert_eq!(count(&html, r#"class="lp-delta pos""#), 1);
    assert_eq!(count(&html, r#"class="most-played-row""#), 3);
    assert_eq!(count(&html, r#"class="teammate-row""#), 3);
    assert_eq!(
        count(&html, r#"class="teammate-avatar-image""#),
        3,
        "every teammate has an icon"
    );
    assert_eq!(count(&html, "teammate-avatar-fallback"), 0);
    assert_eq!(count(&html, "profile-segment-btn"), 2);
    assert_eq!(
        count(&html, r#"class="profile-overview-grid profile-layout""#),
        1
    );
    assert!(html.contains(r#"id="profile-history""#));
    // The sparkline is the SVG of the model: curve, area and the last marker.
    assert!(html.contains(r#"class="lp-sparkline""#));
    assert!(html.contains("preserve_aspect_ratio") || html.contains("preserveAspectRatio"));
    assert_eq!(count(&html, "<polyline"), 1);
    assert_eq!(
        count(&html, "<circle"),
        1,
        "the marker of the latest snapshot"
    );
    assert!(html.contains(r#"role="img""#) && html.contains("lp-spark-label"));
}

#[test]
fn the_season_stripe_lists_one_badge_per_finished_year() {
    let html = render_panel(own_overview);
    assert_eq!(count(&html, r#"class="season-badge""#), 2, "{html}");
    let first = position(&html, r#"class="season-year">2025<"#);
    let second = position(&html, r#"class="season-year">2024<"#);
    assert!(first < second, "newest year first");
    assert!(
        html.contains("2025 · Solo/Duo · GOLD I"),
        "the best rank of the year wins over the flex entry"
    );
    // The stripe sits in the hero and is not hidden.
    let content = position(&html, r#"class="profile-season-content""#);
    assert!(
        !html[content..content + 80].contains("hidden"),
        "{}",
        &html[content..content + 80]
    );
}

#[test]
fn the_season_stripe_counts_the_years_before_the_local_year() {
    // Only the year the platform reports decides which seasons are finished:
    // an early local year keeps 2025 out, a late one lets 2026 in.
    let badge_years = |year: i32| -> Vec<String> {
        let html = render_panel_in_year(year, |state, prefs| {
            own_overview(state, prefs);
            let data = &mut state.displayed.as_mut().expect("a profile is shown").data;
            data.season_ranks = Some(
                serde_json::from_value(json!([
                    { "queue": "solo", "season": "2026", "tier": "PLATINUM", "division": "IV", "current": false },
                    { "queue": "solo", "season": "2025", "tier": "GOLD", "division": "I", "current": false },
                    { "queue": "solo", "season": "2024", "tier": "GOLD", "division": "III", "current": false },
                ]))
                .expect("rows"),
            );
        });
        html.split(r#"class="season-year">"#)
            .skip(1)
            .map(|rest| rest[..4].to_owned())
            .collect()
    };
    assert_eq!(badge_years(2027), ["2026", "2025", "2024"]);
    assert_eq!(badge_years(2026), ["2025", "2024"]);
    assert_eq!(badge_years(2025), ["2024"]);
}

#[test]
fn a_profile_without_finished_seasons_hides_the_stripe() {
    let html = render_panel(|state, prefs| {
        own_overview(state, prefs);
        if let Some(Displayed { data, .. }) = state.displayed.as_mut() {
            data.season_ranks = Some(Vec::new());
        }
    });
    let content = position(&html, r#"class="profile-season-content""#);
    assert!(
        html[content..content + 80].contains("hidden"),
        "no stripe, no space: {}",
        &html[content..content + 80]
    );
    assert_eq!(count(&html, "season-badge"), 0);
}

#[test]
fn the_aggregates_load_into_the_sidebar() {
    let loading = render_panel(|state, _| {
        state.view = ProfileView::Own;
        state.show_profile(own_profile(), false, false);
    });
    assert!(
        loading.contains("state-card--loading") && loading.contains("profile.side.statsLoading"),
        "{loading}"
    );
    assert_eq!(count(&loading, "teammate-row"), 0);
    assert_eq!(
        count(&loading, "rank-card-spark"),
        0,
        "no snapshots yet, no curve"
    );

    let unavailable = render_panel(|state, _| {
        state.view = ProfileView::Own;
        state.show_profile(own_profile(), false, false);
        state.aggregates = Aggregates::Loaded {
            stats: None,
            history: LpHistory::default(),
        };
    });
    assert!(
        unavailable.contains("state-card--nodata") && unavailable.contains("profile.mates.empty"),
        "{unavailable}"
    );
}

#[test]
fn the_pool_and_collection_render_into_the_subview_in_place_of_the_overview() {
    // The pool waits for the aggregates (the overview loads them); the
    // collection opens its page and asks for its data.
    for (tab, marker) in [
        (Subtab::Pool, r#"class="settings-hint""#),
        (Subtab::Collection, r#"<section class="col-page""#),
    ] {
        let html = render_panel(move |state, prefs| {
            own_overview(state, prefs);
            state.subtab = tab;
            state.aggregates = Aggregates::Loading;
        });
        assert!(html.contains(marker), "{tab:?}: {html}");
        assert!(
            html.contains("state-card--loading"),
            "{tab:?} shows its loading card: {html}"
        );
        assert_eq!(
            count(&html, "profile-overview-grid"),
            0,
            "only the active sub-view renders"
        );
        assert!(
            !html.contains("profile-pool-slot") && !html.contains("profile-collection-slot"),
            "the hulls are gone: {html}"
        );
    }
}

#[test]
fn a_foreign_profile_is_one_column_with_a_back_row() {
    let html = render_panel(|state, _| {
        state.view = ProfileView::Foreign;
        let mut profile = own_profile();
        profile.puuid = Some("preview-foreign-layout".to_owned());
        profile.mastery =
            serde_json::from_value(json!([{ "championId": 222, "level": 7, "points": 250_000 }]))
                .unwrap();
        state.show_profile(profile, true, false);
    });
    // profile-repair.spec.js: foreign has the back row and the ranks block, no tabs.
    assert!(html.contains("profile-back-btn") && html.contains("← "));
    assert_eq!(count(&html, "profile-subtabs"), 0);
    let head = position(&html, r#"class="profile-head""#);
    let season = position(&html, r#"class="profile-season-content""#);
    let favorites = position(&html, r#"class="profile-favorites""#);
    let ranks = position(&html, r#"class="profile-ranks""#);
    assert!(
        head < season && season < favorites && favorites < ranks,
        "{html}"
    );
    assert!(
        position(&html, "profile-back-btn") < head,
        "the back row sits above the hero"
    );
    assert_eq!(count(&html, "mastery-cell"), 1);
    assert!(
        html.contains("M7") && html.contains("250K"),
        "level and compact points: {html}"
    );
    assert_eq!(
        count(&html, "rank-card-spark"),
        0,
        "no local history for another player"
    );
    assert_eq!(
        count(&html, "most-played-card"),
        0,
        "the sidebar aggregates are the own history only"
    );
    assert!(
        html.contains("profile-recap"),
        "the recap of the client window stays"
    );
}

#[test]
fn a_stored_snapshot_announces_itself_above_everything() {
    let html = render_panel(|state, _| {
        state.view = ProfileView::Own;
        let mut profile = own_profile();
        profile.cached_at = Some(1_750_050_000_000);
        state.show_profile(profile, false, true);
    });
    let notice = position(&html, r#"class="profile-cache-notice""#);
    assert!(notice < position(&html, r#"class="profile-head""#));
    assert!(html[notice..notice + 60].contains(r#"role="status""#));
    assert!(
        html.contains("2025-06-16 05:00"),
        "the neutral date text stands in until Intl answers: {html}"
    );

    let unknown = render_panel(|state, _| {
        state.view = ProfileView::Own;
        state.show_profile(own_profile(), false, true);
    });
    assert!(
        unknown.contains("profile-cache-notice-copy"),
        "a snapshot without a time still shows the notice"
    );
}

#[test]
fn the_tab_states_render_their_cards() {
    let loading = render_panel(|state, _| state.show_skeleton());
    assert!(
        loading.contains(r#"class="profile-state""#) && loading.contains("state-card--loading")
    );

    let note = render_panel(|state, _| state.show_note("profile.search.notAvailable"));
    assert!(note.contains(r#"class="profile-note""#), "{note}");

    let empty = render_panel(|_, _| {});
    assert!(
        empty.contains(r#"id="profile-body""#) && !empty.contains("profile-hero"),
        "before the first open the body is empty"
    );
}

#[test]
fn a_null_answer_shows_the_welcome_card_with_the_search_and_the_accounts() {
    // DECISIONS D-27: a disconnected client is a state, not an error: the
    // welcome card, the favorites and the search with the recent accounts.
    let html = render_panel(|state, prefs| {
        prefs.set_item(
            "profile_favorites_v1",
            &json!([{ "puuid": "preview-nebula", "gameName": "Nebula", "tagLine": "EUW", "profileIconId": 29 }]).to_string(),
        );
        prefs.set_item(
            "profile_recent_accounts_v1",
            &json!([
                { "puuid": "preview-nebula", "gameName": "Nebula", "tagLine": "EUW", "profileIconId": 29, "lastSeenAt": 1, "cachedAt": 1_750_050_000_000_i64 },
                { "puuid": "preview-thresh", "gameName": "Thresh", "tagLine": "EUW", "profileIconId": null, "lastSeenAt": 0, "cachedAt": null },
            ])
            .to_string(),
        );
        state.show_welcome();
    });
    assert!(
        html.contains("state-card--nodata")
            && html.contains(r#"data-i18n="profile.welcome.title""#),
        "{html}"
    );
    assert!(html.contains("profile-favorite-open") && html.contains("profile-favorite-remove"));
    assert!(html.contains(r#"data-puuid="preview-nebula""#));
    // The search is open on the welcome card, with both recent accounts.
    let row = position(&html, r#"id="profile-search-row""#);
    assert!(
        !html[row..row + 70].contains("hidden"),
        "{}",
        &html[row..row + 70]
    );
    assert_eq!(count(&html, r#"class="profile-recent-account""#), 2);
    assert!(html.contains("2025-06-16 05:00"), "{html}");
    assert_eq!(
        count(&html, "profile-hero"),
        0,
        "no profile on the welcome card"
    );
}

#[test]
fn the_favorite_toggle_follows_the_stored_favorites() {
    let off = render_panel(own_overview);
    assert!(
        off.contains(r#"class="profile-favorite-toggle""#)
            && off.contains(r#"aria-pressed="false""#)
    );
    let on = render_panel(|state, prefs| {
        own_overview(state, prefs);
        prefs.set_item(
            "profile_favorites_v1",
            &json!([{ "puuid": "preview-own-puuid", "gameName": "Zeptarus" }]).to_string(),
        );
    });
    assert!(on.contains(r#"aria-pressed="true""#), "{on}");
    // The toggle needs a valid puuid.
    let anonymous = render_panel(|state, prefs| {
        own_overview(state, prefs);
        if let Some(Displayed { data, .. }) = state.displayed.as_mut() {
            data.puuid = None;
        }
    });
    assert_eq!(count(&anonymous, "profile-favorite-toggle"), 0);
}

#[test]
fn the_rail_entry_shows_the_displayed_account() {
    let html = render(|| {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook(|| {
            let mut profile = state.profile.state;
            profile.write().chip = Some(ProfileChip {
                icon_id: Some(4568),
                title: "Zeptarus #EUW".to_owned(),
            });
        });
        rsx! { TabRail {} }
    });
    assert!(html.contains(r#"id="profile-chip-icon""#), "{html}");
    assert!(
        !html.contains("4568"),
        "no patch yet, so the icon asks for nothing: {html}"
    );
    assert!(
        html.contains(r#"title="Zeptarus #EUW""#),
        "the rail entry carries the account name"
    );
    let bare = render(|| {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        rsx! { TabRail {} }
    });
    assert!(
        bare.contains(r#"id="profile-chip-icon""#) && bare.contains("hidden"),
        "no account, no icon: {bare}"
    );
    assert!(
        bare.contains("View your match history and stats"),
        "the default tooltip stays"
    );
}

/// The rail with a known icon id and the given state of the meta catalog.
fn render_rail_with_meta(meta: CatalogState<StaticMeta>) -> String {
    render(move || {
        let meta = meta.clone();
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook(|| {
            let (mut profile, mut catalogs) = (state.profile.state, state.data.static_data.state);
            profile.write().chip = Some(ProfileChip {
                icon_id: Some(4568),
                title: "Zeptarus #EUW".to_owned(),
            });
            catalogs.write().meta = meta;
        });
        rsx! { TabRail {} }
    })
}

/// updateProfileChip (ui/main.js) sets no source before `LolData.version` is
/// known: it waits for `loadMeta()` and does nothing when that fails. The icon
/// id is usually known earlier than the patch, so a rail that offered the
/// CDragon fallback right away would request an icon the old UI never asks for
/// at that time — and abort it when Data Dragon's source replaces it, or the
/// page navigates (tests/preview/champ-detail.spec.js, first-launch onboarding).
#[test]
fn the_rail_icon_requests_nothing_before_the_patch_is_known() {
    for meta in [
        CatalogState::Loading,
        CatalogState::Error("CDN HTTP 503".to_owned()),
    ] {
        let html = render_rail_with_meta(meta.clone());
        let icon = element_of(&html, r#"id="profile-chip-icon""#);
        assert!(
            !icon.contains("src=") && icon.contains("hidden"),
            "{meta:?}: no source and hidden until the catalog is ready: {icon}"
        );
    }
    let ready = render_rail_with_meta(CatalogState::Ready(StaticMeta {
        version: "16.18.1".to_owned(),
        ..StaticMeta::default()
    }));
    let icon = element_of(&ready, r#"id="profile-chip-icon""#);
    assert!(
        icon.contains(
            r#"src="https://ddragon.leagueoflegends.com/cdn/16.18.1/img/profileicon/4568.png""#
        ),
        "with the patch, Data Dragon is the first source: {icon}"
    );
}

#[test]
fn a_new_tab_state_is_an_empty_body() {
    let state = ProfileState::default();
    assert_eq!(state.body, Body::Empty);
    assert_eq!(state.view, ProfileView::None);
}

/// ui/tests/profile-data.test.mjs "profile errors isolate raw diagnostics":
/// the failed search shows its own-language label and keeps the raw backend
/// text in a closed disclosure, never in the visible copy.
#[test]
fn a_failed_search_isolates_the_raw_diagnostic_in_every_language() {
    use super::search::{Note, SearchNote};
    use companion_core::i18n::{t, Lang};

    const RAW: &str = "LCU nicht verbunden: Daten konnten nicht geladen werden.\nRiot-Status: 503";
    for lang in [Lang::En, Lang::Es, Lang::Ko] {
        let html = render(move || {
            rsx! { SearchNote { note: Note::Failed(RAW.to_owned()), lang } }
        });
        assert!(
            html.contains("<details") && !html.contains("<details open"),
            "the disclosure is closed by default: {html}"
        );
        assert!(
            html.contains(&format!(">{RAW}</pre>")),
            "the exact original text is preserved: {html}"
        );
        assert!(
            html.contains(&format!(
                "<summary>{}</summary>",
                t("state.diagnostics", lang)
            )),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                ">{}</span>",
                t("profile.search.notAvailable", lang)
            )),
            "the label follows the language of the moment: {html}"
        );
        let visible = html.split("<details").next().unwrap_or_default();
        assert!(
            !visible.contains("LCU nicht verbunden"),
            "no mixed-language raw error outside the closed disclosure"
        );
    }
}
