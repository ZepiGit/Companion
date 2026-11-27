//! The item freshness of `LolData.load` across the host seam, end to end.
//!
//! Every `item-load-*` case of `companion-core/tests/golden/overlay_next_buy.json`
//! is a script the running JS went through (`tools/oracle/cases/overlay_next_buy.mjs`,
//! op `itemLoad`): loads against a stubbed network, clock moves, network
//! changes. Here the same script runs through the real loader of this crate
//! against a fake fetcher serving the same network: every load first asks the
//! manifest (`static_data::manifest_answer`, the `get_data_dragon_version`
//! command, as `load` awaits `loadVersion()`), then the table of the patch its
//! key names (`static_data::item_db_load_with`, `allowFallback` only without a
//! table in use). The replies cross the seam as the JSON the commands write
//! for `withStatus`, the consumer parses them with `companion-ipc` and keeps
//! the books with `companion_core::catalog_loads`, as the overlay catalog and
//! the app data layer do (a new table keeps the rows of the old one it lacks).
//! A load runs as its own task, so a held item.json keeps it on its way while
//! the script goes on.
//! After every step the status, the two patches, the table's language, the
//! evidence flag, the table size, whether a live tick needs evidence, how long
//! until it asks again and, for a case with a `probe`, the row of that id and
//! its shop verdict must equal what the JS recorded.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use companion_backend::fetch::{Fetch, FetchError};
use companion_backend::static_data;
use companion_core::catalog_loads::{CatalogLoads, ItemStep};
use companion_core::item_status::{evidence_complete_of, ItemAsk};
use companion_core::items::{ItemContext, ItemDb, Purpose};
use companion_core::overlay::next_buy::item_db_from_replies;
use companion_ipc::payloads::catalog::{manifest_answer_of, ItemDbPayload, StaticLoadFailure};
use serde_json::{json, Value};
use tokio::sync::Semaphore;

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
    checked_in("../../crates/companion-core/tests/fixtures/items-preview-16.18.1.json")
}

/// The stubbed network of a case, changed by its `network` steps. An
/// item.json of a held "<patch>:<locale>", and versions.json while
/// "versions" is held, wait for their release.
struct Network {
    spec: Mutex<Value>,
    fixture: Value,
    held: Mutex<HashMap<String, Arc<Semaphore>>>,
}

impl Network {
    fn new(spec: Value, fixture: Value) -> Self {
        let held = spec["held"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|key| (key.to_owned(), Arc::new(Semaphore::new(0))))
            .collect();
        Self {
            spec: Mutex::new(spec),
            fixture,
            held: Mutex::new(held),
        }
    }

    fn hold(&self, key: &str) {
        self.held
            .lock()
            .expect("held")
            .entry(key.to_owned())
            .or_insert_with(|| Arc::new(Semaphore::new(0)));
    }

    fn is_held(&self, key: &str) -> bool {
        self.held.lock().expect("held").contains_key(key)
    }

    fn release(&self, key: &str) {
        if let Some(gate) = self.held.lock().expect("held").remove(key) {
            gate.add_permits(Semaphore::MAX_PERMITS);
        }
    }

