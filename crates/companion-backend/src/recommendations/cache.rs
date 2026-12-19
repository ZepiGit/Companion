//! Disk-backed response cache shared by all provider adapters.

use crate::lock_ext::LockExt;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Cache for provider responses. They barely change within a patch. The cache is
/// persisted to disk with epoch-based TTLs instead of process-local Instants, so
/// recommendations survive an app restart within the TTL and are not refetched.
///
/// The shared state sits behind `Arc`s because the disk write runs as a job on a
/// blocking thread that outlives the call that queued it.
pub struct RecCache {
    pub(super) map: Arc<Mutex<HashMap<String, (u64, Value)>>>,
    path: Mutex<Option<PathBuf>>,
    /// Time of the last successful disk write. Gates coalescing in `persist`.
    last_persist: Arc<Mutex<Option<Instant>>>,
    /// Set when a write was skipped because of the persist interval, or failed.
    /// The next cache access writes it, even without another cache_put.
    /// Otherwise the last state could never reach disk.
    dirty: Arc<AtomicBool>,
    /// A write job is queued or running. At most one exists, so writes cannot
    /// overtake each other and truncate a newer file.
    writing: Arc<AtomicBool>,
    /// The blocking-pool task of the queued write, so `flush` can wait for it.
    in_flight: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Puts a serialized snapshot on the disk. A field so tests can hold a write
    /// that is already running.
    write_snapshot: fn(&Path, &str) -> bool,
    /// The persisted file, still unread until the first demand.
    cold: Arc<ColdLoad>,
}

type Entries = HashMap<String, (u64, Value)>;

/// The persisted cache file, read once on the first demand instead of at app
/// start. A cache nobody asks for (no recommendation view open, nothing fetched)
/// never touches the disk, neither to read nor to write.
#[derive(Default)]
struct ColdLoad {
    /// Fast path: false once the file has been merged, so later accesses skip the
    /// lock below.
    armed: AtomicBool,
    path: Mutex<Option<PathBuf>>,
}

impl ColdLoad {
    fn arm(&self, path: PathBuf) {
        let mut pending = self.path.lock_recover();
        *pending = Some(path);
        self.armed.store(true, Ordering::Release);
    }

    /// Merges the persisted entries into `map` the first time it is called after
    /// `arm`. A caller that arrives while another one reads waits on the lock and
    /// then sees the merged map, so nobody works on a half-loaded cache.
    ///
    /// Entries already in memory win: a fetch that landed before the first read
    /// must not be replaced by an older persisted copy. Entries are kept up to
    /// MAX_TTL_SECS; `cache_get` still applies each caller's own TTL, so a restart
    /// does not resurrect entries that are already stale.
    fn merge_into(&self, map: &Mutex<Entries>) {
        if !self.armed.load(Ordering::Acquire) {
            return;
        }
        let mut pending = self.path.lock_recover();
        if let Some(path) = pending.take() {
            let loaded = read_capped(&path).and_then(|s| serde_json::from_str::<Entries>(&s).ok());
            if let Some(loaded) = loaded {
                let now = now_secs();
                let mut map = map.lock_recover();
                for (k, (t, v)) in loaded {
                    if now.saturating_sub(t) < MAX_TTL_SECS {
                        map.entry(k).or_insert((t, v));
                    }
                }
            }
        }
        // Cleared last, while the lock is still held: a concurrent caller on the
        // fast path must not see "loaded" before the entries are in the map.
        self.armed.store(false, Ordering::Release);
    }
}

/// Largest persisted cache file that is read back. A day of provider
/// responses stays far below it; a larger file is skipped like an unreadable
/// one (the cache starts empty and the next write replaces it), so a file
/// that grew or was replaced out of bounds is not read and parsed whole.
const MAX_PERSISTED_BYTES: u64 = 64 * 1024 * 1024;

/// The persisted file as text, `None` when it is missing, unreadable or larger
/// than [`MAX_PERSISTED_BYTES`]. The size is checked before the read. Blocking.
fn read_capped(path: &Path) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_PERSISTED_BYTES {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_PERSISTED_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= MAX_PERSISTED_BYTES).then_some(text)
}

impl Default for RecCache {
    fn default() -> Self {
        Self {
            cold: Arc::default(),
            map: Arc::default(),
            path: Mutex::default(),
            last_persist: Arc::default(),
            dirty: Arc::default(),
            writing: Arc::default(),
            in_flight: Mutex::default(),
            write_snapshot: write_atomic,
        }
    }
}

/// Atomic: a crash mid-write leaves the old file instead of half a JSON document,
/// which `init_persistence` would have to discard silently.
fn write_atomic(path: &Path, snapshot: &str) -> bool {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, snapshot).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

