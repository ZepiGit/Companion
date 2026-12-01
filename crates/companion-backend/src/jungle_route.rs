//! Static jungle route from the public Blitz `junglePaths` dataset.
//!
//! The provider makes one public, read-only `GET` to [`JUNGLE_PATHS_URL`]. It
//! sends no query parameters and no authentication, and it never contacts the
//! League client. The response covers every champion. Champion and side are
//! selected locally (`root[championKey][blue|red]`, an ordered array of
//! `{index, expected_time}`). The array order is the recommended order.
//!
//! The provider has no camp progress, no actual timings, no game objects or GEP
//! data, and no game storage. It returns only the static route, its expected
//! times, and the source fetch time. It does not claim the route is optimal or
//! current for the patch.
//!
//! Deviation from the reference: Blitz throttles fetches to 30 seconds (spec
//! `spec-jungle-route.md:62-71,197`). This module keeps the response in process
//! RAM for 30 minutes (`CACHE_TTL_MS`). There is no disk cache, no `RecCache`,
//! and no retry or `source_lock` system. After a failed fetch, the last
//! successfully read root stays in use (stale-on-error), and its original source
//! time remains visible.
//!
//! `JungleRouteCache::fetch_route` depends only on `serde`, `serde_json`,
//! `tokio`, and `reqwest`; its HTTP client is injected by the caller.
//! `get_jungle_route` is the command logic and supplies the shared provider
//! client.

use crate::backend::Backend;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Public Blitz dataset. One GET returns every champion.
pub const JUNGLE_PATHS_URL: &str = "https://utils.iesdev.com/static/json/lol/junglePaths";
/// In-process cache lifetime: 30 minutes. The Blitz reference uses 30 seconds.
pub const CACHE_TTL_MS: u64 = 1_800_000;
/// Source tag in every response, including `unavailable` ones.
pub const SOURCE: &str = "blitz-junglePaths";

/// Camp IDs used on Map 11. IDs 6 and 12 are not assigned.
const CAMP_IDS: [u8; 12] = [1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 13, 14];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JungleRouteSide {
    Blue,
    Red,
}

