//! Disk cache for CDN images.
//!
//! A URL is fetched only when its host is on the allowlist and the scheme is
//! `https`. The allowlist mirrors the `img-src` hosts of the app shell's
//! Content-Security-Policy (the desktop index page in `companion-app`); the
//! two lists are kept in step by hand, and this gate is the one that decides
//! whether a fetch happens at all. The cache file is `cache/img/<sha256(url)>`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::Context;
use base64::Engine;
use sha2::{Digest, Sha256};

use crate::fetch::{self, Fetch};

/// Hosts the CSP allows as image sources, plus the CommunityDragon CDN the
/// collection assets use. Compared against the URL host, lowercase, no port.
const ALLOWED_HOSTS: &[&str] = &[
    "ddragon.leagueoflegends.com",
    "raw.communitydragon.org",
    "blitz-cdn.blitz.gg",
    "blitz-cdn-plain.blitz.gg",
    "cdn.communitydragon.org",
];

/// Bytes of `url`, from the disk cache when the file exists, otherwise from
/// the network. A refused URL is not requested.
pub async fn get<F: Fetch>(fetch: &F, cache_dir: &Path, url: &str) -> anyhow::Result<Vec<u8>> {
    let parsed = reqwest::Url::parse(url).context("Bild-URL ungültig")?;
    if parsed.scheme() != "https" {
        anyhow::bail!("Bild-URL nicht erlaubt");
    }
    let host = parsed.host_str().unwrap_or("");
    if !ALLOWED_HOSTS.contains(&host) {
        anyhow::bail!("Bild-URL nicht erlaubt");
    }
    // A URL with userinfo or a non-default port is not the host the allowlist
    // names, even when the host string matches.
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.port().is_some() {
        anyhow::bail!("Bild-URL nicht erlaubt");
    }

    // The cache read and the store run on the blocking pool: `get` is polled on
    // a runtime worker for the overlay and on the UI thread for the window, and
    // file I/O in the profile directory can stall (antivirus, slow disks).
    let path = cache_path(cache_dir, url);
    let cached = {
        let path = path.clone();
        tokio::task::spawn_blocking(move || read_cached(&path))
    };
    if let Ok(Some(bytes)) = cached.await {
        return Ok(bytes);
    }
    let bytes = fetch::get_with_retry(fetch, url, fetch::MAX_ATTEMPTS, tokio::time::sleep).await?;
    // The cache is only an optimization: the fetched bytes are the result, so
    // a failed write (full or read-only cache directory, a temp file held by
    // antivirus software) must not fail the call. It is awaited, so the file
    // is in place when the call returns, as it was with the inline write.
    let stored = bytes.clone();
    let _ = tokio::task::spawn_blocking(move || store(&path, &stored)).await;
    // The scan reads the metadata of every cached file, so it runs on the
    // blocking pool and only on every `PRUNE_EVERY`th store, starting with the
    // first one of the process: a session that stores anything prunes once.
    if STORES
        .fetch_add(1, Ordering::Relaxed)
        .is_multiple_of(PRUNE_EVERY)
    {
        let cache_dir = cache_dir.to_owned();
        tokio::task::spawn_blocking(move || prune_image_cache(&cache_dir));
    }
    Ok(bytes)
}

/// Largest cache file read back. Icons and splash art are well under a MB;
/// a larger file at a cache name is not something this cache wrote whole, so
/// it is not read into memory and the URL is fetched (and stored) again.
const MAX_CACHED_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

/// The cached bytes at `path`, or `None` when the file is missing, unreadable
/// or larger than [`MAX_CACHED_IMAGE_BYTES`]. Blocking.
fn read_cached(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_CACHED_IMAGE_BYTES {
        return None;
    }
    // The length check above can race a writer; the bounded read cannot.
    let mut bytes = Vec::new();
    file.take(MAX_CACHED_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_CACHED_IMAGE_BYTES).then_some(bytes)
}

/// Stores this process made, for the pruning cadence.
static STORES: AtomicUsize = AtomicUsize::new(0);

/// Stores between two scans of `cache/img`. The folder can outgrow the cap by
/// this many files at most before the next scan trims it.
const PRUNE_EVERY: usize = 32;

/// Puts `bytes` at `path` through a temp file of its own, so a reader never sees
/// half an image. The app and the overlay can miss the same icon at once: a
/// shared temp name would let one writer rename the other's file away. Losing
/// the rename to another writer is no failure, the URL names immutable bytes.
fn store(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = temp_path(path);
    if let Err(error) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error.into());
    }
    if let Err(error) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        if !path.is_file() {
            return Err(error.into());
        }
    }
    Ok(())
}

