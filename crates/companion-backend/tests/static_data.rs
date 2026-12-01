//! Oracle for the static-data loader and the image cache (ticket 25).
//!
//! A fake `Fetch` serves the ticket-12 item fixture and small meta documents.
//! Nothing here touches the network. The four cases the ticket names:
//!
//! - a cache hit does not fetch again
//! - a 404 on the current patch falls back to the previous version
//! - a foreign host and `http://` are refused before any request
//! - the item DB built from the fixture matches `tests/golden/items.json`
//!   case `normalize-full-fixture`

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use companion_backend::fetch::{Fetch, FetchError};
use companion_backend::image_cache;
use companion_backend::static_data::{self, StaticMeta, VersionsCache};
use companion_core::items::ItemDb;
use serde_json::{json, Value};

const VERSION: &str = "16.18.1";
const PREVIOUS: &str = "16.17.1";
const LOCALE: &str = "en_US";

struct FakeFetch {
    files: HashMap<String, Result<Vec<u8>, u16>>,
    hits: Mutex<Vec<String>>,
    count: AtomicUsize,
    /// The request consumes this much of the shared test clock before it
    /// answers, so a window armed afterwards starts at the completion moment.
    delay: Option<(TestClock, Duration)>,
    /// Absolute `Retry-After` the status errors report. `fetch.rs` stores the
    /// header on 429 and 503; the fake supplies it directly.
    retry_after: Option<SystemTime>,
}

impl FakeFetch {
    fn new(files: HashMap<String, Result<Vec<u8>, u16>>) -> Self {
        Self {
            files,
            hits: Mutex::new(Vec::new()),
            count: AtomicUsize::new(0),
            delay: None,
            retry_after: None,
        }
    }

    /// Every request burns `delay` of the shared test clock before it answers.
    fn delayed(
        files: HashMap<String, Result<Vec<u8>, u16>>,
        clock: TestClock,
        delay: Duration,
    ) -> Self {
        Self {
            delay: Some((clock, delay)),
            ..Self::new(files)
        }
    }

    /// Status errors carry `retry_after`, the way a 429 with the header does.
    fn throttled(files: HashMap<String, Result<Vec<u8>, u16>>, retry_after: SystemTime) -> Self {
        Self {
            retry_after: Some(retry_after),
            ..Self::new(files)
        }
    }

    fn hits(&self) -> Vec<String> {
        self.hits.lock().expect("hits lock").clone()
    }
}

impl Fetch for FakeFetch {
    async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if let Some((clock, delay)) = &self.delay {
            clock.advance(*delay);
        }
        self.count.fetch_add(1, Ordering::SeqCst);
        self.hits.lock().expect("hits lock").push(url.to_owned());
        let retry_after = self.retry_after;
        match self.files.get(url) {
            Some(Ok(bytes)) => Ok(bytes.clone()),
            Some(Err(status)) => Err(FetchError::Status {
                status: *status,
                url: url.to_owned(),
                retry_after,
            }),
            None => Err(FetchError::Status {
                status: 404,
                url: url.to_owned(),
                retry_after,
            }),
        }
    }
}

/// Wraps a fetch and yields once inside every request, so a concurrent caller
/// on the same runtime reaches the cache while the first request is running.
struct Yielding<F>(F);

impl<F: Fetch> Fetch for Yielding<F> {
    async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        tokio::task::yield_now().await;
        self.0.get(url).await
    }
}

/// A shared, manually advanced stand-in for the monotonic clock.
#[derive(Clone)]
struct TestClock(Arc<Mutex<Instant>>);

impl TestClock {
    fn started() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }

    fn get(&self) -> Instant {
        *self.0.lock().expect("test clock")
    }

    fn advance(&self, by: Duration) {
        let mut now = self.0.lock().expect("test clock");
        *now += by;
    }
}

fn fixture() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../companion-core/tests/fixtures/items-16.18.1.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("item fixture readable"))
        .expect("item fixture is JSON")
}

fn golden_items() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../companion-core/tests/golden/items.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("golden readable"))
            .expect("golden is JSON");
    golden["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == "normalize-full-fixture")
        .expect("normalize-full-fixture case")["result"]["items"]
        .clone()
}

fn fresh() {
    static_data::clear_version_cache();
    static_data::clear_evidence_cache();
}

/// The loader's manifest cache is process-global, and cargo runs these tests
/// in parallel. Every case that calls `fresh()` or loads through it holds this
/// lock, so one case cannot clear another's re-check window mid-flight. A
/// tokio mutex because the guard is held across awaits inside the cases.
static GLOBAL_CACHE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Held for the whole case.
async fn serial() -> tokio::sync::MutexGuard<'static, ()> {
    GLOBAL_CACHE_LOCK.lock().await
}

fn versions_body() -> Vec<u8> {
    serde_json::to_vec(&json!([VERSION, PREVIOUS, "16.16.1"])).unwrap()
}

fn item_urls(fixture: &Value) -> (String, String, String, String) {
    let version = fixture["dataDragon"]["version"].as_str().unwrap();
    let patch = fixture["evidence"]["patch"].as_str().unwrap();
    let item = format!("https://ddragon.leagueoflegends.com/cdn/{version}/data/{LOCALE}/item.json");
    let plugin = format!(
        "https://raw.communitydragon.org/{patch}/plugins/rcp-be-lol-game-data/global/default/v1/items.json"
    );
    let catalog = format!("https://raw.communitydragon.org/{patch}/game/items.cdtb.bin.json");
    (item, plugin, catalog, patch.to_owned())
}

fn catalog(fixture: &Value) -> HashMap<String, Result<Vec<u8>, u16>> {
    let (item, plugin, catalog, _) = item_urls(fixture);
    let mut files = HashMap::new();
    files.insert(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(versions_body()),
    );
    files.insert(
        item,
        Ok(serde_json::to_vec(&fixture["dataDragon"]).unwrap()),
    );
    files.insert(
        plugin,
        Ok(serde_json::to_vec(&fixture["evidence"]["plugin"]).unwrap()),
    );
    files.insert(
        catalog,
        Ok(serde_json::to_vec(&fixture["evidence"]["catalog"]).unwrap()),
    );
    files
}

fn champ_doc(version: &str, name: &str) -> Value {
    json!({
        "version": version,
        "data": {
            "Diana": {
                "key": "131",
                "id": "Diana",
                "name": name,
                "title": "Scorn of the Moon",
                "blurb": "A lunar assassin.",
                "tags": ["Fighter", "Assassin"],
                "info": { "attack": 7, "defense": 6, "magic": 8, "difficulty": 4 },
                "stats": { "hp": 570 },
                "spells": [
                    { "image": { "full": format!("{name}Q.png") } },
                    { "image": { "full": format!("{name}W.png") } },
                    { "image": { "full": format!("{name}E.png") } },
                    { "image": { "full": format!("{name}R.png") } }
                ]
            }
        }
    })
}

fn rune_doc(name: &str) -> Value {
    json!([{
        "id": 8000,
        "name": name,
        "icon": format!("{name}.png"),
        "slots": [{ "runes": [{ "id": 8005, "name": name, "icon": format!("{name}Rune.png") }] }]
    }])
}

fn spell_doc(version: &str, name: &str) -> Value {
    json!({
        "version": version,
        "data": {
            "Flash": { "key": "4", "name": name, "image": { "full": format!("{name}.png") } }
        }
    })
}

