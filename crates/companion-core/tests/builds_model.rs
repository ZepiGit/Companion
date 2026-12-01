//! Golden test for the `builds_model` module: every case in
//! `tests/golden/builds_model.json` (recorded from the running ui/main.js, see
//! `tools/oracle/cases/builds_model.mjs`) must be reproduced by the Rust port.
//!
//! The mutating cases compare the stored `builds_v2` text byte for byte, so
//! the model's output is exactly what the old UI reads back. Render cases
//! compare a projection of the DOM the JS wrote against the view models,
//! rendered to the same text through the shared dictionary.

mod common;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::build::BuildData;
use companion_core::builds_model::{
    apply, champion_by_name, chip_views, default_new_name, filter_champions, grouped_number,
    origin_key, popular_items, popularity_rows, pro_import_ids, provider_diagnostic_text,
    row_views, tag_chips, total_label, BuildAction, BuildList, RowState, StepDirection, TagChip,
};
use companion_core::i18n::{t, Lang};
use companion_core::items::{ItemContext, ItemDb, ItemMode, Purpose};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const VERSION: &str = "16.18.1";

/// The item table the oracle installs: the committed Data Dragon fixture
/// through `normalizeItemData`, both version fields set.
fn fixture_db() -> ItemDb {
    let text = include_str!("fixtures/items-16.18.1.json");
    let fixture: Value = serde_json::from_str(text).expect("fixture parses");
    ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        VERSION,
        "en_US",
    )
    .expect("fixture normalizes")
    .with_versions(Some(VERSION.to_owned()), Some(VERSION.to_owned()))
}

/// `buildsDataContext()` of the oracle page: Rift, the edited champion, the
/// installed asset version.
fn context(champion: Option<i64>) -> ItemContext {
    ItemContext {
        mode: ItemMode::Rift,
        map_id: None,
        asset_version: Some(VERSION.to_owned()),
        mode_variant: None,
        champion_id: champion,
    }
}

fn lang_of(spec: &Value) -> Lang {
    spec["lang"]
        .as_str()
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En)
}

fn champion_of(spec: &Value) -> i64 {
    spec["scope"]["id"].as_i64().expect("the case has a scope")
}

/// What `getBuilds()` returns for a spec: the stored text, or the migrated
/// empty document when nothing is stored.
const EMPTY_DOCUMENT: &str =
    r#"{"default":{"builds":[{"name":"Standard","items":[],"off":[]}],"active":0},"perChamp":{}}"#;

fn stored_text(spec: &Value) -> Option<String> {
    spec["store"]["builds_v2"].as_str().map(str::to_owned)
}

fn start(spec: &Value) -> BuildData {
    let text = stored_text(spec).unwrap_or_else(|| EMPTY_DOCUMENT.to_owned());
    serde_json::from_str(&text).expect("the stored document parses")
}

/// The stored text after a call: a changed document was saved in the compact
/// form, an unchanged one was never written.
fn finish(spec: &Value, before: &BuildData, after: &BuildData) -> Value {
    if after != before {
        json!(after.to_json())
    } else {
        stored_text(spec).map_or(Value::Null, Value::String)
    }
}

fn mutation_result(spec: &Value, after: &BuildData, prompt_args: Value) -> Value {
    let before = start(spec);
    json!({ "builds": finish(spec, &before, after), "promptArgs": prompt_args })
}

/// Runs one action against the stored document. `None` stands for a page that
/// refuses before it touches the document.
fn run_mutation(spec: &Value, make: impl FnOnce(i64) -> Option<BuildAction>) -> Value {
    let before = start(spec);
    let after = match make(champion_of(spec)) {
        Some(action) => apply(before.clone(), action),
        None => before.clone(),
    };
    json!({ "builds": finish(spec, &before, &after), "promptArgs": Value::Null })
}

