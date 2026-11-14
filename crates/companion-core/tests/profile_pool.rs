//! Golden tests for the `profile_pool` module: the rows of the champion pool,
//! their detail panels and the keys that open them are pinned against
//! `tests/golden/profile_pool.json` (recorded from the running
//! ui/profile-view.js by tools/oracle/cases/profile_pool.mjs). The recorded JS
//! runs under the real English i18n of ui/i18n.js and, for the language cases,
//! under German and Korean; the Rust side translates through
//! `companion_core::i18n`.

mod common;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::assets_url::Assets;
use companion_core::i18n::{t, Lang};
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_pool::{
    pool_detail, pool_rows, row_key_toggles, ChampionPerformance, Mastery, PoolDetailView, PoolEnv,
    PoolRowView,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

fn case<'a>(cases: &'a [GoldenCase], id: &str) -> &'a GoldenCase {
    cases
        .iter()
        .find(|case| case.id == id)
        .unwrap_or_else(|| panic!("the golden file records `{id}`"))
}

/// The catalog the recorded JS ran against.
fn assets_of(catalog: &Value, champs: Option<&Value>) -> Assets {
    let version = catalog["version"].as_str().expect("a version").to_owned();
    let table: BTreeMap<i64, _> = champs
        .unwrap_or(&catalog["champs"])
        .as_object()
        .expect("a table")
        .iter()
        .map(|(id, row)| {
            (
                id.parse().expect("an id"),
                serde_json::from_value(row.clone()).expect("a champion row"),
            )
        })
        .collect();
    Assets {
        version: Some(version.clone()),
        meta_version: Some(version),
        champs: Some(table),
        ..Assets::default()
    }
}

fn lang_of(spec: &Value) -> Lang {
    Lang::from_code(spec["lang"].as_str().unwrap_or("en")).expect("a language")
}

fn rows_of(spec: &Value) -> Vec<ChampionPerformance> {
    spec["stats"]["championPerformance"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| serde_json::from_value(row.clone()).expect("a pool row"))
                .collect()
        })
        .unwrap_or_default()
}

