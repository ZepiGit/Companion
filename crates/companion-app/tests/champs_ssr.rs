//! SSR oracle for the left column of the Champs tab. The ids, classes, roles
//! and aria attributes are the contract with ui/index.html (the Playwright
//! specs and the old handlers key on them), so the server-rendered output must
//! carry the same ones. The presentational components render from props; the
//! seeded app renders the whole tab from a prepared state.

#[path = "common/dom_lines.rs"]
mod dom_lines;

#[path = "common/ssr_render.rs"]
mod ssr_render;

use std::collections::BTreeMap;

use companion_app::champs::mayhem_hub::{DeepDiveBody, HubBody};
use companion_app::champs::quick_pick::{QpTile, QuickPickView};
use companion_app::champs::tier_lists::{
    RowProps, SegOption, SegRow, TableProps, TierListBody, TierScreen, ToggleProps,
};
use companion_app::champs::{ChampsTab, DrawerState};
use companion_app::data::static_data::CatalogState;
use companion_app::AppState;
use companion_core::assets_url::{ChampionAsset, StaticMeta};
use companion_core::champs_model::{
    deep_dive_content, AugmentCard, AugmentEntry, HubView, MetaStart, ScopeNote, TierQueue,
    TierRequest,
};
use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_ipc::TierListPayload;
use dioxus::prelude::*;
use dom_lines::{attr_of, count, html_escaped};
use ssr_render::render_without_style as render;

const VERSION: &str = "16.18.1";

/// The Data Dragon champion icon URL of the seeded patch.
fn icon_url(name: &str) -> String {
    format!("https://ddragon.leagueoflegends.com/cdn/{VERSION}/img/champion/{name}.png")
}