fn meta_files(
    version: &str,
    name: &str,
    status: Result<(), u16>,
) -> Vec<(String, Result<Vec<u8>, u16>)> {
    let base = format!("https://ddragon.leagueoflegends.com/cdn/{version}/data/{LOCALE}");
    let docs = [
        (
            format!("{base}/championFull.json"),
            champ_doc(version, name),
        ),
        (format!("{base}/runesReforged.json"), rune_doc(name)),
        (format!("{base}/summoner.json"), spell_doc(version, name)),
    ];
    docs.into_iter()
        .map(|(url, doc)| {
            let body = match status {
                Ok(()) => Ok(serde_json::to_vec(&doc).unwrap()),
                Err(code) => Err(code),
            };
            (url, body)
        })
        .collect()
}

#[tokio::test]
async fn cache_hit_does_not_fetch_again() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let fetch = FakeFetch::new(catalog(&fixture));
    let dir = std::env::temp_dir().join(format!("companion-static-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let first = static_data::item_db(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("first load");
    let after_first = fetch.hits().len();
    assert!(after_first > 0, "the cold load must fetch");
    assert!(first.item(1053).is_some(), "fixture item 1053 present");

    let second = static_data::item_db(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("cached load");
    assert_eq!(
        fetch.hits().len(),
        after_first,
        "a versioned cache hit must not fetch again"
    );
    assert_eq!(
        second.item(1053).map(|item| item.name.as_str()),
        Some("Vampiric Scepter")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn missing_current_version_falls_back_to_the_previous_one() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let mut files = catalog(&fixture);
    // Current patch is published but its catalogs 404, the rollout case in
    // ui/shared.js (cold start, at most the direct predecessor).
    // 16.19.1 is published but its item.json 404s. 16.18.1, already served by
    // `catalog`, is the direct predecessor.
    files.insert(
        format!("https://ddragon.leagueoflegends.com/cdn/16.19.1/data/{LOCALE}/item.json"),
        Err(404),
    );
    files.insert(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(serde_json::to_vec(&json!(["16.19.1", VERSION, PREVIOUS])).unwrap()),
    );
    // 16.19.1 has no documents at all (FakeFetch answers 404). 16.18.1 is the
    // predecessor and is fully served by `catalog`.
    for (url, body) in meta_files(VERSION, "Previous", Ok(())) {
        files.insert(url, body);
    }
    for (url, body) in meta_files("16.19.1", "New", Err(404)) {
        files.insert(url, body);
    }

    let fetch = FakeFetch::new(files);
    let dir =
        std::env::temp_dir().join(format!("companion-static-fallback-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let meta: StaticMeta = static_data::static_meta(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("meta falls back");
    assert_eq!(
        meta.version, VERSION,
        "predecessor version, not the 404 patch"
    );
    assert_eq!(meta.champions["131"]["name"], "Previous");
    assert_eq!(meta.runes["8000"]["name"], "Previous");
    assert_eq!(meta.spells["4"]["name"], "Previous");
    assert!(
        !fetch.hits().iter().any(|url| url.contains("/16.17.1/")),
        "only the direct predecessor is tried"
    );

    let db: ItemDb = static_data::item_db(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("items fall back");
    assert_eq!(
        db.item(1053).map(|item| item.asset_version.as_str()),
        Some(VERSION)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn foreign_host_and_plain_http_are_refused() {
    let _serial = serial().await;
    fresh();
    let fetch = FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/cdn/img/item/1053.png".to_owned(),
        Ok(b"png".to_vec()),
    )]));
    let dir = std::env::temp_dir().join(format!("companion-img-refuse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let foreign =
        image_cache::get(&fetch, &dir, "https://evil.example/cdn/img/item/1053.png").await;
    assert!(foreign.is_err(), "a host outside the allowlist is refused");

    let plain = image_cache::get(
        &fetch,
        &dir,
        "http://ddragon.leagueoflegends.com/cdn/img/item/1053.png",
    )
    .await;
    assert!(plain.is_err(), "http is refused");

    assert!(
        fetch.hits().is_empty(),
        "a refused URL is not requested: {:?}",
        fetch.hits()
    );

    // An allowlisted host is fetched. Dropping that host from the allowlist
    // turns this assertion red; that is the mutation the ticket asks for.
    let allowed = image_cache::get(
        &fetch,
        &dir,
        "https://ddragon.leagueoflegends.com/cdn/img/item/1053.png",
    )
    .await;
    assert!(allowed.is_ok(), "an allowlisted host is fetched");
    assert_eq!(
        fetch.hits().len(),
        1,
        "the allowlisted URL is requested once"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn item_db_from_the_fixture_matches_the_ticket_12_golden() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let fetch = FakeFetch::new(catalog(&fixture));
    let dir = std::env::temp_dir().join(format!("companion-static-golden-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let db = static_data::item_db(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("item db");
    let got = serde_json::to_value(db.items()).expect("items serialize");
    let want = golden_items();
    assert_eq!(got, want, "item DB must match normalize-full-fixture");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn versions_manifest_is_rechecked_only_after_the_ttl() {
    let fetch = FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(versions_body()),
    )]));
    let cache = VersionsCache::new();
    let t0 = Instant::now();

    cache
        .versions(&fetch, move || t0)
        .await
        .expect("first check");
    cache
        .versions(&fetch, move || t0 + Duration::from_secs(3600))
        .await
        .expect("within the ttl");
    assert_eq!(
        fetch.hits().len(),
        1,
        "the manifest is not fetched again inside the ttl window"
    );

    cache
        .versions(&fetch, move || t0 + Duration::from_secs(6 * 3600 + 1))
        .await
        .expect("after the ttl");
    assert_eq!(fetch.hits().len(), 2, "rechecked once the ttl has run out");
}

#[tokio::test]
async fn a_failed_manifest_check_waits_out_the_backoff() {
    let fetch = FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Err(404),
    )]));
    let cache = VersionsCache::new();
    let t0 = Instant::now();

    assert!(
        cache.versions(&fetch, move || t0).await.is_err(),
        "cold start fails"
    );
    let attempts = fetch.hits().len();
    assert_eq!(attempts, 1, "a 404 is not retried inside one check");

    let within = cache
        .versions(&fetch, move || t0 + Duration::from_secs(59))
        .await;
    assert!(within.is_err(), "still inside the backoff window");
    assert_eq!(
        fetch.hits().len(),
        attempts,
        "no second attempt before the backoff has run out"
    );

    cache
        .versions(&fetch, move || t0 + Duration::from_secs(61))
        .await
        .expect_err("still failing after the backoff");
    assert_eq!(
        fetch.hits().len(),
        attempts + 1,
        "the second attempt starts once the backoff has run out"
    );
}

#[tokio::test]
async fn a_failed_recheck_keeps_serving_the_last_manifest() {
    let good = FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(versions_body()),
    )]));
    let bad = FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Err(404),
    )]));
    let cache = VersionsCache::new();
    let t0 = Instant::now();

    let first = cache
        .versions(&good, move || t0)
        .await
        .expect("first check");
    assert_eq!(
        first,
        vec![
            VERSION.to_owned(),
            PREVIOUS.to_owned(),
            "16.16.1".to_owned()
        ]
    );

    let after_ttl = t0 + Duration::from_secs(6 * 3600 + 1);
    let stale = cache
        .versions(&bad, move || after_ttl)
        .await
        .expect("stale manifest");
    assert_eq!(
        stale, first,
        "the last manifest serves after a failed recheck"
    );
    let failed = bad.hits().len();
    assert_eq!(
        failed,
        1,
        "the recheck after the ttl actually ran and failed: {:?}",
        bad.hits()
    );

    let again = cache
        .versions(&good, move || after_ttl + Duration::from_secs(30))
        .await
        .expect("stale manifest within the backoff");
    assert_eq!(again, first);
    assert_eq!(
        good.hits().len(),
        1,
        "no new attempt inside the backoff window"
    );
    assert_eq!(
        bad.hits().len(),
        failed,
        "the failing endpoint is left alone"
    );
}