impl JungleRouteSide {
    fn key(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Red => "red",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JungleRouteStatus {
    Ok,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JungleRouteStep {
    pub camp_id: u8,
    pub expected_time: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JungleRouteResponse {
    pub status: JungleRouteStatus,
    pub source: &'static str,
    pub fetched_at_unix_ms: Option<u64>,
    pub steps: Vec<JungleRouteStep>,
}

impl JungleRouteResponse {
    fn unavailable(fetched_at_unix_ms: Option<u64>) -> Self {
        Self {
            status: JungleRouteStatus::Unavailable,
            source: SOURCE,
            fetched_at_unix_ms,
            steps: Vec::new(),
        }
    }
}

fn valid_champion_key(champion_key: &str) -> bool {
    (1..=64).contains(&champion_key.len())
        && champion_key.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Integer camp index from the Blitz table. Fractions, negative values, and
/// unknown IDs are rejected.
fn parse_camp_id(entry: &Value) -> Option<u8> {
    let id = u8::try_from(entry.get("index")?.as_u64()?).ok()?;
    CAMP_IDS.contains(&id).then_some(id)
}

/// Finite, non-negative expected time. There is deliberately no 90-second fallback.
fn parse_expected_time(entry: &Value) -> Option<f64> {
    let time = entry.get("expected_time")?.as_f64()?;
    (time.is_finite() && time >= 0.0).then_some(time)
}

fn parse_step(entry: &Value) -> Option<JungleRouteStep> {
    Some(JungleRouteStep {
        camp_id: parse_camp_id(entry)?,
        expected_time: parse_expected_time(entry)?,
    })
}

/// Selects `root[championKey][side]` exactly: case-sensitive, no mirroring, no
/// numeric matching. Every entry is validated, and one invalid entry rejects the
/// whole route. Order and times are kept as they are. The step count is not
/// enforced. Each `unavailable` carries the fetch time of the successful root.
pub fn parse_jungle_route(
    root: &Value,
    champion_key: &str,
    side: JungleRouteSide,
    fetched_at_unix_ms: u64,
) -> JungleRouteResponse {
    let unavailable = || JungleRouteResponse::unavailable(Some(fetched_at_unix_ms));
    if !valid_champion_key(champion_key) {
        return unavailable();
    }
    let Some(entries) = root
        .as_object()
        .and_then(|champions| champions.get(champion_key))
        .and_then(|champion| champion.get(side.key()))
        .and_then(Value::as_array)
        .filter(|entries| !entries.is_empty())
    else {
        return unavailable();
    };
    match entries
        .iter()
        .map(parse_step)
        .collect::<Option<Vec<JungleRouteStep>>>()
    {
        Some(steps) => JungleRouteResponse {
            status: JungleRouteStatus::Ok,
            source: SOURCE,
            fetched_at_unix_ms: Some(fetched_at_unix_ms),
            steps,
        },
        None => unavailable(),
    }
}

/// Time source. The monotonic clock drives the TTL. Wall-clock time is only used
/// for the source timestamp.
trait Clock {
    fn now(&self) -> Instant;
    fn unix_ms(&self) -> u64;
}

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn unix_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
            })
    }
}

/// Last successfully fetched root object and its source time.
struct Snapshot {
    root: Value,
    fetched_at_unix_ms: u64,
    fetched_at: Instant,
}

impl Snapshot {
    fn select(&self, champion_key: &str, side: JungleRouteSide) -> JungleRouteResponse {
        parse_jungle_route(&self.root, champion_key, side, self.fetched_at_unix_ms)
    }
}

/// Process-wide provider cache. The async mutex belongs to this provider only,
/// serializes concurrent fetches, and never holds an app lock.
#[derive(Default)]
pub struct JungleRouteCache {
    snapshot: tokio::sync::Mutex<Option<Snapshot>>,
}

impl JungleRouteCache {
    /// Returns the static route for `champion_key` and `side`. A fresh cache
    /// (under 30 minutes old) answers without network access. Otherwise exactly
    /// one GET is made. If the fetch fails (transport, HTTP status, JSON, or a
    /// root that is not an object), only the last successful root is used. Without
    /// one, the response is `unavailable`, `null`, or `[]`.
    pub async fn fetch_route(
        &self,
        client: &reqwest::Client,
        champion_key: &str,
        side: JungleRouteSide,
    ) -> JungleRouteResponse {
        self.fetch_route_with(champion_key, side, &SystemClock, || fetch_root(client))
            .await
    }

