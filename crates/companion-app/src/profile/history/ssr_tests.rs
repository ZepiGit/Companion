//! SSR oracle of the match history: the DOM the old UI builds (ids, classes,
//! roles, ARIA, the order of chart, recap and list, the columns of a row, the
//! detail panel with its rune board, skill grid, gold curve and teams) for the
//! states the history can be in. The expectations come from
//! ui/profile-view.js and tests/preview/profile-v2-contract.spec.js; the
//! numbers behind each element are pinned by the golden tests of
//! `companion_core::profile_history`, and the interactions (open a row, expand
//! a player, wheel and keyboard) run in tests/preview/next/history.spec.js.

use std::rc::Rc;

use companion_core::assets_url::{Assets, StaticMeta};
use companion_core::prefs::PrefStore;
use companion_core::profile_history::data::{HistoryRow, MatchDetail, Timeline, V5Timeline};
use companion_core::profile_history::field::Field;
use companion_core::profile_history::source::{HistoryNote, HistorySource};
use companion_core::rune_trees::parse_rune_trees;
use companion_ipc::ProfilePayload;
use dioxus::prelude::*;
use serde_json::{json, Value};

use super::detail::MatchDetailPanel;
use super::state::{HistoryBody, HistoryState, PanelLoad, PanelSlot};
use super::{HistoryView, MatchesSection};
use crate::builds::Shared;
use crate::profile::state::{ProfileState, ProfileView};
use crate::profile::test_support::{count, history_golden_case, position, render};
use crate::profile::{AssetsMemo, ProfilePanel};
use crate::state::AppState;
use companion_core::i18n::Lang;

/// One recorded fixture or catalog of the golden file.
fn golden(id: &str) -> Value {
    history_golden_case(id)["result"].clone()
}

/// One table of the recorded catalog as typed entries.
fn catalog_entries<T>(
    catalog: &Value,
    key: &str,
    read: fn(Value) -> serde_json::Result<T>,
) -> Option<std::collections::BTreeMap<i64, T>> {
    Some(
        catalog[key]
            .as_object()
            .expect("a table")
            .iter()
            .map(|(id, row)| {
                (
                    id.parse().expect("an id"),
                    read(row.clone()).expect("a catalog entry"),
                )
            })
            .collect(),
    )
}

/// The icon catalog the recorded JS used.
fn assets() -> Assets {
    let catalog = golden("catalog");
    let version = catalog["version"].as_str().expect("a version").to_owned();
    Assets {
        version: Some(version.clone()),
        item_version: Some(version.clone()),
        meta_version: Some(version),
        items: catalog_entries(&catalog, "items", serde_json::from_value),
        champs: catalog_entries(&catalog, "champs", serde_json::from_value),
        runes: catalog_entries(&catalog, "runes", serde_json::from_value),
        spells: catalog_entries(&catalog, "spells", serde_json::from_value),
        rune_trees: parse_rune_trees(catalog.get("runeTrees")),
    }
}

type Seed = Rc<dyn Fn(&mut HistoryState, &mut ProfileState, &mut PrefStore)>;

/// Renders `body` inside an app whose history, tab state and storage the seed
/// prepared; `body` sees the icon catalog the way the profile tab provides it.
fn render_in_app(seed: Seed, body: impl Fn() -> Element + Clone + 'static) -> String {
    render_in_app_over(assets(), seed, body)
}

/// `render_in_app` over a catalog of the test's choosing.
fn render_in_app_over(
    catalog: Assets,
    seed: Seed,
    body: impl Fn() -> Element + Clone + 'static,
) -> String {
    render(move || {
        let seed = seed.clone();
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        let catalog = catalog.clone();
        let memo: AssetsMemo = use_memo(move || Shared(Rc::new(catalog.clone())));
        use_context_provider(|| memo);
        use_hook(|| {
            let (mut history, mut profile, mut prefs) =
                (state.profile.history, state.profile.state, state.prefs());
            seed(
                &mut history.write(),
                &mut profile.write(),
                &mut prefs.write(),
            );
        });
        body()
    })
}

fn rows_of(value: &Value) -> Vec<HistoryRow> {
    HistoryRow::from_values(value.as_array().expect("rows"))
}

