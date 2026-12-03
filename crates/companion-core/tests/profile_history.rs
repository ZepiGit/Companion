//! Golden tests for the `profile_history` module: the match row, the
//! performance chart, the rune board and strip, the skill panel, the gold
//! curve, the teams of a detail, the history source rule, the sync notes and
//! the session caches are pinned against `tests/golden/profile_history.json`
//! (recorded from the running ui/profile-view.js and ui/main.js by
//! tools/oracle/cases/profile_history.mjs). The recorded JS answers `I18N.t`
//! with the key (and the tokens a text takes as `{token}`), and its relative
//! times in English on the pinned clock.

mod common;

use common::{assert_case, assert_json_close, load_golden};
use companion_core::assets_url::{Assets, StaticMeta};
use companion_core::profile::ProfileAccount;
use companion_core::profile_history::cache::InsertionCache;
use companion_core::profile_history::data::{
    GoldPoint, HistoryRow, MatchDetail, Participant, Timeline, V5Timeline,
};
use companion_core::profile_history::detail::{
    detail_context, find_self, panel_participant, teams, LoadoutPart, PlayerName, TeamsEnv,
};
use companion_core::profile_history::field::Field;
use companion_core::profile_history::gold::{fmt_minutes, gold_at, gold_curve};
use companion_core::profile_history::perf::perf_chart;
use companion_core::profile_history::row::{row_view, RowEnv, RowView};
use companion_core::profile_history::runes::{
    detail_strip, normalize_runes, rune_board, runes_preview, Board, BoardLine, BoardOption, Mini,
    RunesPreview, StripItem,
};
use companion_core::profile_history::skills::{full_skill_order, skill_panel};
use companion_core::profile_history::source::{
    backfill_outcome, backfill_region, select_history, stored_region, sync_outcome, HistoryNote,
    SyncAnswer, HISTORY_FILTERS, HISTORY_LIMIT,
};
use companion_core::profile_history::{Icon, SvgShape};
use companion_core::rune_trees::parse_rune_trees;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The pinned oracle clock (tools/oracle/load-ui.mjs ORACLE_NOW_MS).
const FULL_RUNES_JSON: &str = r#"{"keystone":8005,"primary":[8005,8009,9104,8014],"secondary":[8126,8137],"primaryStyle":8000,"secondaryStyle":8100,"shards":[5008,5010,5011]}"#;

const ORACLE_NOW_MS: f64 = 1_700_000_000_000.0;

fn parse<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).expect("typed argument")
}

/// Everything the cases of one op share: the recorded catalog and the
/// translator the recorded JS used.
struct Oracle {
    assets: Assets,
    templates: BTreeMap<String, String>,
    cases: Vec<common::GoldenCase>,
}

impl Oracle {
    fn load() -> Self {
        let cases = load_golden("profile_history");
        let by_id = |id: &str| {
            cases
                .iter()
                .find(|case| case.id == id)
                .unwrap_or_else(|| panic!("the golden file records `{id}`"))
                .result
                .clone()
        };
        let templates = parse(&by_id("templates"));
        let catalog = by_id("catalog");
        let version = catalog["version"].as_str().expect("a version").to_owned();
        let table = |key: &str| -> BTreeMap<i64, Value> {
            catalog[key]
                .as_object()
                .expect("a table")
                .iter()
                .map(|(id, row)| (id.parse().expect("an id"), row.clone()))
                .collect()
        };
        let assets = Assets {
            version: Some(version.clone()),
            item_version: Some(version.clone()),
            meta_version: Some(version),
            items: Some(
                table("items")
                    .into_iter()
                    .map(|(id, row)| (id, parse(&row)))
                    .collect(),
            ),
            champs: Some(
                table("champs")
                    .into_iter()
                    .map(|(id, row)| (id, parse(&row)))
                    .collect(),
            ),
            runes: Some(
                table("runes")
                    .into_iter()
                    .map(|(id, row)| (id, parse(&row)))
                    .collect(),
            ),
            spells: Some(
                table("spells")
                    .into_iter()
                    .map(|(id, row)| (id, parse(&row)))
                    .collect(),
            ),
            rune_trees: parse_rune_trees(catalog.get("runeTrees")),
        };
        Self {
            assets,
            templates,
            cases,
        }
    }

    /// `I18N.t` of the recorded JS.
    fn t(&self, key: &str) -> String {
        self.templates
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_owned())
    }

    /// The cases of one op: id and the arguments after the op name.
    fn op(&self, name: &str) -> Vec<(&str, &[Value], &Value)> {
        self.cases
            .iter()
            .filter(|case| case.args[0] == name)
            .map(|case| {
                assert_eq!(
                    case.function, "Date.__profileHistoryOracle",
                    "oracle dispatcher"
                );
                (
                    case.id.as_str(),
                    &case.args.as_array().expect("args")[1..],
                    &case.result,
                )
            })
            .collect()
    }
}

fn icon(icon: &Icon) -> Value {
    json!({ "src": icon.url, "title": icon.title })
}

fn icon_with(class: &str, icon: &Icon) -> Value {
    json!({ "cls": class, "src": icon.url, "title": icon.title })
}

fn shape(shape: &SvgShape) -> Value {
    json!({
        "tag": shape.tag,
        "attrs": shape.attrs.iter().map(|(name, value)| ((*name).to_owned(), json!(value))).collect::<Map<String, Value>>(),
    })
}