#[tokio::test]
async fn a_new_manifest_version_loads_the_new_documents() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let dir = std::env::temp_dir().join(format!(
        "companion-static-version-switch-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let next = "16.19.1";
    let t0 = Instant::now();

    let mut first_files = catalog(&fixture);
    for (url, body) in meta_files(VERSION, "Old", Ok(())) {
        first_files.insert(url, body);
    }
    let first_fetch = FakeFetch::new(first_files);
    let first = static_data::static_meta(&first_fetch, &dir, LOCALE, move || t0)
        .await
        .expect("first meta");
    assert_eq!(first.version, VERSION);
    assert_eq!(first.champions["131"]["name"], "Old");

    // No reset between the loads: the re-check window armed by the first load
    // must expire on the clock. Six hours after the first check the manifest
    // is believed again — and now names a new patch, whose documents the
    // loader fetches instead of answering from the 16.18.1 cache files.
    let mut next_files = catalog(&fixture);
    next_files.insert(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(serde_json::to_vec(&json!([next, VERSION, PREVIOUS])).unwrap()),
    );
    for (url, body) in meta_files(next, "New", Ok(())) {
        next_files.insert(url, body);
    }
    let next_fetch = FakeFetch::new(next_files);

    let second = static_data::static_meta(&next_fetch, &dir, LOCALE, move || {
        t0 + Duration::from_secs(6 * 3600 + 1)
    })
    .await
    .expect("meta for the new version");
    assert_eq!(second.version, next, "the new patch is served");
    assert_eq!(second.champions["131"]["name"], "New");
    assert!(
        next_fetch
            .hits()
            .iter()
            .any(|url| url.ends_with("/api/versions.json")),
        "the expired window re-checks the manifest: {:?}",
        next_fetch.hits()
    );
    assert!(
        next_fetch
            .hits()
            .iter()
            .any(|url| url.contains(&format!("/{next}/"))),
        "the new patch's documents are fetched: {:?}",
        next_fetch.hits()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn concurrent_manifest_checks_share_one_request() {
    let fetch = Yielding(FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(versions_body()),
    )])));
    let cache = VersionsCache::new();

    let (first, second) = tokio::join!(
        cache.versions(&fetch, Instant::now),
        cache.versions(&fetch, Instant::now),
    );
    let first = first.expect("first caller");
    let second = second.expect("second caller");
    assert_eq!(first, second, "both callers see the same manifest");
    assert_eq!(
        fetch.0.hits().len(),
        1,
        "the in-flight request is shared: {:?}",
        fetch.0.hits()
    );
}

#[tokio::test]
async fn concurrent_manifest_failures_share_one_request() {
    let fetch = Yielding(FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Err(404),
    )])));
    let cache = VersionsCache::new();

    let (first, second) = tokio::join!(
        cache.versions(&fetch, Instant::now),
        cache.versions(&fetch, Instant::now),
    );
    assert!(first.is_err(), "the first caller fails");
    assert!(second.is_err(), "the second caller fails with it");
    assert_eq!(
        fetch.0.hits().len(),
        1,
        "the failing request is shared, not duplicated: {:?}",
        fetch.0.hits()
    );
}

#[tokio::test]
async fn the_backoff_counts_from_the_failure_moment() {
    let clock = TestClock::started();
    let fetch = FakeFetch::delayed(
        HashMap::from([(
            "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
            Err(404),
        )]),
        clock.clone(),
        Duration::from_secs(2 * 3600),
    );
    let cache = VersionsCache::new();

    assert!(
        cache.versions(&fetch, || clock.get()).await.is_err(),
        "cold start fails"
    );
    assert_eq!(fetch.hits().len(), 1, "one failed request");

    // The request failed 2 h after it started. The 60 s window runs from the
    // failure, so a check 30 s later must not retry; measured from the start
    // it would have run out long ago.
    let within = cache
        .versions(&fetch, || clock.get() + Duration::from_secs(30))
        .await;
    assert!(within.is_err(), "still inside the backoff window");
    assert_eq!(
        fetch.hits().len(),
        1,
        "no retry inside a window that starts at the failure"
    );

    cache
        .versions(&fetch, || clock.get() + Duration::from_secs(70))
        .await
        .expect_err("still failing after the backoff");
    assert_eq!(
        fetch.hits().len(),
        2,
        "the retry starts one backoff after the failure"
    );
}

#[tokio::test]
async fn the_ttl_counts_from_the_completion_moment() {
    let clock = TestClock::started();
    let fetch = FakeFetch::delayed(
        HashMap::from([(
            "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
            Ok(versions_body()),
        )]),
        clock.clone(),
        Duration::from_secs(2 * 3600),
    );
    let cache = VersionsCache::new();

    let first = cache
        .versions(&fetch, || clock.get())
        .await
        .expect("first check");
    assert_eq!(fetch.hits().len(), 1);

    // The request completed 2 h after it started; the 6 h window runs from
    // completion, so a check 5 h after the start is still inside.
    let within = cache
        .versions(&fetch, || clock.get() + Duration::from_secs(5 * 3600))
        .await
        .expect("within the ttl");
    assert_eq!(within, first);
    assert_eq!(
        fetch.hits().len(),
        1,
        "the window starts when the request ended"
    );

    let after = cache
        .versions(&fetch, move || {
            clock.get() + Duration::from_secs(6 * 3600 + 1)
        })
        .await
        .expect("after the ttl");
    assert_eq!(after, first);
    assert_eq!(
        fetch.hits().len(),
        2,
        "rechecked one ttl after the completion"
    );
}

#[tokio::test]
async fn a_retry_after_further_out_than_the_backoff_is_honored() {
    let retry_at = SystemTime::now() + Duration::from_secs(5 * 60);
    let fetch = FakeFetch::throttled(
        HashMap::from([(
            "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
            Err(429),
        )]),
        retry_at,
    );
    let cache = VersionsCache::new();

    assert!(
        cache.versions(&fetch, Instant::now).await.is_err(),
        "the throttled check fails"
    );
    assert_eq!(
        fetch.hits().len(),
        1,
        "the 429 is not retried inside one check"
    );

    let within = cache
        .versions(&fetch, || Instant::now() + Duration::from_secs(61))
        .await;
    assert!(
        within.is_err(),
        "61 s later the server's 5 minutes still run"
    );
    assert_eq!(
        fetch.hits().len(),
        1,
        "a Retry-After further out than the backoff decides the window"
    );

    cache
        .versions(&fetch, || Instant::now() + Duration::from_secs(5 * 60 + 1))
        .await
        .expect_err("still failing once the Retry-After has run out");
    assert_eq!(
        fetch.hits().len(),
        2,
        "the check resumes after the Retry-After"
    );
}

