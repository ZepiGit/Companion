//! Shared helpers for the golden tests: load the oracle files and compare
//! their JSON against the Rust ports.
//!
//! Every test binary includes this module as its own `mod common`, so a helper
//! is dead in the binaries that do not use it even though the tree uses it.
#![allow(dead_code)]

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::item_status::ManifestNews;
use companion_core::items::ItemDb;
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_core::prefs::PrefStore;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// One recorded case from `tests/golden/<module>.json`
/// (`node tools/oracle/run.mjs` writes id, fn, args, result in this order).
#[derive(Deserialize, Clone)]
pub struct GoldenCase {
    pub id: String,
    #[serde(rename = "fn")]
    pub function: String,
    pub args: Value,
    pub result: Value,
}

#[derive(Deserialize)]
pub struct GoldenFile {
    pub module: String,
    pub cases: Vec<GoldenCase>,
}

/// Reads the golden file of one module and checks its `module` field.
pub fn load_golden(module: &str) -> Vec<GoldenCase> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join(format!("{module}.json"));
    let text = fs::read_to_string(path).expect("golden file exists (recorded golden)");
    let file: GoldenFile =
        serde_json::from_str(&text).expect("golden file matches the oracle schema");
    assert_eq!(
        file.module, module,
        "golden file carries the wrong module field"
    );
    file.cases
}

/// [`load_golden`] parsed once per test binary: the large golden files are
/// read by many tests, and they are frozen, so every test can share one copy.
pub fn golden(module: &'static str) -> &'static [GoldenCase] {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, &'static [GoldenCase]>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache
        .entry(module)
        .or_insert_with(|| Vec::leak(load_golden(module)))
}

/// Golden equality: numbers match within 1e-9 (the JS oracle prints doubles),
/// everything else — strings, bools, null, structure, object key sets — exact.
pub fn assert_json_close(actual: &Value, expected: &Value) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (
                a.as_f64().expect("finite JSON number"),
                b.as_f64().expect("finite JSON number"),
            );
            assert!((a - b).abs() <= 1e-9, "number differs: {a} vs {b}");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(
                a.len(),
                b.len(),
                "array length differs: {actual} vs {expected}"
            );
            for (x, y) in a.iter().zip(b) {
                assert_json_close(x, y);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(
                a.len(),
                b.len(),
                "object key set differs: {actual} vs {expected}"
            );
            for (key, x) in a {
                let y = b
                    .get(key)
                    .unwrap_or_else(|| panic!("object key {key} missing on the expected side"));
                assert_json_close(x, y);
            }
        }
        _ => assert_eq!(actual, expected, "JSON values differ"),
    }
}

/// Golden equality with the case id in the message, so a red run names its
/// offender; the numeric tolerance stays with `assert_json_close`.
pub fn assert_case(case_id: &str, actual: &Value, expected: &Value) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_json_close(actual, expected);
    }));
    if let Err(panic) = result {
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        panic!("case {case_id} diverges: {message}");
    }
}

/// Runs every recorded case through the port and compares it with the golden;
/// the case id reaches the panic message through `assert_case`.
/// The golden files are frozen, so the count is exact: a case lost in a bad
/// merge fails here instead of shrinking the replay silently.
pub fn check(cases: &[GoldenCase], expected: usize, run: impl Fn(&GoldenCase) -> Value) {
    assert_eq!(
        cases.len(),
        expected,
        "the golden file must record exactly {expected} cases"
    );
    for case in cases {
        assert_case(&case.id, &run(case), &case.result);
    }
}

/// The `store` half of an oracle case as a pref snapshot for `overlay`.
pub fn prefs_of(spec: &Value) -> PrefStore {
    let store: BTreeMap<String, String> = spec["store"]
        .as_object()
        .map(|store| {
            store
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().expect("raw string").to_owned()))
                .collect()
        })
        .unwrap_or_default();
    PrefStore::with_snapshot("overlay", store)
}

/// The recorded case with `id`; a golden file that lost it fails by name.
pub fn case<'a>(cases: &'a [GoldenCase], id: &str) -> &'a GoldenCase {
    cases
        .iter()
        .find(|case| case.id == id)
        .unwrap_or_else(|| panic!("the golden file records `{id}`"))
}

/// The champion catalog of a recorded profile case: the version and table of
/// the oracle, or the `champs` override a case names instead.
pub fn assets_of(catalog: &Value, champs: Option<&Value>) -> Assets {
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

/// The language a spec names; the recorded profile cases carry only known
/// codes, so an unknown one is a broken golden file, not English.
pub fn lang_of(spec: &Value) -> Lang {
    Lang::from_code(spec["lang"].as_str().unwrap_or("en")).expect("a language")
}

/// The language a spec names, leniently: a missing or unknown code reads as
/// English, the way the shell's `uiLang` fallback does.
pub fn lang_of_or_en(spec: &Value) -> Lang {
    spec["lang"]
        .as_str()
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En)
}