fn project_runes_preview(preview: &RunesPreview) -> Value {
    json!({
        "key": icon(&preview.keystone),
        "name": preview.name,
        "minis": preview.minis.iter().map(|mini| match mini {
            Mini::Rune { icon: rune, secondary } => icon_with(
                if *secondary { "match-rune-mini sec" } else { "match-rune-mini" },
                rune,
            ),
            Mini::Separator => json!({ "cls": "match-rune-sep" }),
            Mini::Shard(shard) => icon_with("match-rune-shard", shard),
        }).collect::<Vec<_>>(),
        "title": preview.title,
    })
}

fn project_row(view: &RowView, t: &dyn Fn(&str) -> String) -> Value {
    json!({
        "entryCls": format!("match-entry {}", view.state.class()),
        "rowCls": format!("match-row {}{}", view.state.class(), if view.expandable() { " expandable" } else { "" }),
        "champion": icon(&view.champion),
        "level": view.level,
        "queue": view.queue,
        "result": view.result,
        "time": view.time,
        "lane": view.lane,
        "badges": view.badges.iter().map(|badge| json!({ "key": badge.key, "text": badge.text })).collect::<Vec<_>>(),
        "runes": view.runes.as_ref().map(project_runes_preview),
        "spells": view.spells.iter().map(icon).collect::<Vec<_>>(),
        "items": view.items.iter().map(icon).collect::<Vec<_>>(),
        "stats": view.stats.iter().map(|stat| json!({ "cls": stat.class, "text": stat.text })).collect::<Vec<_>>(),
        "kda": view.kda,
        "ratio": view.ratio,
        "expandable": view.expandable(),
        "title": view.expandable().then(|| t("profile.detail.expand")),
        "chevron": view.expandable().then_some("caret"),
    })
}

fn row_of(value: &Value) -> HistoryRow {
    parse(value)
}

#[test]
fn match_rows_reproduce_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("row");
    assert!(
        cases.len() >= 60,
        "the row cases are recorded: {}",
        cases.len()
    );
    for (id, args, expected) in cases {
        let lang = args.get(1).and_then(Value::as_str).unwrap_or("en");
        let env = RowEnv {
            assets: &oracle.assets,
            lang,
            now_ms: ORACLE_NOW_MS,
        };
        let t = |key: &str| oracle.t(key);
        let view = row_view(&row_of(&args[0]), &env, &t);
        let actual = project_row(&view, &t);
        let expected = expected.clone();
        assert_case(id, &actual, &expected);
    }
}

#[test]
fn the_performance_chart_reproduces_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("perf");
    assert!(cases.len() >= 12, "the perf cases are recorded");
    for (id, args, expected) in cases {
        let rows: Vec<HistoryRow> = match &args[0] {
            Value::Array(values) => HistoryRow::from_values(values),
            _ => Vec::new(),
        };
        let t = |key: &str| oracle.t(key);
        let actual = perf_chart(&rows, &oracle.assets, "en", &t).map(|chart| {
            json!({
                "legend": chart.legend.iter().map(|(swatch, key)| json!({ "swatch": format!("perf-swatch {swatch}"), "text": t(key) })).collect::<Vec<_>>(),
                "note": t("profile.perf.axes"),
                "left": chart.left,
                "right": chart.right,
                "viewBox": "0 0 600 92",
                "cls": "perf-svg",
                "preserve": "none",
                "role": "img",
                "aria": format!("{}: {}", t("profile.perf.title"), t("profile.perf.axes")),
                "shapes": chart.shapes.iter().map(shape).collect::<Vec<_>>(),
                "labels": chart.labels,
            })
        });
        assert_case(id, &actual.unwrap_or(Value::Null), expected);
    }
}

#[test]
fn runes_normalize_like_the_js() {
    let oracle = Oracle::load();
    let cases = oracle.op("normalizeRunes");
    assert!(cases.len() >= 10);
    for (id, args, expected) in cases {
        let actual = normalize_runes(Some(&args[0])).map_or(Value::Null, |runes| {
            json!({
                "keystone": runes.keystone,
                "primary": runes.primary,
                "secondary": runes.secondary,
                "shards": runes.shards,
                "primaryStyle": runes.primary_style,
                "secondaryStyle": runes.secondary_style,
            })
        });
        assert_case(id, &actual, expected);
    }
}

#[test]
fn the_rune_preview_of_a_row_reproduces_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("runesPreview");
    assert!(cases.len() >= 7);
    let t = |key: &str| oracle.t(key);
    for (id, args, expected) in cases {
        let actual = runes_preview(Some(&args[0]), &oracle.assets, &t)
            .as_ref()
            .map_or(Value::Null, project_runes_preview);
        assert_case(id, &actual, expected);
    }
}

fn project_option(option: &BoardOption) -> Value {
    let class = format!("{}{}", option.class, if option.on { " on" } else { "" });
    if option.dot {
        json!({
            "cls": format!("shard-dot{}", if option.on { " on" } else { "" }),
            "src": null,
            "title": option.icon.title,
            "on": option.on,
            "mark": option.on,
        })
    } else {
        json!({
            "cls": class,
            "src": option.icon.url,
            "title": option.icon.title,
            "on": option.on,
            "mark": option.on,
        })
    }
}

/// A board as the oracle records it. The tree selector holds bare images, so
/// its options carry no check mark.
fn project_board(board: &Board) -> Value {
    json!({
        "aria": board.aria,
        "role": "img",
        "cols": board.columns.iter().map(|column| column.iter().map(|line| match line {
            BoardLine::Row { keystone_row, options } => json!({
                "line": format!("md-rune-rowline {}", if *keystone_row { "keys" } else { "wells" }),
                "options": options.iter().map(project_option).collect::<Vec<_>>(),
            }),
            BoardLine::Trees(options) => json!({
                "line": "md-rune-rowline trees",
                "options": options.iter().map(|option| {
                    let mut projected = project_option(option);
                    projected["mark"] = json!(false);
                    projected
                }).collect::<Vec<_>>(),
            }),
            BoardLine::Shards(rows) => json!({
                "shards": rows.iter().map(|row| row.iter().map(project_option).collect::<Vec<_>>()).collect::<Vec<_>>(),
            }),
        }).collect::<Vec<_>>()).collect::<Vec<_>>(),
    })
}