#[test]
fn ssr_renders_the_left_column_ids_of_the_old_markup() {
    let html = ssr_render::render_tab(companion_core::shell::TabId::Recs);
    for id in [
        "rec-champ",
        "rec-champ-ac",
        "rec-tier",
        "rec-tier-list",
        "champs-customize-btn",
        "rec-toggles",
        "pos-tabs",
        "quick-pick",
        "qp-toggle",
        "qp-grid",
        "qp-all",
        "qp-all-grid",
        "champion-overview-panel",
        "ov-tiers-host",
        "tier-queue-row",
        "tier-role-row",
        "tier-search",
        "tier-list-container",
        "ov-mayhem-host",
        "mayhem-search",
        "mayhem-champ",
        "mayhem-champ-ac",
        "mayhem-champ-clear",
        "mayhem-champ-bar",
        "mayhem-scope-note",
        "mayhem-augment-grid",
        "deep-dive-drawer",
        "deep-dive-title",
        "close-deep-dive",
        "deep-dive-content",
    ] {
        assert_eq!(
            count(&html, &format!(r#"id="{id}""#)),
            1,
            "#{id} must exist exactly once: duplicate ids break the contract"
        );
    }
    // The grid hull of the two columns.
    assert!(html.contains(r#"class="champs-split""#));
    assert!(html.contains(r#"class="champs-left card""#));
    assert!(html.contains(r#"class="champs-right""#));
}

#[test]
fn ssr_renders_the_search_as_an_aria_combobox() {
    let html = ssr_render::render_tab(companion_core::shell::TabId::Recs);
    assert!(html.contains(r#"id="rec-champ""#));
    assert!(html.contains(r#"role="combobox""#));
    assert!(html.contains(r#"aria-autocomplete="list""#));
    assert!(html.contains(r#"aria-controls="rec-champ-ac""#));
    assert!(html.contains(r#"role="listbox""#));
    // The closed list is hidden, the placeholder carries its i18n key.
    assert!(html.contains(r#"class="champ-ac""#));
    assert!(html.contains(r#"data-i18n-ph="champions.search""#));
    assert!(html.contains(r#"placeholder="Search champion…""#));
}

#[test]
fn ssr_renders_the_eight_position_tabs_with_auto_active() {
    let html = ssr_render::render_tab(companion_core::shell::TabId::Recs);
    for (pos, class) in [
        ("AUTO", "pos-tab active"),
        ("TOP", "pos-tab"),
        ("JUNGLE", "pos-tab"),
        ("MID", "pos-tab"),
        ("ADC", "pos-tab"),
        ("SUPPORT", "pos-tab"),
        ("ARAM", "pos-tab mode"),
        ("ARENA", "pos-tab mode"),
    ] {
        assert!(
            html.contains(&format!(r#"class="{class}""#))
                && html.contains(&format!(r#"data-pos="{pos}""#)),
            "position tab {pos} with class {class}"
        );
    }
    assert_eq!(count(&html, "data-pos="), 8);
    // The two mode tabs carry a title and no i18n key.
    assert!(html.contains(r#"title="ARAM""#));
    assert!(html.contains(r#"title="Arena""#));
    assert!(html.contains(r#"data-i18n="pos.jungle""#));
}

#[test]
fn ssr_renders_the_rank_dropdown_collapsed_on_emerald() {
    let html = ssr_render::render_tab(companion_core::shell::TabId::Recs);
    assert!(html.contains(r#"class="icon-dd""#));
    assert!(html.contains(r#"class="dd-btn""#));
    assert!(html.contains(r#"aria-haspopup="listbox""#));
    assert!(html.contains(r#"aria-controls="rec-tier-list""#));
    assert!(html.contains("Emerald+"), "the default rank shows");
    assert!(html.contains(r#"src="assets/ranks/emerald.svg""#));
    // The list only exists while open (the old dropdown builds it on open).
    assert!(!html.contains("dd-opt"));
}

#[test]
fn ssr_renders_the_customize_switches_hidden() {
    let html = ssr_render::render_tab(companion_core::shell::TabId::Recs);
    assert!(html.contains(r#"id="champs-customize-btn""#));
    assert!(html.contains(r#"aria-expanded="false""#));
    // Other tabs render switches of their own, and the sections of the
    // champion page carry `data-elem` too: the customize grid holds the
    // switches that do.
    assert_eq!(count(&html, r#"role="switch" data-elem=""#), 8);
    for elem in [
        "runes",
        "spells",
        "skills",
        "variants",
        "starter",
        "completed",
        "probuilds",
        "matchups",
    ] {
        assert!(
            html.contains(&format!(r#"data-elem="{elem}""#)),
            "switch {elem}"
        );
    }
}

#[test]
fn ssr_renders_the_two_hosts_for_the_selected_mode() {
    // The default mode is Rift: the tier host shows, the hub host hides.
    let html = ssr_render::render_tab(companion_core::shell::TabId::Recs);
    assert!(
        html.contains(r#"id="ov-mayhem-host" hidden=true"#),
        "{html}"
    );
    assert!(!html.contains(r#"id="ov-tiers-host" hidden=true"#));
    // The tier toolbar: four queue buttons and six role buttons.
    assert_eq!(count(&html, r#"role="radio""#), 10);
    for queue in ["SR", "ARAM", "MAYHEM", "ARENA"] {
        assert!(html.contains(&format!(r#"data-value="{queue}""#)));
    }
    for role in ["ALL", "TOP", "JUNGLE", "MID", "ADC", "SUPPORT"] {
        assert!(html.contains(&format!(r#"data-value="{role}""#)));
    }
    // Before any request the tier container is the empty live region; the hub
    // shows its loading card.
    assert!(html.contains(r#"id="tier-list-container" role="status""#));
    assert!(html.contains(r#"data-i18n="mayhem.status.loading""#));
}

fn row(id: i64, tier: &str, name: &str) -> RowProps {
    RowProps {
        champion_id: id,
        position: "MID".to_owned(),
        tier: tier.to_owned(),
        name: name.to_owned(),
        icon: Some(icon_url(name)),
        rank: "1".to_owned(),
        games: "10,000".to_owned(),
        win_rate: "53.4%".to_owned(),
        pick_rate: "12.1%".to_owned(),
        ban_rate: "–".to_owned(),
        lane_win_rate: "–".to_owned(),
        win_rate_change: "–".to_owned(),
        avg_placement: "–".to_owned(),
        first_place_rate: "–".to_owned(),
        top4_rate: "–".to_owned(),
        appearances: "–".to_owned(),
        title: format!("Open recommendations for {name}"),
    }
}

fn table(rows: Vec<RowProps>, toggle: Option<ToggleProps>, note: Option<&str>) -> TierScreen {
    TierScreen::Table(TableProps {
        meta: "Summoner's Rift · Mid".to_owned(),
        note: note.map(str::to_owned),
        rows,
        toggle,
        sort: companion_core::champs_model::TierSort::Original,
        best_first: true,
        queue: companion_core::champs_model::TierQueue::Sr,
        arena_columns: false,
    })
}

fn tier_body(screen: TierScreen) -> String {
    render(move || {
        let screen = screen.clone();
        rsx! {
            TierListBody { screen, lang: Lang::En, on_sort: |_| {}, on_retry: |_| {}, on_toggle: |_| {}, on_open: |_| {} }
        }
    })
}

#[test]
fn ssr_renders_the_tier_table_with_its_source_line_and_stale_marker() {
    let html = tier_body(table(
        vec![row(103, "S", "Ahri"), row(157, "A", "Yasuo")],
        None,
        Some("16.18 · GLOBAL · emerald · Stale"),
    ));
    assert!(html.contains(r#"role="region""#));
    assert!(html.contains(r#"aria-label="Tier Lists""#));
    assert!(html.contains(r#"class="tier-list-meta""#));
    assert!(html.contains("Summoner&#39;s Rift · Mid") || html.contains("Summoner's Rift · Mid"));
    assert!(html.contains(r#"class="data-source-note""#));
    assert!(
        html.contains("16.18 · GLOBAL · emerald · Stale"),
        "the stale marker stays visible"
    );
    assert!(html.contains(r#"class="tier-table""#));
    for header in ["Tier", "Champion", "WR", "Pick"] {
        assert!(html.contains(&format!(">{header}<")), "{header}");
    }
    assert_eq!(count(&html, r#"class="tier-table-row""#), 2);
    assert_eq!(count(&html, r#"class="tier-open""#), 2);
    assert!(!html.contains("aria-sort="));
    assert!(html.contains(r#"title="Open recommendations for Ahri""#));
    assert!(html.contains(r#"class="tier-label tier-S""#));
    assert!(html.contains(r#"class="tier-table-icon""#));
    assert!(html.contains(r#"class="tier-table-name""#));
    assert!(html.contains(r#"class="tier-table-num""#));
    assert!(html.contains(">53.4%<") && html.contains(">12.1%<"));
    assert!(
        !html.contains("tier-list-toggle"),
        "no toggle without a long list"
    );
}

#[test]
fn ssr_renders_the_expand_toggle_of_a_long_list() {
    let rows: Vec<RowProps> = (0..20)
        .map(|id| row(id, "S", &format!("Champ{id}")))
        .collect();
    let collapsed = tier_body(table(
        rows.clone(),
        Some(ToggleProps {
            label: "Show all 25".to_owned(),
            expanded: false,
        }),
        None,
    ));
    assert_eq!(
        count(&collapsed, r#"class="tier-table-row""#),
        20,
        "the Top-20 window"
    );
    assert!(collapsed.contains(r#"class="mini tier-list-toggle""#));
    assert!(collapsed.contains(r#"aria-expanded="false""#));
    assert!(collapsed.contains(r#"aria-controls="tier-list-container""#));
    assert!(collapsed.contains("Show all 25"));
    let expanded = tier_body(table(
        rows,
        Some(ToggleProps {
            label: "Show top 20".to_owned(),
            expanded: true,
        }),
        None,
    ));
    assert!(expanded.contains(r#"aria-expanded="true""#));
}

#[test]
fn ssr_renders_the_tier_state_cards_like_the_old_status_cards() {
    // Loading: the card carries its own role, the container none.
    let loading = tier_body(TierScreen::Loading);
    assert!(loading.contains(r#"class="state-card state-card--loading""#));
    assert!(loading.contains(r#"role="status""#));
    assert!(loading.contains(r#"data-i18n="tiers.loading""#));
    assert!(!loading.contains(r#"role="region""#));
    // Failed: an alert with the retry action.
    let failed = tier_body(TierScreen::Failed);
    assert!(failed.contains(r#"class="state-card state-card--error""#));
    assert!(failed.contains(r#"role="alert""#));
    assert!(failed.contains(r#"data-i18n="tiers.failed""#));
    assert!(failed.contains(r#"data-i18n="state.retry""#));
    // Empty search: the no-data card.
    let empty = tier_body(TierScreen::Empty);
    assert!(empty.contains(r#"class="state-card state-card--nodata""#));
    assert!(empty.contains(r#"data-i18n="tiers.empty""#));
    // The container stays a polite live region.
    assert!(failed.contains(r#"aria-live="polite""#) && failed.contains(r#"aria-atomic="true""#));
}

#[test]
fn ssr_renders_the_segmented_row_as_a_roving_radiogroup() {
    let html = render(|| {
        rsx! {
            SegRow {
                id: "tier-queue-row".to_owned(),
                aria_label_key: "tiers.queueLabel".to_owned(),
                options: TierQueue::ALL
                    .iter()
                    .map(|queue| SegOption { value: queue.as_str(), label_key: queue.label_key(), icon: Some(*queue) })
                    .collect::<Vec<_>>(),
                value: "ARAM".to_owned(),
                disabled: false,
                title: None,
                lang: Lang::En,
                on_select: |_| {},
            }
        }
    });
    assert!(html.contains(r#"role="radiogroup""#));
    assert!(html.contains(r#"class="seg-icon-row""#));
    assert!(html.contains(r#"aria-disabled="false""#));
    for queue in TierQueue::ALL {
        assert!(html.contains(&format!(r#"data-value="{}" role="radio""#, queue.as_str())));
    }
    // Roving tabindex: exactly the selected radio is a tab stop.
    assert_eq!(count(&html, "tabindex=0"), 1, "{html}");
    assert_eq!(
        count(&html, "tabindex=-1"),
        TierQueue::ALL.len() - 1,
        "{html}"
    );
    assert!(
        html.contains(r#"data-value="ARAM" role="radio" aria-checked="true""#),
        "{html}"
    );
    assert_eq!(count(&html, r#"aria-checked="true""#), 1);
    assert_eq!(
        count(&html, r#"class="seg-icon""#),
        TierQueue::ALL.len(),
        "the queue row has icons"
    );
    assert!(html.contains(r#"class="seg-label""#));
}

#[test]
fn ssr_renders_a_disabled_role_row_without_stealing_the_tab_stop() {
    let html = render(|| {
        rsx! {
            SegRow {
                id: "tier-role-row".to_owned(),
                aria_label_key: "tiers.roleLabel".to_owned(),
                options: vec![
                    SegOption { value: "ALL", label_key: "tiers.role.all", icon: None },
                    SegOption { value: "TOP", label_key: "tiers.role.top", icon: None },
                ],
                value: "ALL".to_owned(),
                disabled: true,
                title: Some("Roles exist only on Summoner's Rift".to_owned()),
                lang: Lang::En,
                on_select: |_| {},
            }
        }
    });
    assert!(html.contains(r#"aria-disabled="true""#));
    assert_eq!(
        count(&html, "disabled=true"),
        2,
        "every radio is disabled: {html}"
    );
    assert_eq!(
        count(&html, r#"class="seg-icon""#),
        0,
        "the role row has no icons"
    );
}

fn tile(id: i64, name: &str, fav: bool) -> QpTile {
    QpTile {
        id,
        name: name.to_owned(),
        icon: Some(icon_url(name)),
        fav,
    }
}

#[test]
fn ssr_renders_the_quick_pick_tiles_with_stars() {
    let html = render(|| {
        rsx! {
            QuickPickView {
                tiles: vec![tile(103, "Ahri", true), tile(222, "Jinx", false)],
                all_tiles: Vec::new(),
                open: false,
                lang: Lang::En,
                on_toggle: |_| {},
                on_select: |_| {},
                on_star: |_| {},
            }
        }
    });
    assert!(html.contains(r#"class="quick-pick""#));
    assert!(
        !html.contains(r#"id="quick-pick" hidden"#),
        "tiles show the panel: {html}"
    );
    assert!(html.contains(r#"id="qp-toggle""#));
    assert!(html.contains(r#"aria-expanded="false""#));
    assert!(html.contains(r#"aria-controls="qp-all""#));
    assert!(html.contains("All champions"));
    // The dropdown of the rank is not part of this fragment.
    assert!(!html.contains("dd-btn"));
    assert_eq!(count(&html, r#"class="qp-tile""#), 2);
    assert!(html.contains(r#"aria-label="Ahri""#));
    assert!(html.contains(r#"class="qp-tile-icon""#));
    assert!(html.contains(r#"class="qp-tile-name""#));
    // The favorite star is its own pressed button; the other stays off.
    assert!(html.contains(r#"class="qp-star on""#));
    assert!(html.contains(r#"aria-pressed="true""#) && html.contains(r#"aria-pressed="false""#));
    assert!(html.contains(r#"class="qp-star-glyph""#));
    assert!(
        html.contains(r#"aria-label="Remove from favorites""#),
        "the starred tile offers the removal"
    );
    assert!(
        html.contains(r#"aria-label="Add to favorites""#),
        "the other tile offers the add"
    );
    // The expanded list stays hidden while collapsed.
    assert!(html.contains(r#"id="qp-all" hidden=true"#), "{html}");
}

#[test]
fn ssr_renders_the_expanded_quick_pick_with_all_champions() {
    let html = render(|| {
        rsx! {
            QuickPickView {
                tiles: vec![tile(103, "Ahri", false)],
                all_tiles: vec![tile(103, "Ahri", false), tile(222, "Jinx", false), tile(1, "Annie", false)],
                open: true,
                lang: Lang::En,
                on_toggle: |_| {},
                on_select: |_| {},
                on_star: |_| {},
            }
        }
    });
    assert!(
        html.contains("Show fewer"),
        "the open toggle offers to collapse"
    );
    assert!(html.contains(r#"aria-expanded="true""#));
    assert_eq!(
        count(&html, r#"class="qp-tile""#),
        4,
        "one compact tile plus three in the full grid"
    );
    assert!(html.contains(r#"class="qp-grid qp-grid-all""#));
    assert!(!html.contains(r#"id="qp-all" hidden"#));
}

#[test]
fn ssr_hides_the_quick_pick_without_tiles() {
    let html = render(|| {
        rsx! {
            QuickPickView {
                tiles: Vec::new(),
                all_tiles: Vec::new(),
                open: false,
                lang: Lang::En,
                on_toggle: |_| {},
                on_select: |_| {},
                on_star: |_| {},
            }
        }
    });
    assert!(html.contains(r#"id="quick-pick" hidden=true"#), "{html}");
}

fn entry(id: i64, name: &str, tier: Option<&str>, pick_rate: Option<f64>) -> AugmentEntry {
    AugmentEntry {
        id: Some(id),
        name: Some(name.to_owned()),
        tier: tier.map(str::to_owned),
        description: Some(format!("{name} text")),
        top_champions: vec!["Jinx".to_owned()],
        pick_rate,
        ..AugmentEntry::default()
    }
}

fn card(entry: AugmentEntry, icon: Option<&str>) -> AugmentCard {
    AugmentCard {
        key: format!(
            "mode:{}:{}",
            entry.id.unwrap(),
            entry.tier.clone().unwrap_or_default()
        ),
        name: entry.name.clone().unwrap(),
        tier: entry.tier.clone(),
        icon: icon.map(str::to_owned),
        pick_rate: entry.pick_rate.map(|rate| format!("{:.1}%", rate * 100.0)),
        entry,
    }
}

fn hub_body(view: HubView, drawer: DrawerState) -> String {
    render(move || {
        let (view, drawer) = (view.clone(), drawer.clone());
        rsx! {
            HubBody { view, lang: Lang::En, drawer, on_retry: |_| {}, on_card: |_| {} }
        }
    })
}

/// Outside the Mayhem mode the hub builds no cards; its containers and their
/// ids stay, so the document contract holds in every mode.
#[test]
fn ssr_builds_no_hub_cards_while_another_mode_is_selected() {
    let cards = vec![card(entry(1001, "Critical Missile", Some("S"), None), None)];
    let html = render(move || {
        let cards = cards.clone();
        rsx! {
            HubBody {
                view: HubView::Cards { note: ScopeNote::Mode, cards },
                lang: Lang::En,
                drawer: DrawerState::default(),
                shown: false,
                on_retry: |_| {},
                on_card: |_| {},
            }
        }
    });
    assert!(html.contains(r#"id="mayhem-scope-note""#));
    assert!(html.contains(r#"id="mayhem-augment-grid""#));
    assert_eq!(count(&html, r#"class="aug-card""#), 0, "{html}");
}

#[test]
fn ssr_renders_the_hub_cards_with_tier_badges_and_the_scope_note() {
    let cards = vec![
        card(
            entry(1001, "Critical Missile", Some("S"), None),
            Some("https://blitz-cdn.blitz.gg/x.webp"),
        ),
        card(entry(1003, "Back To Basics", None, None), None),
        card(entry(1004, "Rated", Some("B"), Some(0.096)), None),
    ];
    let html = hub_body(
        HubView::Cards {
            note: ScopeNote::Mode,
            cards,
        },
        DrawerState::default(),
    );
    assert!(html.contains(r#"id="mayhem-scope-note""#));
    assert!(html.contains("Mode ranking"));
    assert!(html.contains(r#"class="augment-grid mayhem-augment-scroll""#));
    assert_eq!(count(&html, r#"class="aug-card""#), 3);
    assert!(html.contains(r#"data-deep-dive-key="mode:1001:S""#));
    assert!(html.contains(r#"aria-controls="deep-dive-drawer""#));
    assert!(html.contains(r#"class="tier-badge t-S""#));
    assert!(
        html.contains(r#"class="tier-badge""#),
        "the unrated augment has a plain badge"
    );
    assert!(html.contains(">–<"), "the unrated dash");
    assert!(
        html.contains(r#"class="aug-card-icon""#) && html.contains(r#"class="aug-card-symbol""#)
    );
    assert!(html.contains(r#"class="aug-card-name""#) && html.contains(r#"class="aug-card-type""#));
    assert!(html.contains(r#"class="aug-card-stats""#) && html.contains("Pick 9.6%"));
    // Riot prohibits augment win rates on every surface.
    assert!(!html.contains("WR"));
    assert!(!html.contains(r#"aria-expanded"#), "no card is expanded");
}

#[test]
fn ssr_marks_the_card_that_opened_the_drawer() {
    let cards = vec![
        card(entry(1001, "Critical Missile", Some("S"), None), None),
        card(entry(1002, "Other", Some("A"), None), None),
    ];
    let drawer = DrawerState {
        key: Some("mode:1001:S".to_owned()),
        open: true,
        hidden: false,
        ..DrawerState::default()
    };
    let html = hub_body(
        HubView::Cards {
            note: ScopeNote::Mode,
            cards,
        },
        drawer,
    );
    assert_eq!(count(&html, r#"aria-expanded="true""#), 1);
}

#[test]
fn ssr_renders_the_hub_state_cards() {
    let loading = hub_body(HubView::Loading { champion: None }, DrawerState::default());
    assert!(loading.contains(r#"class="state-card state-card--loading""#));
    assert!(loading.contains(r#"data-i18n="mayhem.status.loading""#));
    assert!(
        loading.contains(r#"id="mayhem-scope-note" class="mayhem-scope-note" hidden=true"#),
        "{loading}"
    );

    let champion_loading = hub_body(
        HubView::Loading {
            champion: Some("Ahri".to_owned()),
        },
        DrawerState::default(),
    );
    assert!(champion_loading.contains("Loading augment tiers for Ahri"));
    // The message names the champion, so it carries no translation key.
    assert!(!champion_loading.contains(r#"data-i18n="mayhem.champ.loading""#));

    let failed = hub_body(HubView::Error { champion: false }, DrawerState::default());
    assert!(
        failed.contains(r#"role="alert""#) && failed.contains(r#"data-i18n="mayhem.status.error""#)
    );
    assert!(failed.contains(r#"data-i18n="state.retry""#));
    let champion_failed = hub_body(HubView::Error { champion: true }, DrawerState::default());
    assert!(champion_failed.contains(r#"data-i18n="mayhem.champ.failed""#));

    let unavailable = hub_body(HubView::Unavailable, DrawerState::default());
    assert!(unavailable.contains(r#"class="state-card state-card--unavailable""#));
    assert!(unavailable.contains(r#"data-i18n="mayhem.champ.unavailable""#));

    let no_data = hub_body(
        HubView::NoData {
            note: ScopeNote::Champion("Ahri".to_owned()),
        },
        DrawerState::default(),
    );
    assert!(no_data.contains(r#"data-i18n="mayhem.empty""#));
    assert!(
        no_data.contains("For Ahri"),
        "the note names the champion: {no_data}"
    );
}

fn dive(entry: AugmentEntry) -> String {
    let content = deep_dive_content(&entry, "Augment");
    render(move || {
        let content = content.clone();
        rsx! {
            DeepDiveBody { content, lang: Lang::En }
        }
    })
}

#[test]
fn ssr_renders_the_deep_dive_content() {
    let html = dive(entry(1001, "Critical Missile", Some("S"), None));
    assert!(html.contains(r#"class="deep-dive-hero""#));
    assert!(html.contains(r#"class="deep-dive-name""#) && html.contains("Critical Missile"));
    assert!(html.contains("Augment · Tier S"));
    assert!(html.contains(r#"class="deep-dive-description""#));
    assert!(html.contains(r#"class="deep-dive-chip""#) && html.contains(">Jinx<"));
    // Neither a win rate nor a pick rate: the honest note, no invented stat.
    assert!(html.contains(r#"class="deep-dive-note""#));
    assert!(!html.contains("deep-dive-stats"));

    let rated = dive(entry(1004, "Rated", Some("B"), Some(0.096)));
    assert!(rated.contains(r#"class="deep-dive-stats""#));
    assert!(rated.contains(r#"class="deep-dive-stat-value""#) && rated.contains("9.6%"));
    assert!(!rated.contains("deep-dive-note"));
}

fn seed_meta(state: &AppState) {
    let champions: BTreeMap<i64, ChampionAsset> = [
        (32, "Amumu"),
        (103, "Ahri"),
        (112, "Viktor"),
        (134, "Syndra"),
        (157, "Yasuo"),
        (222, "Jinx"),
    ]
    .into_iter()
    .map(|(id, name)| {
        (
            id,
            ChampionAsset {
                slug: name.to_owned(),
                name: name.to_owned(),
                title: String::new(),
                abilities: BTreeMap::new(),
            },
        )
    })
    .collect();
    let mut data = state.data.static_data.state;
    data.write().meta = CatalogState::Ready(StaticMeta {
        version: VERSION.to_owned(),
        champions,
        runes: BTreeMap::new(),
        spells: BTreeMap::new(),
        rune_trees: None,
    });
}

/// Seeds the meta and applies the ranked tier fixture for `query`.
fn load_tier_fixture(state: &AppState, query: &str) {
    seed_meta(state);
    let payload: TierListPayload = serde_json::from_str(include_str!(
        "../../companion-ipc/tests/fixtures/tier_list_sr.json"
    ))
    .expect("the fixture parses");
    let mut tier = state.data.champs.tier;
    let mut tier = tier.write();
    let TierRequest::Fetch { seq } = tier.request(query, false, MetaStart::Loaded) else {
        panic!("a fresh state fetches");
    };
    tier.apply(seq, Ok(payload));
}

/// The tier-list container without the hub that follows it.
fn tier_container(html: &str) -> &str {
    let container = &html[html
        .find(r#"id="tier-list-container""#)
        .expect("the container")..];
    &container[..container.find(r#"id="ov-mayhem-host""#).expect("the hub")]
}

/// Every element the stylesheet-independent i18n pass of the old UI would
/// translate through an attribute (`data-i18n-aria`, `-title`, `-ph`) must
/// already carry the translation for the window's language, or a language
/// switch leaves the accessible name behind.
#[test]
fn ssr_translates_every_i18n_marked_attribute_for_each_language() {
    use companion_app::champs::mayhem_hub::DeepDiveDrawer;
    for (code, lang) in [
        ("en", Lang::En),
        ("de", Lang::De),
        ("es", Lang::Es),
        ("ko", Lang::Ko),
        ("fr", Lang::Fr),
    ] {
        let html = render(move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            use_hook({
                let state = state.clone();
                move || {
                    let mut prefs = state.prefs();
                    let _ = prefs.write().set_item(PrefKeys::UI_LANG_V1, code);
                }
            });
            rsx! {
                ChampsTab {}
                DeepDiveDrawer {}
            }
        });
        let mut checked = 0;
        for tag in html.split('<').skip(1) {
            let tag = tag.split('>').next().unwrap_or_default();
            for (marker, attribute) in [
                ("data-i18n-aria", "aria-label"),
                ("data-i18n-title", "title"),
                ("data-i18n-ph", "placeholder"),
            ] {
                let Some(key) = attr_of(tag, marker) else {
                    continue;
                };
                let expected = html_escaped(&companion_core::i18n::t(key, lang));
                assert_eq!(
                    attr_of(tag, attribute),
                    Some(expected.as_str()),
                    "{marker}=\"{key}\" must render its {lang:?} text in {attribute}: <{tag}>"
                );
                checked += 1;
            }
        }
        assert!(
            checked >= 12,
            "the column carries many marked attributes, found {checked}"
        );
    }
}

/// A refetch that is still running while the user searches: the container
/// was painted with the loading card at the fetch start, and the search edit
/// paints it again from the list it still holds (the previous selection's).
#[test]
fn ssr_a_search_during_a_refetch_draws_the_held_list_not_the_loading_card() {
    for (search_edited, want_table) in [(false, false), (true, true)] {
        let html = render(move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            use_hook({
                let state = state.clone();
                move || {
                    load_tier_fixture(&state, "SR");
                    // ARAM is requested and its answer is held back.
                    let mut tier = state.data.champs.tier;
                    let mut tier = tier.write();
                    assert!(matches!(
                        tier.request("ARAM", false, MetaStart::Loaded),
                        TierRequest::Fetch { .. }
                    ));
                    if search_edited {
                        tier.search_edited();
                    }
                    let mut search = state.data.champs.tier_search;
                    search.set("ahri".to_owned());
                }
            });
            rsx! { ChampsTab {} }
        });
        let loading = html.contains("state-card--loading") && html.contains("tiers.loading");
        assert_eq!(
            !loading, want_table,
            "search_edited = {search_edited}: {html}"
        );
        if want_table {
            assert_eq!(count(&html, r#"class="tier-table-row""#), 1, "{html}");
            assert!(html.contains("Ahri"));
        }
    }
}

/// The meta and the tier fetch are one attempt, and each attempt holds its own
/// meta half: an attempt that started on a failed meta shows the error card
/// although the fetch is still loading, while a meta that fails later (a
/// locale reload) leaves an attempt that found the catalog loaded loading.
#[test]
fn ssr_a_failed_meta_shows_the_error_card_while_the_fetch_is_still_out() {
    // (the meta half at the start, the meta now, whether the card is the error)
    let cases = [
        (MetaStart::Loaded, None, false),
        (MetaStart::Loaded, Some("reload failed"), false),
        (MetaStart::Chain(1), None, false),
        (
            MetaStart::Failed("CDN down".to_owned()),
            Some("CDN down"),
            true,
        ),
    ];
    for (start, meta_error, want_error) in cases {
        let case = format!("{start:?} / {meta_error:?}");
        let html = render({
            let start = start.clone();
            move || {
                let start = start.clone();
                let state = use_hook(AppState::new);
                use_context_provider(|| state.clone());
                use_hook({
                    let state = state.clone();
                    move || {
                        seed_meta(&state);
                        if let Some(error) = meta_error {
                            let mut data = state.data.static_data.state;
                            data.write().meta = CatalogState::Error(error.to_owned());
                        }
                        // The fetch is requested and its answer is held back.
                        let mut tier = state.data.champs.tier;
                        assert!(matches!(
                            tier.write().request("SR", false, start),
                            TierRequest::Fetch { .. }
                        ));
                    }
                });
                rsx! { ChampsTab {} }
            }
        });
        // The container, without the hub that follows it.
        let container = tier_container(&html);
        let error = container.contains("state-card--error") && container.contains("tiers.failed");
        let loading = container.contains("state-card--loading");
        assert_eq!(error, want_error, "{case}: {html}");
        assert_eq!(loading, !want_error, "{case}: {html}");
    }
}

/// A finished list draws its names from the catalog in use, and a later meta
/// load (a language switch) leaves that catalog in place while it runs and
/// after it failed, like `LolData.champs` (ui/shared.js:480-500, 590-625): no
/// loading card, no error card, the names stay.
#[test]
fn ssr_a_finished_list_keeps_its_names_while_the_meta_reloads_and_after_it_failed() {
    for failed in [false, true] {
        let html = render(move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            use_hook({
                let state = state.clone();
                move || {
                    load_tier_fixture(&state, "SR");
                    // The language switch reloads the meta, and that load fails.
                    let mut data = state.data.static_data.state;
                    data.write().manifest_told(
                        companion_core::item_status::ManifestNews {
                            version: Some(VERSION.to_owned()),
                            stale: false,
                            recheck_after_ms: Some(21_600_000),
                            previous: None,
                        },
                        0,
                    );
                    let chain = data
                        .write()
                        .start("de_DE", 0)
                        .meta
                        .began()
                        .expect("a meta load of its own");
                    if failed {
                        data.write()
                            .apply_meta(chain, Err("CDN down".to_owned()), 0);
                    }
                }
            });
            rsx! { ChampsTab {} }
        });
        let container = tier_container(&html);
        assert!(
            !container.contains("state-card"),
            "failed = {failed}: no loading or error card over a finished list: {container}"
        );
        assert!(
            count(container, r#"class="tier-table-row""#) > 0 && container.contains("Ahri"),
            "failed = {failed}: the rows keep their names: {container}"
        );
    }
}

#[test]
fn ssr_renders_the_whole_tab_from_a_seeded_state() {
    let html = render(|| {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook({
            let state = state.clone();
            move || {
                // The tier list of the ranked fixture, loaded and applied.
                load_tier_fixture(&state, "SR:ALL:emerald:GLOBAL");
                // Favorites and the last pick feed the quick pick.
                let mut prefs = state.prefs();
                let mut prefs = prefs.write();
                let _ = prefs.set_item(PrefKeys::FAV_CHAMPS_V1, "[222]");
                let _ = prefs.set_item(PrefKeys::LAST_CHAMP_V1, r#"{"id":103,"name":"Ahri"}"#);
            }
        });
        rsx! { ChampsTab {} }
    });
    // Quick pick: the favorite first, then the last pick; the panel shows.
    assert!(!html.contains(r#"id="quick-pick" hidden"#), "{html}");
    assert_eq!(count(&html, r#"class="qp-tile""#), 2);
    // Favorites first: the starred tile (Jinx) comes before the last pick.
    let mut names = html.split(r#"class="qp-tile-name">"#).skip(1);
    assert!(names.next().is_some_and(|s| s.starts_with("Jinx<")));
    assert!(names.next().is_some_and(|s| s.starts_with("Ahri<")));
    assert_eq!(count(&html, r#"class="qp-star on""#), 1);
    // The tier table of the fixture with its source line (patch, region, rank).
    assert_eq!(
        count(&html, r#"class="tier-table-row""#),
        4,
        "Syndra, Viktor, Ahri and Amumu are known, id 2 is not in the seeded meta: {html}"
    );
    assert!(html.contains("16.17 · GLOBAL · emerald"));
    assert!(html.contains(">52.1%<"), "{html}");
    // A rate the provider leaves null (Syndra's pick rate, both of Amumu's)
    // draws the dash instead of a number.
    assert_eq!(count(&html, r#"data-column="pickRate">–</td>"#), 2);
    assert_eq!(count(&html, r#"data-column="winRate">–</td>"#), 1);
    assert!(html.contains("Summoner&#39;s Rift · Mid") || html.contains("Summoner's Rift · Mid"));
    // The tab does not draw the stale marker for a fresh list.
    assert!(!html.contains("Stale"));
}

/// feature-regressions.test.mjs "Neue UI-Texte sind in allen regulaeren
/// Sprachen vorhanden", for the keys of this tab: the champions column and the
/// Mayhem hub read their texts from the embedded catalog, so every one of them
/// has a text in all four regular languages instead of falling back to its key.
#[test]
fn every_text_key_of_the_champs_tab_exists_in_the_four_languages() {
    // The raw catalog, not `t()`: the lookup falls back to English, so a
    // missing de/es/ko text would pass through it unnoticed.
    let catalog = translation_catalog();
    for key in [
        "champions.customize",
        "champions.detailNav",
        "champions.search",
        "champions.tier.all",
        "champions.tierLabel",
        "champions.view.build",
        "champions.view.matchups",
        "champions.view.overview",
        "champions.view.runes",
        "champions.view.trends",
        "champions.view.variants",
        "mayhem.augment",
        "mayhem.champ.failed",
        "mayhem.champ.loading",
        "mayhem.champ.note",
        "mayhem.champ.unavailable",
        "mayhem.champClear",
        "mayhem.champPlaceholder",
        "mayhem.closeDetails",
        "mayhem.description",
        "mayhem.detailsNoStats",
        "mayhem.detailsTitle",
        "mayhem.empty",
        "mayhem.hint",
        "mayhem.live.champTiers",
        "mayhem.live.champTiersTitle",
        "mayhem.mode.aram",
        "mayhem.scope.champion",
        "mayhem.scope.general",
        "mayhem.search",
        "mayhem.status.empty",
        "mayhem.status.error",
        "mayhem.status.loading",
        "mayhem.status.partial",
        "mayhem.status.ready",
        "mayhem.tier",
        "mayhem.title",
        "mayhem.topChampions",
    ] {
        for lang in ["en", "de", "es", "ko"] {
            let text = catalog[key][lang].as_str().unwrap_or_default().trim();
            assert!(!text.is_empty(), "{key}:{lang} has no text of its own");
        }
    }
}

/// The embedded translation catalog as shipped: the per-language check reads
/// the raw entries, because the lookup falls back to English.
fn translation_catalog() -> serde_json::Value {
    serde_json::from_str(include_str!("../../companion-core/assets/i18n.json"))
        .expect("the embedded catalog parses")
}

/// feature-regressions.test.mjs "Neue UI-Texte sind in allen regulaeren
/// Sprachen vorhanden": the central list of the case — the window chrome,
/// the profile, the live tab, the builds, the trends, the modes and the
/// settings surfaces — has a text of its own in all four regular languages,
/// and no `focus` key survives the old focus-mode rework.
#[test]
fn every_new_ui_text_of_the_central_list_exists_in_the_four_languages() {
    let catalog = translation_catalog();
    for key in [
        "window.minimize",
        "window.maximize",
        "window.restore",
        "window.close",
        "profile.tabs.label",
        "profile.tabs.overview",
        "profile.tabs.pool",
        "profile.tabs.lp",
        "profile.side.statsTitle",
        "profile.side.statsLoading",
        "profile.side.lpTitle",
        "profile.lp.viewFull",
        "profile.lp.empty",
        "profile.lp.current",
        "live.variants",
        "build.profile.ap",
        "build.profile.ad",
        "build.profile.crit",
        "build.profile.attackspeed",
        "build.profile.tank",
        "build.profile.sustain",
        "build.profile.pen",
        "build.profile.haste",
        "build.fallbackAram",
        "live.bestAugments",
        "live.compTitle",
        "comp.noAp",
        "comp.noAd",
        "comp.noFrontline",
        "builds.probuildsTitle",
        "builds.proImport",
        "builds.proEmpty",
        "profile.side.queues",
        "profile.side.recentN",
        "profile.side.champPerf",
        "profile.side.playedWith",
        "profile.showMore",
        "profile.showLess",
        "rec.probuildsExpand",
        "rec.probuildsCollapse",
        "profile.pool.empty",
        "profile.dpm",
        "profile.gpm",
        "profile.csmin",
        "badge.mvp",
        "badge.csMaster",
        "badge.goodDamage",
        "badge.cashMoney",
        "settings.subtab.overlay",
        "settings.subtab.appear",
        "settings.subtab.app",
        "settings.preflight",
        "settings.loadscreenHint",
        "settings.hotkeys.heading",
        "settings.hotkeys.hint",
        "settings.hotkeys.previous",
        "settings.hotkeys.next",
        "settings.hotkeys.unassigned",
        "settings.hotkeys.saved",
        "settings.hotkeys.conflict",
        "settings.hotkeys.noTarget",
        "settings.hotkeys.targetChanged",
        "champions.detailNav",
        "champions.view.overview",
        "champions.view.build",
        "champions.view.runes",
        "champions.view.matchups",
        "champions.view.trends",
        "trends.winRate",
        "trends.pickRate",
        "trends.banRate",
        "trends.byGameLength",
        "trends.championAverage",
        "trends.patch",
        "trends.autoContext",
        "trends.loading",
        "trends.failed",
        "trends.invalid",
        "trends.retry",
        "trends.empty",
        "trends.notRanked",
        "trends.rankImproved",
        "trends.rankDeclined",
        "trends.rankUnchanged",
        "profile.perf.title",
        "mode.rift",
        "mode.riftShort",
        "mode.alt",
        "mode.aram",
        "mode.mayhem",
        "mode.arena",
        "mode.classic",
        "mode.classicComingSoon",
        "patch.label",
        "banner.phase.ChampSelect",
        "settings.overlay.modules",
        "settings.overlay.diagram.chain",
        "settings.overlay.diagram.example",
        "settings.gameConfig",
        "profile.recent.title",
        "profile.recent.open",
        "profile.recent.cached",
        "profile.recent.noSnapshot",
        "profile.recent.forget",
        "profile.recent.forgetNamed",
        "profile.cache.offline",
        "profile.cache.updated",
        "profile.cache.unknownAge",
        "tiers.loading",
        "tiers.failed",
        "tiers.roleUnavailable",
        "mayhem.status.loading",
        "mayhem.status.ready",
        "mayhem.status.partial",
        "mayhem.status.error",
        "mayhem.description",
        "mayhem.topChampions",
        "mayhem.closeDetails",
        "rec.itemTierGroup",
    ] {
        for lang in ["en", "de", "es", "ko"] {
            let text = catalog[key][lang].as_str().unwrap_or_default().trim();
            assert!(!text.is_empty(), "{key}:{lang} has no text of its own");
        }
    }
    let focused: Vec<&str> = catalog
        .as_object()
        .expect("the catalog holds entries")
        .keys()
        .map(String::as_str)
        .filter(|key| key.to_lowercase().contains("focus"))
        .collect();
    assert!(focused.is_empty(), "focus keys survive: {focused:?}");
}

fn arena_pick(id: u64, name: &str, tier: &str, pick_rate: f64) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "name": name,
        "tier": tier,
        "pickRate": pick_rate,
        "icon": format!("https://blitz-cdn.blitz.gg/blitz/lol/item/{id}.webp"),
    })
}

/// The skill view of a Q > W > E order: the level row over the four ability
/// rows, each cell carrying the letter where the level takes it.
fn arena_skills() -> companion_core::rec_model::SkillsView {
    use companion_core::rec_model::{Img, SkillGridRow, SkillHead, SkillsView};
    let order = [
        "Q", "W", "E", "Q", "Q", "R", "Q", "Q", "W", "W", "R", "W", "W", "E", "E", "R", "E", "E",
    ];
    let mut rows = vec![SkillGridRow {
        head: Some(Img::new(
            Some(icon_url("Caitlyn")),
            Some("g-head champ"),
            Some("Caitlyn"),
        )),
        key: None,
        cells: (1..=18).map(|level| level.to_string()).collect(),
        taken: vec![false; 18],
    }];
    for key in ["Q", "W", "E", "R"] {
        let taken: Vec<bool> = order.iter().map(|skill| *skill == key).collect();
        rows.push(SkillGridRow {
            head: Some(Img::new(
                Some(format!(
                    "https://ddragon.leagueoflegends.com/cdn/{VERSION}/img/spell/Caitlyn{key}.png"
                )),
                Some("g-head"),
                Some(key),
            )),
            key: Some(key.to_owned()),
            cells: taken
                .iter()
                .map(|on| if *on { key.to_owned() } else { String::new() })
                .collect(),
            taken,
        });
    }
    SkillsView {
        head: SkillHead {
            chip: None,
            expl: String::new(),
        },
        prio_aria: String::new(),
        prio: Vec::new(),
        grid_aria: "Skill order".to_owned(),
        rows,
    }
}

fn arena_groups_html(builds: bool, show_completed: bool, lang: Lang) -> String {
    use companion_app::champs::detail::arena::ArenaGroups;
    let data = serde_json::json!({
        "prismatics": [
            arena_pick(443069, "Hamstringer", "A", 0.293),
            // Out of contract: the tier is unknown, so the row is left out.
            arena_pick(443060, "Sword of the Divine", "Z", 0.167),
        ],
        "common": [arena_pick(223031, "Infinity Edge", "B", 0.726)],
        "starting": [arena_pick(223006, "Berserker's Greaves", "D", 0.53)],
        "augments": [{
            "id": 225, "name": "Dual Wield", "tier": "S", "pickRate": 0.263,
            "icon": "https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/dualwield_large.webp",
        }],
    });
    render(move || {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        rsx! {
            ArenaGroups {
                data: data.clone(),
                skills: Some(arena_skills()),
                show_completed,
                show_starting: true,
                show_skills: true,
                builds,
                lang,
            }
        }
    })
}

/// The Arena groups of the reference: four pick groups with the tier shield,
/// the one-decimal pick rate and the PR label, and the 18-level skill grid
/// with the letter in the taken cells. The Builds host owns the hide buttons
/// and the `#rec-skills` anchor; the live host paints the same groups without
/// them, so the two mounted tabs never share an id.
#[test]
fn ssr_renders_the_arena_groups_and_the_skill_grid() {
    let builds = arena_groups_html(true, true, Lang::En);
    for group in ["prismatics", "common", "starting", "augments", "skills"] {
        assert_eq!(
            count(&builds, &format!(r#"data-arena-group="{group}""#)),
            1,
            "{group}"
        );
    }
    assert!(
        !builds.contains(r#"data-id="443060""#),
        "an out-of-contract row was painted"
    );
    let pick = builds
        .split(r#"<li class="arena-pick""#)
        .find(|chunk| chunk.contains(r#"data-id="443069""#))
        .expect("Hamstringer is painted");
    assert_eq!(attr_of(pick, "data-tier"), Some("A"));
    assert!(pick.contains(r#"<b class="arena-shield" aria-hidden="true">A</b>"#));
    assert!(pick.contains(r#"<span class="arena-rate">29.3%</span>"#));
    assert!(pick.contains(">PR</abbr>"));
    assert!(builds.contains(r#"<span class="arena-rate">72.6%</span>"#));
    assert!(builds.contains("dualwield_large.webp"));
    assert_eq!(count(&builds, r#"class="card-hide-btn""#), 4);

    assert_eq!(count(&builds, r#"id="rec-skills""#), 1);
    assert_eq!(count(&builds, r#"<th scope="col">"#), 18);
    assert_eq!(count(&builds, r#"class="arena-skill-icon""#), 5);
    for (key, levels) in [("Q", 5), ("W", 5), ("E", 5), ("R", 3)] {
        let row = builds
            .split("<tr ")
            .find(|chunk| chunk.starts_with(&format!(r#"data-key="{key}""#)))
            .unwrap_or_else(|| panic!("row {key}"));
        assert_eq!(
            count(row, &format!(r#"<td class="on">{key}</td>"#)),
            levels,
            "{key}"
        );
        assert_eq!(count(row, "<td"), 18, "{key}");
    }

    let live = arena_groups_html(false, true, Lang::En);
    assert_eq!(count(&live, r#"data-arena-group="#), 5);
    assert!(!live.contains("card-hide-btn"));
    assert!(!live.contains(r#"id="rec-skills""#));
    assert!(!live.contains("data-elem"));

    let hidden = arena_groups_html(true, false, Lang::En);
    assert!(!hidden.contains(r#"data-arena-group="prismatics""#));
    assert!(!hidden.contains(r#"data-arena-group="common""#));
    assert!(hidden.contains(r#"data-arena-group="augments""#));

    for lang in [Lang::De, Lang::Es, Lang::Ko] {
        let html = dom_lines::decode(&arena_groups_html(false, true, lang));
        for key in [
            "rec.arena.prismatics",
            "rec.arena.common",
            "rec.arena.starting",
            "rec.arena.augments",
            "rec.skills",
            "rec.arena.pr",
        ] {
            let text = companion_core::i18n::t(key, lang);
            assert!(html.contains(text.as_ref()), "{key} in {lang:?}: {html}");
        }
    }
}