/// A history whose body shows `rows` from `source`.
fn shown(rows: Vec<HistoryRow>, source: HistorySource) -> Seed {
    Rc::new(move |history, _, _| {
        history.begin_host(Vec::new());
        history.note = HistoryNote::after_fill(rows.len(), source);
        history.body = HistoryBody::Matches {
            rows: rows.clone(),
            source,
        };
    })
}

fn view() -> impl Fn() -> Element + Clone + 'static {
    || rsx! { HistoryView { lang: Lang::En } }
}

#[test]
fn the_bar_keeps_the_old_ids_and_offers_the_backfill_only_with_a_key() {
    let html = render_in_app(
        shown(rows_of(&golden("fixture-matches")), HistorySource::Live),
        view(),
    );
    assert!(
        html.contains(r#"id="profile-history""#) && html.contains(r#"class="profile-history""#)
    );
    assert!(
        html.contains(r#"<label class="history-filter-label" for="history-queue">"#),
        "{html}"
    );
    assert!(html.contains(r#"id="history-queue""#) && html.contains(r#"class="history-queue""#));
    for (value, label) in [
        ("", "All queues"),
        ("420", "Ranked Solo/Duo"),
        ("440", "Ranked Flex"),
        ("450", "ARAM"),
        ("1700", "Arena"),
    ] {
        assert!(
            html.contains(&format!(r#"value="{value}""#)),
            "option {value}: {html}"
        );
        assert!(
            html.contains(&format!(">{label}</option>")),
            "label {label}: {html}"
        );
    }
    assert!(
        html.contains(r#"value="" selected=true"#),
        "all queues is chosen first"
    );
    assert_eq!(
        count(&html, r#"class="history-sync""#),
        1,
        "the sync button only"
    );
    assert!(html.contains(r#"id="history-note""#) && html.contains(r#"aria-live="polite""#));
    assert!(!html.contains("history-riot-backfill"));

    let with_key: Seed = Rc::new(|history, _, prefs| {
        history.begin_host(Vec::new());
        history.body = HistoryBody::Empty;
        prefs.set_item("riotApiKey_v1", "RGAPI-secret");
        prefs.set_item("recRegion_v1", "EUW");
    });
    let html = render_in_app(with_key, view());
    assert_eq!(count(&html, r#"class="history-sync""#), 2, "{html}");
    assert!(html.contains(r#"id="history-riot-backfill""#));
    assert!(!html.contains("RGAPI"), "the key is never rendered");

    for (key, region) in [("", "EUW"), ("RGAPI-secret", "GLOBAL"), ("   ", "EUW")] {
        let seed: Seed = Rc::new(move |history, _, prefs| {
            history.begin_host(Vec::new());
            prefs.set_item("riotApiKey_v1", key);
            prefs.set_item("recRegion_v1", region);
        });
        assert!(
            !render_in_app(seed, view()).contains("history-riot-backfill"),
            "no backfill for key {key:?} in {region}"
        );
    }
}

#[test]
fn the_chosen_queue_is_selected_and_a_busy_button_says_so() {
    let seed: Seed = Rc::new(|history, _, _| {
        history.begin_host(Vec::new());
        history.queue_id = Some(450);
        history.begin_run(super::state::SyncKind::Lcu, 1);
    });
    let html = render_in_app(seed, view());
    assert!(html.contains(r#"value="450" selected"#), "{html}");
    assert!(!html.contains(r#"value="" selected"#));
    assert!(
        html.contains(r#"class="history-sync" type="button" disabled"#) && html.contains("Syncing"),
        "{html}"
    );
}

#[test]
fn the_note_names_where_the_numbers_come_from() {
    let stored = render_in_app(
        shown(rows_of(&golden("fixture-matches")), HistorySource::Stored),
        view(),
    );
    assert!(stored.contains(">8 games stored locally<"), "{stored}");
    let live = render_in_app(
        shown(rows_of(&golden("fixture-matches")), HistorySource::Live),
        view(),
    );
    assert!(
        live.contains(">Live from client \u{2014} not synced yet<"),
        "{live}"
    );
}

#[test]
fn a_new_host_is_empty_and_nothing_anywhere_shows_the_empty_state() {
    let pending = render_in_app(
        Rc::new(|history, _, _| {
            history.begin_host(Vec::new());
        }),
        view(),
    );
    let body = position(&pending, r#"class="history-body""#);
    assert!(
        pending[body..].starts_with(r#"class="history-body"></div>"#),
        "{}",
        &pending[body..]
    );
    let empty = render_in_app(
        Rc::new(|history, _, _| {
            history.begin_host(Vec::new());
            history.body = HistoryBody::Empty;
        }),
        view(),
    );
    assert!(
        empty.contains("state-card--nodata")
            && empty.contains(">No games found \u{2014} pick another queue or sync again.<"),
        "{empty}"
    );
    assert_eq!(count(&empty, "match-row"), 0);
}

#[test]
fn the_body_holds_chart_recap_and_list_in_the_old_order() {
    let html = render_in_app(
        shown(rows_of(&golden("fixture-matches")), HistorySource::Live),
        view(),
    );
    let chart = position(&html, r#"class="profile-chart-wrap""#);
    let recap = position(&html, r#"class="profile-recap""#);
    let list = position(&html, r#"class="profile-matches match-list""#);
    assert!(chart < recap && recap < list, "{html}");
    // The list is a focusable region that scrolls on its own.
    assert!(
        html.contains(
            r#"class="profile-matches match-list" tabindex="0" role="region" aria-label="#
        ),
        "{html}"
    );
    assert_eq!(count(&html, "match-entry"), 8);
    // profile-v2-contract.spec.js: eight expandable rows.
    assert_eq!(
        count(&html, "match-row win expandable") + count(&html, "match-row loss expandable"),
        8,
        "{html}"
    );
    assert_eq!(count(&html, r#"role="button""#), 8);
    assert_eq!(count(&html, r#"aria-expanded="false""#), 8);
    assert_eq!(
        count(&html, r#"tabindex="0""#),
        9,
        "eight rows and the list region"
    );
    assert_eq!(
        count(&html, "match-detail"),
        0,
        "no panel before the first open"
    );
    assert_eq!(
        count(&html, "aria-controls"),
        0,
        "the row names its panel once it exists"
    );
}

#[test]
fn a_row_lays_out_its_columns_in_the_order_of_the_grid() {
    let html = render_in_app(
        shown(
            rows_of(&golden("fixture-matches"))[1..2].to_vec(),
            HistorySource::Live,
        ),
        view(),
    );
    let order = [
        "match-champbox",
        "match-meta",
        "match-build",
        "match-stats",
        "match-kdabox",
    ];
    let positions: Vec<usize> = order
        .iter()
        .map(|class| position(&html, &format!(r#"class="{class}""#)))
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "{positions:?}"
    );
    // The caret goes inside the KDA track (the last grid track).
    let caret = position(&html, r#"class="match-caret""#);
    assert!(caret > positions[4], "the caret sits inside .match-kdabox");
    for hook in [
        "match-champ",
        "match-level",
        "match-queue",
        "match-result",
        "match-time",
        "match-lane",
        "match-runes",
        "match-rune-key",
        "match-rune-minis",
        "match-spells",
        "match-items",
        "match-stat",
        "match-dpm",
        "match-gpm",
        "match-kda",
        "kda-k",
        "kda-d",
        "kda-a",
        "match-ratio",
        "match-chevron",
    ] {
        // A whole class token, not a substring: `match-champ` must not pass
        // on the `match-champbox` container alone.
        assert!(
            html.contains(&format!(r#"class="{hook}""#))
                || html.contains(&format!(r#"class="{hook} "#))
                || html.contains(&format!(r#" {hook}""#)),
            "missing {hook}: {html}"
        );
    }
    assert!(
        html.contains(">Ranked Solo/Duo<")
            && (html.contains(">Victory<") || html.contains(">Defeat<")),
        "{html}"
    );
}

#[test]
fn a_row_without_a_game_id_is_display_only() {
    let mut rows = rows_of(&golden("fixture-matches"));
    rows[0].game_id = Field::Missing;
    let html = render_in_app(shown(rows[..1].to_vec(), HistorySource::Live), view());
    assert_eq!(count(&html, "match-row"), 1);
    assert!(
        !html.contains("expandable")
            && !html.contains(r#"role="button""#)
            && !html.contains("match-caret"),
        "{html}"
    );
}

#[test]
fn the_chart_has_the_old_dom_and_one_line_per_series() {
    let html = render_in_app(
        shown(rows_of(&golden("fixture-matches")), HistorySource::Live),
        view(),
    );
    assert!(html.contains(r#"class="perf-block""#));
    assert_eq!(count(&html, "perf-legend-item"), 2, "damage and KDA");
    assert!(html.contains("perf-swatch dmg") && html.contains("perf-swatch kda"));
    assert_eq!(
        count(&html, r#"class="perf-ax left""#) + count(&html, r#"class="perf-ax right""#),
        2
    );
    assert!(
        html.contains(r#"class="perf-svg""#) && html.contains("0 0 600 92"),
        "{html}"
    );
    assert_eq!(
        count(&html, "data-series=\"damage\""),
        9,
        "eight dots and the line"
    );
    assert_eq!(count(&html, "data-series=\"kda\""), 9);
    assert!(html.contains(r#"class="perf-labels""#));
}

#[test]
fn the_recap_describes_the_selection_the_list_shows() {
    // The stored history has three games; the client window of the profile has
    // eight. The recap, like the list, follows the stored selection.
    let own: ProfilePayload = serde_json::from_value(json!({
        "puuid": "preview-own-puuid", "gameName": "Zeptarus", "tagLine": "EUW",
        "matches": golden("fixture-matches"),
    }))
    .expect("a profile");
    let stored = rows_of(&golden("fixture-matches"))[..3].to_vec();
    let seed: Seed = Rc::new(move |history, profile, _| {
        history.begin_host(HistoryRow::from_values(own.match_values()));
        history.note = HistoryNote::Stored(3);
        history.body = HistoryBody::Matches {
            rows: stored.clone(),
            source: HistorySource::Stored,
        };
        profile.view = ProfileView::Own;
        profile.show_profile(own.clone(), false, false);
    });
    let html = render_in_app(seed, view());
    assert_eq!(
        count(&html, "match-entry"),
        3,
        "the list shows the stored games"
    );
    assert!(html.contains(">Last 3 games<"), "{html}");
    assert!(
        !html.contains("Last 8 games"),
        "the recap does not name the client window"
    );
}

/// The own profile the detail panels are seeded over.
fn preview_own() -> ProfilePayload {
    serde_json::from_value(json!({
        "puuid": "preview-own-puuid", "gameName": "Zeptarus", "tagLine": "EUW",
    }))
    .expect("a profile")
}

/// A detail panel in the state `load` puts it in.
fn panel(load: PanelLoad) -> String {
    panel_over(assets(), load)
}

/// `panel` over a catalog of the test's choosing.
fn panel_over(catalog: Assets, load: PanelLoad) -> String {
    let rows = rows_of(&golden("fixture-matches"));
    let row = rows[1].clone();
    let own = preview_own();
    let seed: Seed = Rc::new(move |history, profile, _| {
        history.panels.insert(
            9_000_001,
            PanelSlot {
                request: 1,
                load: load.clone(),
            },
        );
        profile.view = ProfileView::Own;
        profile.show_profile(own.clone(), false, false);
        // The timelines of the same game: the skill grid and the gold curve.
        let Some(request) = history.begin_timeline(9_000_001) else {
            unreachable!("a new game is fetched")
        };
        let mut timeline = golden("fixture-timeline");
        timeline
            .as_object_mut()
            .expect("an object")
            .remove("gameId");
        history.finish_timeline(
            9_000_001,
            request,
            Ok(Some(
                serde_json::from_value::<Timeline>(timeline).expect("a timeline"),
            )),
        );
        let Some(request) = history.begin_timeline_v5(9_000_001) else {
            unreachable!("a new game is fetched")
        };
        history.finish_timeline_v5(
            9_000_001,
            request,
            Ok(Some(
                serde_json::from_value::<V5Timeline>(golden("fixture-timeline-v5"))
                    .expect("a timeline"),
            )),
        );
    });
    render_in_app_over(catalog, seed, move || {
        let row = row.clone();
        rsx! { MatchDetailPanel { row, game_id: 9_000_001, hidden: false, lang: Lang::En } }
    })
}

fn detail() -> PanelLoad {
    PanelLoad::Ready(Rc::new(
        serde_json::from_value::<MatchDetail>(golden("fixture-detail")).expect("a detail"),
    ))
}

#[test]
fn the_detail_panel_says_what_it_is_waiting_for() {
    let loading = panel(PanelLoad::Loading);
    assert!(
        loading.contains(r#"id="match-detail-9000001""#) && loading.contains("match-detail-note"),
        "{loading}"
    );
    assert!(loading.contains("Loading"), "{loading}");
    let unavailable = panel(PanelLoad::Unavailable);
    assert!(unavailable.contains("match-detail-note"), "{unavailable}");
    let failed = panel(PanelLoad::Failed("LCU down".to_owned()));
    assert!(
        failed.contains("state-card--error") && failed.contains(r#"role="alert""#),
        "{failed}"
    );
    assert!(
        failed.contains(r#"<details class="data-provenance">"#)
            && failed.contains(">LCU down</pre>"),
        "{failed}"
    );
    let bare = panel(PanelLoad::Ready(Rc::new(MatchDetail::default())));
    assert!(
        bare.contains("match-detail-note") && !bare.contains("md-main"),
        "{bare}"
    );
}

#[test]
fn an_opened_detail_matches_the_counts_of_the_old_contract_spec() {
    // profile-v2-contract.spec.js "match detail v2 renders board, skill panel,
    // and both teams": the same selectors, the same exact counts.
    let html = panel(detail());
    assert_eq!(count(&html, r#"class="md-rune-board""#), 1);
    assert_eq!(count(&html, "md-rune-option is-selected"), 9, "{html}");
    assert_eq!(
        count(&html, r#"class="md-rune-rowline""#),
        3,
        "the three rows of stat shards"
    );
    assert_eq!(
        count(&html, "md-shard"),
        9,
        "three options in each of the three rows"
    );
    assert_eq!(count(&html, r#"class="md-team""#), 2);
    assert_eq!(
        count(&html, "md-team-result"),
        1,
        "only the player's own team shows its result"
    );
    assert_eq!(count(&html, "md-player-icon-btn"), 10);
    assert_eq!(
        count(&html, "md-player-name-btn"),
        9,
        "ten players minus the own `You` row"
    );
    // The skill panel fills from the timeline: 18 level columns, three priority tiles.
    assert_eq!(count(&html, r#"class="lv""#), 18);
    assert_eq!(count(&html, r#"class="md-skill-prio""#), 1);
    // The gold curve: one line and one kill marker.
    assert_eq!(count(&html, r#"class="md-gold-panel""#), 1);
    let gold = &html[position(&html, r#"class="md-gold-svg""#)..];
    assert_eq!(
        count(&gold[..gold.find("</svg>").expect("an svg")], "<polyline"),
        1
    );
    assert_eq!(
        count(&gold[..gold.find("</svg>").expect("an svg")], "<circle"),
        1
    );
}

/// The catalog the app builds from the answer the real backend parser wrote
/// for a real runesReforged.json: all five trees and the complete flat index
/// (`StaticMeta::from_value`, `Assets::from_catalogs`), over the items,
/// champions and spells of the recorded catalog.
fn real_catalog() -> Assets {
    let answer: Value = serde_json::from_str(include_str!(
        "../../../../companion-ipc/tests/fixtures/static_meta_backend.json"
    ))
    .expect("the fixture is JSON");
    let meta = StaticMeta::from_value(&answer).expect("the real answer parses");
    let real = Assets::from_catalogs(None, Some(meta));
    Assets {
        rune_trees: real.rune_trees,
        runes: real.runes,
        ..assets()
    }
}

/// The class and title of every `<img>` of `html` whose class starts with one
/// of `prefixes`, in document order.
fn images_of(html: &str, prefixes: &[&str]) -> Vec<(String, String)> {
    let attr = |tag: &str, name: &str| {
        let marker = format!(" {name}=\"");
        let start = tag.find(&marker)? + marker.len();
        Some(tag[start..start + tag[start..].find('"')?].to_owned())
    };
    html.split("<img ")
        .skip(1)
        .filter_map(|rest| {
            let tag = &rest[..rest.find('>')?];
            let tag = format!(" {tag}");
            let class = attr(&tag, "class")?;
            prefixes
                .iter()
                .any(|prefix| class.starts_with(prefix))
                .then(|| (class, attr(&tag, "title").unwrap_or_default()))
        })
        .collect()
}

#[test]
fn the_real_catalog_draws_both_selectors_and_every_slot_in_the_order_of_the_document() {
    // The own participant plays Domination (keystone Dark Harvest) with
    // Precision as the secondary tree. The expectation is written by hand
    // from the real CDN document: the selector of the primary column lists
    // all five trees, the one of the secondary column the other four.
    let catalog = real_catalog();
    assert_eq!(catalog.rune_trees.as_ref().map(Vec::len), Some(5));
    let html = panel_over(catalog, detail());
    assert_eq!(count(&html, r#"class="md-rune-board""#), 1);
    assert_eq!(
        count(&html, r#"class="md-rune-rowline trees""#),
        2,
        "one tree selector per column: {html}"
    );
    assert_eq!(
        count(&html, "md-tree"),
        5 + 4,
        "five trees on the left, four on the right"
    );
    assert_eq!(
        count(&html, r#"class="md-tree on""#),
        2,
        "the player's tree is lit in each selector"
    );
    assert_eq!(
        count(&html, "md-ks"),
        3,
        "every keystone of the primary tree"
    );
    assert_eq!(
        count(&html, "md-well"),
        3 * 3 + 3 * 3,
        "three rows of three below the keystones, in both trees"
    );
    assert_eq!(
        count(&html, "md-rune-option is-selected"),
        9,
        "the same runes are lit as on the compact board"
    );
    assert_eq!(count(&html, "md-shard"), 9, "the shard rows are unchanged");

    let lit = |on: bool, class: &str| format!("{class}{}", if on { " on" } else { "" });
    let (tree, ks, well) = ("md-tree", "md-ks", "md-well");
    let expected: Vec<(String, &str)> = [
        // The primary column: all five trees, Domination lit, then its four
        // slots.
        (lit(true, tree), "Domination"),
        (lit(false, tree), "Inspiration"),
        (lit(false, tree), "Precision"),
        (lit(false, tree), "Resolve"),
        (lit(false, tree), "Sorcery"),
        (lit(false, ks), "Electrocute"),
        (lit(true, ks), "Dark Harvest"),
        (lit(false, ks), "Hail of Blades"),
        (lit(false, well), "Cheap Shot"),
        (lit(true, well), "Taste of Blood"),
        (lit(false, well), "Sudden Impact"),
        (lit(false, well), "Sixth Sense"),
        (lit(false, well), "Grisly Mementos"),
        (lit(true, well), "Deep Ward"),
        (lit(false, well), "Treasure Hunter"),
        (lit(true, well), "Relentless Hunter"),
        (lit(false, well), "Ultimate Hunter"),
        // The secondary column: the other four trees, Precision lit, and the
        // three rows of Precision after its keystone row.
        (lit(false, tree), "Inspiration"),
        (lit(true, tree), "Precision"),
        (lit(false, tree), "Resolve"),
        (lit(false, tree), "Sorcery"),
        (lit(true, well), "Absorb Life"),
        (lit(false, well), "Triumph"),
        (lit(false, well), "Presence of Mind"),
        (lit(false, well), "Legend: Alacrity"),
        (lit(false, well), "Legend: Haste"),
        (lit(false, well), "Legend: Bloodline"),
        (lit(false, well), "Coup de Grace"),
        (lit(true, well), "Cut Down"),
        (lit(false, well), "Last Stand"),
    ]
    .into_iter()
    .collect();
    let drawn = images_of(&html, &["md-tree", "md-ks", "md-well"]);
    assert_eq!(
        drawn
            .iter()
            .map(|(class, title)| (class.clone(), title.as_str()))
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn a_catalog_without_the_trees_draws_the_compact_board() {
    let mut catalog = assets();
    catalog.rune_trees = None;
    let html = panel_over(catalog, detail());
    assert_eq!(count(&html, r#"class="md-rune-board""#), 1);
    assert_eq!(count(&html, "md-rune-rowline trees"), 0, "{html}");
    assert_eq!(count(&html, "md-tree"), 0);
    assert_eq!(count(&html, "md-ks"), 1, "the chosen keystone only");
    assert_eq!(count(&html, "md-well"), 3 + 2, "the chosen runes only");
    assert_eq!(count(&html, "md-rune-option is-selected"), 9);
}

#[test]
fn the_detail_keeps_the_ids_and_roles_the_old_contract_scans() {
    let html = panel(detail());
    assert!(html.contains(r#"id="match-detail-9000001""#));
    assert_eq!(count(&html, r#"role="listitem""#), 10);
    assert_eq!(count(&html, r#"role="list""#), 2);
    assert!(
        html.contains(r#"aria-controls="md-player-detail-9000001-1""#),
        "{html}"
    );
    assert!(html.contains("You"), "the own row is named You");
    assert_eq!(count(&html, "md-player detail-part me"), 1);
    assert!(html.contains(r#"class="md-team-name mine""#));
    assert!(
        html.contains("Your team") && html.contains("Enemy team"),
        "{html}"
    );
    assert_eq!(
        count(&html, r#"class="md-player-detail""#),
        0,
        "no strip before a player opens"
    );
}

#[test]
fn a_detail_without_runes_applies_the_no_runes_class() {
    // A mode without runes (Arena, Mayhem) draws no board and tags the panel.
    let rows = rows_of(&golden("fixture-matches"));
    let mut row = rows[1].clone();
    row.queue_id = Field::Value(1700);
    row.game_mode = Field::Value("CHERRY".to_owned());
    // The detail names the mode as well and wins over the row.
    let mut arena: MatchDetail =
        serde_json::from_value(golden("fixture-detail")).expect("a detail");
    arena.queue_id = Field::Value(1700);
    arena.game_mode = Field::Value("CHERRY".to_owned());
    let seed: Seed = Rc::new(move |history, _, _| {
        history.panels.insert(
            9_000_001,
            PanelSlot {
                request: 1,
                load: PanelLoad::Ready(Rc::new(arena.clone())),
            },
        );
    });
    let html = render_in_app(seed, move || {
        let row = row.clone();
        rsx! { MatchDetailPanel { row, game_id: 9_000_001, hidden: false, lang: Lang::En } }
    });
    assert!(html.contains(r#"class="match-detail no-runes""#), "{html}");
    assert_eq!(count(&html, "md-rune-board"), 0);
    assert_eq!(
        count(&html, "state-card--nodata"),
        0,
        "no board is expected, so no missing-runes card"
    );
}

#[test]
fn a_missing_board_in_a_rune_mode_says_so() {
    let mut bare: MatchDetail = serde_json::from_value(golden("fixture-detail")).expect("a detail");
    let Field::Value(parts) = &mut bare.participants else {
        panic!("participants")
    };
    for part in parts {
        part.runes = Field::Missing;
    }
    let seed: Seed = Rc::new(move |history, profile, _| {
        history.panels.insert(
            9_000_001,
            PanelSlot {
                request: 1,
                load: PanelLoad::Ready(Rc::new(bare.clone())),
            },
        );
        profile.view = ProfileView::Own;
        profile.show_profile(preview_own(), false, false);
    });
    let row = rows_of(&golden("fixture-matches"))[1].clone();
    let html = render_in_app(seed, move || {
        let row = row.clone();
        rsx! { MatchDetailPanel { row, game_id: 9_000_001, hidden: false, lang: Lang::En } }
    });
    assert!(
        html.contains("state-card--nodata") && html.contains("md-main"),
        "{html}"
    );
    assert_eq!(count(&html, "md-rune-board"), 0);
}

/// The client's window of a foreign profile, as the page renders it.
fn foreign(count: usize) -> String {
    let base = rows_of(&golden("fixture-matches"))[0].clone();
    let matches: Vec<Value> = (0..count)
        .map(|index| {
            let mut row = serde_json::to_value(&base).expect("a row");
            row["gameId"] = json!(8_000_000 + index as i64);
            row["queueId"] = json!(420);
            row["gameMode"] = json!("CLASSIC");
            row["championId"] = json!(if index == 100 { 103 } else { 21 });
            row
        })
        .collect();
    let profile: ProfilePayload = serde_json::from_value(json!({
        "puuid": "preview-foreign", "gameName": "Nebula", "tagLine": "EUW", "matches": matches,
    }))
    .expect("a profile");
    let seed: Seed = Rc::new(move |_, state, _| {
        state.view = ProfileView::Foreign;
        state.show_profile(profile.clone(), true, false);
    });
    render_in_app(seed, || rsx! { ProfilePanel {} })
}

#[test]
fn a_foreign_profile_lists_the_clients_window_up_to_100_games() {
    // profile-v2-contract.spec.js "profile client windows include up to 100
    // games": 101 available games show 100 rows, 37 show 37.
    for (available, shown) in [(101, 100), (37, 37)] {
        let html = foreign(available);
        assert_eq!(
            count(&html, r#"class="match-entry"#),
            shown,
            "{available} games"
        );
        assert!(
            html.contains("perf-block") && html.contains("profile-recap"),
            "the chart and the recap of that window"
        );
        assert!(
            !html.contains("history-bar") && !html.contains("history-queue"),
            "no local store, no filter bar"
        );
    }
}

#[test]
fn a_foreign_profile_without_games_has_no_list() {
    let html = foreign(0);
    assert_eq!(count(&html, "match-entry"), 0);
    assert!(!html.contains("profile-matches"));
}

#[test]
fn the_list_section_is_a_plain_component() {
    let rows = rows_of(&golden("fixture-matches"));
    let html = render_in_app(Rc::new(|_, _, _| {}), move || {
        let rows = rows.clone();
        rsx! { MatchesSection { rows, lang: Lang::En } }
    });
    assert_eq!(count(&html, "match-entry"), 8);
    assert!(html.contains("profile-section-title"));
}

#[test]
fn an_opened_detail_carries_the_review_with_every_line() {
    let html = panel(detail());
    assert_eq!(count(&html, r#"class="md-review""#), 1, "{html}");
    // Rift or ARAM: kda, CS/min, gold/min, damage/min, vision/min, the three
    // team shares, skill order, gold at 10 and 15 and the death times.
    assert_eq!(count(&html, "md-review-line"), 12, "{html}");
    for label in ["Match review", "CS/min", "Kill participation", "Vision/min"] {
        assert!(html.contains(label), "{label}: {html}");
    }
}

#[test]
fn the_review_of_an_arena_game_has_no_cs_per_minute() {
    let rows = rows_of(&golden("fixture-matches"));
    let mut row = rows[1].clone();
    row.queue_id = Field::Value(1700);
    row.game_mode = Field::Value("CHERRY".to_owned());
    let mut arena: MatchDetail =
        serde_json::from_value(golden("fixture-detail")).expect("a detail");
    arena.queue_id = Field::Value(1700);
    arena.game_mode = Field::Value("CHERRY".to_owned());
    let seed: Seed = Rc::new(move |history, profile, _| {
        history.panels.insert(
            9_000_001,
            PanelSlot {
                request: 1,
                load: PanelLoad::Ready(Rc::new(arena.clone())),
            },
        );
        profile.view = ProfileView::Own;
        profile.show_profile(preview_own(), false, false);
    });
    let html = render_in_app(seed, move || {
        let row = row.clone();
        rsx! { MatchDetailPanel { row, game_id: 9_000_001, hidden: false, lang: Lang::En } }
    });
    assert_eq!(count(&html, r#"class="md-review""#), 1, "{html}");
    assert_eq!(count(&html, "md-review-line"), 11, "{html}");
    assert!(!html.contains("CS/min"), "{html}");
}
