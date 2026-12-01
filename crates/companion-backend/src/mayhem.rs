//! Read-only Augment-Tiers for ARAM Mayhem and Arena.
//!
//! Blitz serves both lists as Svelte SSR HTML. The two modes intentionally use
//! separate URLs, cache entries, timestamps, and error states. No client
//! memory, input automation, or offered-augment detection is involved.

use crate::backend::Backend;
use crate::lock_ext::LockExt;
use crate::recommendations::now_secs;
use companion_ipc::events::EventName;
use futures_util::lock::Mutex as AsyncMutex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const ARAM_URL: &str = "https://blitz.gg/lol/aram-mayhem-augments";
const ARENA_URL: &str = "https://blitz.gg/lol/arena-augments";
const TTL_SECS: u64 = 24 * 3600;
const RETRY_SECS: u64 = 60;

fn empty_cache() -> Value {
    json!({
        "updated": 0,
        "aramUpdated": 0,
        "arenaUpdated": 0,
        "aram": [],
        "arena": [],
        "metadata": {},
    })
}

struct FetchedPool {
    entries: Vec<Value>,
    metadata: Value,
}

#[derive(Clone, Debug, Default)]
struct PoolStatus {
    ready: bool,
    cached: bool,
    stale: bool,
    error: Option<String>,
}

impl PoolStatus {
    fn as_json(&self) -> Value {
        json!({
            "ready": self.ready,
            "cached": self.cached,
            "stale": self.stale,
            "error": self.error,
        })
    }
}

#[derive(Clone, Debug, Default)]
struct RefreshReport {
    aram: PoolStatus,
    arena: PoolStatus,
}

impl RefreshReport {
    fn any_ready(&self) -> bool {
        self.aram.ready || self.arena.ready
    }

    fn fully_cached(&self) -> bool {
        [self.aram.clone(), self.arena.clone()]
            .iter()
            .all(|s| s.ready && s.cached && !s.stale && s.error.is_none())
    }

    fn as_json(&self) -> Value {
        json!({ "aram": self.aram.as_json(), "arena": self.arena.as_json() })
    }

    fn error_message(&self) -> String {
        let describe = |mode: &str, status: &PoolStatus| {
            format!(
                "{mode}: {}",
                status.error.as_deref().unwrap_or("keine Daten")
            )
        };
        format!(
            "Augment-Tierdaten konnten nicht geladen werden ({}, {})",
            describe("ARAM", &self.aram),
            describe("Arena", &self.arena)
        )
    }
}

/// Cached Augment tiers plus a refresh lock shared by preload and Tauri calls.
pub struct MayhemTiers {
    data: Mutex<Value>,
    report: Mutex<RefreshReport>,
    path: Mutex<Option<PathBuf>>,
    last_attempt: Mutex<u64>,
    refresh: AsyncMutex<()>,
    /// Pools stored in memory that the file does not have yet. Set by a refresh,
    /// cleared when a write starts, set again if that write fails.
    unsaved: Arc<AtomicBool>,
    /// Held by the one write that is running, so writes cannot overtake each
    /// other and `flush` can wait for the running one.
    write: Arc<tokio::sync::Mutex<()>>,
    /// Puts the serialized pools on the disk. A field so tests can hold a write
    /// that is already running.
    write_file: fn(&Path, &str) -> bool,
}

fn write_file(path: &Path, contents: &str) -> bool {
    std::fs::write(path, contents).is_ok()
}

impl Default for MayhemTiers {
    fn default() -> Self {
        Self {
            data: Mutex::new(empty_cache()),
            report: Mutex::new(RefreshReport::default()),
            path: Mutex::new(None),
            last_attempt: Mutex::new(0),
            refresh: AsyncMutex::new(()),
            unsaved: Arc::new(AtomicBool::new(false)),
            write: Arc::new(tokio::sync::Mutex::new(())),
            write_file,
        }
    }
}