/// The language of a code the case names; an unknown code is a broken
/// fixture, not English.
pub fn lang_of_code(code: &str) -> Lang {
    Lang::from_code(code).expect("a known language")
}

/// The manifest answer the load tests answer with: a patch, due again after
/// `recheck_after_ms`, no predecessor named.
pub fn manifest_news(version: &str, recheck_after_ms: u64) -> ManifestNews {
    ManifestNews {
        version: Some(version.to_owned()),
        stale: false,
        recheck_after_ms: Some(recheck_after_ms),
        previous: None,
    }
}

/// Every named case is still recorded; a dropped case fails by name instead
/// of silently shrinking the golden file.
pub fn assert_cases_present(cases: &[GoldenCase], ids: &[&str]) {
    for id in ids {
        assert!(
            cases.iter().any(|case| case.id == *id),
            "golden file is missing {id}"
        );
    }
}

/// The `get_static_meta` reply for a case's `champs` table ({id: slug}).
pub fn champion_meta_of(spec: &Value) -> Option<Value> {
    spec["champs"].as_object().map(|champs| {
        let champions: serde_json::Map<String, Value> = champs
            .iter()
            .map(|(id, slug)| (id.clone(), json!({ "slug": slug })))
            .collect();
        json!({ "champions": champions })
    })
}

/// The preview catalog of a case: the fixture normalized, the case's edits
/// applied, reached through the same constructor the host replies use.
pub fn preview_item_db(edits: &Value, meta: Option<&Value>) -> ItemDb {
    // The normalization is pure, so it runs once per test binary.
    static NORMALIZED: OnceLock<Value> = OnceLock::new();
    let mut items = NORMALIZED
        .get_or_init(|| {
            let fixture = preview_fixture();
            let normalized = ItemDb::from_data_dragon(
                &fixture["dataDragon"],
                Some(&fixture["evidence"]),
                "16.18.1",
                "en_US",
            )
            .expect("the preview catalog normalizes");
            serde_json::to_value(normalized.items()).expect("items serialize")
        })
        .clone();
    apply_edits(&mut items, edits);
    item_db_from_replies(&items, meta).expect("the edited table is a catalog")
}

/// Deserialises one golden argument into its typed form.
pub fn parse<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).expect("typed argument")
}

/// The preview item catalog the overlay oracle cases run against.
pub fn preview_fixture() -> Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE
        .get_or_init(|| {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/items-preview-16.18.1.json");
            serde_json::from_str(&fs::read_to_string(path).expect("preview catalog exists"))
                .expect("preview catalog is JSON")
        })
        .clone()
}

/// `{ path, set } | { path, delete: true } | { path, copy }` on dotted (or
/// bare) paths, the edit list of the oracle cases. Every parent along the path
/// is an object; `copy` names a sibling of the last path segment and puts a
/// deep copy of it there.
pub fn apply_edits(root: &mut Value, edits: &Value) {
    for edit in edits.as_array().into_iter().flatten() {
        let path = edit["path"].as_str().expect("edit path");
        let mut keys: Vec<&str> = path.split('.').collect();
        let last = keys.pop().expect("a path");
        let mut parent = &mut *root;
        for key in keys {
            parent = &mut parent[key];
        }
        let map = parent.as_object_mut().expect("an object to edit");
        if let Some(value) = edit.get("set") {
            map.insert(last.to_owned(), value.clone());
        } else if let Some(sibling) = edit.get("copy").and_then(Value::as_str) {
            let copy = map[sibling].clone();
            map.insert(last.to_owned(), copy);
        } else {
            assert_eq!(edit["delete"], json!(true), "unknown edit {edit}");
            map.remove(last);
        }
    }
}

/// The ids of the cases whose run diverges from `expected`, all of them, so
/// one red run names every offender. `expected` returning `None` skips the
/// case without running it (cases another binary replays). A panic from
/// `run` itself is not caught: only the comparison may diverge.
pub fn diverging_cases(
    cases: &[GoldenCase],
    run: impl Fn(&GoldenCase) -> Value,
    expected: impl Fn(&GoldenCase) -> Option<Value>,
) -> Vec<&str> {
    cases
        .iter()
        .filter_map(|case| {
            let expected = expected(case)?;
            let actual = run(case);
            std::panic::catch_unwind(|| assert_json_close(&actual, &expected))
                .is_err()
                .then_some(case.id.as_str())
        })
        .collect()
}