/// A temp name no other store uses: unique per process and per store.
fn temp_path(path: &Path) -> PathBuf {
    let store = TEMP_NAMES.fetch_add(1, Ordering::Relaxed);
    path.with_extension(format!("{}-{store}.tmp", std::process::id()))
}

/// Temp files this process created, so no two stores share one.
static TEMP_NAMES: AtomicUsize = AtomicUsize::new(0);

/// Files kept in `cache/img` before the oldest are dropped. The URLs are
/// immutable keys, so every patch and locale adds files and nothing ever
/// removed them; the cap keeps the folder bounded. Best effort: a failed scan
/// only costs a re-download later.
const IMG_CACHE_MAX_FILES: usize = 512;

/// Drops the oldest quarter of `cache/img` once the cap is exceeded.
fn prune_image_cache(cache_dir: &Path) {
    let root = cache_dir.join("cache").join("img");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file() {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, path))
        })
        .collect();
    if files.len() <= IMG_CACHE_MAX_FILES {
        return;
    }
    files.sort_by_key(|entry| entry.0);
    let drop_count = files.len() - (IMG_CACHE_MAX_FILES * 3 / 4);
    for (_, path) in files.into_iter().take(drop_count) {
        let _ = std::fs::remove_file(path);
    }
}

/// `cache/img/<sha256(url)>`, hex. The URL is the cache key, not a path, so a
/// `../` in the URL cannot escape the cache directory.
fn cache_path(cache_dir: &Path, url: &str) -> PathBuf {
    let name = format!("{:x}", Sha256::digest(url.as_bytes()));
    cache_dir.join("cache").join("img").join(name)
}

/// Standard base64, no line wraps. The command returns this, not a data URI.
pub(crate) fn encode_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::FetchError;
    use std::sync::{Arc, Barrier};

    const URL: &str = "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/1053.png";

    /// Holds every request until all callers are inside one, so they all miss
    /// the cache and then store the same icon at the same moment.
    struct Together(Arc<Barrier>);

    impl Fetch for Together {
        async fn get(&self, _url: &str) -> Result<Vec<u8>, FetchError> {
            self.0.wait();
            Ok(b"png".to_vec())
        }
    }

    /// The app and the overlay can miss the same icon at once. Every caller gets
    /// the bytes it downloaded, one file holds them, and no temp file is left.
    #[test]
    fn concurrent_misses_of_one_icon_all_get_the_bytes() {
        const CALLERS: usize = 4;
        let dir = tempfile::tempdir().unwrap();
        let barrier = Arc::new(Barrier::new(CALLERS));
        let callers: Vec<_> = (0..CALLERS)
            .map(|_| {
                let dir = dir.path().to_owned();
                let fetch = Together(Arc::clone(&barrier));
                std::thread::spawn(move || {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_time()
                        .build()
                        .unwrap()
                        .block_on(get(&fetch, &dir, URL))
                        .map_err(|error| error.to_string())
                })
            })
            .collect();
        for caller in callers {
            assert_eq!(caller.join().unwrap(), Ok(b"png".to_vec()));
        }
        let files: Vec<PathBuf> = std::fs::read_dir(dir.path().join("cache").join("img"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        let expected_name = format!("{:x}", Sha256::digest(URL.as_bytes()));
        assert_eq!(
            files,
            vec![dir.path().join("cache").join("img").join(expected_name)]
        );
        assert_eq!(std::fs::read(&files[0]).unwrap(), b"png");
    }

    struct StaticFetch;

    impl Fetch for StaticFetch {
        async fn get(&self, _url: &str) -> Result<Vec<u8>, FetchError> {
            Ok(b"png".to_vec())
        }
    }

    /// The bytes were fetched successfully; a cache directory that cannot be
    /// written (here: a regular file standing where the directory belongs)
    /// must not turn that success into a failed icon request.
    #[test]
    fn a_failed_cache_write_does_not_fail_the_fetch() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not-a-dir");
        std::fs::write(&file, b"x").unwrap();
        let bytes = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(get(&StaticFetch, &file, URL))
            .expect("fetched bytes survive a failed cache write");
        assert_eq!(bytes, b"png");
    }

    /// A file at a cache name that is larger than any icon is not read back:
    /// the URL is fetched again and the cache file replaced.
    #[test]
    fn an_oversized_cache_file_is_fetched_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = cache_path(dir.path(), URL);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_CACHED_IMAGE_BYTES + 1).unwrap();
        drop(file);
        assert_eq!(read_cached(&path), None);
        let bytes = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(get(&StaticFetch, dir.path(), URL))
            .unwrap();
        assert_eq!(bytes, b"png");
        assert_eq!(read_cached(&path), Some(b"png".to_vec()));
    }
}