/// A JS index as the model takes it; a negative one can never be in range.
fn index(value: i64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn prompted(spec: &Value, key: &str, default: &str) -> (String, Value) {
    let args = json!([t(key, lang_of(spec)), default]);
    (spec["prompt"].as_str().unwrap_or("").to_owned(), args)
}

fn number_list(value: &Value) -> Vec<i64> {
    value
        .as_array()
        .expect("an array")
        .iter()
        .map(|entry| entry.as_i64().expect("an integer"))
        .collect()
}

/// The skip list the page reads from `skips_v1`.
fn skips_of(spec: &Value) -> Vec<i64> {
    spec["store"]["skips_v1"]
        .as_str()
        .map(|text| number_list(&serde_json::from_str(text).expect("skips parse")))
        .unwrap_or_default()
}

fn manual_target_of(spec: &Value) -> Option<i64> {
    if spec["store"]["targetMode_v1"] != json!("manual") {
        return None;
    }
    spec["store"]["flexTarget_v1"]
        .as_str()
        .and_then(|text| text.parse().ok())
}

fn champs_of(spec: &Value) -> BTreeMap<i64, companion_core::assets_url::ChampionAsset> {
    spec["champs"]
        .as_object()
        .expect("champs")
        .iter()
        .map(|(id, name)| {
            let name = name.as_str().expect("name").to_owned();
            (
                id.parse().expect("id"),
                companion_core::assets_url::ChampionAsset {
                    slug: name.clone(),
                    name,
                    title: String::new(),
                    abilities: BTreeMap::new(),
                },
            )
        })
        .collect()
}

fn dispatch(case: &GoldenCase) -> Value {
    assert_eq!(case.function, "Date.__buildsOracle", "case {}", case.id);
    let args = case.args.as_array().expect("args is a JSON array");
    let op = args[0].as_str().expect("op name");
    let spec = &args[1];
    let rest = &args[2..];
    let usize_at = |index: usize| rest[index].as_i64().expect("an integer");
    match op {
        "new" => {
            let before = start(spec);
            let default = default_new_name(&before, champion_of(spec));
            let (name, prompt_args) = prompted(spec, "builds.newPrompt", &default);
            let after = apply(
                before,
                BuildAction::New {
                    champion: champion_of(spec),
                    name,
                },
            );
            mutation_result(spec, &after, prompt_args)
        }
        "rename" => {
            let before = start(spec);
            let current = BuildList::of(&before, champion_of(spec))
                .active_build()
                .map(|entry| entry.name.clone())
                .unwrap_or_default();
            let (name, prompt_args) = prompted(spec, "builds.renamePrompt", &current);
            let after = apply(
                before,
                BuildAction::Rename {
                    champion: champion_of(spec),
                    name,
                },
            );
            mutation_result(spec, &after, prompt_args)
        }
        "delete" => run_mutation(spec, |champion| Some(BuildAction::Delete { champion })),
        "setLive" => run_mutation(spec, |champion| Some(BuildAction::SetLive { champion })),
        "select" => run_mutation(spec, |champion| {
            Some(BuildAction::Select {
                champion,
                index: index(usize_at(0)),
            })
        }),
        "toggleFavorite" => run_mutation(spec, |champion| {
            Some(BuildAction::ToggleFavorite {
                champion,
                index: index(usize_at(1)),
            })
        }),
        "move" => run_mutation(spec, |champion| {
            Some(BuildAction::Move {
                champion,
                from: index(usize_at(0)),
                to: index(usize_at(1)),
            })
        }),
        "step" => run_mutation(spec, |champion| {
            Some(BuildAction::Step {
                champion,
                position: index(usize_at(0)),
                direction: if usize_at(1) < 0 {
                    StepDirection::Up
                } else {
                    StepDirection::Down
                },
            })
        }),
        "toggleItem" => run_mutation(spec, |champion| {
            Some(BuildAction::ToggleItem {
                champion,
                position: index(usize_at(0)),
            })
        }),
        "remove" => run_mutation(spec, |champion| {
            Some(BuildAction::Remove {
                champion,
                position: index(usize_at(0)),
            })
        }),
        "addItem" => {
            // addItemToBuild refuses an item the shop does not offer here
            // before it touches the document; the page decides that.
            let db = fixture_db();
            let id = usize_at(0);
            let legal = db.item_allowed(id, &context(Some(champion_of(spec))), Purpose::Shop);
            run_mutation(spec, |champion| {
                legal.then_some(BuildAction::AddItem { champion, id })
            })
        }
        "toggleTag" => run_mutation(spec, |champion| {
            Some(BuildAction::ToggleTag {
                champion,
                tag: rest[0].as_str().expect("tag").to_owned(),
                add_only: rest[1].as_bool().expect("flag"),
            })
        }),
        "import" => run_mutation(spec, |champion| {
            Some(BuildAction::ImportItems {
                champion,
                ids: spec["ids"]
                    .as_array()
                    .map(|_| number_list(&spec["ids"]))
                    .unwrap_or_default(),
            })
        }),
        "importPro" => {
            let db = fixture_db();
            let pro = &rest[0];
            let final_build = number_list(&pro["finalBuild"]);
            let ids = pro_import_ids(&db, &final_build);
            run_mutation(spec, |champion| {
                Some(BuildAction::ImportPro {
                    champion,
                    name: pro["name"].as_str().map(str::to_owned),
                    ids,
                })
            })
        }
        "saveProFavorite" => {
            let db = fixture_db();
            let pro_match = &rest[0];
            let ids = pro_import_ids(&db, &number_list(&pro_match["finalBuild"]));
            // The saved `pro` object reads the raw match with the JS `||`
            // fallbacks; only `items` is filtered.
            let or = |key: &str, default: Value| match &pro_match[key] {
                Value::Null => default,
                value => value.clone(),
            };
            let name = pro_match["name"].as_str().filter(|name| !name.is_empty());
            let pro = json!({
                "name": name.unwrap_or("Match"),
                "runes": or("runes", json!({})),
                "spells": or("spells", json!([])),
                "skillOrder": or("skillOrder", json!([])),
                "finalBuild": or("finalBuild", json!([])),
            });
            run_mutation(spec, |champion| {
                Some(BuildAction::SaveProFavorite {
                    champion,
                    name: name.map(str::to_owned),
                    ids,
                    pro,
                    patch: pro_match["patch"].as_str().map(str::to_owned),
                    asset_version: Some(VERSION.to_owned()),
                })
            })
        }
        "rows" => rows_projection(spec),
        "chips" => chips_projection(spec),
        "tags" => tags_projection(spec),
        "popular" => {
            let db = fixture_db();
            let rows = popularity_rows(&spec["rec"]);
            let build_ids: Vec<i64> = rest[0]
                .as_array()
                .expect("build ids")
                .iter()
                .map(|id| {
                    id.as_i64()
                        .or_else(|| id.as_str().and_then(|text| text.parse().ok()))
                        .expect("an id")
                })
                .collect();
            let hits = popular_items(&db, &context(Some(champion_of(spec))), &rows, &build_ids);
            Value::Array(
                hits.iter()
                    .map(|hit| {
                        json!({
                            "id": hit.id,
                            "pickRate": hit.pick_rate,
                            "metric": hit.metric,
                            "name": hit.name,
                            "gold": hit.gold,
                        })
                    })
                    .collect(),
            )
        }
        "filterChamps" => {
            let hits = filter_champions(
                &champs_of(spec),
                rest[0].as_str().expect("query"),
                usize_at(1) as usize,
            );
            Value::Array(
                hits.iter()
                    .map(|hit| json!({ "id": hit.id, "name": hit.name }))
                    .collect(),
            )
        }
        "champByName" => champion_by_name(&champs_of(spec), rest[0].as_str().expect("query"))
            .map_or(Value::Null, |hit| json!({ "id": hit.id, "name": hit.name })),
        "grouped" => json!(grouped_number(usize_at(0), lang_of(spec))),
        "providerText" => json!(provider_diagnostic_text(
            rest[0].as_str().expect("text"),
            &t("builds.origin.meta", lang_of(spec))
        )),
        other => panic!("case {}: unknown op {other}", case.id),
    }
}

fn rows_projection(spec: &Value) -> Value {
    let lang = lang_of(spec);
    let champion = champion_of(spec);
    let db = fixture_db();
    let ctx = context(Some(champion));
    let data = start(spec);
    let list = BuildList::of(&data, champion);
    let entry = list.active_build();
    let owned = spec["owned"]
        .as_array()
        .map(|_| number_list(&spec["owned"]))
        .unwrap_or_default();
    let rows = entry.map_or_else(Vec::new, |entry| {
        row_views(
            &db,
            &ctx,
            entry,
            &owned,
            &skips_of(spec),
            manual_target_of(spec),
        )
    });
    let unavailable = t("builds.itemUnavailable", lang).into_owned();
    let projected: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut classes: Vec<&str> = Vec::new();
            if !row.available {
                classes.push("item-unavailable");
            }
            if row.target {
                classes.push("target");
            }
            match row.state {
                RowState::Off => classes.push("off"),
                RowState::Owned => classes.push("owned"),
                RowState::Next => classes.push("next"),
                RowState::Open => {}
            }
            classes.sort_unstable();
            let pick = |available_key: &str| {
                if row.available {
                    t(available_key, lang).into_owned()
                } else {
                    unavailable.clone()
                }
            };
            json!({
                "index": row.position,
                "classes": classes,
                "title": if row.available { String::new() } else { unavailable.clone() },
                "checked": row.state != RowState::Off,
                "disabled": !row.available,
                "checkboxTitle": pick("builds.includeItem"),
                "number": (row.position + 1).to_string(),
                "name": row.name,
                "nameTitle": pick("builds.setTarget"),
                "acquisition": if row.available { Value::Null } else { json!(unavailable) },
                "gold": row.gold.map_or(Value::Null, |gold| json!(format!("{} g", grouped_number(gold, lang)))),
                "badge": if row.target { json!(t("builds.target", lang)) } else { Value::Null },
            })
        })
        .collect();
    let origin = entry.and_then(origin_key);
    json!({
        "total": total_label(&db, &ctx, entry, lang),
        "originHidden": origin.is_none(),
        "origin": origin.map_or(String::new(), |key| t(key, lang).into_owned()),
        "source": spec["scope"]["name"],
        "rows": projected,
    })
}