/// A checked-in file of another crate, parsed.
fn checked_in(path: &str) -> Value {
    let full = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(path);
    serde_json::from_str(&std::fs::read_to_string(&full).expect("the file exists"))
        .expect("the file is JSON")
}

/// What the real backend parser wrote for a real runesReforged.json (patch
/// 16.18.1, en_US): the whole answer of `get_static_meta`, flat index and
/// trees.
fn real_meta_answer() -> Value {
    checked_in("companion-ipc/tests/fixtures/static_meta_backend.json")
}

/// The catalog the app builds from that answer (`StaticMeta::from_value`,
/// `Assets::from_catalogs`): the complete flat index and all five trees.
fn real_assets() -> Assets {
    let meta = StaticMeta::from_value(&real_meta_answer()).expect("the real answer parses");
    Assets::from_catalogs(None, Some(meta))
}

/// The catalog one board op ran against in the recorded JS: `runeBoard` had no
/// trees (the compact fallback), `runeBoardTrees` the reduced synthetic trees
/// of the oracle catalog, `runeBoardWith` the trees its second argument names,
/// `runeBoardReal` the real runesReforged.json with its complete flat index.
fn assets_of_board_op(oracle: &Oracle, op: &str, args: &[Value]) -> Assets {
    let mut assets = oracle.assets.clone();
    match op {
        "runeBoard" => assets.rune_trees = None,
        "runeBoardTrees" => {}
        "runeBoardWith" => assets.rune_trees = parse_rune_trees(args.get(1)),
        "runeBoardReal" => return real_assets(),
        other => panic!("unknown board op {other}"),
    }
    assets
}

#[test]
fn the_rune_board_reproduces_the_js_golden() {
    let oracle = Oracle::load();
    let t = |key: &str| oracle.t(key);
    for (op, at_least) in [
        ("runeBoard", 8),
        ("runeBoardTrees", 10),
        ("runeBoardWith", 5),
        ("runeBoardReal", 6),
    ] {
        let cases = oracle.op(op);
        assert!(cases.len() >= at_least, "{op} is recorded");
        for (id, args, expected) in cases {
            let assets = assets_of_board_op(&oracle, op, args);
            let actual = rune_board(Some(&args[0]), &assets, &t)
                .as_ref()
                .map_or(Value::Null, project_board);
            assert_case(id, &actual, expected);
        }
    }
}

/// The titles of the chosen options of a recorded board, tree selector rows
/// left out, in drawing order; and the number of option images.
fn chosen_and_total(board: &Value) -> (Vec<String>, usize) {
    let (mut chosen, mut total) = (Vec::new(), 0);
    for line in board["cols"]
        .as_array()
        .expect("columns")
        .iter()
        .flat_map(|col| col.as_array().expect("lines"))
    {
        let groups: Vec<&Value> = match (line["options"].as_array(), line["shards"].as_array()) {
            (Some(options), _)
                if line["line"]
                    .as_str()
                    .is_some_and(|name| name.ends_with("trees")) =>
            {
                total += options.len();
                continue;
            }
            (Some(options), _) => options.iter().collect(),
            (None, Some(rows)) => rows
                .iter()
                .flat_map(|row| row.as_array().expect("row"))
                .collect(),
            _ => continue,
        };
        total += groups.len();
        chosen.extend(
            groups
                .iter()
                .filter(|option| option["on"] == json!(true))
                .map(|option| option["title"].as_str().expect("a title").to_owned()),
        );
    }
    (chosen, total)
}

#[test]
fn the_full_rune_board_lights_what_the_compact_one_shows_and_draws_the_rest() {
    // Both boards of the same runes, drawn from the same real catalog: the
    // compact one holds the chosen options only, the full one every option of
    // every slot plus the tree selector rows.
    let oracle = Oracle::load();
    let full_catalog = real_assets();
    assert_eq!(
        full_catalog.rune_trees.as_ref().map(Vec::len),
        Some(5),
        "the real catalog carries all five trees"
    );
    let t = |key: &str| oracle.t(key);
    let runes: Value = serde_json::from_str(FULL_RUNES_JSON).expect("json");
    let compact_catalog = Assets {
        rune_trees: None,
        ..full_catalog.clone()
    };
    let compact = rune_board(Some(&runes), &compact_catalog, &t)
        .map(|board| project_board(&board))
        .expect("a compact board");
    let full = rune_board(Some(&runes), &full_catalog, &t)
        .map(|board| project_board(&board))
        .expect("a full board");
    let (compact_chosen, compact_total) = chosen_and_total(&compact);
    let (full_chosen, full_total) = chosen_and_total(&full);
    assert_eq!(compact_chosen, full_chosen, "the same runes are lit");
    // 5 + 4 selector images, 4 + 3 + 3 + 3 primary options, 3 + 3 + 3
    // secondary options, 9 shard options.
    assert_eq!(full_total, 5 + 4 + 13 + 9 + 9, "{full_total}");
    assert!(
        full_total > compact_total + 6,
        "{full_total} vs {compact_total}"
    );
}

/// The names of the options of one recorded line, and which are lit.
fn line_of(line: &Value) -> (Vec<String>, Vec<bool>) {
    let options = line["options"].as_array().expect("a row of options");
    (
        options
            .iter()
            .map(|option| option["title"].as_str().expect("a title").to_owned())
            .collect(),
        options
            .iter()
            .map(|option| option["on"] == json!(true))
            .collect(),
    )
}

