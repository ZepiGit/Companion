//! Golden test for the `assets_url` module: every case in
//! `tests/golden/assets_url.json` (recorded from the running JS) must be
//! reproduced by the Rust port of the URL builders.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::assets_url::Assets;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Builds the `Assets` state the spec describes — the same fields the oracle
/// bridge installs on LolData (`tools/oracle/cases/assets_url.mjs`). The spec
/// rows carry exactly the fields the builders read; everything else starts
/// default, like a row the commands never filled.
fn assets_of(spec: &Value) -> Assets {
    fn opt_str(spec: &Value, key: &str) -> Option<String> {
        spec[key].as_str().map(str::to_owned)
    }
    fn str_field(row: &Value, key: &str) -> String {
        row.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }
    fn opt_str_field(row: &Value, key: &str) -> Option<String> {
        row.get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }
    fn table<T>(spec: &Value, key: &str, row_of: impl Fn(&Value) -> T) -> Option<BTreeMap<i64, T>> {
        spec.get(key).map(|rows| {
            rows.as_object()
                .expect("spec table is an object")
                .iter()
                .map(|(id, row)| {
                    (
                        id.parse::<i64>().expect("spec id is an integer"),
                        row_of(row),
                    )
                })
                .collect()
        })
    }
    Assets {
        version: opt_str(spec, "version"),
        item_version: opt_str(spec, "itemVersion"),
        meta_version: opt_str(spec, "metaVersion"),
        items: table(spec, "items", |row| {
            use companion_core::assets_url::ItemEntry;
            ItemEntry {
                name: str_field(row, "name"),
                gold: row.get("gold").and_then(Value::as_i64).unwrap_or_default(),
                image: opt_str_field(row, "image"),
                maps: row
                    .get("maps")
                    .map(|maps| serde_json::from_value(maps.clone()).expect("maps parse"))
                    .unwrap_or_default(),
                sr: row.get("sr").and_then(Value::as_bool).unwrap_or_default(),
                from: row
                    .get("from")
                    .map(|from| serde_json::from_value(from.clone()).expect("from parses"))
                    .unwrap_or_default(),
                tags: row
                    .get("tags")
                    .map(|tags| serde_json::from_value(tags.clone()).expect("tags parse"))
                    .unwrap_or_default(),
                asset_version: opt_str_field(row, "assetVersion"),
            }
        }),
        champs: table(spec, "champs", |row| {
            use companion_core::assets_url::ChampionAsset;
            ChampionAsset {
                slug: str_field(row, "slug"),
                name: str_field(row, "name"),
                title: str_field(row, "title"),
                abilities: row
                    .get("abilities")
                    .map(|abilities| {
                        serde_json::from_value(abilities.clone()).expect("abilities parse")
                    })
                    .unwrap_or_default(),
            }
        }),
        runes: table(spec, "runes", |row| {
            use companion_core::assets_url::RuneAsset;
            RuneAsset {
                icon: str_field(row, "icon"),
                name: str_field(row, "name"),
                tree: row.get("tree").and_then(Value::as_i64),
            }
        }),
        spells: table(spec, "spells", |row| {
            use companion_core::assets_url::SpellAsset;
            SpellAsset {
                img: str_field(row, "img"),
                name: str_field(row, "name"),
            }
        }),
        rune_trees: None,
    }
}

fn opt_json(url: Option<String>) -> Value {
    url.map(Value::String).unwrap_or(Value::Null)
}

