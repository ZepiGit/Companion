//! The item freshness of `LolData.load` across the host seam, end to end.
//!
//! Every `item-load-*` case of `companion-core/tests/golden/overlay_next_buy.json`
//! is a script the running JS went through (`tools/oracle/cases/overlay_next_buy.mjs`,
//! op `itemLoad`): loads against a stubbed network, clock moves, network
//! changes. Here the same script runs through the real loader of this crate
//! (`static_data::item_db_load` against a fake fetcher serving the same
//! network), the reply crosses the seam as the JSON the command writes for
//! `withStatus`, the consumer parses it with `companion-ipc` and keeps the
//! books with `companion_core::item_status`, as the overlay catalog and the
//! app data layer do (a new table keeps the rows of the old one it lacks).
//! After every step the status, the two patches, the table's language, the
//! evidence flag, the table size, whether a live tick needs evidence, how long
//! until it asks again and, for a case with a `probe`, the row of that id and
//! its shop verdict must equal what the JS recorded.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use companion_backend::fetch::{Fetch, FetchError};
use companion_backend::static_data;
use companion_core::item_status::{evidence_complete_of, ItemAsk, ItemLoads, Manifest};
use companion_core::items::{ItemContext, ItemDb, Purpose};
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_ipc::payloads::catalog::{ItemDbPayload, StaticLoadFailure};
use serde_json::{json, Value};

const DD: &str = "https://ddragon.leagueoflegends.com";
const CD: &str = "https://raw.communitydragon.org";
const PLUGIN_PATH: &str = "/plugins/rcp-be-lol-game-data/global/default/v1/items.json";
const CATALOG_PATH: &str = "/game/items.cdtb.bin.json";

fn checked_in(path: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
    serde_json::from_str(&std::fs::read_to_string(&path).expect("file readable"))
        .expect("file is JSON")
}

fn preview_fixture() -> Value {
    checked_in("../../ui/tests/fixtures/items-preview-16.18.1.json")
}

/// The stubbed network of a case, changed by its `network` steps.
struct Network {
    spec: Mutex<Value>,
    fixture: Value,
}

/// An answer of the stubbed network: a body, or an HTTP status with an
/// optional `Retry-After` in seconds.
#[derive(Debug, PartialEq)]
enum Answer {
    Body(Value),
    Status(u16, Option<u64>),
}

/// `responseOf` of the oracle.
fn answer_of(answer: &Value, body: &Value, thin: Value) -> Answer {
    let (kind, status, retry_after) = match answer {
        Value::Number(status) => (None, status.as_u64(), None),
        Value::Object(spec) => (
            spec.get("kind").and_then(Value::as_str),
            spec.get("status").and_then(Value::as_u64),
            spec.get("retryAfter").and_then(Value::as_u64),
        ),
        Value::String(kind) => (Some(kind.as_str()), None, None),
        other => panic!("unknown answer {other}"),
    };
    if let Some(status) = status {
        return Answer::Status(status as u16, retry_after);
    }
    match kind.unwrap_or("ok") {
        "missing" => Answer::Status(404, None),
        "ok" | "full" => Answer::Body(body.clone()),
        "empty" => Answer::Body(if body.is_array() {
            json!([])
        } else {
            json!({})
        }),
        "thin" => Answer::Body(thin),
        other => panic!("unknown answer kind {other}"),
    }
}

