//! Disk cache for CDN images.
//!
//! A URL is fetched only when its host is on the allowlist and the scheme is
//! `https`. The allowlist is the CSP `img-src` hosts from
//! the Tauri config (bundle identifier) plus `cdn.communitydragon.org`, which the CSP
//! keeps out of `img-src` on purpose (`get_collection_asset` is the SSRF gate
//! for that host). The cache file is `cache/img/<sha256(url)>`.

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

    let path = cache_path(cache_dir, url);
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let bytes = fetch::get_with_retry(fetch, url, fetch::MAX_ATTEMPTS, tokio::time::sleep).await?;
    store(&path, &bytes)?;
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
pub fn cache_path(cache_dir: &Path, url: &str) -> PathBuf {
    let digest = Sha256::digest(url.as_bytes());
    let name = hex_encode(&digest);
    cache_dir.join("cache").join("img").join(name)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xf) as usize] as char);
    }
    out
}

/// Standard base64, no line wraps. The command returns this, not a data URI.
pub fn encode_base64(bytes: &[u8]) -> String {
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
        assert_eq!(files, vec![cache_path(dir.path(), URL)]);
        assert_eq!(std::fs::read(&files[0]).unwrap(), b"png");
    }
}