/// Builds one champion row tolerantly: the spec's object-path case (and the
/// URL-focused spec tables) carry only the fields the builders read.
fn champ_row(row: &Value) -> companion_core::assets_url::ChampionAsset {
    use companion_core::assets_url::ChampionAsset;
    let str_field = |key: &str| {
        row.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    ChampionAsset {
        slug: str_field("slug"),
        name: str_field("name"),
        title: str_field("title"),
        abilities: row
            .get("abilities")
            .map(|abilities| serde_json::from_value(abilities.clone()).expect("abilities parse"))
            .unwrap_or_default(),
    }
}

/// One recorded case → the Rust builder call with the same spec state.
fn evaluate(case: &common::GoldenCase) -> Value {
    let args = case.args.as_array().expect("args are an array");
    let op = args[0].as_str().expect("op name");
    let assets = assets_of(&args[1]);
    let rest: &[Value] = &args[2..];
    let id = |index: usize| rest[index].as_i64().expect("integer id");
    let key = |index: usize| {
        rest.get(index)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    match op {
        "iconUrl" => opt_json(assets.icon_url(id(0))),
        "itemIconUrl" => opt_json(assets.item_icon_url(id(0))),
        "champById" => match assets.champ_by_id(id(0)) {
            Some(champ) => serde_json::to_value(champ).expect("champ serializes"),
            None => Value::Null,
        },
        "champIconUrl" => opt_json(assets.champ_icon_url(id(0))),
        "abilityIconUrl" => match &rest[0] {
            // The object path of ui/shared.js:655: a champion row instead of
            // an id.
            Value::Object(_) => opt_json(assets.ability_icon_url_of(&champ_row(&rest[0]), &key(1))),
            _ => opt_json(assets.ability_icon_url(id(0), &key(1))),
        },
        "runeIconUrl" => opt_json(assets.rune_icon_url(id(0))),
        "runeShardIconUrl" => opt_json(assets.rune_shard_icon_url(id(0))),
        "spellIconUrl" => opt_json(assets.spell_icon_url(id(0))),
        "profileIconUrl" => opt_json(assets.profile_icon_url(id(0))),
        "profileIconFallbackUrl" => opt_json(assets.profile_icon_fallback_url(id(0))),
        "profileBackgroundUrl" => {
            let skin = rest[0]
                .get("backgroundSkinId")
                .and_then(Value::as_i64)
                .expect("backgroundSkinId");
            opt_json(assets.profile_background_url(skin))
        }
        other => panic!("unknown op {other}"),
    }
}

#[test]
fn the_url_builders_match_the_running_js() {
    let cases = load_golden("assets_url");
    assert!(cases.len() >= 50, "the golden file carries the URL matrix");
    for case in &cases {
        assert_eq!(case.function, "Date.__assetsUrlOracle");
        let result = evaluate(case);
        // Name the case before the comparison panics, so a red run points at it.
        std::panic::catch_unwind(|| assert_json_close(&result, &case.result))
            .unwrap_or_else(|_| panic!("case {} diverges from the golden", case.id));
    }
}

/// The parse side of the two command responses the data layer loads: both
/// producers (backend `get_static_meta`/`get_item_db`, preview mock) emit this
/// shape and both must parse into the entry types.
#[test]
fn parse_static_meta_from_both_producers() {
    // Backend shape (crates/companion-backend/src/static_data.rs parse_meta):
    // full champion rows, rune trees flattened, spells by numeric id.
    let backend = json!({
        "version": "16.18.1",
        "champions": {
            "131": {
                "slug": "Diana", "name": "Diana", "title": "Scorn of the Moon",
                "blurb": "", "tags": ["Fighter"], "info": null, "stats": null,
                "abilities": { "Q": "DianaQ.png" },
            }
        },
        "runes": {
            "8100": { "icon": "perk-images/Styles/7200_Domination.png", "name": "Domination" },
            "8112": { "icon": "perk-images/Styles/Domination/Electrocute/Electrocute.png", "name": "Electrocute", "tree": 8100 },
        },
        "spells": { "14": { "img": "SummonerIgnite.png", "name": "Ignite" } },
    });
    let meta = companion_core::assets_url::StaticMeta::from_value(&backend)
        .expect("the backend shape parses");
    assert_eq!(meta.version, "16.18.1");
    let diana = &meta.champions[&131];
    assert_eq!(diana.slug, "Diana");
    assert_eq!(
        diana.abilities.get("Q").map(String::as_str),
        Some("DianaQ.png")
    );
    assert_eq!(meta.runes[&8112].tree, Some(8100));
    assert_eq!(meta.runes[&8100].tree, None);
    assert_eq!(meta.spells[&14].img, "SummonerIgnite.png");

    // Preview mock shape (tools/preview/mock-bootstrap.js get_static_meta):
    // compact champion rows without abilities.
    let mock = json!({
        "version": "16.18.1",
        "champions": { "222": { "slug": "Jinx", "name": "Jinx", "title": "the Loose Cannon", "tags": ["Marksman"] } },
        "runes": { "8112": { "icon": "perk-images/Styles/Domination/Electrocute/Electrocute.png", "name": "Electrocute", "tree": 8100 } },
        "spells": { "14": { "img": "SummonerIgnite.png", "name": "Ignite" } },
    });
    let meta =
        companion_core::assets_url::StaticMeta::from_value(&mock).expect("the mock shape parses");
    assert!(meta.champions[&222].abilities.is_empty());
}

/// The answer of the real backend parser for a real runesReforged.json
/// (`companion-ipc/tests/fixtures/static_meta_backend.json`).
fn backend_meta_answer() -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../companion-ipc/tests/fixtures/static_meta_backend.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("fixture readable"))
        .expect("fixture is JSON")
}

#[test]
fn the_meta_keeps_the_rune_trees_of_the_backend_answer() {
    use companion_core::assets_url::StaticMeta;
    let meta = StaticMeta::from_value(&backend_meta_answer()).expect("the answer parses");
    let trees = meta.rune_trees.expect("the trees are kept");
    let ids: Vec<Option<i64>> = trees.iter().map(|tree| tree.id.get()).collect();
    assert_eq!(ids, [8100, 8300, 8000, 8400, 8200].map(Some));
    let keystones: Vec<Option<i64>> = trees[2].slots()[0]
        .runes()
        .iter()
        .map(|rune| rune.id.get())
        .collect();
    assert_eq!(keystones, [8005, 8008, 8021, 8010].map(Some));
    assert_eq!(trees[2].slots().len(), 4);
}

