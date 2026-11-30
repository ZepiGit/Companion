//! Disk cache for CDN images.
//!
//! A URL is fetched only when its host is on the allowlist and the scheme is
//! `https`. The allowlist is the CSP `img-src` hosts from
//! the Tauri config (bundle identifier) plus `cdn.communitydragon.org`, which the CSP
//! keeps out of `img-src` on purpose (`get_collection_asset` is the SSRF gate
//! for that host). The cache file is `cache/img/<sha256(url)>`.

use std::path::{Path, PathBuf};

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
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &path)?;
    prune_image_cache(cache_dir);
    Ok(bytes)
}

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