impl Network {
    /// `routeOf` of the oracle.
    fn route(&self, url: &str) -> Answer {
        let spec = self.spec.lock().expect("network").clone();
        if url == format!("{DD}/api/versions.json") {
            return match &spec["versions"] {
                Value::Array(_) => Answer::Body(spec["versions"].clone()),
                other => answer_of(other, &Value::Null, Value::Null),
            };
        }
        if let Some(rest) = url.strip_prefix(&format!("{DD}/cdn/")) {
            let mut parts = rest.split('/');
            let patch = parts.next().expect("patch");
            assert_eq!(parts.next(), Some("data"), "unrouted {url}");
            let locale = parts.next().expect("locale");
            assert_eq!(parts.next(), Some("item.json"), "unrouted {url}");
            let listed = spec["versions"]
                .as_array()
                .is_some_and(|versions| versions.iter().any(|version| version == patch));
            let answer = spec["items"]
                .get(format!("{patch}:{locale}"))
                .or_else(|| spec["items"].get(patch))
                .cloned()
                .unwrap_or_else(|| json!(if listed { "ok" } else { "missing" }));
            let mut body = self.fixture["dataDragon"].clone();
            body["version"] = json!(patch);
            if let (Some(rows), Some(removed)) = (
                body["data"].as_object_mut(),
                spec["removed"][patch].as_array(),
            ) {
                for id in removed.iter().filter_map(Value::as_str) {
                    rows.remove(id);
                }
            }
            return answer_of(&answer, &body, Value::Null);
        }
        let rest = url
            .strip_prefix(&format!("{CD}/"))
            .unwrap_or_else(|| panic!("unrouted {url}"));
        let (patch, path) = rest.split_once('/').expect("a patch and a path");
        let path = format!("/{path}");
        let (part, thin) = if path == PLUGIN_PATH {
            ("plugin", json!([{ "id": 1001, "iconPath": "" }]))
        } else if path == CATALOG_PATH {
            (
                "catalog",
                json!({ "Items/1001": { "itemID": 1001, "__type": "Other" } }),
            )
        } else {
            panic!("unrouted {url}")
        };
        let answer = spec["evidence"][patch]
            .get(part)
            .cloned()
            .unwrap_or_else(|| json!("full"));
        answer_of(&answer, &self.fixture["evidence"][part], thin)
    }
}

impl Fetch for Network {
    async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        match self.route(url) {
            Answer::Body(body) => Ok(serde_json::to_vec(&body).expect("body serializes")),
            Answer::Status(status, retry_after) => Err(FetchError::Status {
                status,
                url: url.to_owned(),
                retry_after: retry_after
                    .map(|seconds| SystemTime::now() + Duration::from_secs(seconds)),
            }),
        }
    }
}

/// The clock both sides read: the loader as an `Instant`, the consumer in ms.
#[derive(Clone)]
struct TestClock {
    origin: Instant,
    offset_ms: Arc<Mutex<u64>>,
}

impl TestClock {
    fn new() -> Self {
        Self {
            origin: Instant::now(),
            offset_ms: Arc::new(Mutex::new(0)),
        }
    }

    fn now_ms(&self) -> u64 {
        *self.offset_ms.lock().expect("clock")
    }

    fn instant(&self) -> Instant {
        self.origin + Duration::from_millis(self.now_ms())
    }

    fn advance(&self, ms: u64) {
        *self.offset_ms.lock().expect("clock") += ms;
    }
}

/// The global caches of the loader (manifest, evidence) belong to one case at
/// a time.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The consumer side: what the overlay catalog and the app keep.
#[derive(Default)]
struct Consumer {
    manifest: Manifest,
    loads: ItemLoads<String>,
    table: Option<ItemDb>,
    evidence_complete: Option<bool>,
    /// A load completed once (`LolData.itemStatus` is set).
    settled: bool,
}