    /// The gate of the item.json or versions.json `url` while it is held.
    fn gate_of(&self, url: &str) -> Option<Arc<Semaphore>> {
        if url == format!("{DD}/api/versions.json") {
            return self.held.lock().expect("held").get("versions").cloned();
        }
        let rest = url.strip_prefix(&format!("{DD}/cdn/"))?;
        let mut parts = rest.split('/');
        let (patch, _, locale) = (parts.next()?, parts.next()?, parts.next()?);
        self.held
            .lock()
            .expect("held")
            .get(&format!("{patch}:{locale}"))
            .cloned()
    }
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
        if let Some(gate) = self.gate_of(url) {
            let _ = gate.acquire().await.expect("the gate stays open");
        }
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

/// A load on its way: its generation, the "<patch>:<locale>" it fetches,
/// and its task.
struct Running {
    generation: u64,
    key: String,
    task: tokio::task::JoinHandle<Result<static_data::ItemDbLoad, static_data::LoadFailure>>,
}

/// A manifest call on its way: its order and its task.
type ManifestCall = (u64, tokio::task::JoinHandle<Result<Value, String>>);

/// The consumer side: what the overlay catalog and the app keep.
#[derive(Default)]
struct Consumer {
    loads: CatalogLoads<String>,
    table: Option<ItemDb>,
    evidence_complete: Option<bool>,
    /// A load completed once (`LolData.itemStatus` is set).
    settled: bool,
    running: Vec<Running>,
    /// The manifest call on its way and the requests that wait for it, with
    /// their language, in the order they started.
    manifest: Option<ManifestCall>,
    waiting: Vec<(u64, String)>,
}

impl Consumer {
    /// `LolData.load()` of `locale`: the manifest step, then the decision; a
    /// load it begins runs as a task of its own. A held manifest call keeps
    /// the request waiting until its release.
    async fn start(
        &mut self,
        network: &Arc<Network>,
        dir: &std::path::Path,
        clock: &TestClock,
        locale: &str,
    ) {
        let now = clock.now_ms();
        match self.loads.ask_items(locale.to_owned(), now) {
            ItemStep::Waiting { number, call } => {
                self.waiting.push((number, locale.to_owned()));
                if let Some(call) = call {
                    let (network, loader_clock) = (Arc::clone(network), clock.clone());
                    let task = tokio::spawn(async move {
                        static_data::manifest_answer(network.as_ref(), move || {
                            loader_clock.instant()
                        })
                        .await
                    });
                    self.manifest = Some((call, task));
                }
                if !network.is_held("versions") {
                    self.manifest_answered(network, dir, clock).await;
                }
            }
            step => self.decided(step, network, dir, clock, locale),
        }
    }

    /// The manifest call answered: the requests that waited are decided in
    /// the order they started.
    async fn manifest_answered(
        &mut self,
        network: &Arc<Network>,
        dir: &std::path::Path,
        clock: &TestClock,
    ) {
        let Some((call, task)) = self.manifest.take() else {
            return;
        };
        let answer = task.await.expect("the manifest call ends");
        self.loads
            .manifest_answered(call, manifest_answer_of(answer), clock.now_ms());
        for (number, locale) in std::mem::take(&mut self.waiting) {
            let step = self.loads.take_items(number).expect("decided");
            self.decided(step, network, dir, clock, &locale);
        }
    }

    /// What a decided request does: a load it begins runs as a task.
    fn decided(
        &mut self,
        step: ItemStep,
        network: &Arc<Network>,
        dir: &std::path::Path,
        clock: &TestClock,
        locale: &str,
    ) {
        let generation = match step {
            ItemStep::Ready(ItemAsk::Begin(generation)) => generation,
            ItemStep::Failed(_) => {
                self.settled = true;
                return;
            }
            ItemStep::Ready(_) => return,
            ItemStep::Waiting { .. } => unreachable!("the manifest answered"),
        };
        let (version, cold) = self
            .loads
            .items()
            .load_of(generation)
            .map(|(version, cold)| (version.map(str::to_owned), cold))
            .expect("the load is on its way");
        let fallback = self
            .loads
            .items()
            .fallback_of(generation)
            .map(str::to_owned);
        let key = format!("{}:{locale}", version.clone().unwrap_or_default());
        let (network, dir, locale) = (Arc::clone(network), dir.to_path_buf(), locale.to_owned());
        let loader_clock = clock.clone();
        let task = tokio::spawn(async move {
            static_data::item_db_load_with(
                network.as_ref(),
                &dir,
                &locale,
                move || loader_clock.instant(),
                cold,
                static_data::LoadPatch::of(version.as_deref(), fallback.as_deref()),
            )
            .await
        });
        self.running.push(Running {
            generation,
            key,
            task,
        });
    }

    /// After a release: every load that ends now (its own item.json, or the
    /// predecessor's it fell back to) is applied, in the order they started;
    /// a load still held stays on its way.
    async fn settle(&mut self, clock: &TestClock) {
        let mut still = Vec::new();
        for mut load in std::mem::take(&mut self.running) {
            match tokio::time::timeout(Duration::from_millis(300), &mut load.task).await {
                Ok(result) => {
                    let result = result.expect("the load ends");
                    self.apply(load.generation, result, clock.now_ms());
                }
                Err(_) => still.push(load),
            }
        }
        self.running = still;
    }