/// A runesReforged.json as Data Dragon serves it (patch 16.18.1, en_US),
/// byte for byte.
fn real_runes_reforged() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runes_reforged_16.18.1_en_US.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("rune sample readable"))
        .expect("rune sample is JSON")
}

/// The meta of the current patch, parsed from the real rune document and the
/// small champion and spell documents of this file.
async fn meta_of_the_real_runes(dir_name: &str) -> StaticMeta {
    let mut files: HashMap<String, Result<Vec<u8>, u16>> = HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(versions_body()),
    )]);
    for (url, body) in meta_files(VERSION, "Current", Ok(())) {
        files.insert(url, body);
    }
    files.insert(
        format!(
            "https://ddragon.leagueoflegends.com/cdn/{VERSION}/data/{LOCALE}/runesReforged.json"
        ),
        Ok(serde_json::to_vec(&real_runes_reforged()).unwrap()),
    );
    let fetch = FakeFetch::new(files);
    let dir = std::env::temp_dir().join(format!("{dir_name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let meta = static_data::static_meta(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("meta of the real runes");
    let _ = std::fs::remove_dir_all(&dir);
    meta
}

#[tokio::test]
async fn parse_meta_keeps_the_trees_of_a_real_response_unchanged() {
    let _serial = serial().await;
    fresh();
    let meta = meta_of_the_real_runes("companion-static-trees").await;
    let written = serde_json::to_value(&meta).expect("meta serializes");
    assert_eq!(
        written["runeTrees"],
        real_runes_reforged(),
        "trees, slots, runes, their order and every field stay as the CDN sent them"
    );
    // The flat index next to them is still derived from the same document.
    assert_eq!(written["runes"]["8000"]["name"], "Precision");
    assert_eq!(written["runes"]["8005"]["tree"], 8000);
    assert_eq!(written["runes"]["8128"]["name"], "Dark Harvest");
}

/// The roundtrip fixture of companion-ipc is what the parser writes for the
/// real sample, not a hand-written copy: this case compares them, and
/// rewrites the file when `COMPANION_WRITE_FIXTURES` is set.
#[tokio::test]
async fn the_ipc_fixture_is_what_the_parser_writes() {
    let _serial = serial().await;
    fresh();
    let meta = meta_of_the_real_runes("companion-static-fixture").await;
    let written = serde_json::to_value(&meta).expect("meta serializes");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../companion-ipc/tests/fixtures/static_meta_backend.json");
    if std::env::var_os("COMPANION_WRITE_FIXTURES").is_some() {
        let text = serde_json::to_string_pretty(&written).expect("fixture text");
        std::fs::write(&path, text + "\n").expect("fixture written");
    }
    let recorded: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("ipc fixture readable"))
            .expect("ipc fixture is JSON");
    assert_eq!(
        written, recorded,
        "the fixture drifted from the parser; rerun with COMPANION_WRITE_FIXTURES=1"
    );
}

// Freshness of the item table across the host seam.