#[test]
fn the_real_full_board_has_both_selectors_all_slots_in_order_and_the_chosen_runes_lit() {
    // The runes are Precision (keystone Press the Attack) with Domination as
    // the secondary tree, on the real five-tree catalog. The expectation is
    // written by hand from the CDN document, not derived from the model.
    let oracle = Oracle::load();
    let t = |key: &str| oracle.t(key);
    let runes: Value = serde_json::from_str(FULL_RUNES_JSON).expect("json");
    let board = rune_board(Some(&runes), &real_assets(), &t).expect("a board");
    let board = project_board(&board);
    let columns = board["cols"].as_array().expect("columns");
    assert_eq!(columns.len(), 2);
    let primary = columns[0].as_array().expect("lines");
    let secondary = columns[1].as_array().expect("lines");

    let strings = |names: &[&str]| {
        names
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>()
    };
    // The primary column: all five trees in the order of the document, the
    // player's lit; then every slot of the tree.
    let expected_primary: [(&str, &[&str], &[bool]); 5] = [
        (
            "md-rune-rowline trees",
            &[
                "Domination",
                "Inspiration",
                "Precision",
                "Resolve",
                "Sorcery",
            ],
            &[false, false, true, false, false],
        ),
        (
            "md-rune-rowline keys",
            &[
                "Press the Attack",
                "Lethal Tempo",
                "Fleet Footwork",
                "Conqueror",
            ],
            &[true, false, false, false],
        ),
        (
            "md-rune-rowline wells",
            &["Absorb Life", "Triumph", "Presence of Mind"],
            &[false, false, true],
        ),
        (
            "md-rune-rowline wells",
            &["Legend: Alacrity", "Legend: Haste", "Legend: Bloodline"],
            &[true, false, false],
        ),
        (
            "md-rune-rowline wells",
            &["Coup de Grace", "Cut Down", "Last Stand"],
            &[true, false, false],
        ),
    ];
    assert_eq!(primary.len(), expected_primary.len());
    for (line, (class, names, lit)) in primary.iter().zip(expected_primary) {
        assert_eq!(line["line"], json!(class));
        assert_eq!(line_of(line), (strings(names), lit.to_vec()), "{class}");
    }

    // The secondary column: the four other trees (the primary one is left
    // out), the secondary one lit; its slots after the keystone row; the
    // three rows of stat shards.
    let expected_secondary: [(&str, &[&str], &[bool]); 4] = [
        (
            "md-rune-rowline trees",
            &["Domination", "Inspiration", "Resolve", "Sorcery"],
            &[true, false, false, false],
        ),
        (
            "md-rune-rowline wells",
            &["Cheap Shot", "Taste of Blood", "Sudden Impact"],
            &[true, false, false],
        ),
        (
            "md-rune-rowline wells",
            &["Sixth Sense", "Grisly Mementos", "Deep Ward"],
            &[true, false, false],
        ),
        (
            "md-rune-rowline wells",
            &["Treasure Hunter", "Relentless Hunter", "Ultimate Hunter"],
            &[false, false, false],
        ),
    ];
    assert_eq!(
        secondary.len(),
        expected_secondary.len() + 1,
        "and the shards"
    );
    for (line, (class, names, lit)) in secondary.iter().zip(expected_secondary) {
        assert_eq!(line["line"], json!(class));
        assert_eq!(line_of(line), (strings(names), lit.to_vec()), "{class}");
    }
    let shards = secondary[4]["shards"].as_array().expect("shard rows");
    let lit_shards: Vec<Vec<bool>> = shards
        .iter()
        .map(|row| {
            row.as_array()
                .expect("a row")
                .iter()
                .map(|option| option["on"] == json!(true))
                .collect()
        })
        .collect();
    assert_eq!(
        lit_shards,
        [
            [true, false, false],
            [false, true, false],
            [true, false, false]
        ]
    );
}

#[test]
fn the_real_catalog_is_the_document_and_the_index_the_running_js_loaded() {
    // The recorded JS read this runesReforged.json and derived the flat index
    // the way `loadMeta` does; the app reads the answer the backend parser
    // wrote for the same file. Both must be the same catalog.
    let oracle = Oracle::load();
    let document = checked_in("companion-backend/tests/fixtures/runes_reforged_16.18.1_en_US.json");
    let answer = real_meta_answer();
    assert_eq!(
        answer["runeTrees"], document,
        "the answer carries the document"
    );
    let recorded = oracle.op("realFlatIndex");
    assert_eq!(recorded.len(), 1);
    assert_json_close(&answer["runes"], recorded[0].2);
}

#[test]
fn a_catalog_without_trees_draws_the_compact_board() {
    let oracle = Oracle::load();
    let t = |key: &str| oracle.t(key);
    let compact_golden = oracle
        .op("runeBoard")
        .into_iter()
        .find(|(id, _, _)| *id == "board-full")
        .expect("recorded")
        .2
        .clone();
    let mut assets = oracle.assets.clone();
    assets.rune_trees = None;
    let runes: Value = serde_json::from_str(FULL_RUNES_JSON).expect("json");
    let board = rune_board(Some(&runes), &assets, &t).expect("a board");
    assert_case("board-full", &project_board(&board), &compact_golden);
}

