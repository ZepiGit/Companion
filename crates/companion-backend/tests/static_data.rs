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