fn hits_of(fetch: &FakeFetch, url: &str) -> usize {
    fetch.hits().iter().filter(|hit| *hit == url).count()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("companion-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The fixture's network with the plugin list answering `plugin`.
fn catalog_with_plugin(
    fixture: &Value,
    plugin: Result<Value, u16>,
) -> HashMap<String, Result<Vec<u8>, u16>> {
    let (_, plugin_url, _, _) = item_urls(fixture);
    let mut files = catalog(fixture);
    files.insert(
        plugin_url,
        plugin.map(|body| serde_json::to_vec(&body).unwrap()),
    );
    files
}

#[tokio::test]
async fn unusable_evidence_is_fetched_again_a_minute_later_and_not_before() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let (_, plugin_url, catalog_url, _) = item_urls(&fixture);
    let dir = temp_dir("evidence-revalidation");
    let t0 = Instant::now();

    // The plugin list answers an empty array: usable JSON, unusable evidence.
    let empty = FakeFetch::new(catalog_with_plugin(&fixture, Ok(json!([]))));
    let first = static_data::item_db_load(&empty, &dir, LOCALE, move || t0)
        .await
        .expect("the table loads without the evidence");
    assert!(
        !first.report.evidence_complete,
        "an empty plugin list is no evidence"
    );
    assert_eq!(hits_of(&empty, &plugin_url), 1);

    // Inside the minute nobody asks the network again, whatever it answers now.
    let full = FakeFetch::new(catalog(&fixture));
    let within =
        static_data::item_db_load(&full, &dir, LOCALE, move || t0 + Duration::from_secs(59))
            .await
            .expect("loads");
    assert!(!within.report.evidence_complete);
    assert_eq!(
        hits_of(&full, &plugin_url),
        0,
        "the unusable answer stands for a minute"
    );

    // A minute after the check the plugin list is fetched again and counts.
    let after =
        static_data::item_db_load(&full, &dir, LOCALE, move || t0 + Duration::from_secs(60))
            .await
            .expect("loads");
    assert!(
        after.report.evidence_complete,
        "the new answer completes the evidence"
    );
    assert_eq!(
        hits_of(&full, &plugin_url),
        1,
        "fetched again after the minute"
    );
    assert_eq!(
        hits_of(&full, &catalog_url),
        0,
        "the usable catalog was kept and is not fetched again"
    );
    assert!(after
        .db
        .items()
        .values()
        .any(|item| item.provenance.plugin.is_some()));

    // Complete evidence is the document: no later load fetches it again.
    let later = FakeFetch::new(catalog(&fixture));
    let done = static_data::item_db_load(&later, &dir, LOCALE, move || {
        t0 + Duration::from_secs(7 * 3600)
    })
    .await
    .expect("loads");
    assert!(done.report.evidence_complete);
    assert_eq!(
        hits_of(&later, &plugin_url) + hits_of(&later, &catalog_url),
        0
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn every_kind_of_unusable_evidence_is_asked_for_again() {
    let _serial = serial().await;
    let fixture = fixture();
    let (_, plugin_url, catalog_url, _) = item_urls(&fixture);
    let catalog_without_item_data = json!({ "Items/1001": { "itemID": 1001, "__type": "Other" } });
    let cases: [(&str, &str, Result<Value, u16>); 6] = [
        ("plugin-404", &plugin_url, Err(404)),
        ("plugin-503", &plugin_url, Err(503)),
        ("plugin-object", &plugin_url, Ok(json!({}))),
        ("catalog-empty", &catalog_url, Ok(json!({}))),
        ("catalog-array", &catalog_url, Ok(json!([]))),
        (
            "catalog-without-item-data",
            &catalog_url,
            Ok(catalog_without_item_data),
        ),
    ];
    for (name, url, answer) in cases {
        fresh();
        let dir = temp_dir(&format!("evidence-kind-{name}"));
        let t0 = Instant::now();
        let mut files = catalog(&fixture);
        files.insert(
            url.to_owned(),
            answer.map(|body| serde_json::to_vec(&body).unwrap()),
        );
        let broken = FakeFetch::new(files);
        let first = static_data::item_db_load(&broken, &dir, LOCALE, move || t0)
            .await
            .unwrap_or_else(|failure| panic!("{name}: the table loads anyway: {}", failure.error));
        assert!(!first.report.evidence_complete, "{name}");
        assert_eq!(
            hits_of(&broken, url),
            1,
            "{name}: one attempt, like `attempts: 1`"
        );

        let full = FakeFetch::new(catalog(&fixture));
        let again =
            static_data::item_db_load(&full, &dir, LOCALE, move || t0 + Duration::from_secs(60))
                .await
                .expect("loads");
        assert!(
            again.report.evidence_complete,
            "{name}: the retry completes it"
        );
        assert_eq!(
            hits_of(&full, url),
            1,
            "{name}: asked again after the minute"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[tokio::test]
async fn an_unusable_copy_on_disk_from_an_older_build_does_not_count() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let (_, plugin_url, _, _) = item_urls(&fixture);
    let dir = temp_dir("evidence-old-copy");
    // The loader before kept every answer; an empty list may sit on disk.
    let path = dir
        .join("cache/static")
        .join(VERSION)
        .join(LOCALE)
        .join("items-plugin.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"[]").unwrap();

    let fetch = FakeFetch::new(catalog(&fixture));
    let load = static_data::item_db_load(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("loads");
    assert_eq!(
        hits_of(&fetch, &plugin_url),
        1,
        "the unusable copy is no cache hit"
    );
    assert!(load.report.evidence_complete);
    let stored: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(
        stored.as_array().is_some_and(|rows| !rows.is_empty()),
        "the usable answer replaced it"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 16.19.1 is the newest patch, its item table is missing; 16.18.1 serves.
fn rollout_files(fixture: &Value) -> HashMap<String, Result<Vec<u8>, u16>> {
    let mut files = catalog(fixture);
    files.insert(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(serde_json::to_vec(&json!(["16.19.1", VERSION, PREVIOUS])).unwrap()),
    );
    files.insert(
        format!("https://ddragon.leagueoflegends.com/cdn/16.19.1/data/{LOCALE}/item.json"),
        Err(404),
    );
    files
}

#[tokio::test]
async fn a_table_of_the_previous_patch_reports_both_patches_so_it_reads_stale() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let dir = temp_dir("fallback-report");
    let fetch = FakeFetch::new(rollout_files(&fixture));
    let load = static_data::item_db_load(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("the predecessor serves");
    assert_eq!(load.report.version.as_deref(), Some(VERSION));
    let manifest = load.report.manifest.as_ref().expect("the manifest is told");
    assert_eq!(manifest.version.as_deref(), Some("16.19.1"));
    assert!(!manifest.stale);
    assert!(load.report.is_fallback());
    assert!(load
        .fallback_error
        .as_deref()
        .is_some_and(|error| error.contains("16.19.1")));
    assert_eq!(load.report.retry_after_ms, None, "a 404 asks for no wait");
    // The table names the newest patch as the latest and its own as installed.
    assert_eq!(load.db.version(), Some("16.19.1"));
    assert_eq!(load.db.item_version(), Some(VERSION));

    // The consumer's books, the manifest asked first: stale, asked again a
    // minute later.
    let mut books = companion_core::item_status::ItemLoads::<String>::default();
    let mut known = companion_core::item_status::Manifest::default();
    let order = known.call();
    known.hear(order, manifest, 0);
    let companion_core::item_status::ItemAsk::Begin(generation) =
        books.request(LOCALE.to_owned(), &known, 0)
    else {
        panic!("the first request loads");
    };
    assert!(books
        .installed(generation, &load.report, &known, 0)
        .is_table());
    assert_eq!(
        books.status(),
        companion_core::item_status::CatalogStatus::Stale
    );
    assert_eq!(books.tick_due_ms(&known), Some(60_000));

    // The reply the command writes for `withStatus`.
    let reply = static_data::item_db_reply(&load);
    assert_eq!(reply["version"], VERSION);
    assert_eq!(reply["manifestVersion"], "16.19.1");
    assert_eq!(reply["manifestStale"], false);
    assert!(reply["manifestRecheckAfterMs"]
        .as_u64()
        .is_some_and(|ms| ms > 0));
    assert_eq!(reply["evidenceComplete"], true);
    assert!(reply["fallbackError"].is_string());
    assert!(reply.get("retryAfterMs").is_none(), "no wait, no key");
    assert_eq!(
        reply["items"],
        serde_json::to_value(load.db.items()).unwrap(),
        "`items` is the answer of a caller without `withStatus`"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_load_that_names_its_patch_loads_that_one_whatever_the_manifest_says_now() {
    // The reader keyed its load after `get_data_dragon_version` (`version +
    // ":" + locale`); the fetch is of that patch (ui/shared.js:359), also
    // when the host's manifest names a newer one by then.
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let dir = temp_dir("named-patch");
    let fetch = FakeFetch::new(rollout_files(&fixture));
    let manifest = static_data::manifest_answer(&fetch, Instant::now)
        .await
        .expect("the manifest answers");
    assert_eq!(manifest["manifestVersion"], "16.19.1");
    assert_eq!(manifest["manifestStale"], false);
    let load = static_data::item_db_load_with(
        &fetch,
        &dir,
        LOCALE,
        Instant::now,
        false,
        static_data::LoadPatch::of(Some(VERSION), None),
    )
    .await
    .expect("the named patch serves");
    assert_eq!(load.report.version.as_deref(), Some(VERSION));
    assert_eq!(load.db.item_version(), Some(VERSION));
    assert!(
        !fetch.hits().iter().any(|url| url.contains("/16.19.1/")),
        "the newest patch is not asked for: {:?}",
        fetch.hits()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

const VERSIONS_URL: &str = "https://ddragon.leagueoflegends.com/api/versions.json";

fn versions_file(list: &[&str]) -> (String, Result<Vec<u8>, u16>) {
    (
        VERSIONS_URL.to_owned(),
        Ok(serde_json::to_vec(&json!(list)).unwrap()),
    )
}

/// The reader's manifest step at `t0` names 16.19.1 with VERSION as its
/// predecessor; the predecessor named by that step, `LoadPatch`.
async fn manifest_step_at(t0: Instant, files: HashMap<String, Result<Vec<u8>, u16>>) -> Value {
    let step = FakeFetch::new(files);
    static_data::manifest_answer(&step, move || t0)
        .await
        .expect("the manifest answers")
}

#[tokio::test]
async fn a_cold_item_load_takes_the_predecessor_its_manifest_step_named() {
    // `previous` and `candidates` are read when the task begins, right after
    // `loadVersion()` (ui/shared.js:354-356): a newer manifest by the time
    // the host runs the load does not change them, and the load does not
    // ask the manifest again.
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let dir = temp_dir("pinned-items");
    let t0 = Instant::now();
    let mut files = catalog(&fixture);
    files.extend([versions_file(&["16.19.1", VERSION])]);
    let step = manifest_step_at(t0, files).await;
    assert_eq!(step["manifestVersion"], "16.19.1");
    assert_eq!(step["manifestPrevious"], VERSION);

    // Six hours later the host's manifest lists a newer patch. The primary
    // (16.19.1) has no documents. Re-reading the new list would take its first
    // other patch, 16.20.1, which serves a different table from the predecessor
    // the original step named (VERSION).
    let primary = "16.19.1";
    let advanced = "16.20.1";
    let (item_url, _, _, _) = item_urls(&fixture);
    let mut files = catalog(&fixture);
    files.extend([versions_file(&[advanced, primary, VERSION])]);
    files.insert(
        item_url.replace(VERSION, advanced),
        Ok(serde_json::to_vec(&json!({
            "type": "item", "version": advanced,
            "data": { "9999": { "name": "Newer Predecessor", "gold": { "total": 1, "base": 1, "sell": 1, "purchasable": true } } }
        }))
        .unwrap()),
    );
    let later = t0 + Duration::from_secs(6 * 3600 + 1);
    let fetch = FakeFetch::new(files);
    let load = static_data::item_db_load_with(
        &fetch,
        &dir,
        LOCALE,
        move || later,
        true,
        static_data::LoadPatch::of(Some(primary), Some(VERSION)),
    )
    .await
    .expect("the predecessor of the manifest step serves");
    assert_eq!(load.report.version.as_deref(), Some(VERSION));
    assert!(
        load.db.item(1053).is_some(),
        "the original predecessor's table, not the newer list's"
    );
    assert!(load.db.item(9999).is_none());
    let manifest = load.report.manifest.as_ref().expect("the manifest is told");
    assert_eq!(manifest.version.as_deref(), Some(primary));
    let hits = fetch.hits();
    assert!(
        !hits.iter().any(|url| url == VERSIONS_URL),
        "no second manifest step: {hits:?}"
    );
    assert!(
        hits.iter().any(|url| url.contains(&format!("/{primary}/"))),
        "the primary is tried and fails: {hits:?}"
    );
    assert!(
        !hits
            .iter()
            .any(|url| url.contains(&format!("/{advanced}/"))),
        "the newer list's predecessor is not the candidate: {hits:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_cold_meta_load_takes_the_predecessor_its_manifest_step_named() {
    let _serial = serial().await;
    fresh();
    let dir = temp_dir("pinned-meta");
    let t0 = Instant::now();
    let step = manifest_step_at(t0, HashMap::from([versions_file(&["16.19.1", VERSION])])).await;
    assert_eq!(step["manifestPrevious"], VERSION);

    // The primary has no documents. The predecessor a re-read of the new list
    // would pick (16.20.1) serves a different catalog from the one the original
    // step named (VERSION).
    let primary = "16.19.1";
    let advanced = "16.20.1";
    let mut files: HashMap<String, Result<Vec<u8>, u16>> =
        HashMap::from([versions_file(&[advanced, primary, VERSION])]);
    files.extend(meta_files(advanced, "Newer Predecessor", Ok(())));
    files.extend(meta_files(VERSION, "Original Predecessor", Ok(())));
    let later = t0 + Duration::from_secs(6 * 3600 + 1);
    let fetch = FakeFetch::new(files);
    let load = static_data::static_meta_load_with(
        &fetch,
        &dir,
        LOCALE,
        move || later,
        true,
        static_data::LoadPatch::of(Some(primary), Some(VERSION)),
    )
    .await
    .expect("the predecessor of the manifest step serves");
    assert_eq!(load.meta.version, VERSION);
    assert_eq!(
        load.meta.champions["131"]["name"], "Original Predecessor",
        "the original predecessor, not the newer list's"
    );
    assert_eq!(load.manifest.version.as_deref(), Some(primary));
    assert!(load.fallback_error.is_some());
    let hits = fetch.hits();
    assert!(
        !hits.iter().any(|url| url == VERSIONS_URL),
        "no second manifest step: {hits:?}"
    );
    assert!(
        hits.iter().any(|url| url.contains(&format!("/{primary}/"))),
        "the primary is tried and fails: {hits:?}"
    );
    assert!(
        !hits
            .iter()
            .any(|url| url.contains(&format!("/{advanced}/"))),
        "the newer list's predecessor is not the candidate: {hits:?}"
    );

    // Without a predecessor named, a failed patch is the answer.
    let failure = static_data::static_meta_load_with(
        &fetch,
        &temp_dir("pinned-meta-none"),
        LOCALE,
        move || later,
        true,
        static_data::LoadPatch::of(Some("16.19.1"), None),
    )
    .await
    .expect_err("no predecessor to take");
    assert_eq!(
        failure
            .report
            .manifest
            .and_then(|news| news.version)
            .as_deref(),
        Some("16.19.1")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_manifest_step_without_any_list_is_a_json_error_without_a_patch() {
    let _serial = serial().await;
    fresh();
    let fetch = FakeFetch::new(HashMap::new());
    let text = static_data::manifest_answer(&fetch, Instant::now)
        .await
        .expect_err("no list, no manifest");
    let error: Value = serde_json::from_str(&text).expect("a JSON error text");
    assert_eq!(error["manifestVersion"], Value::Null);
    assert!(error["error"].as_str().is_some_and(|text| !text.is_empty()));
}

#[tokio::test]
async fn the_newest_patch_replaces_the_fallback_once_it_serves() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let dir = temp_dir("fallback-recovery");
    let t0 = Instant::now();
    let rollout = FakeFetch::new(rollout_files(&fixture));
    let first = static_data::item_db_load(&rollout, &dir, LOCALE, move || t0)
        .await
        .expect("the predecessor serves");
    assert!(first.report.is_fallback());

    // A minute later the new table is out.
    let mut files = rollout_files(&fixture);
    let mut new_table = fixture["dataDragon"].clone();
    new_table["version"] = json!("16.19.1");
    new_table["data"]["1053"]["name"] = json!("Vampiric Scepter (new)");
    files.insert(
        format!("https://ddragon.leagueoflegends.com/cdn/16.19.1/data/{LOCALE}/item.json"),
        Ok(serde_json::to_vec(&new_table).unwrap()),
    );
    let recovered = FakeFetch::new(files);
    let second = static_data::item_db_load(&recovered, &dir, LOCALE, move || {
        t0 + Duration::from_secs(60)
    })
    .await
    .expect("the newest patch serves");
    assert_eq!(second.report.version.as_deref(), Some("16.19.1"));
    assert!(!second.report.is_fallback());
    assert_eq!(second.fallback_error, None);
    assert_eq!(
        second.db.item(1053).map(|item| item.name.as_str()),
        Some("Vampiric Scepter (new)")
    );
    assert_eq!(second.db.item_version(), Some("16.19.1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_failed_load_still_names_the_manifest_patch_and_the_wait() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let (item_url, ..) = item_urls(&fixture);
    let dir = temp_dir("failure-report");
    let mut files = catalog(&fixture);
    files.insert(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(serde_json::to_vec(&json!([VERSION])).unwrap()),
    );
    files.insert(item_url, Err(429));
    let fetch = FakeFetch::throttled(files, SystemTime::now() + Duration::from_secs(300));
    let failure = static_data::item_db_load(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect_err("the only patch fails");
    let manifest = failure
        .report
        .manifest
        .as_ref()
        .expect("the manifest is told");
    assert_eq!(manifest.version.as_deref(), Some(VERSION));
    let wait = failure
        .report
        .retry_after_ms
        .expect("the 429 asked for a wait");
    assert!((299_000..=300_000).contains(&wait), "{wait}");

    let text = static_data::failure_text(&failure);
    let parsed: Value = serde_json::from_str(&text).expect("the error text is JSON");
    assert_eq!(
        parsed["error"],
        failure.error.to_string(),
        "the text of before"
    );
    assert_eq!(parsed["manifestVersion"], VERSION);
    assert!(parsed["retryAfterMs"].as_u64().is_some());

    // The manifest itself fails: the patch is unknown, named so (`null`).
    fresh();
    let down = FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Err(404),
    )]));
    let failure = static_data::item_db_load(&down, &dir, LOCALE, Instant::now)
        .await
        .expect_err("no manifest, no table");
    let manifest = failure
        .report
        .manifest
        .as_ref()
        .expect("the manifest is told");
    assert_eq!(manifest.version, None);
    assert_eq!(manifest.recheck_after_ms, Some(60_000));
    let parsed: Value = serde_json::from_str(&static_data::failure_text(&failure)).expect("JSON");
    assert_eq!(parsed["manifestVersion"], Value::Null);
    assert!(parsed.get("retryAfterMs").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_failed_manifest_recheck_is_reported_stale_with_its_window() {
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let dir = temp_dir("manifest-stale-report");
    let t0 = Instant::now();
    let good = FakeFetch::new(catalog(&fixture));
    let first = static_data::item_db_load(&good, &dir, LOCALE, move || t0)
        .await
        .expect("loads");
    let news = first.report.manifest.expect("told");
    assert!(!news.stale);
    assert_eq!(news.recheck_after_ms, Some(6 * 3600 * 1000));

    let mut files = catalog(&fixture);
    files.insert(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Err(404),
    );
    let bad = FakeFetch::new(files);
    let after_ttl = t0 + Duration::from_secs(6 * 3600);
    let second = static_data::item_db_load(&bad, &dir, LOCALE, move || after_ttl)
        .await
        .expect("the last list serves");
    let news = second.report.manifest.expect("told");
    assert!(news.stale, "the recheck failed");
    assert_eq!(news.version.as_deref(), Some(VERSION));
    assert_eq!(news.recheck_after_ms, Some(60_000));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_meta_load_reports_a_fallback_and_a_failure_like_the_items() {
    let _serial = serial().await;
    fresh();
    let dir = temp_dir("meta-report");
    let mut files: HashMap<String, Result<Vec<u8>, u16>> = HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(serde_json::to_vec(&json!(["16.19.1", VERSION])).unwrap()),
    )]);
    for (url, body) in meta_files(VERSION, "Previous", Ok(())) {
        files.insert(url, body);
    }
    let fetch = FakeFetch::new(files);
    let load = static_data::static_meta_load(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect("the predecessor serves");
    assert_eq!(load.meta.version, VERSION);
    assert_eq!(load.manifest.version.as_deref(), Some("16.19.1"));
    assert!(load.fallback_error.is_some());
    let reply = static_data::static_meta_reply(&load);
    assert_eq!(reply["version"], VERSION);
    assert_eq!(reply["manifestVersion"], "16.19.1");
    assert_eq!(reply["manifestStale"], false);
    assert!(reply["fallbackError"].is_string());
    let plain = serde_json::to_value(&load.meta).unwrap();
    for (key, value) in plain.as_object().unwrap() {
        assert_eq!(
            &reply[key], value,
            "{key}: the fields of before stay as they were"
        );
    }

    // Only the newest patch is listed and it fails: the failure names it.
    fresh();
    let only = FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(serde_json::to_vec(&json!(["16.19.1"])).unwrap()),
    )]));
    let failure = static_data::static_meta_load(&only, &dir, LOCALE, Instant::now)
        .await
        .expect_err("nothing serves");
    assert_eq!(
        failure
            .report
            .manifest
            .and_then(|news| news.version)
            .as_deref(),
        Some("16.19.1")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The status fixtures of companion-ipc are what the loader writes, not
/// hand-written copies: a fallback item load of the preview catalog, a meta
/// fallback and a failed load. `COMPANION_WRITE_FIXTURES` rewrites them.
#[tokio::test]
async fn the_ipc_status_fixtures_are_what_the_loader_writes() {
    let _serial = serial().await;
    fresh();
    let preview: Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../crates/companion-core/tests/fixtures/items-preview-16.18.1.json"),
        )
        .expect("preview catalog"),
    )
    .expect("JSON");
    let dir = temp_dir("ipc-status-fixtures");
    let mut files = HashMap::from([
        (
            "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
            Ok(serde_json::to_vec(&json!(["16.19.1", VERSION])).unwrap()),
        ),
        (
            format!("https://ddragon.leagueoflegends.com/cdn/{VERSION}/data/{LOCALE}/item.json"),
            Ok(serde_json::to_vec(&preview["dataDragon"]).unwrap()),
        ),
        (
            preview["evidence"]["urls"][0].as_str().unwrap().to_owned(),
            Ok(serde_json::to_vec(&preview["evidence"]["plugin"]).unwrap()),
        ),
        (
            preview["evidence"]["urls"][1].as_str().unwrap().to_owned(),
            Ok(serde_json::to_vec(&preview["evidence"]["catalog"]).unwrap()),
        ),
    ]);
    for (url, body) in meta_files(VERSION, "Previous", Ok(())) {
        files.insert(url, body);
    }
    let fetch = FakeFetch::new(files);
    // A fixed clock: the recheck window in the fixture is the whole TTL.
    let t0 = Instant::now();
    let items = static_data::item_db_load(&fetch, &dir, LOCALE, move || t0)
        .await
        .expect("the predecessor serves");
    let meta = static_data::static_meta_load(&fetch, &dir, LOCALE, move || t0)
        .await
        .expect("the predecessor serves");
    let failure = static_data::item_db_load(&fetch, &dir, "de_DE", move || t0)
        .await
        .expect_err("no German table on either patch");
    let written = [
        (
            "item_db_status_backend.json",
            static_data::item_db_reply(&items),
        ),
        (
            "static_meta_status_backend.json",
            static_data::static_meta_reply(&meta),
        ),
        (
            "static_failure_backend.json",
            serde_json::from_str(&static_data::failure_text(&failure)).expect("JSON"),
        ),
    ];
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../companion-ipc/tests/fixtures");
    for (name, value) in written {
        let path = fixtures.join(name);
        if std::env::var_os("COMPANION_WRITE_FIXTURES").is_some() {
            let text = serde_json::to_string_pretty(&value).expect("fixture text");
            std::fs::write(&path, text + "\n").expect("fixture written");
        }
        let recorded: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("fixture readable"))
                .expect("fixture is JSON");
        assert_eq!(
            value, recorded,
            "{name} drifted from the loader; rerun with COMPANION_WRITE_FIXTURES=1"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn without_with_status_the_answers_are_the_ones_of_before() {
    // The old shapes stay byte for byte: the table keyed by id, the meta
    // object, the plain error text.
    let _serial = serial().await;
    fresh();
    let fixture = fixture();
    let dir = temp_dir("answers-of-before");
    let mut files = catalog(&fixture);
    for (url, body) in meta_files(VERSION, "Current", Ok(())) {
        files.insert(url, body);
    }
    let fetch = FakeFetch::new(files);
    let t0 = Instant::now();
    let table = static_data::item_db_answer(&fetch, &dir, LOCALE, move || t0, false, true, None)
        .await
        .expect("the table");
    let db = static_data::item_db(&fetch, &dir, LOCALE, move || t0)
        .await
        .expect("loads");
    assert_eq!(table, serde_json::to_value(db.items()).unwrap());
    assert!(table.get("items").is_none() && table.get("manifestVersion").is_none());
    let meta = static_data::static_meta_answer(&fetch, &dir, LOCALE, move || t0, false, true, None)
        .await
        .expect("the meta");
    let parsed = static_data::static_meta(&fetch, &dir, LOCALE, move || t0)
        .await
        .expect("loads");
    assert_eq!(meta, serde_json::to_value(&parsed).unwrap());
    assert!(meta.get("manifestVersion").is_none());

    // With it, the same table travels in the envelope.
    let envelope = static_data::item_db_answer(&fetch, &dir, LOCALE, move || t0, true, true, None)
        .await
        .expect("the envelope");
    assert_eq!(envelope["items"], table);
    let meta_status =
        static_data::static_meta_answer(&fetch, &dir, LOCALE, move || t0, true, true, None)
            .await
            .expect("the meta with status");
    for (key, value) in meta.as_object().unwrap() {
        assert_eq!(&meta_status[key], value, "{key}");
    }
    assert_eq!(meta_status["manifestVersion"], VERSION);

    // A failure: the plain text without, the JSON object with the argument,
    // whose `error` is that very text.
    fresh();
    let down = FakeFetch::new(HashMap::from([(
        "https://ddragon.leagueoflegends.com/api/versions.json".to_owned(),
        Ok(serde_json::to_vec(&json!([VERSION])).unwrap()),
    )]));
    let plain = static_data::item_db_answer(
        &down,
        &temp_dir("answers-down"),
        "de_DE",
        Instant::now,
        false,
        true,
        None,
    )
    .await
    .expect_err("no German table");
    assert!(!plain.trim_start().starts_with('{'), "{plain}");
    let status = static_data::item_db_answer(
        &down,
        &temp_dir("answers-down"),
        "de_DE",
        Instant::now,
        true,
        true,
        None,
    )
    .await
    .expect_err("no German table");
    let status: Value = serde_json::from_str(&status).expect("JSON");
    assert_eq!(status["error"], plain);
    assert_eq!(status["manifestVersion"], VERSION);
    let meta_plain = static_data::static_meta_answer(
        &down,
        &temp_dir("answers-down"),
        "de_DE",
        Instant::now,
        false,
        true,
        None,
    )
    .await
    .expect_err("no meta");
    assert!(!meta_plain.trim_start().starts_with('{'), "{meta_plain}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn map_locale_covers_every_regular_ui_language() {
    // Ticket 78, gap 49: `LolData.mapLocale` of ui/shared.js. German, Spanish
    // and Korean keep their file; everything else, `en_GB` and the empty
    // string included, falls back to en_US. The match is a prefix match on the
    // lowercased locale, so a region suffix never changes the file.
    let table = [
        ("de_DE", "de_DE"),
        ("de_AT", "de_DE"),
        ("DE_de", "de_DE"),
        ("es_ES", "es_ES"),
        ("es_MX", "es_ES"),
        ("ko_KR", "ko_KR"),
        ("en_US", "en_US"),
        ("en_GB", "en_US"),
        ("fr_FR", "en_US"),
        ("", "en_US"),
    ];
    for (locale, expected) in table {
        assert_eq!(
            static_data::map_locale(locale),
            expected,
            "locale {locale:?}"
        );
    }
}

/// Ticket 78, gap 52: `LolData.loadMeta` without any usable predecessor asks
/// each of the three documents exactly once and gives up on that one patch
/// (`ui/shared.js:500-560`, the `versions.length === 1` case). A retry of a
/// read document inside the run would show up as a second hit.
#[tokio::test]
async fn a_meta_load_without_a_predecessor_asks_three_documents_exactly_once() {
    let _serial = serial().await;
    fresh();
    let base = format!("https://ddragon.leagueoflegends.com/cdn/{VERSION}/data/{LOCALE}");
    let spells = format!("{base}/summoner.json");
    let mut files: HashMap<String, Result<Vec<u8>, u16>> = HashMap::new();
    files.insert(
        VERSIONS_URL.to_owned(),
        Ok(serde_json::to_vec(&json!([VERSION])).unwrap()),
    );
    for (url, body) in meta_files(VERSION, "Only", Ok(())) {
        files.insert(url, body);
    }
    // The one patch fails on its last document, so the two readable ones stay.
    files.insert(spells.clone(), Err(404));

    let fetch = FakeFetch::new(files);
    let dir = temp_dir("static-meta-no-predecessor");
    let error = static_data::static_meta(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect_err("the only listed patch is unusable");
    assert!(format!("{error:#}").contains("summoner"), "{error:#}");

    let documents: Vec<String> = fetch
        .hits()
        .into_iter()
        .filter(|url| url.as_str() != VERSIONS_URL)
        .collect();
    assert_eq!(
        documents.len(),
        3,
        "one request per document of the single patch: {documents:?}"
    );
    for name in ["championFull.json", "runesReforged.json", "summoner.json"] {
        assert_eq!(
            documents.iter().filter(|url| url.ends_with(name)).count(),
            1,
            "{name} is asked once: {documents:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ticket 78, gap 53: three listed patches, the first two unusable on the same
/// document. `loadMeta` tries the newest and its direct predecessor, three
/// documents each, and never the third patch (`versions.length === 3` case of
/// the same golden).
#[tokio::test]
async fn a_meta_load_with_three_patches_asks_six_documents_and_never_the_third() {
    const THIRD: &str = "16.16.1";
    let _serial = serial().await;
    fresh();
    let mut files: HashMap<String, Result<Vec<u8>, u16>> = HashMap::new();
    files.insert(
        VERSIONS_URL.to_owned(),
        Ok(serde_json::to_vec(&json!([VERSION, PREVIOUS, THIRD])).unwrap()),
    );
    for version in [VERSION, PREVIOUS] {
        for (url, body) in meta_files(version, "Partial", Ok(())) {
            files.insert(url, body);
        }
        files.insert(
            format!(
                "https://ddragon.leagueoflegends.com/cdn/{version}/data/{LOCALE}/summoner.json"
            ),
            Err(404),
        );
    }

    let fetch = FakeFetch::new(files);
    let dir = temp_dir("static-meta-three-patches");
    let error = static_data::static_meta(&fetch, &dir, LOCALE, Instant::now)
        .await
        .expect_err("both tried patches are unusable");
    assert!(format!("{error:#}").contains("summoner"), "{error:#}");

    let documents: Vec<String> = fetch
        .hits()
        .into_iter()
        .filter(|url| url.as_str() != VERSIONS_URL)
        .collect();
    assert_eq!(
        documents.len(),
        6,
        "three documents for the newest and three for the predecessor: {documents:?}"
    );
    assert!(
        !documents
            .iter()
            .any(|url| url.contains(&format!("/{THIRD}/"))),
        "the second predecessor is refused right away: {documents:?}"
    );
    for version in [VERSION, PREVIOUS] {
        for name in ["championFull.json", "runesReforged.json", "summoner.json"] {
            assert_eq!(
                documents
                    .iter()
                    .filter(|url| url.contains(&format!("/{version}/")) && url.ends_with(name))
                    .count(),
                1,
                "{version} {name} is asked once: {documents:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