    /// The loads whose item.json is `key` (all when `None`) end, in the order
    /// they started, and their answers are applied.
    async fn finish(&mut self, key: Option<&str>, clock: &TestClock) {
        let (done, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.running)
            .into_iter()
            .partition(|load| key.is_none_or(|key| load.key == key));
        self.running = rest;
        for load in done {
            let result = load.task.await.expect("the load ends");
            self.apply(load.generation, result, clock.now_ms());
        }
    }

    fn apply(
        &mut self,
        generation: u64,
        result: Result<static_data::ItemDbLoad, static_data::LoadFailure>,
        now: u64,
    ) {
        let manifest = self.loads.manifest().clone();
        match result {
            Ok(load) => {
                // The reply as the command writes it for `withStatus`.
                let payload = ItemDbPayload::from_reply(static_data::item_db_reply(&load))
                    .expect("an envelope");
                let db = item_db_from_replies(&payload.items, None).expect("a table");
                let report = payload.report(|| evidence_complete_of(&db));
                let db = db.with_versions(
                    manifest.version().map(str::to_owned),
                    report.version.clone(),
                );
                let installed = self
                    .loads
                    .items_mut()
                    .installed(generation, &report, &manifest, now);
                if installed.is_table() {
                    self.evidence_complete = Some(report.evidence_complete);
                    let db = match &self.table {
                        Some(held) => db.merged_over(held),
                        None => db,
                    };
                    self.table = Some(db);
                }
                self.settled |= installed != companion_core::item_status::Installed::Overtaken;
            }
            Err(failure) => {
                let failure =
                    StaticLoadFailure::from_error_text(&static_data::failure_text(&failure));
                let report = failure.report();
                self.settled |= self
                    .loads
                    .items_mut()
                    .failed(generation, &report, &manifest, now);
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
        let items = self.loads.items();
        let status = items.status();
        let table = self.table.as_ref();
        json!({
            "step": step,
            "state": self.settled.then(|| status.as_str()),
            "itemVersion": items.table_version(),
            "version": self.loads.manifest().version(),
            "locale": items.table_locale(),
            "evidenceComplete": table.and(self.evidence_complete),
            "itemCount": table.map_or(0, |db| db.items().len()),
            "needsEvidence": status.needs_evidence(),
            "tickDueAfterMs": items
                .tick_due_ms(self.loads.manifest())
                .map(|due| due.saturating_sub(now)),
        })
    }
}

async fn run_case(case: &Value) -> Vec<Value> {
    let spec = &case["args"][1];
    let network = Arc::new(Network::new(spec["network"].clone(), preview_fixture()));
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
            "load" => {
                consumer.start(&network, &dir, &clock, &locale).await;
                consumer.finish(None, &clock).await;
            }
            "start" => {
                consumer.start(&network, &dir, &clock, &locale).await;
                // Like the oracle's flush: the load runs until it waits for
                // a held answer.
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            "release" => {
                let key = step["key"].as_str().expect("key");
                network.release(key);
                if key == "versions" {
                    consumer.manifest_answered(&network, &dir, &clock).await;
                }
                consumer.settle(&clock).await;
            }
            "advance" => clock.advance(step["ms"].as_u64().expect("ms")),
            "network" => {
                let mut current = network.spec.lock().expect("network");
                if let Some(versions) = step.get("versions") {
                    current["versions"] = versions.clone();
                }
                for key in step["held"].as_array().into_iter().flatten() {
                    network.hold(key.as_str().expect("a held key"));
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
        if spec["countLoads"].as_bool() == Some(true) {
            record["loadsInFlight"] = json!(consumer.loads.items().loads_in_flight());
        }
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
        cases.len() >= 22,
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
    let network = Network::new(
        json!({
            "versions": ["16.19.1", "16.18.1"],
            "items": { "16.19.1": "missing", "16.18.1:de_DE": { "status": 429, "retryAfter": 300 } },
            "evidence": { "16.18": { "plugin": "empty", "catalog": "thin" } },
            "removed": { "16.18.1": ["1001"] },
        }),
        preview_fixture(),
    );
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