impl MayhemTiers {
    /// Load either the current per-pool cache format or the legacy shared-
    /// timestamp format. Missing timestamps fall back to `updated`.
    pub fn init(&self, path: PathBuf) {
        let mut loaded = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(empty_cache);
        ensure_cache_shape(&mut loaded);
        let now = now_secs();
        let report = report_from_cache(&loaded, now);
        *self.data.lock_recover() = loaded;
        *self.report.lock_recover() = report;
        *self.path.lock_recover() = Some(path);
        *self.last_attempt.lock_recover() = 0;
    }

    fn cached_fresh_at(&self, now: u64) -> bool {
        let data = self.data.lock_recover();
        pool_fresh_at(&data, "aram", now) && pool_fresh_at(&data, "arena", now)
    }

    fn snapshot(&self) -> Value {
        let mut data = self.data.lock_recover().clone();
        ensure_cache_shape(&mut data);
        if let Some(obj) = data.as_object_mut() {
            obj.insert("status".into(), self.report.lock_recover().as_json());
        }
        data
    }

    /// Writes the current pools to the cache file on tokio's blocking pool, so a
    /// slow disk never stalls the async worker. The write is a detached task that
    /// owns the write lock: it finishes even if this future is dropped, and
    /// `flush` waits for it through that lock. A failed write leaves the pools
    /// unsaved for the next refresh or `flush`; the in-memory pools stay
    /// authoritative meanwhile.
    async fn persist(&self) {
        let writer = Arc::clone(&self.write).lock_owned().await;
        // This write covers everything stored so far; a later refresh sets the
        // flag again.
        if !self.unsaved.swap(false, Ordering::AcqRel) {
            return;
        }
        let Some(path) = self.path.lock_recover().clone() else {
            return;
        };
        let data = self.data.lock_recover().clone();
        let unsaved = Arc::clone(&self.unsaved);
        let write_file = self.write_file;
        let task = tokio::task::spawn_blocking(move || {
            let _writer = writer;
            let written = serde_json::to_string(&data).is_ok_and(|s| write_file(&path, &s));
            if !written {
                unsaved.store(true, Ordering::Release);
            }
        });
        let _ = task.await;
    }

    /// Finishes the running write and writes pools it did not cover. Call it
    /// before the process exits; the caller bounds the wait.
    pub async fn flush(&self) {
        self.persist().await;
    }

    async fn refresh_if_needed(&self) -> RefreshReport {
        // `preload` and both webviews may arrive together. One fetch populates
        // the state; the others wait and then consume it.
        let _guard = self.refresh.lock().await;
        let now = now_secs();
        if self.cached_fresh_at(now) {
            let report = report_from_cache(&self.data.lock_recover(), now);
            *self.report.lock_recover() = report.clone();
            return report;
        }

        let last_attempt = *self.last_attempt.lock_recover();
        if last_attempt != 0 && now.saturating_sub(last_attempt) < RETRY_SECS {
            return self.report.lock_recover().clone();
        }
        *self.last_attempt.lock_recover() = now;

        let mut data = self.data.lock_recover().clone();
        ensure_cache_shape(&mut data);
        let aram_fresh = pool_fresh_at(&data, "aram", now);
        let arena_fresh = pool_fresh_at(&data, "arena", now);

        let aram_fetch = async {
            if aram_fresh {
                None
            } else {
                Some(fetch_pool(ARAM_URL).await)
            }
        };
        let arena_fetch = async {
            if arena_fresh {
                None
            } else {
                Some(fetch_pool(ARENA_URL).await)
            }
        };
        let (aram_result, arena_result) = futures_util::future::join(aram_fetch, arena_fetch).await;

        self.apply_refresh(data, aram_result, arena_result, now)
            .await
    }