#[test]
fn the_player_rune_strip_reproduces_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("detailStrip");
    assert!(cases.len() >= 6);
    let t = |key: &str| oracle.t(key);
    for (id, args, expected) in cases {
        let mode = args[1].as_str().expect("a mode");
        let applicable = mode == "RIFT" || mode == "ARAM";
        let strip = detail_strip(applicable, args[0].get("runes"), &oracle.assets, &t);
        let actual: Vec<Value> = strip
            .iter()
            .map(|item| match item {
                StripItem::Keystone(key) => icon_with("pd-key", key),
                StripItem::Rune(rune) => icon_with("pd-rune", rune),
                StripItem::Shard(shard) => icon_with("pd-shard", shard),
                StripItem::Separator => json!({ "cls": "pd-sep", "text": "" }),
                StripItem::Missing(key) => json!({ "cls": "pd-missing", "text": t(key) }),
            })
            .collect();
        assert_case(id, &json!(actual), expected);
    }
}

/// The old UI named the stat shards from a German table in every language.
/// The preview, the board and the strip name them through the translator
/// they get; a shard without a name stays `Shard <id>`.
#[test]
fn the_stat_shards_are_named_in_the_ui_language() {
    use companion_core::i18n::{t, Lang};
    let oracle = Oracle::load();
    let english = |key: &str| t(key, Lang::En).into_owned();
    let korean = |key: &str| t(key, Lang::Ko).into_owned();
    let runes: Value = serde_json::from_str(FULL_RUNES_JSON).expect("json");

    let preview = runes_preview(Some(&runes), &oracle.assets, &english).expect("a preview");
    assert_eq!(
        preview.title.as_deref(),
        Some(
            "Press the Attack \u{b7} Presence of Mind \u{b7} Legend: Alacrity \u{b7} \
             Coup de Grace \u{b7} Cheap Shot \u{b7} Sixth Sense \u{b7} Adaptive Force \u{b7} \
             Move Speed \u{b7} Health"
        )
    );
    // 5004 is a shard id the name table does not know; 9999 is not a shard
    // id at all and normalize_runes drops it before the naming.
    let mut unknown = runes.clone();
    unknown["shards"] = json!([5005, 9999, 5004]);
    let preview = runes_preview(Some(&unknown), &oracle.assets, &english).expect("a preview");
    let shard_titles: Vec<&str> = preview
        .minis
        .iter()
        .filter_map(|mini| match mini {
            Mini::Shard(icon) => Some(icon.title.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(shard_titles, ["Attack Speed", "Shard 5004"]);

    let board = rune_board(Some(&runes), &oracle.assets, &korean).expect("a board");
    assert!(
        board
            .aria
            .ends_with(" \u{b7} 적응형 능력치, 이동 속도, 체력"),
        "{}",
        board.aria
    );
    let Some(BoardLine::Shards(rows)) = board.columns.iter().flatten().last() else {
        panic!("the board ends with the shard rows");
    };
    let row_titles: Vec<&str> = rows[0]
        .iter()
        .map(|option| option.icon.title.as_str())
        .collect();
    assert_eq!(row_titles, ["적응형 능력치", "공격 속도", "스킬 가속"]);

    let strip = detail_strip(true, Some(&runes), &oracle.assets, &english);
    let strip_titles: Vec<&str> = strip
        .iter()
        .filter_map(|item| match item {
            StripItem::Shard(icon) => Some(icon.title.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(strip_titles, ["Adaptive Force", "Move Speed", "Health"]);
}

#[test]
fn the_skill_order_pads_like_dom_js() {
    let oracle = Oracle::load();
    let cases = oracle.op("skillOrder");
    assert!(cases.len() >= 6);
    let letters = |value: &Value| -> Vec<String> {
        value.as_array().map_or_else(Vec::new, |entries| {
            entries
                .iter()
                .map(|entry| entry.as_str().unwrap_or_default().to_owned())
                .collect()
        })
    };
    for (id, args, expected) in cases {
        let order = full_skill_order(&letters(&args[0]), &letters(&args[1]));
        assert_case(id, &json!(order), expected);
    }
}

fn ability_tile(oracle: &Oracle, champion_id: Option<i64>, key: &str, small: bool) -> Value {
    let champion = champion_id.and_then(|id| oracle.assets.champ_by_id(id));
    json!({
        "cls": if small { "md-abil sm" } else { "md-abil" },
        "key": key,
        "img": champion.and_then(|champion| oracle.assets.ability_icon_url_of(champion, key)),
        "title": key,
    })
}

#[test]
fn the_skill_panel_reproduces_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("skills");
    assert!(cases.len() >= 15);
    let t = |key: &str| oracle.t(key);
    for (id, args, expected) in cases {
        let row = row_of(&args[2]);
        let me: Option<Participant> = (!args[1].is_null()).then(|| parse(&args[1]));
        let actual = match panel_participant(row.game_id.get(), me.as_ref()) {
            None => json!({ "present": false }),
            Some(participant_id) => {
                let points = match &args[0] {
                    Value::Object(_) => parse::<Timeline>(&args[0])
                        .skills_of(participant_id)
                        .to_vec(),
                    // `null` and a failed fetch both end without a panel.
                    _ => Vec::new(),
                };
                match skill_panel(&points, &t) {
                    None => json!({ "present": false, "removed": true }),
                    Some(panel) => {
                        let champion_id = me.as_ref().and_then(|me| me.champion_id.get());
                        let mut prio = Vec::new();
                        for (index, key) in panel.priority.iter().enumerate() {
                            if index > 0 {
                                prio.push(json!({ "arrow": "\u{203a}" }));
                            }
                            prio.push(ability_tile(&oracle, champion_id, key, false));
                        }
                        let mut cells = vec![json!({ "corner": true })];
                        cells.extend((1..=18).map(|level| json!({ "lv": level.to_string() })));
                        for key in ["Q", "W", "E", "R"] {
                            cells.push(ability_tile(&oracle, champion_id, key, true));
                            for level in 0..18 {
                                let taken = panel.order[level] == key;
                                cells.push(json!({
                                    "cls": if taken { format!("md-skill-cell on sk-{key}") } else { "md-skill-cell".to_owned() },
                                    "text": if taken { key } else { "" },
                                }));
                            }
                        }
                        json!({
                            "present": true,
                            "title": t("profile.match.skillOrder"),
                            "sub": panel.sub,
                            "prio": prio,
                            "prioHidden": if panel.priority.is_empty() { Value::Null } else { json!("true") },
                            "aria": panel.aria,
                            "role": "img",
                            "cells": cells,
                        })
                    }
                }
            }
        };
        assert_case(id, &actual, expected);
    }
}

#[test]
fn the_gold_curve_reproduces_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("gold");
    assert!(cases.len() >= 12);
    let t = |key: &str| oracle.t(key);
    for (id, args, expected) in cases {
        let row = row_of(&args[2]);
        let me: Option<Participant> = (!args[1].is_null()).then(|| parse(&args[1]));
        let connected = args.get(3).is_none_or(|flag| flag != &json!(false));
        let curve = panel_participant(row.game_id.get(), me.as_ref())
            .filter(|_| connected)
            .and_then(|participant_id| {
                let timeline: V5Timeline = match &args[0] {
                    Value::Object(_) => parse(&args[0]),
                    _ => V5Timeline::default(),
                };
                let participant = timeline.participant(participant_id)?.clone();
                gold_curve(&participant, "en", &t)
            });
        let actual = curve.map_or(Value::Null, |curve| {
            json!({
                "title": t("profile.match.goldCurve"),
                "viewBox": "0 0 600 110",
                "cls": "md-gold-svg",
                "role": "img",
                "aria": curve.aria,
                "hidden": null,
                "shapes": curve.shapes.iter().map(shape).collect::<Vec<_>>(),
                "time": curve.minutes,
                "gold": curve.peak,
            })
        });
        assert_case(id, &actual, expected);
    }
}

#[test]
fn gold_is_interpolated_between_frames() {
    let oracle = Oracle::load();
    let cases = oracle.op("goldAt");
    assert!(cases.len() >= 6);
    for (id, args, expected) in cases {
        let points: Vec<GoldPoint> = parse(&args[0]);
        let actual = gold_at(&points, args[1].as_f64().expect("a second"))
            .map_or(Value::Null, |gold| json!(gold));
        assert_case(id, &actual, expected);
    }
    for (id, args, expected) in oracle.op("fmtMinutes") {
        assert_case(
            id,
            &json!(fmt_minutes(args[0].as_f64().expect("seconds"))),
            expected,
        );
    }
}

fn project_loadout(parts: Option<&Vec<LoadoutPart>>) -> Value {
    parts.map_or(Value::Null, |parts| {
        json!(parts
            .iter()
            .map(|part| match part {
                LoadoutPart::Keystone(key) => json!({ "cls": "lo-key", "src": key.url, "title": key.title, "alt": key.title }),
                LoadoutPart::Rune(rune) => json!({ "cls": "lo-rune", "src": rune.url, "title": rune.title, "alt": "" }),
                LoadoutPart::Spell(spell) => json!({ "cls": "lo-spell", "src": spell.url, "title": spell.title, "alt": spell.title }),
                LoadoutPart::Item(item) => json!({ "cls": "lo-item", "src": item.url, "title": item.title, "alt": item.title }),
                LoadoutPart::Separator => json!({ "cls": "lo-sep" }),
            })
            .collect::<Vec<_>>())
    })
}

#[test]
fn the_teams_of_a_detail_reproduce_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("teams");
    assert!(cases.len() >= 18);
    let t = |key: &str| oracle.t(key);
    for (id, args, expected) in cases {
        let participants: Vec<Participant> = args[0]
            .as_array()
            .expect("participants")
            .iter()
            .map(parse)
            .collect();
        let row = row_of(&args[1]);
        let detail_json = args.get(2).cloned().unwrap_or_else(|| json!({}));
        let detail: MatchDetail = parse(&detail_json);
        let account: Option<ProfileAccount> =
            args.get(3).filter(|account| account.is_object()).map(parse);
        let me = find_self(&participants, &row, account.as_ref());
        let context = detail_context(&row, &detail);
        let env = TeamsEnv {
            game_id: row.game_id.get(),
            context: &context,
            assets: &oracle.assets,
            lang: "en",
        };
        let views = teams(&participants, me, &env, &t);
        let actual = json!({
            "meIndex": me,
            "teams": views.iter().map(|team| json!({
                "teamId": team.team_id.map(|id| id.to_string()),
                "unknown": team.team_id.is_none().then_some("true"),
                "label": team.label,
                "mine": team.mine,
                "result": team.result.as_ref().map(|(state, text)| json!({
                    "cls": format!("md-team-result result {}", state.class()),
                    "text": text,
                })),
                "listRole": "list",
                "players": team.players.iter().map(|player| {
                    let label = t("profile.detail.expandParticipant");
                    let toggle = player.expandable;
                    let champion = icon(&player.champion);
                    json!({
                        "role": "listitem",
                        "rowCls": format!("md-player detail-part{}", if player.is_me { " me" } else { "" }),
                        "toggle": toggle,
                        "toggleAttrs": toggle.then(|| json!({
                            "expanded": "false",
                            "controls": format!("md-player-detail-{}-{}", row.game_id.get().expect("a game id"), player.participant_id.expect("a participant id")),
                            "title": label,
                            "label": format!("{label}: {}", player.display_name),
                            "type": "button",
                        })),
                        "champ": champion,
                        "name": match &player.name {
                            PlayerName::You => json!({ "tag": "span", "cls": "md-player-name", "text": t("profile.match.you"), "title": null, "label": null }),
                            PlayerName::Profile(_) => json!({
                                "tag": "button",
                                "cls": "md-player-name-btn detail-part-link",
                                "text": player.display_name,
                                "title": t("profile.detail.openProfile"),
                                "label": format!("{}: {}", t("profile.detail.openProfile"), player.display_name),
                            }),
                            PlayerName::Plain => json!({ "tag": "span", "cls": "md-player-name", "text": player.display_name, "title": null, "label": null }),
                        },
                        "sub": player.champion_name,
                        "placement": player.placement,
                        "loadout": project_loadout(player.loadout.as_ref()),
                        "loadoutAria": player.loadout.as_ref().map(|_| t("profile.loadout.aria")),
                        "kda": player.kda,
                        "dmg": { "text": player.damage, "title": t("profile.match.damage") },
                    })
                }).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        });
        assert_case(id, &actual, expected);
    }
}

fn answer_of(spec: &Value) -> Result<SyncAnswer, String> {
    if spec.get("reject").is_some() {
        return Err(spec["error"].as_str().unwrap_or_default().to_owned());
    }
    Ok(if spec.is_null() {
        SyncAnswer::default()
    } else {
        parse(spec)
    })
}

#[test]
fn the_history_source_rule_reproduces_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("fill");
    assert!(cases.len() >= 12);
    let t = |key: &str| oracle.t(key);
    for (id, args, expected) in cases {
        let spec = &args[0];
        let queue_id = spec["queueId"].as_i64();
        let rows = |value: &Value| {
            HistoryRow::from_values(value.as_array().map_or(&[][..], Vec::as_slice))
        };
        // A failed or malformed answer of the store reads as no answer.
        let stored = spec["stored"].is_array().then(|| rows(&spec["stored"]));
        let live = rows(&spec["live"]);
        let (shown, source) = select_history(stored, &live, queue_id);
        let note = HistoryNote::after_fill(shown.len(), source);
        let actual = json!({
            "shown": if shown.is_empty() { json!([]) } else { json!([shown.iter().map(|row| row.game_id.get()).collect::<Vec<_>>()]) },
            "empty": shown.is_empty().then(|| json!({ "kind": "nodata", "title": "state.nodata", "body": "history.empty" })),
            "notes": [note.text(&t)],
        });
        // The recorded calls carry the arguments of the store request.
        assert_eq!(
            expected["calls"][0]["args"]["limit"],
            json!(HISTORY_LIMIT),
            "{id}"
        );
        assert_eq!(
            expected["calls"][0]["args"]["queueId"],
            json!(queue_id),
            "{id}"
        );
        assert_case(
            id,
            &actual,
            &json!({ "shown": expected["shown"], "empty": expected["empty"], "notes": expected["notes"] }),
        );
    }
}

#[test]
fn the_queue_filter_keeps_only_the_chosen_queue_of_the_live_window() {
    // ui/main.js:1366 — `m.queueId === historyState.queueId` over the live
    // list, after the store answered nothing.
    let live: Vec<HistoryRow> = [(1, Some(420)), (2, Some(440)), (3, Some(420)), (4, None)]
        .iter()
        .map(|(game_id, queue_id)| HistoryRow {
            game_id: Some(*game_id).into(),
            queue_id: (*queue_id).into(),
            ..HistoryRow::default()
        })
        .collect();
    let ids = |queue_id| {
        select_history(Some(Vec::new()), &live, queue_id)
            .0
            .iter()
            .map(|row| row.game_id.get())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(Some(420)), [Some(1), Some(3)]);
    assert_eq!(ids(Some(440)), [Some(2)]);
    assert_eq!(ids(Some(450)), Vec::<Option<i64>>::new());
    assert_eq!(ids(None), [Some(1), Some(2), Some(3), Some(4)]);
}

#[test]
fn the_sync_and_backfill_notes_reproduce_the_js_golden() {
    let oracle = Oracle::load();
    let t = |key: &str| oracle.t(key);
    let mut checked = 0;
    for (op, outcome_of) in [
        ("sync", sync_outcome as fn(Result<SyncAnswer, String>) -> _),
        ("backfill", backfill_outcome),
    ] {
        for (id, args, expected) in oracle.op(op) {
            let spec = &args[0];
            let outcome = outcome_of(answer_of(&spec["answer"]));
            let notes = expected["notes"].as_array().expect("notes");
            assert_eq!(
                outcome.note.text(&t),
                notes[0].as_str().expect("a note"),
                "{id}"
            );
            let calls = expected["calls"].as_array().expect("calls");
            assert_eq!(
                outcome.reload,
                calls
                    .iter()
                    .any(|call| call["command"] == "get_match_history"),
                "{id}: the list reloads exactly when the run did not fail"
            );
            if outcome.reload {
                let rows = HistoryRow::from_values(
                    spec["stored"].as_array().map_or(&[][..], Vec::as_slice),
                );
                let (shown, source) = select_history(Some(rows), &[], None);
                assert_eq!(
                    HistoryNote::after_fill(shown.len(), source).text(&t),
                    notes[1].as_str().expect("the note after the reload"),
                    "{id}"
                );
            } else {
                assert_eq!(notes.len(), 1, "{id}: a failed run does not reload");
            }
            if op == "backfill" {
                let storage = spec["storage"].as_object();
                let region = storage
                    .and_then(|storage| storage.get("recRegion_v1"))
                    .and_then(Value::as_str);
                assert_eq!(
                    calls[0]["args"]["region"],
                    json!(stored_region(region)),
                    "{id}"
                );
                assert_eq!(calls[0]["args"]["count"], json!(100), "{id}");
            }
            checked += 1;
        }
    }
    assert!(checked >= 20, "the sync cases are recorded: {checked}");
}

#[test]
fn the_filter_bar_reproduces_the_js_golden() {
    let oracle = Oracle::load();
    let cases = oracle.op("bar");
    assert!(cases.len() >= 6);
    let t = |key: &str| oracle.t(key);
    for (id, args, expected) in cases {
        let spec = &args[0];
        let storage = spec["storage"].as_object();
        let stored = |key: &str| {
            storage
                .and_then(|storage| storage.get(key))
                .and_then(Value::as_str)
        };
        let queue_id = spec["queueId"].as_i64();
        let mut buttons = vec![json!({ "id": null, "text": t("history.sync") })];
        if backfill_region(stored("riotApiKey_v1"), stored("recRegion_v1")).is_some() {
            buttons
                .push(json!({ "id": "history-riot-backfill", "text": t("history.riotBackfill") }));
        }
        let actual = json!({
            "label": { "text": t("history.filter"), "htmlFor": "history-queue" },
            "select": {
                "id": "history-queue",
                "options": HISTORY_FILTERS.iter().map(|(id, key)| json!({
                    "text": t(key),
                    "value": id.map_or_else(String::new, |id| id.to_string()),
                    "selected": *id == queue_id,
                })).collect::<Vec<_>>(),
            },
            "buttons": buttons,
            "note": { "id": "history-note", "live": "polite" },
        });
        assert_case(id, &actual, expected);
    }
}

#[test]
fn the_session_caches_keep_fifty_entries_in_insertion_order() {
    let oracle = Oracle::load();
    let mut checked = 0;
    for (id, args, expected) in oracle
        .op("detailCache")
        .into_iter()
        .chain(oracle.op("timelines"))
    {
        let spec = &args[0];
        if spec["reject"] == json!(true) || spec["concurrent"] == json!(true) {
            // Failures and concurrent requests belong to the chains of the app.
            continue;
        }
        let mut cache: InsertionCache<i64, ()> = InsertionCache::default();
        for game_id in spec["ids"].as_array().expect("ids") {
            cache.insert(game_id.as_i64().expect("an id"), ());
        }
        let keys = json!(cache.keys());
        let recorded = if expected.is_array() {
            expected
        } else {
            &expected["keys"]
        };
        assert_case(id, &keys, recorded);
        checked += 1;
    }
    assert!(checked >= 6, "the cache cases are recorded: {checked}");
}

#[test]
fn a_cache_entry_written_again_keeps_its_place() {
    let mut cache: InsertionCache<i64, &str> = InsertionCache::default();
    cache.insert(1, "first");
    cache.insert(2, "second");
    cache.insert(1, "again");
    assert_eq!(cache.keys(), [1, 2]);
    assert_eq!(cache.get(&1), Some(&"again"));
    cache.remove(&1);
    assert_eq!(cache.keys(), [2]);
}

#[test]
fn the_row_time_needs_a_real_timestamp() {
    use companion_core::profile_history::time::profile_time_ago;
    assert_eq!(profile_time_ago(None, ORACLE_NOW_MS, "en"), "\u{2013}");
    assert_eq!(profile_time_ago(Some(0.0), ORACLE_NOW_MS, "en"), "\u{2013}");
    assert_eq!(
        profile_time_ago(Some(f64::NAN), ORACLE_NOW_MS, "en"),
        "\u{2013}"
    );
    assert_eq!(
        profile_time_ago(Some(8.64e15 + 1.0), ORACLE_NOW_MS, "en"),
        "\u{2013}"
    );
    assert_eq!(
        profile_time_ago(Some(ORACLE_NOW_MS - 3_600_000.0), ORACLE_NOW_MS, "en"),
        "1 hour ago"
    );
}

#[test]
fn the_typed_rows_read_leniently_and_write_back_their_keys() {
    // A mistyped field reads as a key that was not there instead of failing
    // the row, and a row written again keeps exactly the keys it had — an
    // explicit null included.
    let row: HistoryRow = parse(&json!({
        "gameId": 5, "championId": "x", "kills": "7", "win": "true", "position": null,
        "items": [3153, 0, 1.5, null], "spells": [4, null], "runes": null,
    }));
    assert_eq!(row.game_id.get(), Some(5));
    assert_eq!(
        row.champion_id,
        Field::Missing,
        "a string is no champion id"
    );
    assert_eq!(row.kills, Field::Missing);
    assert_eq!(row.win, Field::Missing);
    assert_eq!(
        row.position,
        Field::Null,
        "an explicit null is kept apart from a missing key"
    );
    assert_eq!(row.runes, Field::Null);
    assert_eq!(row.items.value(), Some(&vec![3153, 0]));
    assert_eq!(row.spells.value(), Some(&vec![Some(4), None]));
    let written = serde_json::to_value(&row).expect("a row serializes");
    assert_eq!(
        written,
        json!({ "gameId": 5, "position": null, "items": [3153, 0], "spells": [4, null], "runes": null })
    );
}

#[test]
fn every_state_of_a_field_roundtrips() {
    // Missing, null and a value, for each lenient reader.
    for payload in [
        json!({}),
        json!({ "gameId": null, "puuid": null, "kills": null, "win": null, "items": null, "spells": null, "runes": null }),
        json!({ "gameId": 1, "puuid": "p", "kills": 2, "win": false, "items": [1], "spells": [null, 4], "runes": { "keystone": 1 } }),
    ] {
        let row: HistoryRow = parse(&payload);
        assert_eq!(
            serde_json::to_value(&row).expect("a row serializes"),
            payload
        );
    }
}