fn chips_projection(spec: &Value) -> Value {
    let lang = lang_of(spec);
    let data = start(spec);
    let list = BuildList::of(&data, champion_of(spec));
    Value::Array(
        chip_views(&list)
            .iter()
            .map(|chip| {
                let mut classes = vec!["chip"];
                if chip.active {
                    classes.push("active");
                }
                if chip.fav {
                    classes.push("fav");
                }
                classes.sort_unstable();
                let mut parts = vec![json!({
                    "cls": if chip.fav { "chip-fav on" } else { "chip-fav" },
                    "text": "\u{2605}",
                    "title": t(if chip.fav { "builds.favTitleOn" } else { "builds.favTitleOff" }, lang),
                })];
                let plain = |cls: &str, text: String| json!({ "cls": cls, "text": text, "title": "" });
                parts.push(plain("chip-name", chip.name.clone()));
                if chip.fav {
                    parts.push(plain("chip-fav-badge", t("builds.favBadge", lang).into_owned()));
                }
                parts.push(plain("chip-count", chip.count.to_string()));
                parts.push(plain("chip-src", t(chip.source_key, lang).into_owned()));
                if let Some(patch) = &chip.patch {
                    parts.push(plain(
                        "tag",
                        t("builds.savedVersion", lang).replace("{patch}", patch),
                    ));
                }
                for tag in &chip.tags {
                    parts.push(plain("chip-tag", tag.clone()));
                }
                if chip.more_tags > 0 {
                    parts.push(plain("chip-tag", format!("+{}", chip.more_tags)));
                }
                json!({ "classes": classes, "parts": parts })
            })
            .collect(),
    )
}