impl Consumer {
    async fn load(
        &mut self,
        network: &Network,
        dir: &std::path::Path,
        clock: &TestClock,
        locale: &str,
    ) {
        let now = clock.now_ms();
        let ItemAsk::Begin(generation) = self.loads.request(locale.to_owned(), &self.manifest, now)
        else {
            return;
        };
        let order = self.manifest.call();
        let loader_clock = clock.clone();
        // Only a cold start may take the predecessor (`allowFallback`).
        let cold = self.table.is_none();
        let result = static_data::item_db_load_with(
            network,
            dir,
            locale,
            move || loader_clock.instant(),
            cold,
        )
        .await;
        let now = clock.now_ms();
        self.settled = true;
        match result {
            Ok(load) => {
                // The reply as the command writes it for `withStatus`.
                let payload = ItemDbPayload::from_reply(static_data::item_db_reply(&load))
                    .expect("an envelope");
                let db = item_db_from_replies(&payload.items, None).expect("a table");
                let report = payload.report(|| evidence_complete_of(&db));
                let db = db.with_versions(
                    report
                        .manifest
                        .as_ref()
                        .and_then(|news| news.version.clone()),
                    report.version.clone(),
                );
                if let Some(news) = &report.manifest {
                    if self.manifest.hear(order, news, now) {
                        self.loads.heard(&self.manifest);
                    }
                }
                if self
                    .loads
                    .installed(generation, &report, &self.manifest, now)
                    .is_table()
                {
                    self.evidence_complete = Some(report.evidence_complete);
                    let db = match &self.table {
                        Some(held) => db.merged_over(held),
                        None => db,
                    };
                    self.table = Some(db);
                }
            }
            Err(failure) => {
                let failure =
                    StaticLoadFailure::from_error_text(&static_data::failure_text(&failure));
                let report = failure.report();
                if let Some(news) = &report.manifest {
                    if self.manifest.hear(order, news, now) {
                        self.loads.heard(&self.manifest);
                    }
                }
                self.loads.failed(generation, &report, &self.manifest, now);
            }
        }
    }

    /// The row of `id` as the table in use keeps it and whether the Rift
    /// shop may sell it, the `probe` of the oracle.
    fn probe(&self, id: i64) -> Value {
        let Some((db, item)) = self.table.as_ref().and_then(|db| Some((db, db.item(id)?))) else {
            return Value::Null;
        };
        let context = ItemContext::from_json(&json!({ "mode": "RIFT", "mapId": 11 }));
        let verdict = db.availability(id, &context, Purpose::Shop);
        json!({
            "name": item.name,
            "assetVersion": item.asset_version,
            "legal": verdict.legal,
            "reason": verdict.reason,
        })
    }

    fn record(&self, step: &str, now: u64) -> Value {
        let status = self.loads.status();
        let table = self.table.as_ref();
        json!({
            "step": step,
            "state": self.settled.then(|| status.as_str()),
            "itemVersion": self.loads.table_version(),
            "version": self.manifest.version(),
            "locale": self.loads.table_locale(),
            "evidenceComplete": table.and(self.evidence_complete),
            "itemCount": table.map_or(0, |db| db.items().len()),
            "needsEvidence": status.needs_evidence(),
            "tickDueAfterMs": self
                .loads
                .tick_due_ms(&self.manifest)
                .map(|due| due.saturating_sub(now)),
        })
    }
}