fn mastery_of(spec: &Value) -> Vec<Mastery> {
    spec["profile"]["mastery"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(Mastery {
                        champion_id: row["championId"].as_i64()?,
                        level: row["level"].as_i64(),
                        points: row["points"].as_i64(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn matches_of(spec: &Value) -> Vec<HistoryRow> {
    HistoryRow::from_values(
        spec["profile"]["matches"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default(),
    )
}

/// What the Rust view must say about one panel, in the shape of the recorded
/// projection (the `hidden` flag belongs to the component).
fn panel_json(detail: &PoolDetailView) -> Value {
    let head = if detail.mastery.is_some() || detail.wr.is_some() {
        json!({
            "mastery": detail.mastery.as_ref().map(|m| json!({"text": m.text, "title": m.title})),
            "wr": detail.wr.as_ref().map(|wr| json!({
                "value": {"cls": format!("cp-wr-value{}", wr.class), "text": format!("{}%", wr.percent)},
                "fill": {"cls": format!("cp-wr-fill{}", wr.class), "width": format!("{}%", wr.percent)},
                "record": wr.record,
            })),
        })
    } else {
        Value::Null
    };
    json!({
        "id": detail.detail_id,
        "head": head,
        "statsLabel": detail.stats_label,
        "stats": detail.stats.iter().map(|s| json!({"value": s.value, "label": s.label})).collect::<Vec<_>>(),
        "matchesLabel": detail.matches_label,
        "matches": detail.matches.iter().map(|m| json!({
            "cls": format!("cp-match {}", m.state),
            "result": m.result,
            "queue": m.queue,
            "kda": m.kda,
            "when": m.when,
            "title": m.title,
        })).collect::<Vec<_>>(),
        "empty": detail.matches.is_empty().then_some(detail.no_matches.clone()),
        "builds": {
            "text": detail.builds_label,
            "aria": detail.builds_aria,
            "type": "button",
        },
    })
}

fn row_json(view: &PoolRowView, panel: Option<Value>) -> Value {
    json!({
        "id": view.row_id,
        "icon": {"src": view.icon.url, "title": view.icon.title, "alt": view.icon.title, "hidden": view.icon.url.is_none()},
        "name": view.name,
        "detail": view.summary,
        "wr": view.wr.map(|wr| json!({"cls": format!("side-wr{}", view.wr_class), "text": format!("{wr}%")})),
        "record": {"cls": "side-record", "text": view.record},
        "panel": panel,
    })
}

/// The recorded rows of a projection with the component-only keys removed.
fn expected_row(row: &Value) -> Value {
    let mut keep = Map::new();
    for key in ["id", "icon", "name", "detail", "wr", "record"] {
        keep.insert(key.to_owned(), row[key].clone());
    }
    let panel = match &row["panel"] {
        Value::Null => Value::Null,
        panel => {
            let mut panel = panel.as_object().expect("a panel").clone();
            panel.remove("hidden");
            Value::Object(panel)
        }
    };
    keep.insert("panel".to_owned(), panel);
    Value::Object(keep)
}

fn rendered(oracle: &Value, spec: &Value, expand: &[i64]) -> Value {
    let lang = lang_of(spec);
    let tr = |key: &str| t(key, lang).into_owned();
    let assets = assets_of(oracle, spec.get("catalog"));
    let env = PoolEnv {
        assets: &assets,
        lang: lang.code(),
        now_ms: oracle["nowMs"].as_f64().expect("a clock"),
    };
    let stats = rows_of(spec);
    let mastery = mastery_of(spec);
    let matches = matches_of(spec);
    let views = pool_rows(&stats, &env, &tr);
    let rows: Vec<Value> = views
        .iter()
        .map(|view| {
            let panel = expand.contains(&view.champion_id).then(|| {
                let perf = &stats[view.source];
                panel_json(&pool_detail(perf, &mastery, &matches, &env, &tr))
            });
            row_json(view, panel)
        })
        .collect();
    json!(rows)
}

fn check_view(oracle: &Value, golden: &GoldenCase, expected_expand: &[i64]) {
    assert_eq!(golden.function, "Date.__profilePoolOracle");
    let spec = &golden.args[1];
    let result = &golden.result;
    let actual = rendered(oracle, spec, expected_expand);
    if result["state"].is_object() {
        assert_eq!(
            actual,
            json!([]),
            "case {}: an empty pool shows no rows",
            golden.id
        );
        assert_eq!(
            result["state"]["title"], "profile.tabs.pool",
            "{}",
            golden.id
        );
        assert_eq!(
            result["state"]["body"], "profile.pool.empty",
            "{}",
            golden.id
        );
        return;
    }
    let expected: Vec<Value> = result["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(expected_row)
        .collect();
    assert_json_close(&actual, &json!(expected));
}

#[test]
fn the_pool_reproduces_the_js_golden() {
    let cases = load_golden("profile_pool");
    let oracle = case(&cases, "catalog").result.clone();
    let mut checked = 0;
    for golden in &cases {
        if golden.args[0] != "view" {
            continue;
        }
        let expand: Vec<i64> = golden.args[1]["expand"]
            .as_array()
            .map(|ids| ids.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            check_view(&oracle, golden, &expand);
        }));
        if let Err(panic) = result {
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            panic!("case {} diverges: {message}", golden.id);
        }
        checked += 1;
    }
    assert!(
        checked >= 50,
        "the golden file records the pool cases: {checked}"
    );
}

#[test]
fn toggling_a_row_only_changes_its_own_panel_state() {
    // The expanded state is the component's; the model hands out the same
    // panel for the same row whenever it is asked, so a close and a reopen
    // show the same numbers. The recorded JS agrees: its panel is built once.
    let cases = load_golden("profile_pool");
    let oracle = case(&cases, "catalog").result.clone();
    let golden = case(&cases, "fixture-stats-toggle");
    let spec = &golden.args[1];
    let opened = rendered(&oracle, spec, &[222]);
    let again = rendered(&oracle, spec, &[222]);
    assert_eq!(opened, again);
    let recorded = &golden.result["afterOpen"]["rows"];
    let jinx = recorded
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["id"] == "champ-pool-row-222")
        .expect("the Jinx row");
    assert_eq!(jinx["expanded"], "true");
    let closed = &golden.result["afterClose"]["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["id"] == "champ-pool-row-222")
        .expect("the Jinx row");
    assert_eq!(closed["expanded"], "false");
    assert_eq!(
        closed["panel"]["hidden"], true,
        "the old UI keeps the built panel and hides it"
    );
    let without_hidden = |panel: &Value| {
        let mut panel = panel.as_object().expect("a panel").clone();
        panel.remove("hidden");
        Value::Object(panel)
    };
    assert_json_close(
        &without_hidden(&jinx["panel"]),
        &without_hidden(&closed["panel"]),
    );
}

#[test]
fn the_keys_that_open_a_row_are_enter_and_space_without_repeat() {
    let cases = load_golden("profile_pool");
    let recorded = case(&cases, "keys-enter-space-repeat")
        .result
        .as_array()
        .expect("five presses")
        .clone();
    let presses = [
        ("Enter", false),
        (" ", false),
        ("Enter", true),
        ("a", false),
        ("Enter", false),
    ];
    let mut open = false;
    for (index, (key, repeat)) in presses.into_iter().enumerate() {
        let toggles = row_key_toggles(key, repeat);
        if toggles {
            open = !open;
        }
        assert_eq!(
            recorded[index]["prevented"],
            json!(toggles),
            "press {index} ({key:?}, repeat {repeat}): a key that opens the row is cancelled, the rest travel on"
        );
        assert_eq!(
            recorded[index]["state"],
            json!(open.to_string()),
            "press {index}"
        );
    }
}

#[test]
fn the_builds_shortcut_selects_the_champion_with_its_name_or_an_empty_one() {
    let cases = load_golden("profile_pool");
    let oracle = case(&cases, "catalog").result.clone();
    for id in ["builds-shortcut", "builds-shortcut-unknown-name"] {
        let golden = case(&cases, id);
        let spec = &golden.args[1];
        let lang = lang_of(spec);
        let tr = |key: &str| t(key, lang).into_owned();
        let assets = assets_of(&oracle, spec.get("catalog"));
        let env = PoolEnv {
            assets: &assets,
            lang: lang.code(),
            now_ms: oracle["nowMs"].as_f64().expect("a clock"),
        };
        let stats = rows_of(spec);
        let row = spec["row"].as_i64().expect("a row");
        let perf = stats
            .iter()
            .find(|perf| perf.champion_id.get() == Some(row))
            .expect("the row");
        let detail = pool_detail(perf, &mastery_of(spec), &matches_of(spec), &env, &tr);
        let target = &golden.result["selected"][0];
        assert_eq!(
            json!({"id": detail.builds_target.champion_id, "name": detail.builds_target.name}),
            *target,
            "{id}"
        );
        assert_eq!(golden.result["switched"], json!(["recs"]), "{id}");
    }
}