    async fn apply_refresh(
        &self,
        mut data: Value,
        aram_result: Option<anyhow::Result<FetchedPool>>,
        arena_result: Option<anyhow::Result<FetchedPool>>,
        now: u64,
    ) -> RefreshReport {
        let any_success = [aram_result.as_ref(), arena_result.as_ref()]
            .into_iter()
            .flatten()
            .any(Result::is_ok);
        let aram_fresh = pool_fresh_at(&data, "aram", now);
        let arena_fresh = pool_fresh_at(&data, "arena", now);
        let aram = merge_pool(&mut data, "aram", aram_fresh, aram_result, now);
        let arena = merge_pool(&mut data, "arena", arena_fresh, arena_result, now);
        let updated = pool_updated(&data, "aram").max(pool_updated(&data, "arena"));
        data["updated"] = json!(updated);
        let report = RefreshReport { aram, arena };
        if any_success {
            *self.data.lock_recover() = data;
            self.unsaved.store(true, Ordering::Release);
        }
        // The new pools and the report that describes them become visible
        // together; the file write below is the only await.
        *self.report.lock_recover() = report.clone();
        if any_success {
            self.persist().await;
        }
        report
    }
}

fn ensure_cache_shape(data: &mut Value) {
    if !data.is_object() {
        *data = empty_cache();
        return;
    }
    if !data["metadata"].is_object() {
        data["metadata"] = json!({});
    }
    for key in ["aram", "arena"] {
        if !data[key].is_array() {
            data[key] = json!([]);
        }
    }
    if !data["updated"].is_u64() {
        data["updated"] = json!(0);
    }
}

fn timestamp_key(pool: &str) -> &'static str {
    match pool {
        "aram" => "aramUpdated",
        "arena" => "arenaUpdated",
        _ => "updated",
    }
}

fn pool_updated(data: &Value, pool: &str) -> u64 {
    data[timestamp_key(pool)]
        .as_u64()
        .or_else(|| data["updated"].as_u64())
        .unwrap_or(0)
}

fn pool_nonempty(data: &Value, pool: &str) -> bool {
    data.get(pool)
        .and_then(Value::as_array)
        .is_some_and(|entries| !entries.is_empty())
}

fn pool_fresh_at(data: &Value, pool: &str, now: u64) -> bool {
    pool_nonempty(data, pool)
        && data["metadata"][pool]["metadataSchema"] == 2
        && data["metadata"][pool]["scope"] == "mode"
        && data["metadata"][pool].get("sourceVariant") == Some(&Value::Null)
        && data["metadata"][pool].get("modeVariant") == Some(&Value::Null)
        && data["metadata"][pool]["dataVersion"]
            .as_str()
            .is_some_and(|version| !version.is_empty())
        && now
            .checked_sub(pool_updated(data, pool))
            .is_some_and(|age| age < TTL_SECS)
}

fn report_from_cache(data: &Value, now: u64) -> RefreshReport {
    let status = |pool: &str| {
        let ready = pool_nonempty(data, pool);
        let fresh = pool_fresh_at(data, pool, now);
        PoolStatus {
            ready,
            cached: ready,
            stale: ready && !fresh,
            error: None,
        }
    };
    RefreshReport {
        aram: status("aram"),
        arena: status("arena"),
    }
}

fn merge_pool(
    data: &mut Value,
    pool: &str,
    was_fresh: bool,
    fetched: Option<anyhow::Result<FetchedPool>>,
    now: u64,
) -> PoolStatus {
    if was_fresh {
        return PoolStatus {
            ready: true,
            cached: true,
            stale: false,
            error: None,
        };
    }

    match fetched.expect("stale pools are fetched") {
        Ok(fetched) => {
            data[pool] = Value::Array(fetched.entries);
            data["metadata"][pool] = fetched.metadata;
            data[timestamp_key(pool)] = json!(now);
            PoolStatus {
                ready: true,
                cached: false,
                stale: false,
                error: None,
            }
        }
        Err(error) => {
            let ready = pool_nonempty(data, pool);
            PoolStatus {
                ready,
                cached: ready,
                stale: ready,
                error: Some(error.to_string()),
            }
        }
    }
}