pub(super) const TTL_SECS: u64 = 3600;

/// Longest TTL of any entry. It is also the retention limit when the persisted
/// cache is loaded, so entries older than any caller's freshness window are
/// dropped instead of accumulating. Freshness is decided per caller by
/// `cache_get`.
const MAX_TTL_SECS: u64 = 24 * 3600;

/// Minimum time between two disk writes of the RecCache. A backfill sync creates
/// dozens of keys per second. Without this gate, every cache_put would rewrite the
/// whole cache file.
const PERSIST_MIN_INTERVAL: Duration = Duration::from_secs(30);

/// Write attempts `flush` makes for state that keeps failing to reach the disk.
const FLUSH_ATTEMPTS: usize = 3;

/// Epoch seconds for TTL calculations. Shared across the crate so mayhem.rs does
/// not keep a second copy of the time base that could drift.
pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl RecCache {
    /// Call at app start. Only registers the path: the file is read on the first
    /// cache access (expired entries dropped, see `ColdLoad::merge_into`) and the
    /// path is used for later writes. A cache that is never used costs no I/O.
    pub fn init_persistence(&self, path: PathBuf) {
        self.cold.arm(path.clone());
        *self.path.lock_recover() = Some(path);
    }

    /// Reads the persisted file if that has not happened yet. Every read of the
    /// map goes through here first, so a cold cache never answers "missing" for an
    /// entry that sits on disk.
    fn ensure_loaded(&self) {
        self.cold.merge_into(&self.map);
    }

    /// [`ensure_loaded`](Self::ensure_loaded) on the blocking pool. The async
    /// command entry points call it before the synchronous accessors: the first
    /// access reads and parses the whole file, and on the UI thread (window
    /// commands) or a runtime worker that must not run inline. Afterwards the
    /// accessors' own `ensure_loaded` takes the fast path. If the task does not
    /// run (runtime shutdown), the synchronous path still loads the file, so a
    /// cold cache never answers "missing" for an entry on disk.
    pub(crate) async fn ensure_loaded_async(&self) {
        if !self.cold.armed.load(Ordering::Acquire) {
            return;
        }
        let (cold, map) = (Arc::clone(&self.cold), Arc::clone(&self.map));
        let _ = tokio::task::spawn_blocking(move || cold.merge_into(&map)).await;
    }

    fn persist(&self) {
        self.persist_with(false);
    }

    /// `force` skips the interval gate. Only `flush` uses it: at exit there is no
    /// later access that could write what the gate held back.
    fn persist_with(&self, force: bool) {
        let Some(path) = self.path.lock_recover().clone() else {
            return;
        };
        // Check the interval gate before queueing. Writes closer together than
        // PERSIST_MIN_INTERVAL are skipped and marked dirty. The next cache access
        // flushes them (maybe_flush), so the last state reaches disk even without
        // another cache_put. Freshness and stale contracts are unchanged.
        {
            let last = self.last_persist.lock_recover();
            if !force && last.is_some_and(|at| at.elapsed() < PERSIST_MIN_INTERVAL) {
                self.dirty.store(true, Ordering::Release);
                return;
            }
        }
        // A put that lands while a write is queued or running is marked dirty and
        // flushed by a later access, like one skipped by the interval.
        if self.writing.swap(true, Ordering::AcqRel) {
            self.dirty.store(true, Ordering::Release);
            return;
        }
        let job = PersistJob {
            map: Arc::clone(&self.map),
            last_persist: Arc::clone(&self.last_persist),
            dirty: Arc::clone(&self.dirty),
            writing: Arc::clone(&self.writing),
            path,
            write_snapshot: self.write_snapshot,
            cold: Arc::clone(&self.cold),
        };
        // On an async worker the write must not stall the runtime, so it goes to
        // the blocking pool. Without a runtime there is no worker to protect.
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                *self.in_flight.lock_recover() = Some(runtime.spawn_blocking(move || job.run()));
            }
            Err(_) => job.run(),
        }
    }

    /// Waits until the queued write has reached the disk and writes anything newer
    /// that is still pending (held back by the interval gate, or failed), through
    /// the same single-writer path. Call it before the process exits: the process
    /// does not wait for the blocking pool. The wait itself is async, so it does
    /// not block a worker. It is not bounded here; the caller bounds it.
    pub async fn flush(&self) {
        // A write that fails stays dirty, so the retries are limited.
        for _ in 0..FLUSH_ATTEMPTS {
            self.wait_for_job().await;
            if !self.dirty.load(Ordering::Acquire) {
                return;
            }
            self.persist_with(true);
        }
        self.wait_for_job().await;
    }

    async fn wait_for_job(&self) {
        let queued = self.in_flight.lock_recover().take();
        if let Some(queued) = queued {
            let _ = queued.await;
        }
        // Another flush may have taken the handle; the flag covers that case.
        while self.writing.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    /// Flushes a write that the interval gate skipped. The next cache access
    /// calls persist again, and the gate decides whether that write happens.
    fn maybe_flush(&self) {
        if self.dirty.load(Ordering::Acquire) {
            self.persist();
        }
    }

    /// Test hook for callers outside this module: stores `key` and queues the
    /// write, which then waits behind a thread that holds the map for `hold`.
    /// Returns once the write is queued but not written; join the thread last.
    #[cfg(test)]
    pub(crate) fn queue_write_behind_a_busy_map(
        &self,
        key: &str,
        value: Value,
        hold: Duration,
    ) -> std::thread::JoinHandle<()> {
        self.map
            .lock_recover()
            .insert(key.into(), (now_secs(), value));
        let map = Arc::clone(&self.map);
        let (held, locked) = std::sync::mpsc::channel();
        let busy = std::thread::spawn(move || {
            let _map = map.lock_recover();
            let _ = held.send(());
            std::thread::sleep(hold);
        });
        locked.recv().unwrap();
        self.persist();
        busy
    }
}