fn tags_projection(spec: &Value) -> Value {
    let data = start(spec);
    let list = BuildList::of(&data, champion_of(spec));
    Value::Array(
        tag_chips(list.active_build())
            .iter()
            .map(|chip: &TagChip| {
                let mut classes = vec!["tag-chip"];
                if chip.on {
                    classes.push("on");
                }
                if chip.custom {
                    classes.push("custom");
                }
                if chip.add {
                    classes.push("add");
                }
                classes.sort_unstable();
                json!({ "classes": classes, "text": chip.text, "title": chip.title })
            })
            .collect(),
    )
}

#[test]
fn every_golden_case_is_reproduced() {
    let cases = load_golden("builds_model");
    assert!(
        cases.len() >= 150,
        "the golden file shrank: {}",
        cases.len()
    );
    for case in &cases {
        let actual = dispatch(case);
        let outcome = std::panic::catch_unwind(|| assert_json_close(&actual, &case.result));
        assert!(
            outcome.is_ok(),
            "case {} differs\n  rust: {actual}\n  js:   {}",
            case.id,
            case.result
        );
    }
}

/// Op families the golden file must keep covering, so a refactor of the case
/// module cannot silently drop one.
#[test]
fn the_golden_file_covers_every_mutation_and_view() {
    let cases = load_golden("builds_model");
    let count = |op: &str| {
        cases
            .iter()
            .filter(|case| case.args[0] == json!(op))
            .count()
    };
    for (op, minimum) in [
        ("new", 8),
        ("rename", 5),
        ("delete", 5),
        ("select", 3),
        ("setLive", 2),
        ("toggleFavorite", 4),
        ("move", 11),
        ("step", 5),
        ("toggleItem", 3),
        ("remove", 4),
        ("addItem", 5),
        ("toggleTag", 6),
        ("import", 4),
        ("importPro", 5),
        ("saveProFavorite", 8),
        ("rows", 18),
        ("chips", 4),
        ("tags", 2),
        ("popular", 5),
        ("filterChamps", 8),
        ("champByName", 6),
        ("grouped", 40),
        ("providerText", 16),
    ] {
        assert!(count(op) >= minimum, "op {op} has {} cases", count(op));
    }
}