/// Awaitable command: a cold-start caller waits for the same refresh as
/// preload, so an early empty snapshot cannot become a permanent UI state.
pub async fn get_mayhem_tiers(backend: &Backend<'_>) -> Result<Value, String> {
    let state = backend.mayhem_tiers;
    let report = state.refresh_if_needed().await;
    if report.any_ready() {
        Ok(state.snapshot())
    } else {
        Err(report.error_message())
    }
}

/// Warm both pools at startup and notify already-mounted webviews. The command
/// above remains authoritative if this event is emitted before a listener is
/// registered.
pub async fn preload(backend: &Backend<'_>) {
    let report = backend.mayhem_tiers.refresh_if_needed().await;
    let error = (!report.any_ready()).then(|| report.error_message());
    let _ = backend.events.publish(
        EventName::MayhemTiers,
        json!({
            "ready": report.any_ready(),
            "cached": report.fully_cached(),
            "status": report.as_json(),
            "error": error,
        }),
    );
}

fn http() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| crate::http::external(Duration::from_secs(20)).expect("reqwest client"))
}

/// Fetch one mode and parse the current Svelte SSR cards. An empty parse is an
/// error, never a valid replacement for a previously cached pool.
async fn fetch_pool(url: &str) -> anyhow::Result<FetchedPool> {
    let mut response = http()
        .get(url)
        .send()
        .await
        .map_err(|error| anyhow::anyhow!("{url}: {error}"))?;
    let status = response.status();
    anyhow::ensure!(status.is_success(), "{url}: HTTP {status}");
    let expected = reqwest::Url::parse(url)?;
    anyhow::ensure!(
        response.url().host_str() == expected.host_str()
            && response.url().path().trim_end_matches('/') == expected.path(),
        "augment_source_context_mismatch"
    );
    const MAX_BODY: usize = 4_000_000;
    anyhow::ensure!(
        !response
            .content_length()
            .is_some_and(|n| n > MAX_BODY as u64),
        "augment_source_too_large"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(
            bytes.len().saturating_add(chunk.len()) <= MAX_BODY,
            "augment_source_too_large"
        );
        bytes.extend_from_slice(&chunk);
    }
    let html = String::from_utf8(bytes)?;
    let augments = parse_svelte_cards(&html);
    anyhow::ensure!(
        !augments.is_empty(),
        "{url}: keine Augment-Karten im Svelte-SSR gefunden"
    );
    Ok(FetchedPool {
        entries: augments,
        metadata: json!({
            "source":"blitz.gg", "sourceUrl":url, "sourcePatch":null, "region":null,
            "mode":if url == ARENA_URL { "arena" } else { "mayhem" },
            "modeVariant":null, "sourceVariant":null, "metadataSchema":2,
            "championId":null, "scope":"mode",
            "scale":["S","A","B","C","D"], "dataVersion":crate::augment_provider::fingerprint(&html),
            "evaluatedAtUnixSeconds":now_secs(), "ttlSeconds":TTL_SECS, "coverage":"published-subset"
        }),
    })
}

fn parse_svelte_cards(html: &str) -> Vec<Value> {
    let mut augments = crate::augment_tiers::parse_mode_tiers(html);
    augments.sort_by(|a, b| {
        tier_rank(a["tier"].as_str().unwrap_or(""))
            .cmp(&tier_rank(b["tier"].as_str().unwrap_or("")))
            .then_with(|| a["name"].as_str().cmp(&b["name"].as_str()))
    });
    augments
}