    async fn fetch_route_with<C, F, Fut>(
        &self,
        champion_key: &str,
        side: JungleRouteSide,
        clock: &C,
        fetch: F,
    ) -> JungleRouteResponse
    where
        C: Clock,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Option<Value>>,
    {
        // Hold the lock across the fetch. Waiters re-check freshness afterwards
        // and do not start a second GET.
        let mut slot = self.snapshot.lock().await;
        if !valid_champion_key(champion_key) {
            return JungleRouteResponse::unavailable(
                slot.as_ref().map(|snapshot| snapshot.fetched_at_unix_ms),
            );
        }
        if let Some(snapshot) = slot.as_ref() {
            let age = clock.now().saturating_duration_since(snapshot.fetched_at);
            if age < Duration::from_millis(CACHE_TTL_MS) {
                return snapshot.select(champion_key, side);
            }
        }
        if let Some(root) = fetch().await.filter(Value::is_object) {
            let fresh = Snapshot {
                root,
                fetched_at_unix_ms: clock.unix_ms(),
                fetched_at: clock.now(),
            };
            let response = fresh.select(champion_key, side);
            *slot = Some(fresh);
            return response;
        }
        match slot.as_ref() {
            Some(stale) => stale.select(champion_key, side),
            None => JungleRouteResponse::unavailable(None),
        }
    }
}

/// Returns the static jungle route for a champion and side. The only inputs are
/// the champion and side. There is no game or tracker source. The request runs
/// through the shared HTTP client, and the frontend is the only caller. The
/// process cache survives across games. The provider cannot fail, since errors
/// become `unavailable`, so the response has no error channel.
pub async fn get_jungle_route(
    backend: &Backend<'_>,
    champion_key: String,
    side: JungleRouteSide,
) -> JungleRouteResponse {
    backend
        .jungle_route
        .fetch_route(crate::recommendations::http(), &champion_key, side)
        .await
}

/// One read-only GET. Errors are dropped without logging response content.
async fn fetch_root(client: &reqwest::Client) -> Option<Value> {
    let response = client
        .get(JUNGLE_PATHS_URL)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let root: Value = response.json().await.ok()?;
    root.is_object().then_some(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    const LEE_SIN: &str = r#"{"LeeSin":{"blue":[{"index":4,"expected_time":105},{"index":3,"expected_time":119},{"index":13,"expected_time":152}],"red":[{"index":10,"expected_time":105},{"index":9,"expected_time":119},{"index":14,"expected_time":152}]}}"#;

    fn lee_sin_root() -> Value {
        serde_json::from_str(LEE_SIN).unwrap()
    }

    fn diana_root() -> Value {
        json!({"Diana": {
            "blue": [
                {"index": 4, "expected_time": 105}, {"index": 5, "expected_time": 124},
                {"index": 3, "expected_time": 143}, {"index": 2, "expected_time": 163},
                {"index": 1, "expected_time": 183}, {"index": 13, "expected_time": 193}
            ],
            "red": [
                {"index": 7, "expected_time": 105}, {"index": 14, "expected_time": 126},
                {"index": 8, "expected_time": 146}, {"index": 9, "expected_time": 158},
                {"index": 10, "expected_time": 178}, {"index": 11, "expected_time": 188}
            ]
        }})
    }

    fn ids(response: &JungleRouteResponse) -> Vec<u8> {
        response.steps.iter().map(|step| step.camp_id).collect()
    }

    fn times(response: &JungleRouteResponse) -> Vec<f64> {
        response
            .steps
            .iter()
            .map(|step| step.expected_time)
            .collect()
    }

    fn assert_unavailable(response: &JungleRouteResponse, fetched_at: Option<u64>) {
        assert_eq!(response.status, JungleRouteStatus::Unavailable);
        assert_eq!(response.source, "blitz-junglePaths");
        assert_eq!(response.fetched_at_unix_ms, fetched_at);
        assert!(response.steps.is_empty());
    }

    fn parse(root: &Value, key: &str, side: JungleRouteSide) -> JungleRouteResponse {
        parse_jungle_route(root, key, side, 777)
    }

    #[test]
    fn lee_sin_blue_and_red_are_exact_and_not_mirrored() {
        let root = lee_sin_root();
        let blue = parse_jungle_route(&root, "LeeSin", JungleRouteSide::Blue, 1_000);
        assert_eq!(blue.status, JungleRouteStatus::Ok);
        assert_eq!(blue.source, "blitz-junglePaths");
        assert_eq!(blue.fetched_at_unix_ms, Some(1_000));
        assert_eq!(ids(&blue), [4, 3, 13]);
        assert_eq!(times(&blue), [105.0, 119.0, 152.0]);

        let red = parse_jungle_route(&root, "LeeSin", JungleRouteSide::Red, 1_000);
        assert_eq!(ids(&red), [10, 9, 14]);
        assert_eq!(times(&red), [105.0, 119.0, 152.0]);
    }

    #[test]
    fn diana_sides_keep_six_steps_without_mirroring() {
        let root = diana_root();
        let blue = parse(&root, "Diana", JungleRouteSide::Blue);
        let red = parse(&root, "Diana", JungleRouteSide::Red);
        assert_eq!(ids(&blue), [4, 5, 3, 2, 1, 13]);
        assert_eq!(times(&blue), [105.0, 124.0, 143.0, 163.0, 183.0, 193.0]);
        assert_eq!(ids(&red), [7, 14, 8, 9, 10, 11]);
        assert_eq!(times(&red), [105.0, 126.0, 146.0, 158.0, 178.0, 188.0]);
    }

    #[test]
    fn order_and_times_are_taken_unchanged_without_sorting() {
        let root = json!({"MasterYi": {"blue": [
            {"index": 14, "expected_time": 200.5},
            {"index": 1, "expected_time": 100},
            {"index": 14, "expected_time": 0},
            {"index": 9, "expected_time": 100, "extra": "ignored"}
        ]}, "Other": 1});
        let response = parse(&root, "MasterYi", JungleRouteSide::Blue);
        assert_eq!(response.status, JungleRouteStatus::Ok);
        assert_eq!(ids(&response), [14, 1, 14, 9]);
        assert_eq!(times(&response), [200.5, 100.0, 0.0, 100.0]);
    }

    #[test]
    fn every_documented_camp_id_is_accepted() {
        for id in [1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 13, 14] {
            let root = json!({"Belveth": {"red": [{"index": id, "expected_time": 1}]}});
            let response = parse(&root, "Belveth", JungleRouteSide::Red);
            assert_eq!(ids(&response), [id], "camp {id}");
        }
    }

    #[test]
    fn missing_null_empty_or_non_array_routes_are_unavailable() {
        let cases = [
            json!({}),
            json!({"LeeSin": null}),
            json!({"LeeSin": {}}),
            json!({"LeeSin": {"red": [{"index": 1, "expected_time": 1}]}}),
            json!({"LeeSin": {"blue": null}}),
            json!({"LeeSin": {"blue": []}}),
            json!({"LeeSin": {"blue": {"index": 1, "expected_time": 1}}}),
            json!({"LeeSin": {"blue": "4"}}),
            json!({"LeeSin": "blue"}),
            json!({"LeeSin": [1]}),
            json!([]),
            json!(null),
            json!("LeeSin"),
        ];
        for root in cases {
            let response = parse(&root, "LeeSin", JungleRouteSide::Blue);
            assert_unavailable(&response, Some(777));
        }
        assert_unavailable(
            &parse(&lee_sin_root(), "Diana", JungleRouteSide::Blue),
            Some(777),
        );
    }

    #[test]
    fn invalid_entries_reject_the_whole_route() {
        let bad_entries = [
            json!({"index": 6, "expected_time": 10}),
            json!({"index": 12, "expected_time": 10}),
            json!({"index": 0, "expected_time": 10}),
            json!({"index": 15, "expected_time": 10}),
            json!({"index": 260, "expected_time": 10}),
            json!({"index": -4, "expected_time": 10}),
            json!({"index": 4.5, "expected_time": 10}),
            json!({"index": "4", "expected_time": 10}),
            json!({"index": null, "expected_time": 10}),
            json!({"expected_time": 10}),
            json!({"index": 4, "expected_time": -1}),
            json!({"index": 4, "expected_time": -0.5}),
            json!({"index": 4, "expected_time": "105"}),
            json!({"index": 4, "expected_time": null}),
            json!({"index": 4}),
            json!({}),
            json!(4),
            json!(null),
            json!([4, 105]),
        ];
        for bad in bad_entries {
            let root = json!({"LeeSin": {"blue": [
                {"index": 4, "expected_time": 105}, bad.clone(),
                {"index": 3, "expected_time": 119}
            ]}});
            let response = parse(&root, "LeeSin", JungleRouteSide::Blue);
            assert_unavailable(&response, Some(777));
            let alone = json!({"LeeSin": {"blue": [bad]}});
            assert_unavailable(&parse(&alone, "LeeSin", JungleRouteSide::Blue), Some(777));
        }
    }

    #[test]
    fn missing_time_is_never_replaced_by_a_default() {
        let root = json!({"LeeSin": {"blue": [{"index": 4}, {"index": 3, "expected_time": 90}]}});
        assert_unavailable(&parse(&root, "LeeSin", JungleRouteSide::Blue), Some(777));
        let ok = json!({"LeeSin": {"blue": [{"index": 4, "expected_time": 0}]}});
        let response = parse(&ok, "LeeSin", JungleRouteSide::Blue);
        assert_eq!(times(&response), [0.0]);
    }

    #[test]
    fn champion_key_is_case_sensitive_exact_ascii_alphanumeric() {
        let root = lee_sin_root();
        for key in [
            "leesin", "LEESIN", "Lee Sin", "LeeSin ", " LeeSin", "Lee-Sin", "Lée", "64", "",
        ] {
            assert_unavailable(&parse(&root, key, JungleRouteSide::Blue), Some(777));
        }
        let long = "A".repeat(65);
        assert_unavailable(
            &parse(&json!({ long.clone(): {}}), &long, JungleRouteSide::Blue),
            Some(777),
        );
        let boundary = "A".repeat(64);
        let root = json!({ boundary.clone(): {"blue": [{"index": 1, "expected_time": 5}]}});
        assert_eq!(
            parse(&root, &boundary, JungleRouteSide::Blue).status,
            JungleRouteStatus::Ok
        );
        let root = json!({"64": {"blue": [{"index": 1, "expected_time": 5}]}});
        assert_eq!(
            parse(&root, "64", JungleRouteSide::Blue).status,
            JungleRouteStatus::Ok
        );
        assert_unavailable(
            &parse(&lee_sin_root(), "64", JungleRouteSide::Blue),
            Some(777),
        );
    }

    #[test]
    fn serialization_matches_the_command_contract() {
        let ok = parse_jungle_route(&lee_sin_root(), "LeeSin", JungleRouteSide::Blue, 42);
        assert_eq!(
            serde_json::to_value(&ok).unwrap(),
            json!({
                "status": "ok",
                "source": "blitz-junglePaths",
                "fetchedAtUnixMs": 42,
                "steps": [
                    {"campId": 4, "expectedTime": 105.0},
                    {"campId": 3, "expectedTime": 119.0},
                    {"campId": 13, "expectedTime": 152.0}
                ]
            })
        );
        assert_eq!(
            serde_json::to_value(JungleRouteResponse::unavailable(None)).unwrap(),
            json!({
                "status": "unavailable",
                "source": "blitz-junglePaths",
                "fetchedAtUnixMs": null,
                "steps": []
            })
        );
    }

    #[test]
    fn side_deserializes_lowercase_only() {
        assert_eq!(
            serde_json::from_value::<JungleRouteSide>(json!("blue")).unwrap(),
            JungleRouteSide::Blue
        );
        assert_eq!(
            serde_json::from_value::<JungleRouteSide>(json!("red")).unwrap(),
            JungleRouteSide::Red
        );
        for bad in [
            json!("Blue"),
            json!("RED"),
            json!("mid"),
            json!(""),
            json!(null),
            json!(1),
        ] {
            assert!(serde_json::from_value::<JungleRouteSide>(bad).is_err());
        }
    }

    struct TestClock {
        base: Instant,
        elapsed_ms: AtomicU64,
        unix_ms: AtomicU64,
    }

    impl TestClock {
        fn new(unix_ms: u64) -> Self {
            Self {
                base: Instant::now(),
                elapsed_ms: AtomicU64::new(0),
                unix_ms: AtomicU64::new(unix_ms),
            }
        }

        fn advance(&self, ms: u64) {
            self.elapsed_ms.fetch_add(ms, Ordering::SeqCst);
        }

        fn set_unix(&self, ms: u64) {
            self.unix_ms.store(ms, Ordering::SeqCst);
        }
    }

    impl Clock for TestClock {
        fn now(&self) -> Instant {
            self.base + Duration::from_millis(self.elapsed_ms.load(Ordering::SeqCst))
        }

        fn unix_ms(&self) -> u64 {
            self.unix_ms.load(Ordering::SeqCst)
        }
    }

    /// One call with an injected fetch answer. Counts GETs and yields once so
    /// that waiters on the mutex actually run.
    async fn request(
        cache: &JungleRouteCache,
        clock: &TestClock,
        calls: &AtomicUsize,
        answer: Option<Value>,
        key: &str,
        side: JungleRouteSide,
    ) -> JungleRouteResponse {
        cache
            .fetch_route_with(key, side, clock, || async move {
                calls.fetch_add(1, Ordering::SeqCst);
                tokio::task::yield_now().await;
                answer
            })
            .await
    }

    use JungleRouteSide::{Blue, Red};

    #[tokio::test]
    async fn fresh_cache_serves_without_second_get_and_keeps_source_time() {
        let (cache, clock, calls) = (
            JungleRouteCache::default(),
            TestClock::new(5_000),
            AtomicUsize::new(0),
        );
        let first = request(&cache, &clock, &calls, Some(lee_sin_root()), "LeeSin", Blue).await;
        assert_eq!(first.fetched_at_unix_ms, Some(5_000));
        assert_eq!(ids(&first), [4, 3, 13]);

        clock.advance(CACHE_TTL_MS - 1);
        clock.set_unix(9_999_999);
        let second = request(&cache, &clock, &calls, None, "LeeSin", Red).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(second.status, JungleRouteStatus::Ok);
        assert_eq!(second.fetched_at_unix_ms, Some(5_000));
        assert_eq!(ids(&second), [10, 9, 14]);
    }

    #[tokio::test]
    async fn exactly_thirty_minutes_reloads_with_new_source_time() {
        let (cache, clock, calls) = (
            JungleRouteCache::default(),
            TestClock::new(1_000),
            AtomicUsize::new(0),
        );
        request(&cache, &clock, &calls, Some(lee_sin_root()), "LeeSin", Blue).await;
        clock.advance(CACHE_TTL_MS);
        clock.set_unix(2_801_000);
        let refreshed = json!({"LeeSin": {"blue": [{"index": 1, "expected_time": 50}]}});
        let response = request(&cache, &clock, &calls, Some(refreshed), "LeeSin", Blue).await;
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(response.fetched_at_unix_ms, Some(2_801_000));
        assert_eq!(ids(&response), [1]);
    }

    #[tokio::test]
    async fn wallclock_jump_back_does_not_affect_monotonic_ttl() {
        let (cache, clock, calls) = (
            JungleRouteCache::default(),
            TestClock::new(1_000_000),
            AtomicUsize::new(0),
        );
        request(&cache, &clock, &calls, Some(lee_sin_root()), "LeeSin", Blue).await;
        clock.set_unix(10);
        clock.advance(60_000);
        let response = request(&cache, &clock, &calls, None, "LeeSin", Blue).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(response.status, JungleRouteStatus::Ok);
        assert_eq!(response.fetched_at_unix_ms, Some(1_000_000));
    }

    #[tokio::test]
    async fn stale_root_survives_failed_refresh_with_original_time() {
        for failure in [
            None,
            Some(json!([1, 2])),
            Some(json!("x")),
            Some(json!(null)),
        ] {
            let (cache, clock, calls) = (
                JungleRouteCache::default(),
                TestClock::new(7_000),
                AtomicUsize::new(0),
            );
            request(&cache, &clock, &calls, Some(lee_sin_root()), "LeeSin", Blue).await;
            clock.advance(CACHE_TTL_MS + 1);
            clock.set_unix(8_000_000);
            let response = request(&cache, &clock, &calls, failure, "LeeSin", Red).await;
            assert_eq!(calls.load(Ordering::SeqCst), 2);
            assert_eq!(response.status, JungleRouteStatus::Ok);
            assert_eq!(response.fetched_at_unix_ms, Some(7_000));
            assert_eq!(ids(&response), [10, 9, 14]);

            // A failed fetch does not refresh the cache, so the next call retries.
            request(&cache, &clock, &calls, None, "LeeSin", Red).await;
            assert_eq!(calls.load(Ordering::SeqCst), 3);
        }
    }

    #[tokio::test]
    async fn first_fetch_error_is_unavailable_null_empty_and_not_cached() {
        let (cache, clock, calls) = (
            JungleRouteCache::default(),
            TestClock::new(1),
            AtomicUsize::new(0),
        );
        let first = request(&cache, &clock, &calls, None, "LeeSin", Blue).await;
        assert_unavailable(&first, None);
        let non_object = request(&cache, &clock, &calls, Some(json!([])), "LeeSin", Blue).await;
        assert_unavailable(&non_object, None);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let recovered = request(&cache, &clock, &calls, Some(lee_sin_root()), "LeeSin", Blue).await;
        assert_eq!(recovered.status, JungleRouteStatus::Ok);
    }

    #[tokio::test]
    async fn new_valid_root_without_champion_does_not_rescue_old_route() {
        let (cache, clock, calls) = (
            JungleRouteCache::default(),
            TestClock::new(100),
            AtomicUsize::new(0),
        );
        request(&cache, &clock, &calls, Some(lee_sin_root()), "LeeSin", Blue).await;
        clock.advance(CACHE_TTL_MS);
        clock.set_unix(200);
        let response = request(&cache, &clock, &calls, Some(diana_root()), "LeeSin", Blue).await;
        assert_unavailable(&response, Some(200));

        // A later failure still falls back only to the last successful root.
        clock.advance(CACHE_TTL_MS);
        clock.set_unix(300);
        let after_error = request(&cache, &clock, &calls, None, "LeeSin", Blue).await;
        assert_unavailable(&after_error, Some(200));
        let other = request(&cache, &clock, &calls, None, "Diana", Red).await;
        assert_eq!(ids(&other), [7, 14, 8, 9, 10, 11]);
        assert_eq!(other.fetched_at_unix_ms, Some(200));
    }

    #[tokio::test]
    async fn missing_side_in_fresh_root_does_not_reuse_earlier_selection() {
        let (cache, clock, calls) = (
            JungleRouteCache::default(),
            TestClock::new(100),
            AtomicUsize::new(0),
        );
        request(&cache, &clock, &calls, Some(lee_sin_root()), "LeeSin", Blue).await;
        clock.advance(CACHE_TTL_MS);
        clock.set_unix(400);
        let red_only = json!({"LeeSin": {"red": [{"index": 7, "expected_time": 9}]}});
        let blue = request(&cache, &clock, &calls, Some(red_only), "LeeSin", Blue).await;
        assert_unavailable(&blue, Some(400));
    }

    #[tokio::test]
    async fn invalid_keys_never_start_a_get_and_report_only_cached_time() {
        let (cache, clock, calls) = (
            JungleRouteCache::default(),
            TestClock::new(500),
            AtomicUsize::new(0),
        );
        for key in ["", "Lee Sin", "x/y", "../a", &"A".repeat(65)] {
            let response = request(&cache, &clock, &calls, Some(lee_sin_root()), key, Blue).await;
            assert_unavailable(&response, None);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        request(&cache, &clock, &calls, Some(lee_sin_root()), "LeeSin", Blue).await;
        clock.advance(CACHE_TTL_MS * 2);
        let response = request(&cache, &clock, &calls, Some(lee_sin_root()), "", Blue).await;
        assert_unavailable(&response, Some(500));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn concurrent_loaders_share_a_single_get() {
        let (cache, clock, calls) = (
            JungleRouteCache::default(),
            TestClock::new(3_000),
            AtomicUsize::new(0),
        );
        let mut root = lee_sin_root();
        root["Diana"] = diana_root()["Diana"].clone();
        let (a, b, c) = tokio::join!(
            request(&cache, &clock, &calls, Some(root.clone()), "LeeSin", Blue),
            request(&cache, &clock, &calls, Some(root.clone()), "Diana", Red),
            request(&cache, &clock, &calls, Some(root), "LeeSin", Red),
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(ids(&a), [4, 3, 13]);
        assert_eq!(ids(&b), [7, 14, 8, 9, 10, 11]);
        assert_eq!(ids(&c), [10, 9, 14]);
        for response in [&a, &b, &c] {
            assert_eq!(response.fetched_at_unix_ms, Some(3_000));
        }
    }

    #[tokio::test]
    async fn public_entry_rejects_invalid_key_before_any_network_access() {
        let cache = JungleRouteCache::default();
        let client = reqwest::Client::new();
        let response = cache.fetch_route(&client, "not valid!", Blue).await;
        assert_unavailable(&response, None);
    }
}