#[test]
fn a_meta_without_a_tree_list_has_no_trees() {
    use companion_core::assets_url::StaticMeta;
    let mut answer = backend_meta_answer();
    answer
        .as_object_mut()
        .expect("an object")
        .remove("runeTrees");
    let meta = StaticMeta::from_value(&answer).expect("an older producer parses");
    assert_eq!(meta.rune_trees, None, "no key: no trees");
    for not_a_list in [json!(null), json!({ "id": 8000 }), json!("trees")] {
        answer["runeTrees"] = not_a_list;
        let meta = StaticMeta::from_value(&answer).expect("parses");
        assert_eq!(meta.rune_trees, None, "only a list is a tree document");
    }
    answer["runeTrees"] = json!([]);
    let meta = StaticMeta::from_value(&answer).expect("parses");
    assert_eq!(meta.rune_trees, Some(vec![]), "an empty list is a list");
}

#[test]
fn parse_item_db_from_both_producers() {
    // Backend shape (companion_core::items::Item serialised): full row.
    let backend = json!({
        "3074": {
            "name": "Ravenous Hydra", "gold": 3300, "image": "3074.png",
            "maps": { "11": true }, "sr": true, "from": [3077], "specialRecipe": 0,
            "final": true, "purchasable": true, "inStore": true,
            "tags": ["Damage", "Active"], "consumable": false,
            "acquisition": "purchase", "assetVersion": "16.18.1", "locale": "en_US",
            "provenance": {
                "schema": "dd-item+cdragon-itemdata-v1", "dataDragon": "16.18.1",
                "cDragonPatch": "16.18", "plugin": "items.json", "catalog": "items.cdtb.bin.json",
                "variantKnown": true, "epicness": null, "requiredLevel": null,
            },
        }
    });
    let items =
        companion_core::assets_url::parse_item_db(&backend).expect("the backend shape parses");
    let hydra = &items[&3074];
    assert_eq!(hydra.name, "Ravenous Hydra");
    assert_eq!(hydra.gold, 3300);
    assert_eq!(hydra.asset_version.as_deref(), Some("16.18.1"));

    // Preview mock shape (tools/preview/mock-bootstrap.js get_item_db):
    // compact row without assetVersion.
    let mock = json!({
        "3003": {
            "name": "Archangel's Staff", "gold": 2700, "image": "3003.png",
            "maps": { "11": true }, "sr": true, "from": [], "tags": ["Mage"],
        }
    });
    let items = companion_core::assets_url::parse_item_db(&mock).expect("the mock shape parses");
    let staff = &items[&3003];
    assert_eq!(staff.name, "Archangel's Staff");
    assert_eq!(staff.asset_version, None);
}

/// The patch pill shows `^\d+\.\d+` of the loaded version (ui/main.js
/// refreshPatchPill); anything that does not start with two numeric parts
/// hides the pill.
#[test]
fn patch_prefix_keeps_the_first_two_numeric_parts() {
    use companion_core::assets_url::patch_prefix;
    assert_eq!(patch_prefix("16.18.1").as_deref(), Some("16.18"));
    assert_eq!(patch_prefix("16.18").as_deref(), Some("16.18"));
    assert_eq!(patch_prefix("9.7.1").as_deref(), Some("9.7"));
    assert_eq!(patch_prefix("16.18.1-rc").as_deref(), Some("16.18"));
    assert_eq!(patch_prefix("16").as_deref(), None, "one part is no patch");
    assert_eq!(patch_prefix("").as_deref(), None);
    assert_eq!(
        patch_prefix("v16.18.1").as_deref(),
        None,
        "anchored at the start"
    );
    assert_eq!(patch_prefix("16.x").as_deref(), None);
    assert_eq!(patch_prefix(".18").as_deref(), None);
}

#[test]
fn parse_rejects_shapeless_responses() {
    assert!(companion_core::assets_url::StaticMeta::from_value(&json!({})).is_err());
    assert!(companion_core::assets_url::parse_item_db(&json!([])).is_err());
}

#[test]
fn a_60000_range_id_takes_the_base_champions_icon() {
    use companion_core::assets_url::StaticMeta;
    // The 60xxx block names the base champion: `champ_by_id` subtracts 60000.
    // The icon builder has to follow the same rule instead of failing on the
    // raw id (Ticket 78, gap 51).
    let meta = StaticMeta::from_value(&json!({
        "version": "16.18.1",
        "champions": {
            "15": { "slug": "Sivir", "name": "Sivir", "title": "the Battle Mistress" },
        },
        "runes": {},
        "spells": {},
    }))
    .expect("the answer parses");
    let assets = Assets::from_catalogs(None, Some(meta));
    let icon = assets.champ_icon_url(60015);
    assert_eq!(
        assets.champ_icon_url(15),
        icon,
        "both ids take the same row"
    );
    assert_eq!(
        icon.as_deref(),
        Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/champion/Sivir.png")
    );
    assert_eq!(
        assets.champ_icon_url(60016),
        None,
        "the range alone is no champion: 60016 needs a base row 16"
    );
    assert_eq!(
        assets.champ_icon_url(61015),
        None,
        "the range ends at 60999"
    );
}