/// One disk write of the cache. It owns clones of the shared state, so it can run
/// on a blocking thread without borrowing the `RecCache`.
struct PersistJob {
    map: Arc<Mutex<HashMap<String, (u64, Value)>>>,
    last_persist: Arc<Mutex<Option<Instant>>>,
    dirty: Arc<AtomicBool>,
    writing: Arc<AtomicBool>,
    path: PathBuf,
    write_snapshot: fn(&Path, &str) -> bool,
    cold: Arc<ColdLoad>,
}

impl PersistJob {
    fn run(&self) {
        // A put can reach this point before anyone read the file. Merge it first,
        // otherwise the snapshot below would overwrite the persisted entries with
        // only what is in memory. This also keeps the read off the caller.
        self.cold.merge_into(&self.map);
        // Hold the map lock only while serializing, not during the disk write. The
        // I/O would otherwise block every other cache access. Drop expired entries
        // here so the file does not keep growing with dead keys.
        let snapshot = {
            let mut map = self.map.lock_recover();
            let now = now_secs();
            map.retain(|_, (t, _)| now.saturating_sub(*t) < MAX_TTL_SECS);
            // Cleared under the lock the puts insert under: everything marked dirty
            // from here on is newer than this snapshot.
            self.dirty.store(false, Ordering::Release);
            serde_json::to_string(&*map)
        };
        let written = snapshot.is_ok_and(|s| (self.write_snapshot)(&self.path, &s));
        if written {
            // Set the gate time only after a successful write. A failed write does
            // not consume the interval, so the next access retries immediately.
            *self.last_persist.lock_recover() = Some(Instant::now());
        } else {
            // Unchanged resolved puts only flush when dirty, so a failed write must
            // stay pending for the next access to retry it.
            self.dirty.store(true, Ordering::Release);
        }
    }
}

impl Drop for PersistJob {
    /// Also runs when the blocking pool drops a job it never started, so a
    /// shut-down runtime cannot leave the cache unable to write again.
    fn drop(&mut self) {
        self.writing.store(false, Ordering::Release);
    }
}

pub(super) fn cache_get(cache: &RecCache, key: &str) -> Option<Value> {
    cache_get_ttl(cache, key, TTL_SECS)
}

/// Reads the cache with the freshness each caller asks for; the TTL is capped
/// at MAX_TTL_SECS either way.
pub(super) fn cache_get_ttl(cache: &RecCache, key: &str, ttl_secs: u64) -> Option<Value> {
    cache.ensure_loaded();
    cache.maybe_flush();
    let map = cache.map.lock_recover();
    map.get(key)
        .filter(|(t, _)| now_secs().saturating_sub(*t) < ttl_secs.min(MAX_TTL_SECS))
        .map(|(_, v)| v.clone())
}

pub(super) fn cache_get_stale(cache: &RecCache, key: &str) -> Option<Value> {
    cache.ensure_loaded();
    cache.maybe_flush();
    let map = cache.map.lock_recover();
    map.get(key).map(|(_, v)| v.clone())
}

/// The stale entry under `key`, marked `"stale": true`. The mark only lands
/// on a JSON object; a non-object entry comes back unmarked, exactly as the
/// inline insert in the providers behaved.
pub(super) fn cache_get_stale_marked(cache: &RecCache, key: &str) -> Option<Value> {
    let mut stale = cache_get_stale(cache, key)?;
    if let Some(obj) = stale.as_object_mut() {
        obj.insert("stale".into(), Value::Bool(true));
    }
    Some(stale)
}