async fn run_case(case: &Value) -> Vec<Value> {
    let spec = &case["args"][1];
    let network = Network {
        spec: Mutex::new(spec["network"].clone()),
        fixture: preview_fixture(),
    };
    let dir = std::env::temp_dir().join(format!(
        "companion-item-freshness-{}-{}",
        case["id"].as_str().expect("id"),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    static_data::clear_version_cache();
    static_data::clear_evidence_cache();
    let clock = TestClock::new();
    let mut consumer = Consumer::default();
    let mut locale = "en_US".to_owned();
    let mut out = Vec::new();
    for (index, step) in spec["steps"].as_array().expect("steps").iter().enumerate() {
        let op = step["op"].as_str().expect("op");
        match op {
            "load" => consumer.load(&network, &dir, &clock, &locale).await,
            "advance" => clock.advance(step["ms"].as_u64().expect("ms")),
            "network" => {
                let mut current = network.spec.lock().expect("network");
                if let Some(versions) = step.get("versions") {
                    current["versions"] = versions.clone();
                }
                for part in ["items", "evidence"] {
                    if let Some(changes) = step.get(part).and_then(Value::as_object) {
                        if !current[part].is_object() {
                            current[part] = json!({});
                        }
                        for (key, value) in changes {
                            current[part][key] = value.clone();
                        }
                    }
                }
            }
            "locale" => locale = step["value"].as_str().expect("locale").to_owned(),
            other => panic!("unknown step {other}"),
        }
        let mut record = consumer.record(&format!("{index}:{op}"), clock.now_ms());
        if let Some(id) = spec["probe"].as_i64() {
            record["probe"] = consumer.probe(id);
        }
        out.push(record);
    }
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// The JS record without what has no counterpart here: the URLs the step
/// fetched (the loader serves versioned documents from its disk cache, the
/// browser's cache is outside the oracle's stub).
fn comparable(expected: &Value) -> Vec<Value> {
    expected
        .as_array()
        .expect("steps")
        .iter()
        .map(|step| {
            let mut step = step.clone();
            step.as_object_mut()
                .expect("a step record")
                .remove("fetched");
            step
        })
        .collect()
}

#[tokio::test]
async fn every_item_load_script_of_the_js_golden_ends_in_the_same_books() {
    let _serial = SERIAL.lock().await;
    let golden = checked_in("../companion-core/tests/golden/overlay_next_buy.json");
    let cases: Vec<&Value> = golden["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .filter(|case| case["args"][0] == "itemLoad")
        .collect();
    assert!(
        cases.len() >= 17,
        "the golden file records the item load scripts"
    );
    let mut diverging = Vec::new();
    for case in cases {
        let actual = run_case(case).await;
        let expected = comparable(&case["result"]);
        if actual != expected {
            diverging.push(format!(
                "{}:\n  actual   {}\n  expected {}",
                case["id"],
                serde_json::to_string(&actual).expect("json"),
                serde_json::to_string(&expected).expect("json")
            ));
        }
    }
    assert!(
        diverging.is_empty(),
        "{} script(s) diverge from the JS:\n{}",
        diverging.len(),
        diverging.join("\n")
    );
}

#[test]
fn the_network_of_the_oracle_is_routed_like_the_js() {
    let network = Network {
        spec: Mutex::new(json!({
            "versions": ["16.19.1", "16.18.1"],
            "items": { "16.19.1": "missing", "16.18.1:de_DE": { "status": 429, "retryAfter": 300 } },
            "evidence": { "16.18": { "plugin": "empty", "catalog": "thin" } },
            "removed": { "16.18.1": ["1001"] },
        })),
        fixture: preview_fixture(),
    };
    match network.route(&format!("{DD}/cdn/16.18.1/data/es_ES/item.json")) {
        Answer::Body(body) => {
            assert!(body["data"].get("1001").is_none(), "a removed id is gone");
            assert!(body["data"].get("3020").is_some());
        }
        other => panic!("the listed patch serves its table, got {other:?}"),
    }
    assert_eq!(
        network.route(&format!("{DD}/api/versions.json")),
        Answer::Body(json!(["16.19.1", "16.18.1"]))
    );
    assert_eq!(
        network.route(&format!("{DD}/cdn/16.19.1/data/en_US/item.json")),
        Answer::Status(404, None)
    );
    match network.route(&format!("{DD}/cdn/16.18.1/data/en_US/item.json")) {
        Answer::Body(body) => assert_eq!(body["version"], "16.18.1"),
        other => panic!("the listed patch serves its table, got {other:?}"),
    }
    assert_eq!(
        network.route(&format!("{DD}/cdn/16.18.1/data/de_DE/item.json")),
        Answer::Status(429, Some(300))
    );
    assert_eq!(
        network.route(&format!("{DD}/cdn/16.17.1/data/en_US/item.json")),
        Answer::Status(404, None),
        "a patch the manifest does not list is missing"
    );
    assert_eq!(
        network.route(&format!("{CD}/16.18{PLUGIN_PATH}")),
        Answer::Body(json!([]))
    );
    assert_eq!(
        network.route(&format!("{CD}/16.18{CATALOG_PATH}")),
        Answer::Body(json!({ "Items/1001": { "itemID": 1001, "__type": "Other" } }))
    );
    assert!(matches!(
        network.route(&format!("{CD}/16.19{PLUGIN_PATH}")),
        Answer::Body(Value::Array(rows)) if !rows.is_empty()
    ));
}