fn tier_rank(tier: &str) -> u8 {
    match tier {
        "S" => 0,
        "A" => 1,
        "B" => 2,
        "C" => 3,
        "D" => 4,
        _ => 9,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const SVELTE_FIXTURE: &str = r#"
      <nav><img src="/tier-icon/tier-s.svg"><h4 class="name">Ignore me</h4></nav>
      <div id="11" class="card-container augment svelte-a">
        <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/one.webp" alt="It's Critical" class="augment-img svelte-b">
        <img src="https://blitz-cdn-plain.blitz.gg/tier-icon/tier-s.svg" class="tier-icon">
        <h4 class="type-title name">It&#39;s Critical</h4>
      </div>
      <div class="augment card-container svelte-a" id="12">
        <img class="augment-img" src="https://blitz-cdn.blitz.gg/two.webp">
        <img src="https://blitz-cdn-plain.blitz.gg/tier-icon/tier-b.svg" class="tier-icon">
        <h4 class="name type-title">Bread &amp; Butter</h4>
      </div>
      <div class="augment card-container" id="13">
        <img class="augment-img" src="https://blitz-cdn.blitz.gg/no-tier.webp">
        <h4 class="name">No honest tier</h4>
      </div>
    "#;

    #[test]
    fn preserves_unrated_cards_without_borrowing_tiers() {
        let parsed = parse_svelte_cards(SVELTE_FIXTURE);
        assert_eq!(parsed.len(), 3);
        assert!(parsed[2]["tier"].is_null());
        assert!(parsed[0].get("winRate").is_none());
        assert!(parsed[0].get("pickRate").is_none());
        assert_eq!(parsed[0]["id"], 11);
        assert_eq!(parsed[0]["name"], "It's Critical");
        assert_eq!(parsed[0]["tier"], "S");
        assert_eq!(
            parsed[0]["icon"],
            "https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/one.webp"
        );
        assert_eq!(parsed[1]["name"], "Bread & Butter");
        assert_eq!(parsed[1]["tier"], "B");
    }

    #[test]
    fn both_pools_are_required_for_a_fresh_cache() {
        let state = MayhemTiers::default();
        let now = 50_000;
        *state.data.lock().unwrap() = json!({
            "updated": now,
            "aram": [{"name":"A"}],
            "metadata":{"aram":{"dataVersion":"v1","metadataSchema":2,"scope":"mode","sourceVariant":null,"modeVariant":null},
                        "arena":{"dataVersion":"v2","metadataSchema":2,"scope":"mode","sourceVariant":null,"modeVariant":null}},
            "arena": [],
        });
        assert!(!state.cached_fresh_at(now));
        state.data.lock().unwrap()["arena"] = json!([{"name":"B"}]);
        assert!(state.cached_fresh_at(now));
    }

    #[test]
    fn legacy_or_future_timestamp_cannot_make_unproven_data_fresh() {
        let mut data = json!({"updated":1000, "aram":[{"name":"Legacy", "tier":"S"}]});
        assert!(!pool_fresh_at(&data, "aram", 1001));
        data["metadata"] = json!({"aram":{"dataVersion":"html-v2","metadataSchema":2,"scope":"mode","sourceVariant":null,"modeVariant":null}});
        assert!(!pool_fresh_at(&data, "aram", 999));
        assert!(pool_fresh_at(&data, "aram", 1001));
    }
    #[test]
    fn failed_pool_refresh_preserves_stale_entries() {
        let now = 80_000;
        let mut data = json!({
            "updated": 1,
            "aramUpdated": 1,
            "arenaUpdated": 1,
            "aram": [{"id":1,"name":"Cached ARAM"}],
            "arena": [{"id":2,"name":"Cached Arena"}],
        });
        let status = merge_pool(
            &mut data,
            "arena",
            false,
            Some(Err(anyhow::anyhow!("provider unavailable"))),
            now,
        );
        assert!(status.ready);
        assert!(status.cached);
        assert!(status.stale);
        assert_eq!(status.error.as_deref(), Some("provider unavailable"));
        assert_eq!(data["arena"][0]["name"], "Cached Arena");
        assert_eq!(data["arenaUpdated"], 1);
    }

    #[tokio::test]
    async fn all_failed_refresh_updates_report_without_writing() {
        let path = std::env::temp_dir().join("lolcompanion-mayhem-all-failed.json");
        std::fs::write(&path, "unchanged cache bytes").unwrap();
        let state = MayhemTiers::default();
        *state.path.lock_recover() = Some(path.clone());
        let data = json!({
            "updated":1,"aramUpdated":1,"arenaUpdated":1,"metadata":{},
            "aram":[{"id":1}],"arena":[{"id":2}]
        });
        *state.data.lock_recover() = data.clone();
        let report = state
            .apply_refresh(
                data.clone(),
                Some(Err(anyhow::anyhow!("ARAM unavailable"))),
                Some(Err(anyhow::anyhow!("Arena unavailable"))),
                90_000,
            )
            .await;
        assert!(report.aram.stale && report.arena.stale);
        assert_eq!(report.aram.error.as_deref(), Some("ARAM unavailable"));
        assert_eq!(report.arena.error.as_deref(), Some("Arena unavailable"));
        assert_eq!(state.report.lock_recover().as_json(), report.as_json());
        assert_eq!(*state.data.lock_recover(), data);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "unchanged cache bytes"
        );

        let report = state
            .apply_refresh(
                data,
                Some(Ok(FetchedPool {
                    entries: vec![json!({"id":3})],
                    metadata: json!({"dataVersion":"fresh"}),
                })),
                Some(Err(anyhow::anyhow!("Arena unavailable"))),
                90_001,
            )
            .await;
        assert!(!report.aram.cached && report.arena.stale);
        let stored: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(stored["aram"][0]["id"], 3);
        assert_eq!(stored["aramUpdated"], 90_001);
        assert_eq!(stored["arenaUpdated"], 1);
        assert_eq!(stored["updated"], 90_001);
        let _ = std::fs::remove_file(path);
    }

    /// Quit can arrive while a refresh still waits to write its pools. The pools
    /// are in memory then, and `flush` is what gets them into the file.
    #[tokio::test]
    async fn flush_writes_pools_whose_refresh_never_reached_the_disk() {
        let path = std::env::temp_dir().join("lolcompanion-mayhem-flush.json");
        let _ = std::fs::remove_file(&path);
        let state = MayhemTiers::default();
        *state.path.lock_recover() = Some(path.clone());
        let busy_writer = Arc::clone(&state.write).lock_owned().await;
        let refreshed = state.apply_refresh(
            empty_cache(),
            Some(Ok(FetchedPool {
                entries: vec![json!({"id":3})],
                metadata: json!({"dataVersion":"fresh"}),
            })),
            Some(Err(anyhow::anyhow!("Arena unavailable"))),
            90_000,
        );
        // The refresh stores its pools, then waits behind the busy writer for good.
        assert!(tokio::time::timeout(Duration::from_millis(50), refreshed)
            .await
            .is_err());
        assert!(!path.exists());
        assert_eq!(state.data.lock_recover()["aram"][0]["id"], 3);
        drop(busy_writer);

        state.flush().await;
        let stored: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(stored["aram"][0]["id"], 3);
        assert!(!state.unsaved.load(Ordering::Acquire));
        let _ = std::fs::remove_file(&path);
    }

    static GATE_STARTED: AtomicBool = AtomicBool::new(false);
    static GATE_RELEASED: AtomicBool = AtomicBool::new(false);

    /// A write that has started and does not finish until the test lets it.
    fn gated_write(path: &Path, contents: &str) -> bool {
        GATE_STARTED.store(true, Ordering::Release);
        for _ in 0..1000 {
            if GATE_RELEASED.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        write_file(path, contents)
    }

    async fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
        for _ in 0..1000 {
            if condition() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("timed out waiting for {what}");
    }

    /// A write is already running on the blocking pool and its caller is gone
    /// (the future was dropped); a newer refresh then stores newer pools and
    /// queues behind it. After `flush` the file holds the newer pools: neither
    /// the running write nor the flag it started with may hide them.
    #[tokio::test]
    async fn a_detached_write_and_a_newer_refresh_leave_the_newer_pools_in_the_file() {
        let path = std::env::temp_dir().join("lolcompanion-mayhem-detached.json");
        let _ = std::fs::remove_file(&path);
        let state = MayhemTiers {
            write_file: gated_write,
            ..Default::default()
        };
        *state.path.lock_recover() = Some(path.clone());
        let state = Arc::new(state);
        let refresh = |id: i64, now: u64| {
            let state = Arc::clone(&state);
            tokio::spawn(async move {
                let pool = FetchedPool {
                    entries: vec![json!({ "id": id })],
                    metadata: json!({"dataVersion":"v"}),
                };
                state
                    .apply_refresh(
                        empty_cache(),
                        Some(Ok(pool)),
                        Some(Err(anyhow::anyhow!("Arena unavailable"))),
                        now,
                    )
                    .await
            })
        };

        let first = refresh(3, 90_000);
        wait_until("the first write to start", || {
            GATE_STARTED.load(Ordering::Acquire)
        })
        .await;
        first.abort();
        let second = refresh(4, 90_001);
        wait_until("the newer pools to be stored", || {
            state.data.lock_recover()["aram"][0]["id"] == 4
        })
        .await;
        assert!(!path.exists(), "the running write must still be stalled");

        let release = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            GATE_RELEASED.store(true, Ordering::Release);
        });
        state.flush().await;
        release.join().unwrap();
        second.await.unwrap();

        let stored: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(stored["aram"][0]["id"], 4);
        assert_eq!(stored["aramUpdated"], 90_001);
        assert!(!state.unsaved.load(Ordering::Acquire));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn successful_pool_refresh_does_not_touch_other_mode() {
        let now = 90_000;
        let mut data = json!({
            "updated": 1,
            "aramUpdated": 1,
            "arenaUpdated": 1,
            "aram": [{"id":1,"name":"Old ARAM"}],
            "arena": [{"id":2,"name":"Cached Arena"}],
        });
        let status = merge_pool(
            &mut data,
            "aram",
            false,
            Some(Ok(FetchedPool {
                entries: vec![json!({"id":3,"name":"Fresh ARAM"})],
                metadata: json!({"dataVersion":"new"}),
            })),
            now,
        );
        assert!(status.ready);
        assert!(!status.cached);
        assert!(!status.stale);
        assert_eq!(data["aram"][0]["name"], "Fresh ARAM");
        assert_eq!(data["aramUpdated"], now);
        assert_eq!(data["arena"][0]["name"], "Cached Arena");
        assert_eq!(data["arenaUpdated"], 1);
    }

    #[ignore = "hits live Blitz SSR pages; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn live_blitz_svelte_pages_produce_separate_pools() {
        let (aram, arena) =
            futures_util::future::join(fetch_pool(ARAM_URL), fetch_pool(ARENA_URL)).await;
        let aram = aram.expect("ARAM Mayhem SSR").entries;
        let arena = arena.expect("Arena SSR").entries;
        assert!(
            aram.len() > 50,
            "ARAM pool unexpectedly small: {}",
            aram.len()
        );
        assert!(
            arena.len() > 50,
            "Arena pool unexpectedly small: {}",
            arena.len()
        );
        let aram_ids: HashSet<i64> = aram
            .iter()
            .filter_map(|entry| entry["id"].as_i64())
            .collect();
        let arena_ids: HashSet<i64> = arena
            .iter()
            .filter_map(|entry| entry["id"].as_i64())
            .collect();
        assert_ne!(
            aram_ids, arena_ids,
            "ARAM and Arena must not share one copied pool"
        );
    }
}