pub(crate) fn cache_put(cache: &RecCache, key: String, v: Value) {
    cache.map.lock_recover().insert(key, (now_secs(), v));
    cache.persist();
}

fn resolved_update_is_redundant(previous: &Value, next: &Value) -> bool {
    let timestamp = |key: &str| matches!(key, "resolvedAt" | "fetchedAt" | "observedAt");
    match (previous, next) {
        (Value::Object(previous), Value::Object(next)) => {
            previous.iter().all(|(key, previous)| {
                next.get(key).is_some_and(|next| {
                    if timestamp(key) {
                        // A decreasing timestamp is not redundant.
                        match (previous.as_u64(), next.as_u64()) {
                            (Some(previous), Some(next)) => next >= previous,
                            _ => previous == next,
                        }
                    } else {
                        resolved_update_is_redundant(previous, next)
                    }
                })
            }) && next
                .keys()
                .all(|key| timestamp(key) || previous.contains_key(key))
        }
        (Value::Array(previous), Value::Array(next)) => {
            previous.len() == next.len()
                && previous
                    .iter()
                    .zip(next)
                    .all(|(a, b)| resolved_update_is_redundant(a, b))
        }
        _ => previous == next,
    }
}

pub(super) fn cache_put_resolved(cache: &RecCache, key: String, value: Value) {
    // The redundancy check compares against the persisted entry, so it has to be
    // in the map first.
    cache.ensure_loaded();
    let changed = {
        let mut map = cache.map.lock_recover();
        let unchanged = map
            .get(&key)
            .is_some_and(|(_, previous)| resolved_update_is_redundant(previous, &value));
        // Timestamp-only updates need no new write; pending writes may still flush.
        map.insert(key, (now_secs(), value));
        !unchanged
    };
    if changed {
        cache.persist();
    } else {
        cache.maybe_flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock_ext::LockExt;
    use crate::recommendations::test_support::wait_until;
    use crate::recommendations::*;
    use serde_json::{json, Value};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// A put skipped by the persist interval reaches disk on the next read, even
    /// without another put. The coalescing test does not cover this path.
    #[test]
    fn cache_put_persistence_flushes_dirty_on_next_read() {
        let path = std::env::temp_dir().join("lolcompanion-recache-dirty-flush.json");
        let _ = std::fs::remove_file(&path);
        let cache = RecCache::default();
        cache.init_persistence(path.clone());

        cache_put(&cache, "key1".into(), json!({ "a": 1 })); // writes
        cache_put(&cache, "key2".into(), json!({ "b": 2 })); // gated, marked dirty
        assert!(
            !std::fs::read_to_string(&path).unwrap().contains("key2"),
            "innerhalb des Intervalls darf key2 noch nicht auf Disk sein"
        );
        // Let the interval pass without another put.
        *cache.last_persist.lock_recover() =
            Some(Instant::now() - PERSIST_MIN_INTERVAL - Duration::from_secs(1));
        // A read-only access triggers the deferred flush.
        assert_eq!(cache_get(&cache, "key2"), Some(json!({ "b": 2 })));
        let final_map: HashMap<String, (u64, Value)> =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(final_map.contains_key("key1"));
        assert!(final_map.contains_key("key2"));
        let _ = std::fs::remove_file(&path);
    }

    /// The async entry points load the persisted file on the blocking pool; the
    /// synchronous accessors then find it merged. A file above the size cap is
    /// skipped like an unreadable one.
    #[tokio::test]
    async fn ensure_loaded_async_merges_the_file_and_skips_an_oversized_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rec_cache.json");
        let entries: Entries = HashMap::from([("k".to_string(), (now_secs(), json!({ "a": 1 })))]);
        std::fs::write(&path, serde_json::to_string(&entries).unwrap()).unwrap();
        let cache = RecCache::default();
        cache.init_persistence(path.clone());
        cache.ensure_loaded_async().await;
        assert!(!cache.cold.armed.load(Ordering::Acquire));
        assert_eq!(
            cache.map.lock_recover().get("k").map(|(_, v)| v.clone()),
            Some(json!({ "a": 1 }))
        );

        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_PERSISTED_BYTES + 1).unwrap();
        drop(file);
        assert_eq!(read_capped(&path), None);
        let cache = RecCache::default();
        cache.init_persistence(path);
        cache.ensure_loaded_async().await;
        assert!(cache.map.lock_recover().is_empty());
    }

    /// A failed write stays pending, so an unchanged resolved put or the next read
    /// retries it once the disk is writable again.
    #[test]
    fn failed_persist_stays_dirty_until_a_later_access_writes_it() {
        let dir = std::env::temp_dir().join("lolcompanion-recache-failed-write");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("rec_cache.json");
        let cache = RecCache::default();
        cache.init_persistence(path.clone());
        let value = json!({ "builds": [1], "resolvedAt": 10 });

        cache_put_resolved(&cache, "k".into(), value.clone()); // directory missing: write fails
        assert!(cache.dirty.load(Ordering::Acquire));
        assert!(!path.exists());

        std::fs::create_dir_all(&dir).unwrap();
        cache_put_resolved(&cache, "k".into(), value); // unchanged payload, still retries
        assert!(!cache.dirty.load(Ordering::Acquire));
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"k\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two puts within the 30 s persist interval cause one disk write. After the
    /// gate is reset, writes resume.
    #[test]
    fn cache_put_persistence_coalesces() {
        let path = std::env::temp_dir().join("lolcompanion-recache-coalesce.json");
        let _ = std::fs::remove_file(&path);
        let cache = RecCache::default();
        cache.init_persistence(path.clone());

        cache_put(&cache, "key1".into(), json!({ "a": 1 }));
        let first_meta = std::fs::metadata(&path).expect("erster Put schreibt die Datei");
        let after_first: HashMap<String, (u64, Value)> =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(after_first.contains_key("key1"));

        // The second put falls inside the interval, so nothing is written: the
        // mtime is unchanged and key2 is only in memory.
        cache_put(&cache, "key2".into(), json!({ "b": 2 }));
        let second_meta = std::fs::metadata(&path).unwrap();
        assert_eq!(
            first_meta.modified().unwrap(),
            second_meta.modified().unwrap(),
            "zweiter Put innerhalb des Intervalls darf nicht schreiben"
        );
        let after_second = std::fs::read_to_string(&path).unwrap();
        assert!(!after_second.contains("key2"));

        // Open the gate explicitly (the field is visible to the module). The next
        // put writes again, and the file holds both keys.
        *cache.last_persist.lock_recover() = None;
        cache_put(&cache, "key3".into(), json!({ "c": 3 }));
        let final_map: HashMap<String, (u64, Value)> =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(final_map.contains_key("key1"));
        assert!(final_map.contains_key("key2"));
        assert!(final_map.contains_key("key3"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn resolved_cache_skips_timestamp_only_writes_and_flushes_current_memory() {
        let path = std::env::temp_dir().join("lolcompanion-recache-resolved.json");
        let _ = std::fs::remove_file(&path);
        let cache = RecCache::default();
        cache.init_persistence(path.clone());
        let now = now_secs();
        let requested =
            json!({"championId":1,"queue":"ARAM","position":"ARAM","tier":"all","region":"EUW"});
        let mut value = json!({
            "championId":1,"context":{"championId":1,"mode":"ARAM","queue":"ARAM","tier":"all","region":"KR"},
            "requestedContext":requested,"resolvedAt":now - 301,"fetchedAt":now - 180,
            "provenance":{"core":{"fetchedAt":now - 180}},"core":[{"ids":[1]}]
        });
        cache_put_resolved(&cache, "resolved".into(), value.clone());
        let disk_before = std::fs::read(&path).unwrap();
        assert!(auto_cached(&cache, "resolved", &requested, CandidateKind::Build).is_none());
        cache.map.lock_recover().get_mut("resolved").unwrap().0 = now - 500;

        value["resolvedAt"] = json!(now);
        cache_put_resolved(&cache, "resolved".into(), value.clone());
        assert!(!cache.dirty.load(Ordering::Acquire));
        assert_eq!(std::fs::read(&path).unwrap(), disk_before);
        assert!(cache.map.lock_recover()["resolved"].0 >= now);
        assert_eq!(
            auto_cached(&cache, "resolved", &requested, CandidateKind::Build),
            Some(value.clone())
        );

        let restarted = RecCache::default();
        restarted.init_persistence(path.clone());
        assert!(auto_cached(&restarted, "resolved", &requested, CandidateKind::Build).is_none());
        let persisted = cache_get(&restarted, "resolved").unwrap();
        assert_eq!(persisted["fetchedAt"], value["fetchedAt"]);
        assert_eq!(persisted["provenance"], value["provenance"]);
        assert!(candidate_fresh(&persisted));

        cache_put(&cache, "pending".into(), json!(true));
        assert!(cache.dirty.load(Ordering::Acquire));
        *cache.last_persist.lock_recover() = None;
        cache_put_resolved(&cache, "resolved".into(), value.clone());
        assert!(!cache.dirty.load(Ordering::Acquire));
        let flushed: HashMap<String, (u64, Value)> =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(flushed["resolved"].1, value);
        assert!(flushed.contains_key("pending"));

        value["provenance"]["core"]["fetchedAt"] = json!(now - 179);
        value["fetchedAt"] = json!(now - 179);
        value["diagnostics"] = json!([{"reason":"timeout","observedAt":now - 20}]);
        cache_put_resolved(&cache, "resolved".into(), value.clone());
        assert!(
            cache.dirty.load(Ordering::Acquire),
            "new diagnostic is a payload change"
        );
        *cache.last_persist.lock_recover() = None;
        cache.maybe_flush();
        value["fetchedAt"] = json!(now - 178);
        value["provenance"]["core"]["fetchedAt"] = json!(now - 178);
        value["diagnostics"][0]["observedAt"] = json!(now);
        cache_put_resolved(&cache, "resolved".into(), value.clone());
        assert!(!cache.dirty.load(Ordering::Acquire));
        assert_eq!(cache_get(&cache, "resolved"), Some(value.clone()));
        value["core"][0]["ids"] = json!([2]);
        cache_put_resolved(&cache, "resolved".into(), value.clone());
        assert!(
            cache.dirty.load(Ordering::Acquire),
            "changed payload must be persisted"
        );
        *cache.last_persist.lock_recover() = None;
        cache.maybe_flush();
        let flushed: HashMap<String, (u64, Value)> =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(flushed["resolved"].1, value);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn resolved_payload_comparison_preserves_content_and_order() {
        let payload = json!({"matchups":[{"championId":1,"fetchedAt":10},{"championId":2}]});
        let mut next = payload.clone();
        next["resolvedAt"] = json!(20);
        next["matchups"][0]["fetchedAt"] = json!(20);
        assert!(resolved_update_is_redundant(&payload, &next));
        assert!(!resolved_update_is_redundant(&next, &payload));
        next["matchups"][0]["fetchedAt"] = json!(9);
        assert!(!resolved_update_is_redundant(&payload, &next));
        next["matchups"][0]["fetchedAt"] = json!(20);
        next["stale"] = json!(true);
        assert!(!resolved_update_is_redundant(&payload, &next));
        assert!(!resolved_update_is_redundant(&next, &payload));
        next.as_object_mut().unwrap().remove("stale");
        next["matchups"].as_array_mut().unwrap().reverse();
        assert!(!resolved_update_is_redundant(&payload, &next));
        assert!(!resolved_update_is_redundant(&json!([]), &json!([1])));
    }

    #[test]
    fn stale_cache_returns_expired_data() {
        use crate::lock_ext::LockExt;
        let cache = RecCache::default();
        // Insert an entry timestamped 4000 seconds ago (TTL is 3600 s).
        let old_time = now_secs().saturating_sub(4000);
        let key = "rec:opgg:103:MID:emerald:EUW".to_string();
        cache.map.lock_recover().insert(
            key.clone(),
            (old_time, json!({ "provider": "op.gg", "championId": 103 })),
        );

        // cache_get ignores expired entries and returns None.
        assert!(cache_get(&cache, &key).is_none());

        // cache_get_stale still returns the expired entry.
        let stale = cache_get_stale(&cache, &key);
        assert!(stale.is_some());
        assert_eq!(stale.unwrap()["championId"], 103);
    }

    /// Calls `persist` from a plain thread that sits inside the test runtime, the
    /// way a cache access on an async worker does. Returns whether the call came
    /// back within two seconds. A call that waits for the disk write, or for the
    /// map lock the snapshot needs, does not.
    fn persist_returns_promptly(cache: &Arc<RecCache>) -> bool {
        let (done, returned) = std::sync::mpsc::channel();
        let cache = Arc::clone(cache);
        let runtime = tokio::runtime::Handle::current();
        std::thread::spawn(move || {
            let _enter = runtime.enter();
            cache.persist();
            let _ = done.send(());
        });
        returned.recv_timeout(Duration::from_secs(2)).is_ok()
    }

    /// The disk write runs on a blocking thread. A cache access on an async worker
    /// must not wait for the map lock the snapshot needs, let alone for the write.
    #[tokio::test]
    async fn persist_queues_the_write_instead_of_blocking_the_caller() {
        let path = std::env::temp_dir().join("lolcompanion-recache-queued.json");
        let _ = std::fs::remove_file(&path);
        let cache = Arc::new(RecCache::default());
        cache.init_persistence(path.clone());
        cache
            .map
            .lock_recover()
            .insert("k".into(), (now_secs(), json!(1)));

        let held = cache.map.lock_recover();
        let returned = persist_returns_promptly(&cache);
        drop(held);
        assert!(returned, "persist waited for the snapshot");

        wait_until("the queued write", || path.exists()).await;
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"k\""));
        let _ = std::fs::remove_file(&path);
    }

    /// A put that lands while a write is queued rides on that write: the entry is
    /// not lost, and the cache is not left marked dirty for it.
    #[tokio::test]
    async fn a_put_during_a_queued_write_rides_on_that_write() {
        let path = std::env::temp_dir().join("lolcompanion-recache-rides-along.json");
        let _ = std::fs::remove_file(&path);
        let cache = Arc::new(RecCache::default());
        cache.init_persistence(path.clone());

        {
            let mut held = cache.map.lock_recover();
            held.insert("first".into(), (now_secs(), json!(1)));
            assert!(persist_returns_promptly(&cache), "the write was not queued");
            held.insert("second".into(), (now_secs(), json!(2)));
            assert!(persist_returns_promptly(&cache), "the second put blocked");
        }

        wait_until("the queued write", || path.exists()).await;
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"first\"") && written.contains("\"second\""));
        assert!(
            !cache.dirty.load(Ordering::Acquire),
            "the snapshot already covered the second put"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// A write that fails on the blocking thread stays pending: it does not use up
    /// the interval, and a later access retries it once the disk is writable.
    #[tokio::test]
    async fn failed_background_write_stays_pending_until_a_later_access_retries() {
        let dir = std::env::temp_dir().join("lolcompanion-recache-failed-background-write");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("rec_cache.json");
        let cache = RecCache::default();
        cache.init_persistence(path.clone());

        cache_put(&cache, "k".into(), json!({ "a": 1 })); // directory missing: the write fails
        wait_until("the failed write to be recorded", || {
            cache.dirty.load(Ordering::Acquire)
        })
        .await;
        assert!(cache.last_persist.lock_recover().is_none());
        assert!(!path.exists());

        std::fs::create_dir_all(&dir).unwrap();
        wait_until("a later access to retry the write", || {
            let _ = cache_get(&cache, "k");
            path.exists()
        })
        .await;
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"k\""));
        assert!(!cache.dirty.load(Ordering::Acquire));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Quit does not wait for the blocking pool: a write that is queued when the
    /// caller has long returned must still be on disk once `flush` is done.
    #[tokio::test]
    async fn flush_waits_for_a_queued_write_so_a_reload_sees_it() {
        let path = std::env::temp_dir().join("lolcompanion-recache-flush-queued.json");
        let _ = std::fs::remove_file(&path);
        let cache = Arc::new(RecCache::default());
        cache.init_persistence(path.clone());
        cache
            .map
            .lock_recover()
            .insert("k".into(), (now_secs(), json!({ "a": 1 })));

        // Another thread holds the map, so the queued job cannot snapshot yet.
        let (held, locked) = std::sync::mpsc::channel();
        let blocker = {
            let cache = Arc::clone(&cache);
            std::thread::spawn(move || {
                let _map = cache.map.lock_recover();
                let _ = held.send(());
                std::thread::sleep(Duration::from_millis(150));
            })
        };
        locked.recv().unwrap();
        assert!(persist_returns_promptly(&cache), "the write was not queued");
        assert!(!path.exists(), "the queued write must still be pending");

        cache.flush().await;
        assert!(path.exists(), "flush returned before the queued write");
        blocker.join().unwrap();

        let reloaded = RecCache::default();
        reloaded.init_persistence(path.clone());
        assert_eq!(cache_get(&reloaded, "k"), Some(json!({ "a": 1 })));
        let _ = std::fs::remove_file(&path);
    }

    static STALL_STARTED: AtomicBool = AtomicBool::new(false);
    static STALL_RELEASED: AtomicBool = AtomicBool::new(false);

    /// A write that has started and does not finish until the test lets it.
    fn stalled_write(path: &Path, snapshot: &str) -> bool {
        STALL_STARTED.store(true, Ordering::Release);
        for _ in 0..1000 {
            if STALL_RELEASED.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        write_atomic(path, snapshot)
    }

    /// The write is already running on the blocking pool when a newer put arrives.
    /// `flush` waits for that write and then writes the newer state too, so the
    /// final file holds both.
    #[tokio::test]
    async fn flush_writes_the_put_that_arrived_during_a_running_write() {
        let path = std::env::temp_dir().join("lolcompanion-recache-flush-running.json");
        let _ = std::fs::remove_file(&path);
        let cache = RecCache {
            write_snapshot: stalled_write,
            ..Default::default()
        };
        cache.init_persistence(path.clone());

        cache_put(&cache, "first".into(), json!(1)); // the write starts and stalls
        wait_until("the write to start", || {
            STALL_STARTED.load(Ordering::Acquire)
        })
        .await;
        cache_put(&cache, "second".into(), json!(2)); // newer than the snapshot
        assert!(cache.dirty.load(Ordering::Acquire));
        assert!(!path.exists(), "the running write must still be stalled");

        let release = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            STALL_RELEASED.store(true, Ordering::Release);
        });
        cache.flush().await;
        release.join().unwrap();

        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"first\"") && written.contains("\"second\""));
        assert!(!cache.dirty.load(Ordering::Acquire));
        let _ = std::fs::remove_file(&path);
    }

    fn write_entries(path: &Path, entries: &[(&str, u64, Value)]) -> String {
        let map: HashMap<String, (u64, Value)> = entries
            .iter()
            .map(|(key, at, value)| ((*key).to_string(), (*at, value.clone())))
            .collect();
        let bytes = serde_json::to_string(&map).unwrap();
        std::fs::write(path, &bytes).unwrap();
        bytes
    }

    /// Disabled control: registering the path and quitting without a single cache
    /// access neither reads nor rewrites the file.
    #[tokio::test]
    async fn an_unused_persisted_cache_is_neither_read_nor_written() {
        let path = std::env::temp_dir().join("lolcompanion-recache-cold.json");
        let old = write_entries(&path, &[("old", now_secs(), json!(1))]);
        let cache = RecCache::default();
        cache.init_persistence(path.clone());
        cache.flush().await;
        assert!(cache.map.lock_recover().is_empty(), "init must not read");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), old);

        // Replaced after `init_persistence`: only a read at demand time sees it.
        write_entries(&path, &[("new", now_secs(), json!(2))]);
        assert_eq!(cache_get(&cache, "new"), Some(json!(2)));
        assert_eq!(cache_get(&cache, "old"), None);
        let _ = std::fs::remove_file(&path);
    }

    /// Positive control: the first demand finds the persisted entries, each caller
    /// still applies its own TTL, and entries past the retention limit are gone.
    #[test]
    fn the_first_demand_loads_persisted_entries_and_drops_expired_ones() {
        let path = std::env::temp_dir().join("lolcompanion-recache-first-demand.json");
        let now = now_secs();
        write_entries(
            &path,
            &[
                ("fresh", now, json!({ "a": 1 })),
                ("stale", now - TTL_SECS - 10, json!({ "b": 2 })),
                ("dead", now - MAX_TTL_SECS - 10, json!({ "c": 3 })),
            ],
        );
        let cache = RecCache::default();
        cache.init_persistence(path.clone());

        assert_eq!(cache_get(&cache, "fresh"), Some(json!({ "a": 1 })));
        assert_eq!(cache_get(&cache, "stale"), None);
        assert_eq!(cache_get_stale(&cache, "stale"), Some(json!({ "b": 2 })));
        assert_eq!(cache_get_stale(&cache, "dead"), None);
        let _ = std::fs::remove_file(&path);
    }

    /// A put that arrives before any read must not turn the persisted file into
    /// "only what is in memory": the write merges the file first.
    #[test]
    fn a_first_put_keeps_the_persisted_entries_in_the_file() {
        let path = std::env::temp_dir().join("lolcompanion-recache-put-first.json");
        write_entries(&path, &[("disk", now_secs(), json!(1))]);
        let cache = RecCache::default();
        cache.init_persistence(path.clone());

        cache_put(&cache, "mem".into(), json!(2));
        let written: HashMap<String, (u64, Value)> =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(written.contains_key("disk") && written.contains_key("mem"));
        assert_eq!(cache_get(&cache, "disk"), Some(json!(1)));
        let _ = std::fs::remove_file(&path);
    }

    /// The persisted copy is older than what was fetched since: memory wins when
    /// the file is merged.
    #[test]
    fn a_newer_in_memory_entry_beats_the_persisted_one() {
        let path = std::env::temp_dir().join("lolcompanion-recache-memory-wins.json");
        write_entries(&path, &[("k", now_secs() - 100, json!("disk"))]);
        let cache = RecCache::default();
        cache.init_persistence(path.clone());
        cache
            .map
            .lock_recover()
            .insert("k".into(), (now_secs(), json!("memory")));

        assert_eq!(cache_get(&cache, "k"), Some(json!("memory")));
        let _ = std::fs::remove_file(&path);
    }

    /// State the interval gate held back, or a failed write left dirty, is written
    /// by `flush` as well: after Quit there is no later access to do it.
    #[tokio::test]
    async fn flush_also_writes_state_the_interval_gate_held_back() {
        let path = std::env::temp_dir().join("lolcompanion-recache-flush-gated.json");
        let _ = std::fs::remove_file(&path);
        let cache = RecCache::default();
        cache.init_persistence(path.clone());

        cache_put(&cache, "first".into(), json!(1));
        cache.flush().await;
        cache_put(&cache, "second".into(), json!(2)); // inside the interval: only dirty
        assert!(cache.dirty.load(Ordering::Acquire));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("second"));

        cache.flush().await;
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"first\"") && written.contains("\"second\""));
        assert!(!cache.dirty.load(Ordering::Acquire));
        let _ = std::fs::remove_file(&path);
    }
}
