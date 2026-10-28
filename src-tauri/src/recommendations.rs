//! Build recommendations from external statistics providers, fetched live so
//! they match the current patch. Read-only, no Riot API key.
//!
//! Automatic resolver (no user-selected provider). The resolver queries the
//! sources in a sensible order and takes the first complete, fresh,
//! context-compatible result. If a source fails, the next one takes over: a
//! fresh fallback comes before an old stale cache entry. Each source's field
//! coverage is labeled honestly:
//!   opgg        lol-api-champion.op.gg — region and mode as requested
//!   blitz       data.v2.iesdev.com — builds without rank filter, roles per region
//!   deeplol     b2c-api-cdn.deeplol.gg — KR dataset (region:"KR"), lane "Middle"
//!   mobalytics  extwidget.mobalytics.gg widget GQL — global population (region:"GLOBAL"),
//!               exact tier build per rank enum, tier list only as LOW/HIGH aggregate
//!   lolalytics  lolalytics.com SSR — global population (region:"GLOBAL")
//! ProBuilds (probuildstats.com) stays a separate pro population.
//!
//! u.gg and leagueofgraphs.com block non-browser clients through Cloudflare, so
//! they are not implemented.
//!
//! All providers are normalized into one shared JSON:
//! {
//!   provider, patch, position, positions: ["ADC", ...],
//!   provenance: { runePages|spells|skills|starter|boots|core|late:
//!                 { provider, patch, region, tier, queue, stale? } },
//!   context: { position, tier, region, queue, patch },
//!   requestedContext: { position, tier, region, queue },
//!   runePages: [{ runes: [4 primary incl. keystone], secondary: [2],
//!                 shards: [3], pickRate, winRate, games }],
//!   spells:  [{ ids: [2], pickRate, winRate }],
//!   skills:  { priority: ["Q","W","E"], order: ["Q","W",...], winRate, pickRate },
//!   starter: [{ ids, pickRate, winRate }],
//!   boots:   [{ ids, pickRate, winRate }],
//!   core:    [{ ids, pickRate, winRate, games }],
//!   late:    [itemId, ...],
//! }
//! Each section keeps its origin visible. Rates from different populations are
//! never averaged, and foreign regions are never declared as requested.
//! Synergies and counters come separately via fetch_synergies (always op.gg,
//! the only provider with duo data). deeplol KR counters add to the response,
//! labeled separately. Champion trends are loaded separately too: the public
//! OP.GG trends page embeds its historical series server-side and is normalized
//! here into a small provider-independent contract.

use crate::lock_ext::{LockExt, RwLockExt};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{Manager, State};

/// Cache for provider responses. They barely change within a patch. The cache is
/// persisted to disk with epoch-based TTLs instead of process-local Instants, so
/// recommendations survive an app restart within the TTL and are not refetched.
#[derive(Default)]
pub struct RecCache {
    map: Mutex<HashMap<String, (u64, Value)>>,
    path: Mutex<Option<PathBuf>>,
    /// Time of the last successful disk write. Gates coalescing in `persist`.
    last_persist: Mutex<Option<Instant>>,
    /// Set when a write was skipped because of the persist interval. The next
    /// cache access writes it, even without another cache_put. Otherwise the
    /// last state could never reach disk.
    dirty: AtomicBool,
}

const TTL_SECS: u64 = 3600;
/// Longest TTL of any entry. It is also the retention limit when the persisted
/// cache is loaded, so old parse: keys from the removed Parse.bot sources expire
/// on their own. Freshness is decided per caller by `cache_get`.
const MAX_TTL_SECS: u64 = 24 * 3600;

/// Minimum time between two disk writes of the RecCache. A backfill sync creates
/// dozens of keys per second. Without this gate, every cache_put would rewrite the
/// whole cache file.
const PERSIST_MIN_INTERVAL: Duration = Duration::from_secs(30);

/// Epoch seconds for TTL calculations. Shared across the crate so mayhem.rs does
/// not keep a second copy of the time base that could drift.
pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl RecCache {
    /// Call at app start. Loads the existing cache (dropping expired entries) and
    /// remembers the path for later writes.
    pub fn init_persistence(&self, path: PathBuf) {
        if let Ok(s) = std::fs::read_to_string(&path) {
            if let Ok(loaded) = serde_json::from_str::<HashMap<String, (u64, Value)>>(&s) {
                let now = now_secs();
                let mut map = self.map.lock_recover();
                // Merge into existing (possibly newer) entries instead of overwriting
                // them. Otherwise a fetch that landed in memory before init_persistence
                // would be lost (cold-start race). Entries are kept up to MAX_TTL_SECS.
                // op.gg entries are only a stale fallback after 1 h, since cache_get
                // checks freshness. Parse.bot entries stay fresh for their 12 h TTL,
                // so a restart must not cost credits there.
                for (k, (t, v)) in loaded {
                    if now.saturating_sub(t) < MAX_TTL_SECS {
                        map.entry(k).or_insert((t, v));
                    }
                }
            }
        }
        *self.path.lock_recover() = Some(path);
    }

    fn persist(&self) {
        // The path lock serializes both the snapshot and the write. Otherwise an
        // older parallel fetch could write after a newer snapshot, or truncate the
        // file during another write. Cache readers are not blocked.
        let path_guard = self.path.lock_recover();
        let Some(path) = path_guard.as_ref() else {
            return;
        };
        // Check the interval gate before serializing. Writes closer together than
        // PERSIST_MIN_INTERVAL are skipped and marked dirty. The next cache access
        // flushes them (maybe_flush), so the last state reaches disk even without
        // another cache_put. Freshness and stale contracts are unchanged.
        {
            let last = self.last_persist.lock_recover();
            if last.is_some_and(|at| at.elapsed() < PERSIST_MIN_INTERVAL) {
                self.dirty.store(true, Ordering::Release);
                return;
            }
        }
        // Hold the map lock only while serializing, not during the disk write. The
        // I/O would otherwise block every other cache access. Drop expired entries
        // here so the file does not keep growing with dead keys.
        let snapshot = {
            let mut map = self.map.lock_recover();
            let now = now_secs();
            map.retain(|_, (t, _)| now.saturating_sub(*t) < MAX_TTL_SECS);
            serde_json::to_string(&*map)
        };
        if let Ok(s) = snapshot {
            // Atomic: a crash mid-write leaves the old file instead of half a JSON
            // document, which init_persistence would have to discard silently.
            let tmp = path.with_extension("tmp");
            let written = std::fs::write(&tmp, &s).is_ok() && std::fs::rename(&tmp, path).is_ok();
            if written {
                // Set the gate time only after a successful write. A failed write does
                // not consume the interval, so the next access retries immediately.
                *self.last_persist.lock_recover() = Some(Instant::now());
                self.dirty.store(false, Ordering::Release);
            } else {
                // Unchanged resolved puts only flush when dirty, so a failed write must
                // stay pending for the next access to retry it.
                self.dirty.store(true, Ordering::Release);
            }
        }
    }

    /// Flushes a write that the interval gate skipped. The next cache access
    /// calls persist again, and the gate decides whether that write happens.
    fn maybe_flush(&self) {
        if self.dirty.load(Ordering::Acquire) {
            self.persist();
        }
    }
}
/// Browser user agent for all outgoing requests. Shared across the crate, because
/// providers distinguish by UA and a second value would silently drift apart.
pub(crate) const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

/// Shared HTTP client (connection pool and TLS session reuse). Built once instead
/// of per request, which saves handshakes and allocations on bursts of calls.
/// The update check (updates.rs) uses it too.
pub(crate) fn http() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(UA)
            .timeout(Duration::from_secs(12))
            .build()
            .expect("reqwest client")
    })
}

/// Bounded transport shared by all build adapters. A 429 cools down the host,
/// and other failures cool down the endpoint. There are no immediate retries
/// on rate limits.
const RETRY_ATTEMPTS: usize = 1;
const RETRY_BACKOFF_MS: [u64; RETRY_ATTEMPTS] = [400];
static PROVIDER_COOLDOWNS: std::sync::OnceLock<Mutex<HashMap<String, (u64, &'static str)>>> =
    std::sync::OnceLock::new();

fn cooldowns() -> &'static Mutex<HashMap<String, (u64, &'static str)>> {
    PROVIDER_COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ist_transient(status: Option<reqwest::StatusCode>) -> bool {
    status.is_none_or(|code| code.is_server_error())
}

fn http_failure(status: u16) -> &'static str {
    match status {
        403 => "forbidden",
        404 => "not-found",
        422 => "unsupported",
        429 => "rate-limited",
        500..=599 => "server-error",
        _ => "http-error",
    }
}

// IMF-fixdate is the HTTP Retry-After date format. No locale or timezone guessing.
fn http_date_seconds(raw: &str) -> Option<u64> {
    let parts: Vec<_> = raw.split_whitespace().collect();
    if parts.len() != 6 || parts[5] != "GMT" {
        return None;
    }
    let day: i64 = parts[1].parse().ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|month| *month == parts[2])? as i64
        + 1;
    let mut year: i64 = parts[3].parse().ok()?;
    let time: Vec<u64> = parts[4]
        .split(':')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    if time.len() != 3 || time[0] > 23 || time[1] > 59 || time[2] > 59 || !(1..=31).contains(&day) {
        return None;
    }
    year -= i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    u64::try_from(days)
        .ok()
        .map(|days| days * 86400 + time[0] * 3600 + time[1] * 60 + time[2])
}

fn retry_after_seconds(value: Option<&str>, now: u64) -> u64 {
    value
        .and_then(|value| {
            value
                .parse::<u64>()
                .ok()
                .or_else(|| http_date_seconds(value).map(|at| at.saturating_sub(now)))
        })
        .unwrap_or(60)
        .clamp(30, 3600)
}

pub(crate) async fn provider_request(
    url: &str,
    request: reqwest::RequestBuilder,
) -> anyhow::Result<reqwest::Response> {
    let origin = reqwest::Url::parse(url)?.origin().ascii_serialization();
    {
        let now = now_secs();
        let mut entries = cooldowns().lock_recover();
        entries.retain(|_, (until, _)| *until > now);
        if let Some((until, reason)) = entries.get(&origin).or_else(|| entries.get(url)) {
            anyhow::bail!("{reason}: cooldown until {until}");
        }
    }
    for retry_delay in RETRY_BACKOFF_MS
        .into_iter()
        .map(Some)
        .chain(std::iter::once(None))
    {
        let request = request
            .try_clone()
            .ok_or_else(|| anyhow::anyhow!("transport: request is not replayable"))?;
        match request.send().await {
            Ok(response) => {
                let status = response.status();
                if status.is_success() {
                    return Ok(response);
                }
                let retry_after = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok());
                if let Some(delay) =
                    retry_delay.filter(|_| ist_transient(Some(status)) && retry_after.is_none())
                {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    continue;
                }
                let reason = http_failure(status.as_u16());
                let seconds = if status.as_u16() == 429 || retry_after.is_some() {
                    retry_after_seconds(retry_after, now_secs())
                } else if status.is_client_error() {
                    300
                } else {
                    30
                };
                let key = if status.as_u16() == 429 {
                    origin.clone()
                } else {
                    url.to_owned()
                };
                cooldowns()
                    .lock_recover()
                    .insert(key, (now_secs() + seconds, reason));
                return response.error_for_status().map_err(anyhow::Error::from);
            }
            Err(error) => {
                if let Some(delay) =
                    retry_delay.filter(|_| error.is_timeout() || error.is_connect())
                {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    continue;
                }
                let reason = if error.is_timeout() {
                    "timeout"
                } else {
                    "transport"
                };
                cooldowns()
                    .lock_recover()
                    .insert(url.to_owned(), (now_secs() + 30, reason));
                return Err(error.into());
            }
        }
    }
    unreachable!("bounded request loop always returns")
}

async fn get_with_retry(url: &str) -> anyhow::Result<reqwest::Response> {
    provider_request(url, http().get(url)).await
}

fn failure_reason(error: &anyhow::Error) -> &'static str {
    if let Some(error) = error.downcast_ref::<reqwest::Error>() {
        if let Some(status) = error.status() {
            return http_failure(status.as_u16());
        }
        if error.is_timeout() {
            return "timeout";
        }
        if error.is_decode() {
            return "schema";
        }
        return "transport";
    }
    let text = format!("{error:#}").to_ascii_lowercase();
    for reason in [
        "rate-limited",
        "forbidden",
        "not-found",
        "server-error",
        "timeout",
        "transport",
        "context-mismatch",
        "source-context-unverified",
        "unsupported",
        "empty",
    ] {
        if text.contains(reason) {
            return reason;
        }
    }
    if text.contains("no_data") || text.contains("keine build-daten") {
        "empty"
    } else {
        "schema"
    }
}

async fn get_json(url: &str) -> anyhow::Result<Value> {
    Ok(get_with_retry(url).await?.json().await?)
}

async fn get_text(url: &str) -> anyhow::Result<String> {
    Ok(get_with_retry(url).await?.text().await?)
}

fn cache_get(cache: &RecCache, key: &str) -> Option<Value> {
    cache_get_ttl(cache, key, TTL_SECS)
}

/// Reads the cache with the freshness each caller asks for (Parse.bot: 12 h instead of 1 h).
pub(crate) fn cache_get_ttl(cache: &RecCache, key: &str, ttl_secs: u64) -> Option<Value> {
    cache.maybe_flush();
    let map = cache.map.lock_recover();
    map.get(key)
        .filter(|(t, _)| now_secs().saturating_sub(*t) < ttl_secs.min(MAX_TTL_SECS))
        .map(|(_, v)| v.clone())
}

pub(crate) fn cache_get_stale(cache: &RecCache, key: &str) -> Option<Value> {
    cache.maybe_flush();
    let map = cache.map.lock_recover();
    map.get(key).map(|(_, v)| v.clone())
}

pub const OPGG_REGIONS: [&str; 13] = [
    "GLOBAL", "EUW", "NA", "KR", "EUNE", "JP", "BR", "LAN", "LAS", "OCE", "TR", "RU", "SG",
];

pub fn normalize_region(r: &Option<String>) -> &'static str {
    match r.as_deref().map(|s| s.trim()) {
        Some(s) => {
            let upper = s.to_ascii_uppercase();
            for &known in &OPGG_REGIONS {
                if known == upper {
                    return known;
                }
            }
            "GLOBAL"
        }
        None => "GLOBAL",
    }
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
                        // A rollback invalidates freshness; disk must not retain a newer timestamp.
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

fn cache_put_resolved(cache: &RecCache, key: String, value: Value) {
    let changed = {
        let mut map = cache.map.lock_recover();
        let unchanged = map
            .get(&key)
            .is_some_and(|(_, previous)| resolved_update_is_redundant(previous, &value));
        // Older disk timestamps can only expire/reconsider sooner after restart.
        map.insert(key, (now_secs(), value));
        !unchanged
    };
    if changed {
        cache.persist();
    } else {
        cache.maybe_flush();
    }
}

fn trends_role(position: &str) -> anyhow::Result<&'static str> {
    match position.trim().to_ascii_uppercase().as_str() {
        "TOP" => Ok("top"),
        "JUNGLE" => Ok("jungle"),
        "MID" | "MIDDLE" => Ok("mid"),
        "ADC" | "BOTTOM" | "BOT" => Ok("adc"),
        "SUPPORT" | "UTILITY" => Ok("support"),
        "AUTO" => anyhow::bail!("eine konkrete Rolle wird benötigt"),
        "ARAM" | "ARENA" => anyhow::bail!("Trends sind nur für Summoner's Rift verfügbar"),
        other => anyhow::bail!("unbekannte Rolle: {other}"),
    }
}

fn trends_tier(tier: Option<&str>) -> &'static str {
    match tier
        .unwrap_or("emerald")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "all" => "all",
        "gold" => "gold",
        "platinum" => "platinum",
        "diamond" => "diamond",
        "master" => "master",
        "grandmaster" => "grandmaster",
        "challenger" => "challenger",
        _ => "emerald",
    }
}

fn trends_slug(slug: &str) -> anyhow::Result<String> {
    let normalized = slug.trim().to_ascii_lowercase();
    anyhow::ensure!(
        !normalized.is_empty()
            && normalized.len() <= 64
            && normalized
                .chars()
                .all(|character| character.is_ascii_alphanumeric()),
        "ungültiger Champion-Slug"
    );
    Ok(normalized)
}

/// Reads a JSON list starting at its opening bracket. The scanner handles strings
/// and escape sequences, so ISO timestamps and later provider fields do not
/// throw off the bracket matching.
fn json_array_at(payload: &str, start: usize) -> anyhow::Result<(usize, Vec<Value>)> {
    let bytes = payload.as_bytes();
    anyhow::ensure!(
        bytes.get(start) == Some(&b'['),
        "Trends-Liste beginnt nicht mit '['"
    );
    let mut depth = 0_i32;
    let mut quoted = false;
    let mut escaped = false;
    for index in start..bytes.len() {
        let byte = bytes[index];
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
            continue;
        }
        match byte {
            b'"' => quoted = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    let array: Vec<Value> = serde_json::from_str(&payload[start..=index])?;
                    return Ok((index + 1, array));
                }
            }
            _ => {}
        }
    }
    anyhow::bail!("Trends-Datenliste ist nicht abgeschlossen")
}

/// Collects all JSON arrays behind a `data` key. Unlike the earlier WIP, the
/// mapping does not depend on object field order, or on the three trend cards
/// happening to be the first matching arrays in the RSC stream.
fn data_arrays(payload: &str) -> anyhow::Result<Vec<Vec<Value>>> {
    let marker = "\"data\"";
    let mut arrays = Vec::new();
    let mut from = 0;
    while let Some(relative) = payload.get(from..).and_then(|rest| rest.find(marker)) {
        let key_end = from + relative + marker.len();
        let Some(colon_relative) = payload[key_end..].find(':') else {
            break;
        };
        let colon = key_end + colon_relative;
        if !payload[key_end..colon].chars().all(char::is_whitespace) {
            from = key_end;
            continue;
        }
        let start = payload[colon + 1..]
            .find(|character: char| !character.is_whitespace())
            .map(|relative| colon + 1 + relative);
        let Some(start) = start else { break };
        if payload.as_bytes().get(start) != Some(&b'[') {
            from = start;
            continue;
        }
        let (end, array) = json_array_at(payload, start)?;
        arrays.push(array);
        from = end;
    }
    Ok(arrays)
}

fn json_number(payload: &str, key: &str) -> anyhow::Result<f64> {
    let marker = format!("\"{key}\"");
    let key_end = payload
        .find(&marker)
        .map(|index| index + marker.len())
        .ok_or_else(|| anyhow::anyhow!("Trends-Feld fehlt: {key}"))?;
    let colon = payload[key_end..]
        .find(':')
        .map(|relative| key_end + relative)
        .ok_or_else(|| anyhow::anyhow!("Trends-Feld {key} hat keinen Wert"))?;
    anyhow::ensure!(
        payload[key_end..colon].chars().all(char::is_whitespace),
        "Trends-Feld {key} ist ungültig"
    );
    let start = payload[colon + 1..]
        .find(|character: char| !character.is_whitespace())
        .map(|relative| colon + 1 + relative)
        .ok_or_else(|| anyhow::anyhow!("Trends-Feld {key} hat keinen Wert"))?;
    let end = payload[start..]
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
        .map(|index| start + index)
        .unwrap_or(payload.len());
    let number = payload[start..end]
        .parse::<f64>()
        .map_err(|error| anyhow::anyhow!("Trends-Feld {key} ist ungültig: {error}"))?;
    anyhow::ensure!(number.is_finite(), "Trends-Feld {key} ist nicht endlich");
    Ok(number)
}

fn trend_rate(point: &Value, field: &str) -> anyhow::Result<f64> {
    let value = point[field]
        .as_f64()
        .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
        .ok_or_else(|| anyhow::anyhow!("Trends-Punkt enthält ungültiges {field}"))?;
    Ok(value)
}

fn trend_rank(point: &Value) -> anyhow::Result<u64> {
    point["rank"]
        .as_u64()
        .filter(|rank| *rank > 0)
        .ok_or_else(|| anyhow::anyhow!("Trends-Punkt enthält keinen gültigen Rang"))
}

fn normalize_patch_series(points: &[Value]) -> anyhow::Result<Vec<Value>> {
    anyhow::ensure!(!points.is_empty(), "leere Patch-Trendserie");
    points
        .iter()
        .map(|point| {
            let version = point["version"]
                .as_str()
                .filter(|version| {
                    !version.is_empty()
                        && version.len() <= 24
                        && version.chars().all(|character| {
                            character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
                        })
                })
                .ok_or_else(|| anyhow::anyhow!("Trends-Punkt enthält keinen gültigen Patch"))?;
            Ok(json!({
                "version": version,
                "rate": trend_rate(point, "rate")?,
                "rank": trend_rank(point)?,
            }))
        })
        .collect()
}

fn normalize_game_length(points: &[Value]) -> anyhow::Result<Vec<Value>> {
    anyhow::ensure!(!points.is_empty(), "leere Spieldauer-Trendserie");
    let mut normalized: Vec<Value> = points
        .iter()
        .map(|point| {
            let game_length = point["game_length"]
                .as_u64()
                .ok_or_else(|| anyhow::anyhow!("Trends-Punkt enthält keine gültige Spieldauer"))?;
            Ok(json!({
                "game_length": game_length,
                "rate": trend_rate(point, "rate")?,
                "average": trend_rate(point, "average")?,
                "rank": trend_rank(point)?,
            }))
        })
        .collect::<anyhow::Result<_>>()?;
    normalized.sort_by_key(|point| point["game_length"].as_u64().unwrap_or(u64::MAX));
    let buckets: Vec<u64> = normalized
        .iter()
        .filter_map(|point| point["game_length"].as_u64())
        .collect();
    anyhow::ensure!(
        buckets == [0, 25, 30, 35, 40],
        "unerwartete OP.GG-Spieldauer-Buckets: {buckets:?}"
    );
    Ok(normalized)
}

fn take_series_near(
    candidates: &mut Vec<Vec<Value>>,
    current_rate: f64,
    metric: &str,
) -> anyhow::Result<Vec<Value>> {
    let (index, distance) = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, points)| {
            let rate = points.last()?.get("rate")?.as_f64()?;
            Some((index, (rate - current_rate).abs()))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .ok_or_else(|| anyhow::anyhow!("OP.GG lieferte keine {metric}-Trendserie"))?;
    // Summary values have more decimal places than the chart points. 0.05
    // covers that rounding without matching an unrelated series.
    anyhow::ensure!(
        distance <= 0.05,
        "OP.GG-{metric}-Trendserie passt nicht zum aktuellen Wert"
    );
    Ok(candidates.remove(index))
}

fn parse_opgg_trends(page: &str, role: &str) -> anyhow::Result<Value> {
    // The values sit in Next/RSC string literals, so the HTML escapes them as \".
    // The trend data itself has no nested JSON strings. After this bounded
    // normalization, serde_json can read the arrays without loss.
    let payload = page.replace(r#"\""#, "\"");
    let win_summary = json_number(&payload, "rateWin")?;
    let pick_summary = json_number(&payload, "ratePick")?;
    let ban_summary = json_number(&payload, "rateBan")?;
    for (name, rate) in [
        ("Winrate", win_summary),
        ("Pickrate", pick_summary),
        ("Bannrate", ban_summary),
    ] {
        anyhow::ensure!((0.0..=100.0).contains(&rate), "ungültige {name}: {rate}");
    }

    let arrays = data_arrays(&payload)?;
    let mut patch_candidates: Vec<Vec<Value>> = arrays
        .iter()
        .filter_map(|points| normalize_patch_series(points).ok())
        .collect();
    let game_length = arrays
        .iter()
        .find_map(|points| normalize_game_length(points).ok())
        .ok_or_else(|| {
            anyhow::anyhow!("OP.GG lieferte keine vollständige Spieldauer-Trendserie")
        })?;
    let win_rate = take_series_near(&mut patch_candidates, win_summary, "Winrate")?;
    let pick_rate = take_series_near(&mut patch_candidates, pick_summary, "Pickrate")?;
    let ban_rate = take_series_near(&mut patch_candidates, ban_summary, "Bannrate")?;
    let patch = win_rate
        .last()
        .and_then(|point| point["version"].as_str())
        .ok_or_else(|| anyhow::anyhow!("OP.GG lieferte keinen aktuellen Patch"))?;
    Ok(json!({
        "source": "op.gg",
        "patch": patch,
        "position": role.to_ascii_uppercase(),
        "summary": {
            "winRate": win_summary,
            "pickRate": pick_summary,
            "banRate": ban_summary,
            "rankDelta": {
                "winRate": json_number(&payload, "trendsDiffWin")?,
                "pickRate": json_number(&payload, "trendsDiffPick")?,
                "banRate": json_number(&payload, "trendsDiffBan")?
            }
        },
        "metrics": { "winRate": win_rate, "pickRate": pick_rate, "banRate": ban_rate },
        "gameLength": game_length
    }))
}

async fn opgg_role_population(role: &str, tier: &str, region: &str) -> anyhow::Result<usize> {
    let data = get_json(&format!(
        "https://lol-api-champion.op.gg/api/{region}/champions/ranked?tier={tier}"
    ))
    .await?;
    let champions = data["data"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("OP.GG-Rollenpopulation hat ein unerwartetes Format"))?;
    let role = role.to_ascii_uppercase();
    Ok(champions
        .iter()
        .filter(|champion| {
            champion["positions"].as_array().is_some_and(|positions| {
                positions
                    .iter()
                    .any(|position| position["name"].as_str() == Some(role.as_str()))
            })
        })
        .count())
}

async fn opgg_champion_trends(
    slug: &str,
    role: &str,
    requested_tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let provider_tier = opgg_tier(requested_tier);
    let mut last = anyhow::anyhow!("kein Slug-Kandidat");
    let reg_lower = region.to_lowercase();
    for candidate in slug_candidates(slug) {
        let url = format!(
            "https://op.gg/lol/champions/{candidate}/trends/{role}?region={reg_lower}&tier={provider_tier}"
        );
        match get_text(&url)
            .await
            .and_then(|page| parse_opgg_trends(&page, role))
        {
            Ok(mut trends) => {
                // The page gives the rank but not the role size. If this extra request
                // fails, the historical series are still usable. On success, the
                // denominator is guaranteed to be above zero and comes from the same
                // tier and region context.
                if let Ok(population) = opgg_role_population(role, provider_tier, region).await {
                    if population > 0 {
                        trends["population"] = json!(population);
                    }
                }
                trends["tier"] = json!(requested_tier);
                trends["region"] = json!(region);
                return Ok(trends);
            }
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Versioned namespace. Old manually chosen responses are not reused as
/// automatically verified results.
const AUTO_EPOCH: &str = "auto:v3";
const REC_SECTIONS: [&str; 7] = [
    "runePages",
    "spells",
    "skills",
    "starter",
    "boots",
    "core",
    "late",
];
const SOURCE_TIMEOUT: Duration = Duration::from_secs(15);

fn rec_queue(position: &str) -> &str {
    match position {
        "ARAM" | "ARENA" | "MAYHEM" => position,
        "AUTO" | "TOP" | "JUNGLE" | "MID" | "ADC" | "SUPPORT" => "SR",
        _ => "UNKNOWN",
    }
}

fn rec_mode(position: &str) -> &str {
    match rec_queue(position) {
        "SR" => "RIFT",
        mode => mode,
    }
}

fn valid_ids(value: &Value, minimum: usize, exact: bool) -> bool {
    value.as_array().is_some_and(|ids| {
        (if exact {
            ids.len() == minimum
        } else {
            ids.len() >= minimum
        }) && ids.iter().all(|id| id.as_i64().is_some_and(|id| id > 0))
    })
}

fn section_present(value: &Value, section: &str) -> bool {
    if section == "trends" {
        return value[section]["status"] == "available";
    }
    if section == "skills" {
        return value[section]["priority"].as_array().is_some_and(|ids| {
            ids.len() == 3
                && ["Q", "W", "E"]
                    .iter()
                    .all(|key| ids.iter().any(|id| id == key))
        }) && value[section]["order"].as_array().is_some_and(|order| {
            !order.is_empty()
                && order
                    .iter()
                    .all(|key| matches!(key.as_str(), Some("Q" | "W" | "E" | "R")))
        });
    }
    value[section]
        .as_array()
        .is_some_and(|rows| !rows.is_empty())
}

/// Invalid rows are dropped one by one. Every genuinely compatible section stays
/// usable. Missing runes or trends must not wipe out existing items.
fn sanitize_rec(value: &mut Value) -> anyhow::Result<()> {
    anyhow::ensure!(value.is_object(), "schema: no build object");
    if value["patch"].as_str().is_none_or(str::is_empty) {
        value["patch"] = Value::Null;
    }
    for section in ["core", "starter", "boots", "spells", "runePages"] {
        if let Some(rows) = value[section].as_array_mut() {
            rows.retain(|row| match section {
                "core" => valid_ids(&row["ids"], 2, false),
                "spells" => valid_ids(&row["ids"], 2, true),
                "runePages" => {
                    valid_ids(&row["runes"], 4, true)
                        && valid_ids(&row["secondary"], 2, true)
                        && valid_ids(&row["shards"], 3, true)
                }
                _ => valid_ids(&row["ids"], 1, false),
            });
        } else {
            value[section] = json!([]);
        }
    }
    let mut core_sets = HashSet::new();
    if let Some(rows) = value["core"].as_array_mut() {
        rows.retain(|row| {
            let mut ids = ids_vec(&row["ids"]);
            ids.sort_unstable();
            core_sets.insert(ids)
        });
    }
    if let Some(ids) = value["late"].as_array_mut() {
        ids.retain(|id| id.as_i64().is_some_and(|id| id > 0));
    } else {
        value["late"] = json!([]);
    }
    if !section_present(value, "skills") {
        value["skills"] = Value::Null;
    }
    if let Some(rows) = value["itemRecommendations"].as_array_mut() {
        rows.retain(|row| {
            row["id"].as_i64().is_some_and(|id| id > 0)
                && matches!(row["tier"].as_str(), Some("S" | "A" | "B" | "C" | "D"))
        });
    }
    anyhow::ensure!(
        REC_SECTIONS
            .iter()
            .any(|section| section_present(value, section))
            || section_present(value, "itemRecommendations"),
        "empty: no usable build sections"
    );
    Ok(())
}

fn patch_number(patch: &str) -> Option<(u32, u32)> {
    let mut parts = patch.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

fn source_context(
    value: &Value,
    source: &str,
    position: &str,
    tier: &str,
    region: &str,
    is_tier: bool,
) -> Value {
    let queue = rec_queue(position);
    // Adapters report their actual rank and region filters in metadata
    // (tier_actual/region_actual, canonical). When they are missing, the honest
    // population-independent defaults apply: Deeplol is fixed to KR, Blitz builds
    // are unfiltered by rank and region, and widget and SSR sources are global.
    let default_region = match source {
        "deeplol" => "KR",
        "blitz" | "mobalytics" | "lolalytics" => "GLOBAL",
        _ => region,
    };
    let default_tier = match source {
        "blitz" => "all",
        "deeplol" => deeplol_actual_tier(tier),
        "mobalytics" if is_tier && queue == "SR" => match tier {
            "diamond" | "master" | "grandmaster" | "challenger" => "diamond",
            "all" | "gold" => "all",
            _ => "emerald",
        },
        _ if queue == "ARENA" => "all",
        _ => tier,
    };
    let actual = |key: &str, metadata_key: &str, fallback: &str| {
        value["context"][key]
            .as_str()
            .or_else(|| value["metadata"][metadata_key].as_str())
            .or_else(|| value[key].as_str())
            .unwrap_or(fallback)
            .to_string()
    };
    json!({
        "championId": value["championId"],
        "mode": rec_mode(position),
        "modeVariant": value["metadata"]["modeVariant"],
        "queue": actual("queue", "queue_actual", queue),
        "position": if queue == "SR" { value["position"].clone() } else { Value::Null },
        "role": if queue == "SR" { value["position"].clone() } else { Value::Null },
        "region": actual("region", "region_actual", default_region),
        "tier": actual("tier", "tier_actual", default_tier),
        "patch": value["patch"],
        "population": value["metadata"]["population"].as_str().unwrap_or(if queue == "SR" { "ranked-solo" } else { queue }),
    })
}

fn section_applicable(queue: &str, section: &str) -> bool {
    !((matches!(queue, "ARENA" | "MAYHEM") && section == "runePages")
        || (queue == "ARENA" && section == "spells"))
}

// Also applied to stale entries and donor candidates before selection.
fn candidate_compatible(value: &Value, requested: &Value, is_tier: bool) -> bool {
    if value["context"]["queue"] != requested["queue"] || value.get("fallbackMode").is_some() {
        return false;
    }
    let queue = requested["queue"].as_str().unwrap_or("UNKNOWN");
    if !matches!(queue, "SR" | "ARAM" | "ARENA" | "MAYHEM") {
        return false;
    }
    let mode = if queue == "SR" { "RIFT" } else { queue };
    if value["context"]["mode"] != mode {
        return false;
    }
    if !is_tier
        && (requested["championId"].as_i64().is_none_or(|id| id <= 0)
            || value["championId"] != requested["championId"]
            || value["context"]["championId"] != requested["championId"])
    {
        return false;
    }
    if requested["modeVariant"] != value["context"]["modeVariant"] {
        return false;
    }
    if queue == "SR" {
        let role = requested["position"].as_str();
        if role == Some("AUTO") {
            return value["position"]
                .as_str()
                .is_some_and(|position| OPGG_POSITIONS.contains(&position));
        }
        if role.is_some() && value["context"]["position"] != requested["position"] {
            return false;
        }
    }
    true
}

// Defense in depth: Arena item outcomes and all augment outcomes never leave
// the backend. Champion win rates at the top level and in stats stay valid.
pub(crate) fn strip_restricted_outcomes(value: &mut Value, queue: &str) {
    let keys: &[&str] = if queue == "ARENA" {
        &[
            "starter",
            "boots",
            "core",
            "late",
            "prism",
            "itemPopularity",
            "itemRecommendations",
            "augments",
        ]
    } else {
        &["augments"]
    };
    fn strip(value: &mut Value) {
        match value {
            Value::Object(object) => {
                for key in [
                    "winRate",
                    "win_rate",
                    "wins",
                    "win",
                    "firstPlaceRate",
                    "avgPlacement",
                    "total_place",
                    "first_place",
                ] {
                    object.remove(key);
                }
                for child in object.values_mut() {
                    strip(child);
                }
            }
            Value::Array(rows) => {
                for row in rows {
                    strip(row);
                }
            }
            _ => {}
        }
    }
    for key in keys {
        if let Some(section) = value.get_mut(*key) {
            strip(section);
        }
    }
    if matches!(queue, "ARENA" | "MAYHEM") {
        value["runePages"] = json!([]);
    }
}

fn describe_sections(value: &mut Value) {
    let queue = value["context"]["queue"]
        .as_str()
        .unwrap_or("UNKNOWN")
        .to_owned();
    let mut sections = serde_json::Map::new();
    for section in
        REC_SECTIONS
            .into_iter()
            .chain(["itemPopularity", "itemRecommendations", "trends"])
    {
        let state = if !section_applicable(&queue, section) {
            json!({"status":"not-applicable", "reason":"mode-has-no-section"})
        } else if section_present(value, section)
            || (section == "trends" && value[section]["status"] == "available")
        {
            json!({"status":if value["stale"] == true { "stale" } else { "available" }})
        } else {
            json!({"status":"unavailable", "reason":if section == "itemPopularity" { "no_item_statistics" } else if section == "trends" { "mode-trends-unavailable" } else { "source-section-empty" }})
        };
        sections.insert(section.to_owned(), state);
    }
    value["sections"] = Value::Object(sections);
}

fn rec_complete(value: &Value) -> bool {
    let queue = value["context"]["queue"].as_str().unwrap_or("");
    ["core", "starter", "skills", "spells", "runePages"]
        .iter()
        .filter(|section| section_applicable(queue, section))
        .all(|section| section_present(value, section))
}

fn candidate_fresh(value: &Value) -> bool {
    value["stale"] != true
        && value["fetchedAt"]
            .as_u64()
            .is_some_and(|time| now_secs().saturating_sub(time) < TTL_SECS)
}

fn same_population(left: &Value, right: &Value) -> bool {
    let patch = patch_number(left["context"]["patch"].as_str().unwrap_or(""));
    patch.is_some()
        && patch == patch_number(right["context"]["patch"].as_str().unwrap_or(""))
        && left["championId"].as_i64().is_some_and(|id| id > 0)
        && left["championId"] == right["championId"]
        && [
            "mode",
            "modeVariant",
            "queue",
            "position",
            "region",
            "tier",
            "population",
        ]
        .iter()
        .all(|key| left["context"][key] == right["context"][key])
}

/// Donor selection for section fill. In SR the rank is a real source filter, so
/// a section from another rank would mix two populations and stays strict. In the
/// alt modes (ARAM/ARENA/MAYHEM) source coverage is thin, and the best candidate
/// often wins only because it serves the requested rank (e.g. Lolalytics ARENA).
/// It then lacks sections that the all-rank source (op.gg) has. There, a donor may
/// carry a different rank when champion, mode, variant, patch and region match.
/// The section provenance states the donor rank openly (UI "Data status").
fn donor_compatible(base: &Value, donor: &Value) -> bool {
    if base["context"]["queue"].as_str().unwrap_or("UNKNOWN") == "SR" {
        return same_population(base, donor);
    }
    let patch = patch_number(base["context"]["patch"].as_str().unwrap_or(""));
    patch.is_some()
        && patch == patch_number(donor["context"]["patch"].as_str().unwrap_or(""))
        && base["championId"].as_i64().is_some_and(|id| id > 0)
        && base["championId"] == donor["championId"]
        // Only the rank is relaxed (D-60). The population type must match. An item
        // tier pool ("champion-item-tiers") donates no build rows into a
        // recommendation population.
        && ["mode", "modeVariant", "queue", "position", "region", "population"]
            .iter()
            .all(|key| base["context"][key] == donor["context"][key])
}

/// Selection order. is_current compares patches within the same namespace.
/// No mode is exempt from the freshness check, so stale data is never a first
/// choice. Sample sizes stay Option: null means unknown, never a synthetic 0.
type CandidateScore = (bool, bool, bool, bool, u8, usize, Option<u64>);

#[allow(clippy::type_complexity)]
fn candidate_score(
    value: &Value,
    requested: &Value,
    is_tier: bool,
    current: Option<(u32, u32)>,
) -> CandidateScore {
    let context = &value["context"];
    let coverage = if is_tier {
        value["champions"].as_array().map_or(0, Vec::len)
    } else {
        REC_SECTIONS
            .iter()
            .filter(|section| section_present(value, section))
            .count()
    };
    // The largest single populated section is the last tie-break. Only ranks
    // with the same structure are comparable, never guesses across sources.
    let samples = value[if is_tier { "champions" } else { "core" }]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["games"].as_u64())
        .filter(|games| *games > 0)
        .max();
    let patch_not_older = current.is_some_and(|current| {
        patch_number(value["patch"].as_str().unwrap_or(""))
            .is_some_and(|source| source.0 == current.0 && source.1 >= current.1)
    });
    let exact = u8::from(context["region"] == requested["region"])
        + u8::from(context["tier"] == requested["tier"]);
    (
        candidate_fresh(value),
        patch_not_older,
        context["queue"] == requested["queue"],
        if is_tier {
            coverage >= 20
        } else {
            rec_complete(value)
        },
        exact,
        coverage,
        samples,
    )
}

/// Current Data Dragon major.minor from the shared 1 h version list.
/// A failure returns None, never a synthetic patch.
async fn current_patch(cache: &RecCache) -> Option<(u32, u32)> {
    // A persisted single-patch entry remains usable until its original TTL expires.
    if let Some(patch) =
        cache_get(cache, "auto:v3:ddg").and_then(|value| value.as_str().and_then(patch_number))
    {
        return Some(patch);
    }
    let fetched = game_version_candidates(cache).await.ok()?;
    patch_number(fetched.first()?)
}

fn section_provenance(value: &Value) -> Value {
    let mut provenance = value["context"].clone();
    provenance["provider"] = value
        .get("provider")
        .or_else(|| value.get("source"))
        .cloned()
        .unwrap_or(Value::Null);
    provenance["stale"] = json!(!candidate_fresh(value));
    provenance["fetchedAt"] = value["fetchedAt"].clone();
    provenance
}

fn choose_candidate(
    mut candidates: Vec<Value>,
    requested: &Value,
    is_tier: bool,
    current: Option<(u32, u32)>,
) -> Option<Value> {
    candidates.retain(|value| candidate_compatible(value, requested, is_tier));
    candidates.sort_by_key(|value| {
        std::cmp::Reverse(candidate_score(value, requested, is_tier, current))
    });
    let mut base = candidates.first()?.clone();
    base["requestedContext"] = requested.clone();
    let patch = patch_number(base["patch"].as_str().unwrap_or(""));
    let comparable = patch
        .zip(current)
        .filter(|(patch, current)| patch.0 == current.0);
    let patch_stale = comparable.is_some_and(|(patch, current)| patch.1 < current.1);
    base["patchStatus"] = json!(if patch_stale {
        "stale"
    } else if comparable.is_some_and(|(patch, current)| patch == current) {
        "current"
    } else {
        "unknown"
    });
    base["stale"] = json!(!candidate_fresh(&base)); // transport/cache age only; patchStatus tracks game-patch age
    if !is_tier {
        let mut provenance = serde_json::Map::new();
        let base_provenance = section_provenance(&base);
        for section in
            REC_SECTIONS
                .into_iter()
                .chain(["itemPopularity", "itemRecommendations", "trends"])
        {
            if !section_applicable(base["context"]["queue"].as_str().unwrap_or(""), section) {
                continue;
            }
            if section_present(&base, section) {
                provenance.insert(section.to_string(), base_provenance.clone());
            } else if let Some(donor) = candidates.iter().skip(1).find(|donor| {
                candidate_fresh(donor)
                    && donor_compatible(&base, donor)
                    && section_present(donor, section)
            }) {
                base[section] = donor[section].clone();
                provenance.insert(section.to_string(), section_provenance(donor));
                // The combined response is only as fresh as its oldest section.
                // auto_cached and candidate_fresh must not keep borrowed sections
                // alive beyond the base TTL.
                if let (Some(base_at), Some(donor_at)) =
                    (base["fetchedAt"].as_u64(), donor["fetchedAt"].as_u64())
                {
                    base["fetchedAt"] = json!(base_at.min(donor_at));
                }
            }
        }
        base["stale"] = json!(!candidate_fresh(&base));
        base["provenance"] = Value::Object(provenance);
        base["partial"] = json!(!rec_complete(&base));
        let queue = base["context"]["queue"].as_str().unwrap_or("").to_owned();
        strip_restricted_outcomes(&mut base, &queue);
        describe_sections(&mut base);
    }
    for key in ["region", "tier", "queue"] {
        base[key] = base["context"][key].clone();
    }
    base["selection"] = json!({"strategy":"automatic", "candidates":candidates.len()});
    Some(base)
}

fn auto_cached(cache: &RecCache, key: &str, requested: &Value, is_tier: bool) -> Option<Value> {
    let value = cache_get(cache, key)?;
    if !candidate_fresh(&value)
        || value["partial"] == true
        || !candidate_compatible(&value, requested, is_tier)
    {
        return None;
    }
    // A degraded selection must not push out a source that has since recovered
    // for a full hour. The provider response itself stays cached.
    let degraded = ["region", "tier", "queue"]
        .iter()
        .any(|field| value["context"][field] != value["requestedContext"][field]);
    if degraded && now_secs().saturating_sub(value["resolvedAt"].as_u64().unwrap_or(0)) >= 300 {
        return None;
    }
    Some(value)
}

// Requests for the same identity share one fetch, coalesced behind the cache check.
static SOURCE_LOCKS: std::sync::OnceLock<
    Mutex<HashMap<String, std::sync::Weak<futures_util::lock::Mutex<()>>>>,
> = std::sync::OnceLock::new();
fn source_lock(key: &str) -> std::sync::Arc<futures_util::lock::Mutex<()>> {
    let mut locks = SOURCE_LOCKS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock_recover();
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(key).and_then(std::sync::Weak::upgrade) {
        return lock;
    }
    let lock = std::sync::Arc::new(futures_util::lock::Mutex::new(()));
    locks.insert(key.to_owned(), std::sync::Arc::downgrade(&lock));
    lock
}

fn recommendation_cache_key(source: Option<&str>, requested: &Value) -> String {
    // JSON string serialization keeps null, named variants and names containing
    // delimiters distinct. Source identity is never inferred from this request key.
    format!(
        "{AUTO_EPOCH}:rec:v2:{}:{}:{}:{}:{}:{}",
        source.unwrap_or("auto"),
        requested["championId"],
        requested["position"],
        requested["tier"],
        requested["region"],
        requested["modeVariant"]
    )
}

async fn build_candidate(
    cache: &RecCache,
    source: &str,
    slug: &str,
    requested: &Value,
) -> Option<Value> {
    let champion_id = requested["championId"].as_i64()?;
    let position = requested["position"].as_str()?;
    let tier = requested["tier"].as_str()?;
    let region = requested["region"].as_str()?;
    let key = recommendation_cache_key(Some(source), requested);
    let source_lock = source_lock(&key);
    let _guard = source_lock.lock().await;
    if let Some(value) = cache_get(cache, &key) {
        if candidate_fresh(&value) && candidate_compatible(&value, requested, false) {
            return Some(value);
        }
    }
    let error_key = format!("{key}:failure");
    if cache_get_ttl(cache, &error_key, 60).is_some() {
        return cache_get_stale(cache, &key)
            .filter(|value| candidate_compatible(value, requested, false))
            .map(|mut value| {
                value["stale"] = json!(true);
                value
            });
    }
    let fetch = async {
        match source {
            "opgg" if position == "MAYHEM" => opgg_mayhem_page(slug, tier, region).await,
            "opgg" if rec_queue(position) != "SR" => opgg_aram(slug, position, tier, region).await,
            "opgg" => opgg(slug, position, tier, region).await,
            // Blitz Mayhem has its own item-tier endpoint. Ordinary Blitz and
            // Deeplol builds stay strictly Rift-only.
            "blitz" if position == "MAYHEM" => blitz_mayhem(champion_id).await,
            "blitz" if rec_queue(position) == "SR" => {
                blitz(champion_id, position, tier, region).await
            }
            "deeplol" if rec_queue(position) == "SR" => {
                deeplol(cache, champion_id, position, tier).await
            }
            "mobalytics" => {
                crate::mobalytics_direct::build(slug, champion_id, position, tier, region).await
            }
            "lolalytics" => {
                crate::lolalytics_direct::build(slug, champion_id, position, tier, region).await
            }
            _ => anyhow::bail!("unsupported: provider mode"),
        }
    };
    let result = match tokio::time::timeout(SOURCE_TIMEOUT, fetch).await {
        Ok(result) => result,
        Err(_) => Err(anyhow::anyhow!("timeout: source deadline")),
    }
    .and_then(|mut value| {
        value["context"] = source_context(&value, source, position, tier, region, false);
        anyhow::ensure!(
            candidate_compatible(&value, requested, false),
            "context-mismatch: champion, mode or role"
        );
        strip_restricted_outcomes(&mut value, rec_queue(position));
        sanitize_rec(&mut value)?;
        value["context"]["patch"] = value["patch"].clone();
        value["context"]["sourcePatch"] = value["patch"].clone();
        value["fetchedAt"] = json!(now_secs());
        value["stale"] = json!(false);
        Ok(value)
    });
    match result {
        Ok(value) => {
            cache_put(cache, key, value.clone());
            Some(value)
        }
        Err(error) => {
            cache_put(
                cache,
                error_key,
                json!({"provider":source,"status":"unavailable",
                "reason":failure_reason(&error),"observedAt":now_secs()}),
            );
            cache_get_stale(cache, &key)
                .filter(|value| candidate_compatible(value, requested, false))
                .map(|mut value| {
                    value["stale"] = json!(true);
                    value
                })
        }
    }
}

/// Automatic selection by patch, completeness, real context and sample size.
#[tauri::command]
pub async fn fetch_recommendations(
    app: tauri::AppHandle,
    slug: String,
    champion_id: i64,
    position: String,
    tier: Option<String>,
    region: Option<String>,
    mode_variant: Option<String>,
) -> Result<Value, String> {
    let cache = app.state::<RecCache>();
    let tier = trends_tier(tier.as_deref());
    let reg = normalize_region(&region);
    let position = position.to_ascii_uppercase();
    if champion_id <= 0 || rec_queue(&position) == "UNKNOWN" {
        return Err("ungültige Position".into());
    }
    if mode_variant.as_deref().is_some_and(str::is_empty) {
        return Err("context-mismatch: empty explicit mode variant".into());
    }
    let requested = json!({"championId":champion_id,"mode":rec_mode(&position),"modeVariant":mode_variant,"role":if rec_queue(&position)=="SR" { Some(position.as_str()) } else { None },"position":position,"queue":rec_queue(&position),"tier":tier,"region":reg});
    let key = recommendation_cache_key(None, &requested);
    if let Some(value) = auto_cached(&cache, &key, &requested, false) {
        return Ok(value);
    }
    let mut candidates = Vec::new();
    // Mayhem sources are admitted only with explicit mode evidence. The
    // public page may fail admission while genuine item-tier sections survive.
    if position == "MAYHEM" {
        let (opgg, blitz) = futures_util::join!(
            build_candidate(&cache, "opgg", &slug, &requested),
            build_candidate(&cache, "blitz", &slug, &requested)
        );
        candidates.extend(opgg);
        candidates.extend(blitz);
    } else {
        let (opgg, lola) = futures_util::join!(
            build_candidate(&cache, "opgg", &slug, &requested),
            build_candidate(&cache, "lolalytics", &slug, &requested)
        );
        candidates.extend(opgg);
        candidates.extend(lola);
    }
    let sufficient = candidates.iter().any(|value| {
        candidate_fresh(value)
            && rec_complete(value)
            && ["region", "tier", "queue"]
                .iter()
                .all(|field| value["context"][field] == requested[field])
    });
    if !sufficient && position != "MAYHEM" {
        if rec_queue(&position) == "SR" {
            let (moba, deep, blitz) = futures_util::join!(
                build_candidate(&cache, "mobalytics", &slug, &requested),
                build_candidate(&cache, "deeplol", &slug, &requested),
                build_candidate(&cache, "blitz", &slug, &requested)
            );
            candidates.extend(moba);
            candidates.extend(deep);
            candidates.extend(blitz);
        } else {
            candidates.extend(build_candidate(&cache, "mobalytics", &slug, &requested).await);
        }
    }
    // Deeplol matchups already come from the build payload. Partner IDs from the
    // unspecific teams field are used only after the ChampMap join.
    let champions = app.state::<crate::data_dragon::ChampMap>();
    for candidate in &candidates {
        // Legacy synergy requests have no variant argument. Never publish a
        // variant-qualified population under their unqualified cache keys.
        if !candidate["context"]["modeVariant"].is_null() {
            continue;
        }
        if let Some(mut matchups) = candidate.get("matchupData").cloned() {
            if let Some(rows) = matchups["synergies"].as_array_mut() {
                let map = champions.read_recover();
                rows.retain(|row| {
                    row["championId"]
                        .as_i64()
                        .is_some_and(|id| map.contains_key(&id))
                });
            }
            matchups["context"] = candidate["context"].clone();
            matchups["fetchedAt"] = candidate["fetchedAt"].clone();
            matchups["stale"] = json!(!candidate_fresh(candidate));
            let actual_position = candidate["position"]
                .as_str()
                .unwrap_or(&position)
                .to_string();
            let mut keys = vec![format!(
                "{AUTO_EPOCH}:syn-data:{slug}:{actual_position}:{tier}:{reg}"
            )];
            if actual_position != position {
                keys.push(format!(
                    "{AUTO_EPOCH}:syn-data:{slug}:{position}:{tier}:{reg}"
                ));
            }
            for syn_key in keys {
                cache_put_resolved(&cache, syn_key, matchups.clone());
            }
        }
    }
    let current = current_patch(&cache).await;
    let diagnostics: Vec<Value> = ["opgg", "lolalytics", "mobalytics", "deeplol", "blitz"]
        .iter()
        .filter_map(|source| {
            cache_get_ttl(
                &cache,
                &format!(
                    "{}:failure",
                    recommendation_cache_key(Some(source), &requested)
                ),
                60,
            )
        })
        .collect();
    let mut result = choose_candidate(candidates, &requested, false, current).unwrap_or_else(|| {
        let mut value = json!({"championId":champion_id,"position":position,"context":requested,"requestedContext":requested,
            "provider":null,"patch":null,"patchStatus":"unknown","status":"unavailable","partial":true,
            "core":[],"starter":[],"boots":[],"spells":[],"runePages":[],"skills":null,"late":[],"itemPopularity":[]});
        describe_sections(&mut value);
        value
    });
    result["diagnostics"] = json!(diagnostics);
    result["resolvedAt"] = json!(now_secs());
    if result["stale"] != true {
        cache_put_resolved(&cache, key, result.clone());
    }
    Ok(result)
}

/// Recent pro matches on a champion (probuildstats.com; probuilds.net is gone).
/// The page embeds its Apollo GraphQL cache in the SSR HTML. The full match list
/// comes from there, including runes, spells, skill order and the timestamped item path.
#[tauri::command]
pub async fn fetch_probuilds(
    cache: State<'_, RecCache>,
    slug: String,
    champion_id: i64,
) -> Result<Value, String> {
    let key = format!("pb:{champion_id}");
    // Single-flight: parallel calls for the same champion wait here. The cache check
    // below is the second check, after the wait.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cache_get(&cache, &key) {
        return Ok(v);
    }
    let res = match probuildstats(&slug, champion_id).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(mut stale) = cache_get_stale(&cache, &key) {
                if let Some(obj) = stale.as_object_mut() {
                    obj.insert("stale".into(), json!(true));
                }
                return Ok(stale);
            }
            return Err(format!("probuildstats: {e}"));
        }
    };
    cache_put(&cache, key, res.clone());
    Ok(res)
}

/// Duo synergies and hard counters. op.gg is primary, the only provider with duo
/// win rates. If op.gg fails, the Deeplol KR matchups from the build payload take
/// over (labeled as context.region "KR"). With no data source at all, only the
/// stale cache remains. The origin is always shown.
#[tauri::command]
pub async fn fetch_synergies(
    app: tauri::AppHandle,
    slug: String,
    position: String,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    let cache = app.state::<RecCache>();
    let tier = tier.unwrap_or_else(|| "emerald".into());
    let reg = normalize_region(&region);
    let key = format!("syn:{slug}:{position}:{tier}:{reg}");
    // Single-flight, same pattern as fetch_probuilds. The UI path coalesces.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cache_get(&cache, &key) {
        return Ok(v);
    }
    match opgg_synergies(&slug, &position, &tier, reg).await {
        Ok(v) => {
            cache_put(&cache, key, v.clone());
            Ok(v)
        }
        Err(opgg_error) => {
            // Deeplol KR fallback: the Deeplol path stores matchups under both the requested
            // and the actual position, so this lookup hits after AUTO resolutions too.
            let syn_key = format!("{AUTO_EPOCH}:syn-data:{slug}:{position}:{tier}:{reg}");
            if let Some(mut candidate) = cache_get_stale(&cache, &syn_key).filter(|candidate| {
                candidate["matchups"]
                    .as_array()
                    .is_some_and(|rows| !rows.is_empty())
            }) {
                let fresh = candidate_fresh(&candidate);
                candidate["fallbackSource"] = json!("deeplol");
                if let Some(obj) = candidate.as_object_mut() {
                    obj.insert("stale".into(), json!(!fresh));
                }
                return Ok(candidate);
            }
            if let Some(mut stale) = cache_get_stale(&cache, &key) {
                if let Some(obj) = stale.as_object_mut() {
                    obj.insert("stale".into(), json!(true));
                }
                return Ok(stale);
            }
            Err(format!("op.gg Synergien: {opgg_error}"))
        }
    }
}

/// Synergies with RecCache for the pick advisor (pick_advisor.rs). Same cache keys
/// as fetch_synergies, but returns `Option` instead of a UI error text. A missing
/// matchup consensus leaves the candidate score without a meta share.
pub(crate) async fn synergies_cached(
    cache: &RecCache,
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> Option<Value> {
    let key = format!("syn:{slug}:{position}:{tier}:{region}");
    // Same key space as fetch_synergies. The advisor and UI paths share one
    // single-flight lock instead of fetching in parallel.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cache_get(cache, &key) {
        return Some(v);
    }
    match opgg_synergies(slug, position, tier, region).await {
        Ok(v) => {
            cache_put(cache, key, v.clone());
            Some(v)
        }
        Err(_) => cache_get_stale(cache, &key),
    }
}

fn unavailable_trends(mode: &str, reason: &str) -> Value {
    let status = if matches!(
        reason,
        "mode-trends-unavailable" | "unsupported" | "empty" | "source-context-unverified"
    ) {
        "unavailable"
    } else {
        "error"
    };
    json!({"status":status,"reason":reason,"mode":mode,"position":null,"patch":null,
        "metrics":{"winRate":[],"pickRate":[],"banRate":[]},"gameLength":[],
        "sections":{"trends":{"status":status,"reason":reason}}})
}

fn opgg_api_trends(raw: &Value, position: &str) -> Value {
    let data = &raw["data"];
    let mut metrics = serde_json::Map::new();
    for (source, target) in [("win", "winRate"), ("pick", "pickRate"), ("ban", "banRate")] {
        let mut points: Vec<Value> = data["trends"][source]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                let version = row["version"].as_str()?;
                let rate = row["rate"]
                    .as_f64()
                    .filter(|rate| rate.is_finite() && (0.0..=1.0).contains(rate))?;
                Some(json!({"version":version,"rate":rate*100.0,"rank":row["rank"].as_u64()}))
            })
            .collect();
        points.sort_by_key(|row| patch_number(row["version"].as_str().unwrap_or("")));
        metrics.insert(target.to_owned(), json!(points));
    }
    if metrics
        .values()
        .all(|rows| rows.as_array().is_none_or(Vec::is_empty))
    {
        return unavailable_trends(rec_mode(position), "mode-trends-unavailable");
    }
    let game_length: Vec<Value> = data["game_lengths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let length = row["game_length"].as_u64()?;
            let rate = row["rate"]
                .as_f64()
                .filter(|rate| rate.is_finite() && (0.0..=1.0).contains(rate))?;
            Some(json!({"game_length":length,"rate":rate*100.0,
            "average":row["average"].as_f64().map(|rate|rate*100.0),"rank":row["rank"].as_u64()}))
        })
        .collect();
    json!({"status":"available","source":"op.gg","championId":data["summary"]["id"],
        "mode":rec_mode(position),"position":if rec_queue(position)=="SR" { Some(position) } else { None },
        "patch":raw["meta"]["version"],"seriesKind":"patch","rateUnit":"percent",
        "summary":{"winRate":metrics["winRate"].as_array().and_then(|rows|rows.last()).map(|row| &row["rate"]),
            "pickRate":metrics["pickRate"].as_array().and_then(|rows|rows.last()).map(|row| &row["rate"]),
            "banRate":metrics["banRate"].as_array().and_then(|rows|rows.last()).map(|row| &row["rate"])},
        "metrics":metrics,"gameLength":game_length,"population":data["trends"]["total_position_rank"],
        "sections":{"trends":{"status":"available"}}})
}

fn trends_cache_key(
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
    champion_id: Option<i64>,
) -> String {
    // Arena's public graph is all-rank regardless of the requested rank.
    let actual_tier = if position == "ARENA" { "all" } else { tier };
    format!(
        "{AUTO_EPOCH}:trends:v2:{slug}:{}:{position}:{actual_tier}:{region}",
        champion_id.unwrap_or(0)
    )
}

fn validate_trend_champion(value: &Value, champion_id: Option<i64>) -> anyhow::Result<()> {
    if let Some(champion_id) = champion_id {
        anyhow::ensure!(
            champion_id > 0 && value["championId"].as_i64() == Some(champion_id),
            "context-mismatch: trend champion"
        );
        anyhow::ensure!(
            value["context"]["championId"].is_null()
                || value["context"]["championId"].as_i64() == Some(champion_id),
            "context-mismatch: trend context champion"
        );
    }
    Ok(())
}

fn cached_trends(cache: &RecCache, key: &str, champion_id: Option<i64>) -> Option<Value> {
    cache_get(cache, key).filter(|value| validate_trend_champion(value, champion_id).is_ok())
}

fn checked_opgg_api_trends(
    raw: &Value,
    position: &str,
    champion_id: Option<i64>,
) -> anyhow::Result<Value> {
    let actual_id = raw["data"]["summary"]["id"].as_i64().filter(|id| *id > 0);
    anyhow::ensure!(
        actual_id.is_some() && champion_id.is_none_or(|id| Some(id) == actual_id),
        "context-mismatch: OP.GG trend champion"
    );
    let mut value = opgg_api_trends(raw, position);
    value["championId"] = json!(actual_id);
    Ok(value)
}

/// Historical champion metrics for the Trends subtab of the Champions tab.
///
/// With a champion ID, OP.GG series are only accepted after the numeric response
/// identity has been verified. Callers without an ID use the public Rift SSR path
/// in a separate cache namespace. Arena uses the all-rank population of the public
/// Lolalytics daily series; requested ranks do not trigger separate requests.
#[tauri::command]
pub async fn fetch_champion_trends(
    cache: State<'_, RecCache>,
    slug: String,
    position: String,
    tier: Option<String>,
    region: Option<String>,
    champion_id: Option<i64>,
) -> Result<Value, String> {
    if champion_id.is_some_and(|id| id <= 0) {
        return Err("context-mismatch: invalid champion ID".into());
    }
    let position = position.to_ascii_uppercase();
    if matches!(position.as_str(), "ARAM" | "ARENA" | "MAYHEM") {
        let slug = trends_slug(&slug).map_err(|error| error.to_string())?;
        let tier = trends_tier(tier.as_deref());
        let reg = normalize_region(&region);
        let key = trends_cache_key(&slug, &position, tier, reg, champion_id);
        let request_lock = source_lock(&key);
        let _guard = request_lock.lock().await;
        if let Some(value) = cached_trends(&cache, &key, champion_id) {
            return Ok(value);
        }
        let fetched = if position == "MAYHEM" {
            Ok(unavailable_trends("MAYHEM", "mode-trends-unavailable"))
        } else if position == "ARENA" {
            crate::lolalytics_direct::trends(&slug, &position, reg, champion_id).await
        } else {
            let url = opgg_mode_url(&position, &slug, opgg_tier(tier), reg);
            get_json(&url).await.and_then(|raw| {
                let mut value = checked_opgg_api_trends(&raw, &position, champion_id)?;
                value["context"] = json!({"championId":raw["data"]["summary"]["id"],"mode":"ARAM","queue":"ARAM","role":null,"position":null,"tier":tier,"region":reg,"patch":raw["meta"]["version"]});
                Ok(value)
            })
        };
        let result =
            fetched.unwrap_or_else(|error| unavailable_trends(&position, failure_reason(&error)));
        if result["status"] == "available" {
            cache_put(&cache, key, result.clone());
        }
        return Ok(result);
    }
    let role = trends_role(&position).map_err(|error| format!("OP.GG Trends: {error}"))?;
    let slug = trends_slug(&slug).map_err(|error| format!("OP.GG Trends: {error}"))?;
    let requested_tier = trends_tier(tier.as_deref());
    let provider_tier = opgg_tier(requested_tier);
    let reg = normalize_region(&region);
    let api_position = role.to_ascii_uppercase();
    let key = trends_cache_key(&slug, &api_position, provider_tier, reg, champion_id);
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(v) = cached_trends(&cache, &key, champion_id) {
        return Ok(v);
    }

    let fetched = if champion_id.is_some() {
        opgg_fetch(&slug, &api_position, provider_tier, reg).await.and_then(|raw| {
            let mut value = checked_opgg_api_trends(&raw, &api_position, champion_id)?;
            value["context"] = json!({"championId":raw["data"]["summary"]["id"],"mode":"RIFT","queue":"SR","role":api_position,"position":api_position,"tier":requested_tier,"region":reg,"patch":raw["meta"]["version"]});
            Ok(value)
        })
    } else {
        opgg_champion_trends(&slug, role, requested_tier, reg).await
    };
    let trends = match fetched {
        Ok(v) => v,
        Err(error) => {
            if let Some(mut stale) = cache_get_stale(&cache, &key)
                .filter(|value| validate_trend_champion(value, champion_id).is_ok())
            {
                if let Some(obj) = stale.as_object_mut() {
                    obj.insert("stale".into(), json!(true));
                }
                return Ok(stale);
            }
            return Err(format!("OP.GG Trends: {error}"));
        }
    };
    cache_put(&cache, key, trends.clone());
    Ok(trends)
}

/// Tier lists keep the full population. No row from another region or patch
/// bucket is mixed in.
async fn tier_candidate(
    cache: &RecCache,
    source: &str,
    queue: &str,
    role: Option<&str>,
    tier: &str,
    region: &str,
    champions: &HashMap<i64, crate::data_dragon::ChampInfo>,
) -> Option<Value> {
    let key = format!(
        "{AUTO_EPOCH}:tier-source:{source}:{queue}:{}:{tier}:{region}",
        role.unwrap_or("ALL")
    );
    if let Some(value) = cache_get(cache, &key) {
        if candidate_fresh(&value) {
            return Some(value);
        }
    }
    let fetch = async {
        match source {
            "mobalytics" => {
                crate::mobalytics_direct::tier_list(queue, role, tier, region, champions).await
            }
            "lolalytics" => {
                crate::lolalytics_direct::tier_list(queue, role, tier, region, champions).await
            }
            "opgg" => {
                let mode = match queue {
                    "SR" => "ranked",
                    "ARAM" => "aram",
                    "ARENA" => "arena",
                    _ => anyhow::bail!("nicht unterstützte Queue"),
                };
                let url = format!("https://lol-api-champion.op.gg/api/{region}/champions/{mode}");
                let url = if queue == "ARENA" {
                    url
                } else {
                    format!("{url}?tier={}", opgg_tier(tier))
                };
                normalize_tier_list(&get_json(&url).await?, queue, role)
            }
            _ => anyhow::bail!("unbekannte interne Tier-Quelle"),
        }
    };
    if let Ok(Ok(mut value)) = tokio::time::timeout(SOURCE_TIMEOUT, fetch).await {
        let valid = value["queue"] == queue
            && value["champions"].as_array().is_some_and(|rows| {
                !rows.is_empty()
                    && rows
                        .iter()
                        .all(|row| row["championId"].as_i64().is_some_and(|id| id > 0))
            })
            && role.is_none_or(|role| value["position"] == role);
        if valid {
            value["context"] = source_context(
                &value,
                source,
                if queue == "SR" {
                    role.unwrap_or("AUTO")
                } else {
                    queue
                },
                tier,
                region,
                true,
            );
            value["fetchedAt"] = json!(now_secs());
            value["stale"] = json!(false);
            cache_put(cache, key, value.clone());
            return Some(value);
        }
    }
    let mut value = cache_get_stale(cache, &key)?;
    value["stale"] = json!(true);
    Some(value)
}

#[tauri::command]
pub async fn fetch_tier_list(
    app: tauri::AppHandle,
    queue: String,
    role: Option<String>,
    tier: Option<String>,
    region: Option<String>,
) -> Result<Value, String> {
    let cache = app.state::<RecCache>();
    let queue = tier_queue(&queue).map_err(|error| error.to_string())?;
    let role = if queue == "SR" {
        tier_role(role.as_deref()).map_err(|error| error.to_string())?
    } else {
        None
    };
    let tier = trends_tier(tier.as_deref());
    let reg = normalize_region(&region);
    let requested = json!({"queue":queue,"position":role,"tier":tier,"region":reg});
    let key = format!(
        "{AUTO_EPOCH}:tier:{queue}:{}:{tier}:{reg}",
        role.unwrap_or("ALL")
    );
    // Single-flight before the auto_cached check: waiters re-check the cache
    // inside the lock instead of fetching again.
    let request_lock = source_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some(value) = auto_cached(&cache, &key, &requested, true) {
        return Ok(value);
    }
    let map = app
        .state::<crate::data_dragon::ChampMap>()
        .read_recover()
        .clone();
    let (opgg, lola) = futures_util::join!(
        tier_candidate(&cache, "opgg", queue, role, tier, reg, &map),
        tier_candidate(&cache, "lolalytics", queue, role, tier, reg, &map)
    );
    let mut candidates: Vec<Value> = opgg.into_iter().chain(lola).collect();
    if !candidates.iter().any(|value| {
        candidate_fresh(value)
            && value["context"]["region"] == reg
            && value["context"]["tier"] == tier
            && value["champions"]
                .as_array()
                .is_some_and(|rows| rows.len() >= 20)
    }) {
        candidates.extend(tier_candidate(&cache, "mobalytics", queue, role, tier, reg, &map).await);
    }
    let current = current_patch(&cache).await;
    let mut result = choose_candidate(candidates, &requested, true, current).ok_or_else(|| {
        "Keine kompatible Tier-Liste verfügbar (alle Quellen fehlgeschlagen)".to_string()
    })?;
    result["resolvedAt"] = json!(now_secs());
    if result["stale"] != true {
        cache_put(&cache, key, result.clone());
    }
    Ok(result)
}

// The app's own sources only provide the global mode pool (mayhem.rs and the
// blitz aggregate pages), with no champion context. Champion-specific ARAM
// Mayhem augments come from the read-only SSR page
// blitz.gg/lol/champions/{slug}/aram-mayhem (Svelte SSR, like mayhem.rs).
// The page has three rarity sections (Prismatic/Gold/Silver). Each section has
// div.augment cards with <img class=augment-img>, <img class=tier-icon
// src=.../tier-{s,a,b,c,d}.svg> and <span class=name>. Win and pick rates are
// not served there, only the tier per augment.

fn mm_tier_rank(tier: &str) -> u8 {
    match tier {
        "S" => 0,
        "A" => 1,
        "B" => 2,
        "C" => 3,
        "D" => 4,
        _ => 9,
    }
}

/// Parses the same bounded, decoy-safe cards as the augment provider. Names with
/// conflicting tiers stay explicitly unknown.
fn parse_mayhem_champion_cards(html: &str) -> Vec<Value> {
    let mut entries =
        lol_companion::augment_tiers::parse_champion_tiers(html, "mayhem").unwrap_or_default();
    // Names listed with conflicting tiers stay unknown. One source cannot rate
    // the same card as both S and B.
    let mut seen: HashMap<String, Option<String>> = HashMap::new();
    for entry in &entries {
        let key = entry["name"].as_str().unwrap_or("").to_ascii_lowercase();
        let tier = entry["tier"].as_str().map(str::to_owned);
        seen.entry(key)
            .and_modify(|previous| {
                if *previous != tier {
                    *previous = None;
                }
            })
            .or_insert(tier);
    }
    for entry in &mut entries {
        let key = entry["name"].as_str().unwrap_or("").to_ascii_lowercase();
        entry["tier"] = json!(seen.get(&key).and_then(Option::as_deref));
    }
    entries.sort_by(|a, b| {
        mm_tier_rank(a["tier"].as_str().unwrap_or(""))
            .cmp(&mm_tier_rank(b["tier"].as_str().unwrap_or("")))
            .then_with(|| a["name"].as_str().cmp(&b["name"].as_str()))
    });
    entries.dedup_by(|a, b| a["name"] == b["name"]);
    entries
}

/// Tauri command: champion-specific ARAM Mayhem augment tiers.
/// `slug` is the Data-Dragon slug (e.g. "MissFortune", "BelVeth"). blitz uses the
/// same slug in lowercase. A 404 returns None (the champion has no Mayhem page,
/// e.g. the sample size is too small).
#[tauri::command]
pub async fn fetch_mayhem_augments(
    cache: State<'_, RecCache>,
    slug: String,
    champion_id: i64,
) -> Result<Value, String> {
    let slug_lower = slug.trim().to_lowercase();
    if slug_lower.is_empty()
        || !slug_lower
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return Err("ungültiger Champion-Slug".into());
    }
    let key = format!("mayhem-champ:{champion_id}:{slug_lower}");
    if let Some(v) = cache_get(&cache, &key).filter(|cached| {
        cached["championId"] == champion_id
            && cached["slug"] == slug_lower
            && cached["mode"] == "aram-mayhem"
    }) {
        return Ok(v);
    }
    let url = format!("https://blitz.gg/lol/champions/{slug_lower}/aram-mayhem");
    let response = http()
        .get(&url)
        .send()
        .await
        .map_err(|error| format!("blitz.gg Mayhem: {error}"))?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(format!(
            "blitz.gg: keine Mayhem-Daten für {slug_lower} (404)"
        ));
    }
    if !status.is_success() {
        return Err(format!("blitz.gg Mayhem: HTTP {status}"));
    }
    let html = response
        .text()
        .await
        .map_err(|error| format!("blitz.gg Mayhem: HTML nicht lesbar: {error}"))?;
    let augments = parse_mayhem_champion_cards(&html);
    if augments.is_empty() {
        return Err(format!(
            "blitz.gg: keine Augment-Karten für {slug_lower} gefunden"
        ));
    }
    let result = json!({
        "source": "blitz.gg",
        "mode": "aram-mayhem",
        "championId": champion_id,
        "slug": slug_lower,
        "augments": augments,
    });
    cache_put(&cache, key, result.clone());
    Ok(result)
}

/// Provider slugs: the lowercase Data-Dragon ID plus known deviations.
/// Candidates are tried in order; a 404 moves on to the next one.
fn slug_candidates(slug: &str) -> Vec<String> {
    let s = slug.to_lowercase();
    let mut c = vec![s.clone()];
    match s.as_str() {
        "monkeyking" => c.push("wukong".into()),
        "renataglasc" => c.insert(0, "renata".into()),
        _ => {}
    }
    c
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn tier_queue(queue: &str) -> anyhow::Result<&'static str> {
    match queue.trim().to_ascii_uppercase().as_str() {
        "SR" | "RANKED" => Ok("SR"),
        "ARAM" => Ok("ARAM"),
        "ARENA" => Ok("ARENA"),
        _ => anyhow::bail!("unbekannte Queue: {queue}"),
    }
}

fn tier_role(role: Option<&str>) -> anyhow::Result<Option<&'static str>> {
    match role.unwrap_or("ALL").trim().to_ascii_uppercase().as_str() {
        "" | "ALL" | "AUTO" => Ok(None),
        "TOP" => Ok(Some("TOP")),
        "JUNGLE" => Ok(Some("JUNGLE")),
        "MID" | "MIDDLE" => Ok(Some("MID")),
        "ADC" | "BOTTOM" | "BOT" => Ok(Some("ADC")),
        "SUPPORT" | "UTILITY" => Ok(Some("SUPPORT")),
        other => anyhow::bail!("unbekannte Rolle: {other}"),
    }
}

fn tier_letter(stats: &Value) -> Option<&'static str> {
    let tier = stats["tier_data"]["tier"]
        .as_u64()
        .or_else(|| stats["tier"].as_u64())?;
    match tier {
        1 => Some("S"),
        2 => Some("A"),
        3 => Some("B"),
        4 => Some("C"),
        5 => Some("D"),
        _ => None,
    }
}

fn normalized_tier_entry(champion: &Value, stats: &Value, position: Option<&str>) -> Option<Value> {
    let champion_id = champion["id"].as_i64().filter(|id| *id > 0)?;
    let tier = tier_letter(stats)?;
    let games = stats["play"].as_i64().unwrap_or(0).max(0);
    let win_rate = stats["win_rate"].as_f64().unwrap_or_else(|| {
        let wins = f(&stats["win"]);
        if games > 0 {
            wins / games as f64
        } else {
            0.0
        }
    });
    let rank = stats["tier_data"]["rank"]
        .as_i64()
        .or_else(|| stats["rank"].as_i64())
        .unwrap_or(0)
        .max(0);
    Some(json!({
        "championId": champion_id,
        "tier": tier,
        "winRate": win_rate,
        "pickRate": f(&stats["pick_rate"]),
        "games": games,
        "rank": rank,
        "position": position,
    }))
}

fn normalized_stats<'a>(champion: &'a Value, queue: &str, role: Option<&str>) -> Option<&'a Value> {
    if queue == "SR" {
        if let Some(role) = role {
            return champion["positions"]
                .as_array()?
                .iter()
                .find(|position| position["name"].as_str() == Some(role))
                .map(|position| &position["stats"]);
        }
    }
    champion
        .get("average_stats")
        .filter(|stats| stats.is_object())
}

pub(crate) fn normalized_tier_rank(tier: &Value) -> u8 {
    match tier.as_str().unwrap_or("") {
        "S" => 0,
        "A" => 1,
        "B" => 2,
        "C" => 3,
        "D" => 4,
        _ => 9,
    }
}

fn normalize_tier_list(raw: &Value, queue: &str, role: Option<&str>) -> anyhow::Result<Value> {
    let champions = raw["data"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("unerwartetes Antwortformat"))?;
    let position = (queue == "SR").then_some(role).flatten();
    let mut entries: Vec<Value> = champions
        .iter()
        .filter(|champion| champion["is_rip"].as_bool() != Some(true))
        .filter_map(|champion| {
            let stats = normalized_stats(champion, queue, role)?;
            normalized_tier_entry(champion, stats, position)
        })
        .collect();
    entries.sort_by(|a, b| {
        normalized_tier_rank(&a["tier"])
            .cmp(&normalized_tier_rank(&b["tier"]))
            .then_with(|| {
                let a_rank = a["rank"]
                    .as_i64()
                    .filter(|rank| *rank > 0)
                    .unwrap_or(i64::MAX);
                let b_rank = b["rank"]
                    .as_i64()
                    .filter(|rank| *rank > 0)
                    .unwrap_or(i64::MAX);
                a_rank.cmp(&b_rank)
            })
            .then_with(|| {
                f(&b["winRate"])
                    .partial_cmp(&f(&a["winRate"]))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    anyhow::ensure!(!entries.is_empty(), "keine Tier-Daten für diesen Filter");

    Ok(json!({
        "source": "op.gg",
        "queue": queue,
        "position": position,
        "patch": raw["meta"]["version"].as_str().unwrap_or(""),
        "updated": raw["meta"]["cached_at"]
            .as_str()
            .or_else(|| raw["meta"]["analyzed_at"].as_str())
            .unwrap_or(""),
        "champions": entries,
    }))
}

// The canonical tier value from the UI (gold|platinum|emerald|diamond|master|
// grandmaster|challenger|all) is mapped to each provider's own format. Unknown
// tier strings fall back to Emerald+ (the ranked solo/duo focus) instead of
// failing. Where a provider lacks a bucket, the nearest supported one is used,
// as documented per function.
//
// Rank order (ascending): gold < platinum < emerald < diamond < master <
// grandmaster < challenger. A "+" bucket means that rank and above.
fn opgg_tier(t: &str) -> &'static str {
    // op.gg has its own bucket for every SR rank, including separate
    // Grandmaster and Challenger filters, so no downgrade is needed.
    match t {
        "all" => "all",
        "gold" => "gold_plus",
        "platinum" => "platinum_plus",
        "diamond" => "diamond_plus",
        "master" => "master_plus",
        "grandmaster" => "grandmaster",
        "challenger" => "challenger",
        _ => "emerald_plus",
    }
}
fn blitz_tier(t: &str) -> &'static str {
    match t {
        // blitz has no real "all" bucket for solo queue builds and no ranks below
        // Platinum, so gold, platinum and all all map to Platinum+ (the widest
        // bucket available).
        "all" | "platinum" | "gold" => "PLATINUM+",
        "diamond" => "DIAMOND+",
        // blitz has no separate Grandmaster or Challenger filter, so the highest
        // bucket available is Master+.
        "master" | "grandmaster" | "challenger" => "MASTER+",
        _ => "EMERALD+",
    }
}
fn deeplol_tier(t: &str) -> &'static str {
    match t {
        // "All" switches this API to the ARAM bucket. For SR, Emerald+ is the
        // widest verified bucket. The origin names emerald explicitly, never the
        // requested gold value.
        "all" | "gold" => "Emerald+",
        "platinum" => "Platinum+",
        "diamond" => "Diamond+",
        // deeplol has no separate Grandmaster or Challenger filter, so the
        // highest bucket available is Master+.
        "master" | "grandmaster" | "challenger" => "Master+",
        _ => "Emerald+",
    }
}

/// The canonical Deeplol rank that the requested bucket actually resolves to.
/// gold and all resolve to Emerald+, so the origin must say emerald, never gold.
fn deeplol_actual_tier(tier: &str) -> &'static str {
    match deeplol_tier(tier) {
        "Emerald+" => "emerald",
        "Platinum+" => "platinum",
        "Diamond+" => "diamond",
        "Master+" => "master",
        _ => "emerald",
    }
}

fn ids_vec(v: &Value) -> Vec<i64> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    x.as_i64()
                        .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 1/2/3/4 -> Q/W/E/R
pub(crate) fn skill_letter(n: i64) -> &'static str {
    match n {
        1 => "Q",
        2 => "W",
        3 => "E",
        4 => "R",
        _ => "?",
    }
}

const OPGG_POSITIONS: [&str; 5] = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];

async fn opgg_fetch(slug: &str, pos: &str, tier: &str, region: &str) -> anyhow::Result<Value> {
    let mut last = anyhow::anyhow!("kein Slug-Kandidat");
    for cand in slug_candidates(slug) {
        match get_json(&format!(
            "https://lol-api-champion.op.gg/api/{region}/champions/ranked/{cand}/{pos}?tier={tier}"
        ))
        .await
        {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

async fn opgg(slug: &str, position: &str, tier: &str, region: &str) -> anyhow::Result<Value> {
    let tier = opgg_tier(tier);
    // AUTO: query once with any lane, read the most played lane from the response
    // (summary.positions is champion-wide), then query again if needed.
    let mut pos = if position == "AUTO" { "MID" } else { position }.to_string();
    let mut v = opgg_fetch(slug, &pos, tier, region).await?;
    if position == "AUTO" {
        let best = v["data"]["summary"]["positions"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|p| p["name"].as_str())
            .map(String::from);
        if let Some(best) = best {
            if best != pos {
                pos = best;
                v = opgg_fetch(slug, &pos, tier, region).await?;
            }
        }
    }
    Ok(opgg_normalize(&v, &pos))
}

/// Builds the op.gg mode endpoints in one place, so Mayhem never accidentally
/// queries the regular ARAM item pool.
fn opgg_mode_url(position: &str, cand: &str, tier: &str, region: &str) -> String {
    match position {
        "ARENA" => format!(
            "https://lol-api-champion.op.gg/api/{region}/champions/arena/{cand}"
        ),
        "MAYHEM" => format!(
            "https://lol-api-champion.op.gg/api/{region}/champions/aram_mayhem_classic/{cand}/none?tier={tier}"
        ),
        _ => format!(
            "https://lol-api-champion.op.gg/api/{region}/champions/aram/{cand}/none?tier={tier}"
        ),
    }
}

/// ARAM, Arena and Mayhem via the op.gg champion API (mode in the path, not a lane).
async fn opgg_aram(slug: &str, position: &str, tier: &str, region: &str) -> anyhow::Result<Value> {
    let tier = opgg_tier(tier);
    let mut last = anyhow::anyhow!("kein Slug-Kandidat");
    for cand in slug_candidates(slug) {
        let region_attempts = if position == "ARENA" && region != "GLOBAL" {
            2
        } else {
            1
        };
        for request_region in [region, "GLOBAL"].into_iter().take(region_attempts) {
            let url = opgg_mode_url(position, &cand, tier, request_region);
            match get_json(&url).await {
                Ok(v) => {
                    let mut value = opgg_normalize(&v, position);
                    value["metadata"] = json!({"region_actual":request_region,
                        "tier_actual":if position == "ARENA" { "all" } else { tier.strip_suffix("_plus").unwrap_or(tier) },
                        "queue_actual":position, "endpoint":url});
                    return Ok(value);
                }
                Err(e) => last = e,
            }
        }
    }
    Err(last)
}

// The current Mayhem API mode is not published (422); the public website
// publishes recommendation rows in Next Flight. Decode JSON only, never JS.
fn flight_values(html: &str) -> anyhow::Result<BTreeMap<String, Value>> {
    anyhow::ensure!(html.len() <= 8 * 1024 * 1024, "schema: page too large");
    let mut flight = String::new();
    let marker = "self.__next_f.push(";
    for part in html.split(marker).skip(1) {
        let Some(end) = part.find("</script>") else {
            continue;
        };
        let encoded = part[..end]
            .trim()
            .trim_end_matches(';')
            .trim_end_matches(')');
        if let Ok(value) = serde_json::from_str::<Value>(encoded) {
            if let Some(text) = value[1].as_str() {
                flight.push_str(text);
            }
        }
    }
    let mut values = BTreeMap::new();
    for line in flight.lines() {
        if let Some((id, data)) = line.split_once(':') {
            if let Ok(value) = serde_json::from_str::<Value>(data) {
                values.insert(id.to_owned(), value);
            }
        }
    }
    anyhow::ensure!(!values.is_empty(), "schema: missing public Flight data");
    Ok(values)
}

fn walk_flight(
    value: &Value,
    values: &BTreeMap<String, Value>,
    depth: usize,
    budget: &mut usize,
    visit: &mut impl FnMut(&Value),
) {
    if depth > 48 || *budget == 0 {
        return;
    }
    *budget -= 1;
    visit(value);
    match value {
        Value::Array(rows) => {
            for row in rows {
                walk_flight(row, values, depth + 1, budget, visit);
            }
        }
        Value::Object(object) => {
            for child in object.values() {
                walk_flight(child, values, depth + 1, budget, visit);
            }
        }
        Value::String(reference) => {
            let id = reference
                .strip_prefix("$L")
                .or_else(|| reference.strip_prefix('$'));
            if let Some(target) = id.and_then(|id| values.get(id)) {
                walk_flight(target, values, depth + 1, budget, visit);
            }
        }
        _ => {}
    }
}

fn parse_opgg_mayhem_page(html: &str, slug: &str) -> anyhow::Result<Value> {
    let values = flight_values(html)?;
    let mut patch = None;
    let mut region = None;
    let mut champion_id = None;
    let mut champion_key = false;
    let mut source_mode = None;
    let mut rows: BTreeMap<String, Value> = BTreeMap::new();
    let mut budget = 200_000;
    let inline_values = BTreeMap::new();
    for value in values.values() {
        walk_flight(value, &inline_values, 0, &mut budget, &mut |value| {
            if value["main"] == "modes" && value["sub"] == "aram_mayhem" {
                patch = value["params"]["game_patch_version"]
                    .as_str()
                    .map(str::to_owned);
                region = value["params"]["game_region"]
                    .as_str()
                    .map(str::to_ascii_uppercase);
            }
            if value["championKey"] == slug {
                champion_key = true;
            }
            if value["championName"] == slug {
                source_mode = value["type"].as_str().map(str::to_owned);
            }
            if value["key"] == slug {
                champion_id = value["champion_id"]
                    .as_i64()
                    .or_else(|| value["id"].as_i64());
            }
            if let Some(array) = value.as_array() {
                if let Some(key) = array.get(2).and_then(Value::as_str) {
                    if ["core_items_", "starter_items_", "boots_"]
                        .iter()
                        .any(|prefix| key.starts_with(prefix))
                    {
                        rows.entry(key.to_owned()).or_insert_with(|| value.clone());
                    }
                }
            }
        });
    }
    anyhow::ensure!(budget > 0, "schema: Flight traversal limit");
    anyhow::ensure!(
        champion_key && champion_id.is_some() && patch.is_some(),
        "context-mismatch: Mayhem page identity"
    );
    anyhow::ensure!(
        source_mode.as_deref() == Some("aram_mayhem"),
        "source-context-unverified: Mayhem page uses a different statistical source mode"
    );
    let mut out = json!({"provider":"op.gg", "championId":champion_id, "patch":patch,
        "position":"MAYHEM", "positions":["MAYHEM"], "core":[], "starter":[], "boots":[],
        "runePages":[], "spells":[], "skills":null, "late":[], "itemPopularity":[],
        "metadata":{"modeVariant":null, "queue_actual":"MAYHEM", "region_actual":region,
            "tier_actual":"all", "population":"provider-recommendation", "statisticsScope":"recommendation",
            "access":"public_html", "sourceMode":source_mode, "queueId":null}});
    for (key, row) in rows {
        let mut ids = Vec::new();
        let mut budget = 20_000;
        walk_flight(&row, &values, 0, &mut budget, &mut |value| {
            if value["metaType"] == "item" {
                if let Some(id) = value["metaId"].as_i64().filter(|id| *id > 0) {
                    ids.push(id);
                }
            }
        });
        anyhow::ensure!(budget > 0, "schema: Flight row traversal limit");
        let section = if key.starts_with("core_items_") {
            "core"
        } else if key.starts_with("starter_items_") {
            "starter"
        } else {
            "boots"
        };
        if !ids.is_empty() {
            let rows = out[section].as_array_mut().expect("initialized section");
            let mut identity = ids.clone();
            identity.sort_unstable();
            if !rows.iter().any(|row| {
                let mut previous = ids_vec(&row["ids"]);
                previous.sort_unstable();
                previous == identity
            }) {
                rows.push(json!({"ids":ids, "pickRate":null, "winRate":null, "games":null}));
            }
        }
    }
    sanitize_rec(&mut out)?;
    Ok(out)
}

async fn opgg_mayhem_page(slug: &str, tier: &str, region: &str) -> anyhow::Result<Value> {
    let slug = trends_slug(slug)?;
    let url = format!(
        "https://op.gg/lol/modes/aram-mayhem/{slug}/build?region={}&tier={}",
        region.to_ascii_lowercase(),
        opgg_tier(tier)
    );
    let html = get_text(&url).await?;
    let mut value = parse_opgg_mayhem_page(&html, &slug)?;
    value["metadata"]["endpoint"] = json!(url);
    Ok(value)
}

/// Merges item orders into builds, then prefers the most distinct alternatives.
/// A later relaxed pass still returns up to four useful variants when Mayhem
/// data is thin.
pub(crate) fn distinct_item_builds(arr: &Value, limit: usize) -> Vec<Value> {
    let Some(entries) = arr.as_array() else {
        return Vec::new();
    };

    let mut grouped: BTreeMap<Vec<i64>, Value> = BTreeMap::new();
    for entry in entries {
        let ids = ids_vec(&entry["ids"]);
        if ids.is_empty() {
            continue;
        }
        let mut canonical = ids.clone();
        canonical.sort_unstable();
        canonical.dedup();
        if canonical.len() != ids.len() {
            continue;
        }
        // Buy orders can share the same matches. Never sum them: each item set
        // keeps only its largest single row.
        let games = entry["play"].as_u64();
        let replace = grouped
            .get(&canonical)
            .is_none_or(|old| games > old["games"].as_u64());
        if replace {
            let win_rate = entry["win"]
                .as_f64()
                .zip(games)
                .filter(|(wins, games)| *games > 0 && *wins >= 0.0 && *wins <= *games as f64)
                .map(|(wins, games)| wins / games as f64);
            grouped.insert(
                canonical,
                json!({"ids":ids, "games":games,
                "pickRate":entry["pick_rate"], "winRate":win_rate}),
            );
        }
    }
    let mut candidates: Vec<Value> = grouped.into_values().collect();
    candidates.sort_by(|a, b| {
        b["games"]
            .as_u64()
            .cmp(&a["games"].as_u64())
            .then_with(|| a["ids"].to_string().cmp(&b["ids"].to_string()))
    });

    // Weigh popularity against distinctness. A build that differs clearly from
    // the ones already chosen beats a more popular near-twin, but never a
    // multiple of its games.
    let mut selected: Vec<Value> = Vec::new();
    while selected.len() < limit {
        let mut best: Option<(f64, i64, Value)> = None;
        for candidate in &candidates {
            if selected
                .iter()
                .any(|chosen: &Value| chosen["ids"] == candidate["ids"])
            {
                continue;
            }
            let candidate_ids = ids_vec(&candidate["ids"]);
            let overlap = selected
                .iter()
                .map(|chosen| {
                    let chosen_ids = ids_vec(&chosen["ids"]);
                    let shared = candidate_ids
                        .iter()
                        .filter(|id| chosen_ids.contains(id))
                        .count();
                    let min_len = candidate_ids.len().min(chosen_ids.len()).max(1);
                    shared as f64 / min_len as f64
                })
                .fold(0.0_f64, f64::max);
            // A subset or superset of a chosen build is the same item set.
            if overlap >= 1.0 {
                continue;
            }
            let games = candidate["games"].as_i64().unwrap_or(0);
            let score = games as f64 * (1.0 - overlap);
            let better = match &best {
                None => true,
                Some((best_score, best_games, _)) => {
                    score > *best_score + 1e-9
                        || ((score - *best_score).abs() <= 1e-9 && games > *best_games)
                }
            };
            if better {
                best = Some((score, games, candidate.clone()));
            }
        }
        match best {
            Some((_, _, candidate)) => selected.push(candidate),
            None => break,
        }
    }
    selected.sort_by(|left, right| {
        right["games"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&left["games"].as_i64().unwrap_or(0))
    });
    selected
}

/// Normalizes an op.gg response (`data` + `meta`) into the shared schema.
/// Used by ranked (opgg) and by ARAM/Arena/Mayhem (opgg_aram).
fn opgg_normalize(v: &Value, position: &str) -> Value {
    let d = &v["data"];
    let is_mode = position == "ARAM" || position == "ARENA" || position == "MAYHEM";
    let positions: Vec<String> = if is_mode {
        vec![position.to_string()]
    } else {
        let p: Vec<String> = d["summary"]["positions"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x["name"].as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if p.is_empty() {
            OPGG_POSITIONS.iter().map(|s| s.to_string()).collect()
        } else {
            p
        }
    };

    // Rune pages: top two by games, each using the most popular concrete build
    let rune_pages: Vec<Value> = d["rune_pages"]
        .as_array()
        .map(|a| {
            a.iter()
                .take(2)
                .filter_map(|p| {
                    let b = p["builds"].as_array()?.first()?;
                    Some(json!({
                        "runes": ids_vec(&b["primary_rune_ids"]),
                        "secondary": ids_vec(&b["secondary_rune_ids"]),
                        "shards": ids_vec(&b["stat_mod_ids"]),
                        "pickRate": f(&p["pick_rate"]),
                        "winRate": f(&p["win"]) / f(&p["play"]).max(1.0),
                        "games": p["play"].as_i64().unwrap_or(0),
                    }))
                })
                .collect()
        })
        .unwrap_or_default();

    let top_rates = |arr: &Value, n: usize| -> Vec<Value> {
        arr.as_array()
            .map(|a| {
                a.iter()
                    .take(n)
                    .map(|x| {
                        json!({
                            "ids": ids_vec(&x["ids"]),
                            "pickRate": f(&x["pick_rate"]),
                            "winRate": f(&x["win"]) / f(&x["play"]).max(1.0),
                            "games": x["play"].as_i64().unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    // Skill priority and most popular concrete order (fallback: mastery build)
    let skills = {
        let m = d["skill_masteries"].as_array().and_then(|a| a.first());
        let order_from = |v: &Value| -> Vec<String> {
            v.as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut order = order_from(
            &d["skills"]
                .as_array()
                .and_then(|a| a.first())
                .map(|s| s["order"].clone())
                .unwrap_or(Value::Null),
        );
        if order.is_empty() {
            if let Some(m) = m {
                order = order_from(
                    &m["builds"]
                        .as_array()
                        .and_then(|a| a.first())
                        .map(|b| b["order"].clone())
                        .unwrap_or(Value::Null),
                );
            }
        }
        m.map(|m| {
            json!({
                "priority": m["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>()).unwrap_or_default(),
                "order": order,
                "pickRate": f(&m["pick_rate"]),
                "winRate": f(&m["win"]) / f(&m["play"]).max(1.0),
            })
        })
        .unwrap_or(Value::Null)
    };

    // Late items: single options, deduplicated
    let mut late: Vec<i64> = Vec::new();
    if let Some(arr) = d["last_items"].as_array() {
        for x in arr.iter().take(8) {
            for id in ids_vec(&x["ids"]) {
                if !late.contains(&id) {
                    late.push(id);
                }
            }
        }
    }

    let item_popularity: Vec<Value> = d["last_items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let ids = row["ids"].as_array().filter(|ids| ids.len() == 1)?;
            let id = ids[0].as_i64().filter(|id| *id > 0)?;
            let rate = row["pick_rate"]
                .as_f64()
                .filter(|rate| rate.is_finite() && *rate >= 0.0)?;
            Some(json!({"id":id,"pickRate":rate,"games":row["play"].as_u64(),
                "metric":"last-item-pick-rate","source":"op.gg:last_items"}))
        })
        .collect();
    let mut out = json!({
        "provider": "op.gg",
        "championId": d["summary"]["id"],
        "patch": v["meta"]["version"].as_str().filter(|patch| !patch.is_empty()),
        "position": position,
        "positions": positions,
        "runePages": rune_pages,
        "spells": top_rates(&d["summoner_spells"], 2),
        "skills": skills,
        "starter": top_rates(&d["starter_items"], 2),
        "boots": top_rates(&d["boots"], 2),
        "core": distinct_item_builds(&d["core_items"], 4),
        "prism": top_rates(&d["prism_items"], 3),
        "late": late,
        "itemPopularity": item_popularity,
        "trends": opgg_api_trends(v, position),
    });
    strip_restricted_outcomes(&mut out, position);
    out
}

async fn opgg_synergies(
    slug: &str,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let tier = opgg_tier(tier);
    let mut initial_main = None;
    // Synergies need a concrete lane. For AUTO, resolve the lane first.
    let pos = if position == "AUTO" {
        let v = opgg_fetch(slug, "MID", tier, region).await?;
        let pos = v["data"]["summary"]["positions"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|p| p["name"].as_str())
            .unwrap_or("MID")
            .to_string();
        if pos == "MID" {
            initial_main = Some(v);
        }
        pos
    } else {
        position.to_string()
    };
    let v = {
        let mut res = Err(anyhow::anyhow!("kein Slug-Kandidat"));
        for cand in slug_candidates(slug) {
            res = get_json(&format!(
                "https://lol-api-champion.op.gg/api/{region}/champions/ranked/{cand}/{pos}/synergies?tier={tier}"
            ))
            .await;
            if res.is_ok() {
                break;
            }
        }
        res?
    };
    let mut synergies: Vec<Value> = v["data"]
        .as_array()
        .map(|a| {
            a.iter()
                // Keep the minimum games low. A high threshold would leave
                // unpopular champions with no synergies at all.
                .filter(|s| s["play"].as_i64().unwrap_or(0) >= 50)
                .map(|s| {
                    json!({
                        "championId": s["synergy_champion_id"],
                        "position": s["synergy_position"],
                        "winRate": f(&s["win_rate"]),
                        "games": s["play"],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    synergies.sort_by(|a, b| f(&b["winRate"]).partial_cmp(&f(&a["winRate"])).unwrap());
    synergies.truncate(8);

    // Both matchup sides come from the same lane-scoped OP.GG dataset: highest
    // own win rate is favored, lowest is counter. This keeps the frontend from
    // showing team synergies as opponents.
    let main = match initial_main {
        Some(main) => main,
        None => opgg_fetch(slug, &pos, tier, region).await?,
    };
    let matchups: Vec<Value> = main["data"]["counters"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    json!({
                        "championId": c["champion_id"],
                        // The endpoint is lane-scoped. Keep the context so both
                        // renderers reject stale or wrong roles.
                        "position": pos.as_str(),
                        "winRate": f(&c["win"]) / f(&c["play"]).max(1.0),
                        "games": c["play"],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(matchup_envelope(&pos, synergies, matchups))
}

/// Response envelope for the synergy and matchup query. `matchups` is the FULL
/// lane-scoped list, sorted by games descending. `favored` (top 8 by win rate)
/// and `counters` (bottom 8 by win rate) are derived from it. The full list stays
/// in the envelope on purpose: the draft board shows the win rate against the
/// specific lane opponent, which is usually in neither top nor bottom 8. Pure and
/// testable.
fn matchup_envelope(pos: &str, synergies: Vec<Value>, mut matchups: Vec<Value>) -> Value {
    let mut favored = matchups.clone();
    favored.sort_by(|a, b| f(&b["winRate"]).partial_cmp(&f(&a["winRate"])).unwrap());
    favored.truncate(8);
    let mut counters = matchups.clone();
    counters.sort_by(|a, b| f(&a["winRate"]).partial_cmp(&f(&b["winRate"])).unwrap());
    counters.truncate(8);
    matchups.sort_by(|a, b| f(&b["games"]).partial_cmp(&f(&a["games"])).unwrap());

    json!({
        "source": "op.gg", "position": pos,
        "synergies": synergies, "favored": favored, "counters": counters,
        "matchups": matchups,
    })
}

fn blitz_mayhem_normalize(raw: &Value, champion_id: i64) -> anyhow::Result<Value> {
    anyhow::ensure!(
        raw["meta"]["query"] == "aram_mayhem_champion",
        "context-mismatch: Blitz mode"
    );
    let row = raw["data"]
        .as_array()
        .and_then(|rows| {
            rows.iter().find(|row| {
                row["champion_id"]
                    .as_i64()
                    .or_else(|| row["champion_id"].as_str()?.parse().ok())
                    == Some(champion_id)
            })
        })
        .ok_or_else(|| anyhow::anyhow!("context-mismatch: Blitz champion"))?;
    let mut items: Vec<Value> = row["data"]["items"].as_object().into_iter().flatten().filter_map(|(id, item)| {
        let id = id.parse::<i64>().ok().filter(|id| *id > 0)?;
        // Public TierIcon (nIXzKzVX2.js): [s,a,b,c,d,none][tier-1].
        let code = item["tier"].as_u64()?;
        let tier = code.checked_sub(1).and_then(|index| ["S","A","B","C","D"].get(index as usize)).copied()?;
        Some(json!({"id":id,"tier":tier,"sourceTier":code,"metric":"provider-tier",
            "source":"blitz:aram_mayhem_champion","patch":row["patch"],"championId":champion_id,"mode":"MAYHEM"}))
    }).collect();
    items.sort_by_key(|item| (item["sourceTier"].as_u64(), item["id"].as_i64()));
    anyhow::ensure!(!items.is_empty(), "empty: Mayhem item recommendations");
    Ok(
        json!({"provider":"blitz.gg","championId":champion_id,"position":"MAYHEM","positions":["MAYHEM"],
        "patch":row["patch"].as_str().filter(|patch| !patch.is_empty()),"itemRecommendations":items,"itemPopularity":[],
        "core":[],"starter":[],"boots":[],"late":[],"runePages":[],"spells":[],"skills":null,
        "metadata":{"queue_actual":"MAYHEM","modeVariant":null,"region_actual":"GLOBAL","tier_actual":"all",
            "population":"champion-item-tiers","statisticsScope":"provider-tier","sourceDate":row["dt"],
            "endpoint":"https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion"}}),
    )
}

async fn blitz_mayhem(champion_id: i64) -> anyhow::Result<Value> {
    let url = format!("https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id={champion_id}");
    blitz_mayhem_normalize(&get_json(&url).await?, champion_id)
}

fn blitz_pos(p: &str) -> &str {
    match p {
        "ADC" => "BOT",
        other => other,
    }
}

fn blitz_pos_back(p: &str) -> &str {
    match p {
        "BOT" | "BOTTOM" => "ADC",
        "MIDDLE" => "MID",
        "UTILITY" => "SUPPORT",
        other => other,
    }
}

/// itemIds arrive either as a CSV string or as an array, depending on the field. Both become Vec<i64>.
fn blitz_ids(x: &Value, key: &str) -> Vec<i64> {
    if let Some(s) = x[key].as_str() {
        s.split(',').filter_map(|p| p.trim().parse().ok()).collect()
    } else {
        ids_vec(&x[key])
    }
}

/// Known boot item IDs, including tier 1. Blitz has no separate boots breakdown,
/// so boots are detected from the item paths. New boots must be added here.
/// Unknown IDs are not treated as boots.
const BOOTS_IDS: &[i64] = &[1001, 3006, 3009, 3010, 3020, 3047, 3111, 3117, 3158];

async fn blitz(
    champion_id: i64,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let btier = blitz_tier(tier).replace('+', "%2B");
    let mut role_region = if region == "GLOBAL" { "WORLD" } else { region };
    let pos = if position == "AUTO" {
        let mut found = None;
        for request_region in [role_region, "WORLD"]
            .into_iter()
            .take(if role_region == "WORLD" { 1 } else { 2 })
        {
            let v = get_json(&format!(
                "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/champion_postmatch_stats?queue_id=RANKED_SOLO_5X5&tier={btier}&region={request_region}&columns=champion_id%2Cindividual_position%2Crole_pct_games%2Cis_most_popular_role%2Cgames&champion_id={champion_id}"
            )).await;
            let Ok(v) = v else { continue };
            let row = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| {
                    row["individual_position"]
                        .as_str()
                        .is_some_and(|role| OPGG_POSITIONS.contains(&blitz_pos_back(role)))
                })
                .max_by_key(|row| {
                    (
                        row["is_most_popular_role"] == true,
                        row["games"].as_u64().unwrap_or(0),
                    )
                });
            if let Some(role) = row.and_then(|row| row["individual_position"].as_str()) {
                found = Some(blitz_pos(blitz_pos_back(role)).to_string());
                role_region = request_region;
                break;
            }
        }
        found.ok_or_else(|| anyhow::anyhow!("keine Blitz-Rolle verfügbar"))?
    } else {
        blitz_pos(position).to_string()
    };

    // The Standard build tier is NOT a rank. Neither the region nor the rank of
    // the role request is applied as a filter to the global builds.
    let v = get_json(&format!(
        "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/champion_builds_tags?champion_id={champion_id}&queue_id=RANKED_SOLO_5X5&build_tier=Standard&individual_position={pos}"
    )).await?;
    let mut value = blitz_normalize(&v, &pos)?;
    anyhow::ensure!(
        v["data"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(|row| {
                let id = row["champion_id"]
                    .as_i64()
                    .or_else(|| row["champion_id"].as_str()?.parse().ok());
                id.is_none_or(|id| id == champion_id)
                    && row["queue_id"]
                        .as_str()
                        .is_none_or(|queue| queue == "RANKED_SOLO_5X5")
            })),
        "context-mismatch: blitz champion or mode"
    );
    value["championId"] = json!(champion_id);
    value["metadata"] = json!({"region_actual":"GLOBAL", "tier_actual":"all", "queue_actual":"SR", "roleRegion":role_region, "roleTier":tier});
    Ok(value)
}

/// Normalizes a blitz response (`champion_builds_tags`) into the shared schema.
/// Pure (no network), so it is testable with fixtures. `pos` is the blitz lane
/// ("TOP".."BOT"), mapped back for the position field.
fn blitz_normalize(v: &Value, pos: &str) -> anyhow::Result<Value> {
    let builds = v["data"].as_array().cloned().unwrap_or_default();
    let b = builds
        .iter()
        .max_by_key(|b| b["games"].as_i64().unwrap_or(0))
        .ok_or_else(|| anyhow::anyhow!("kein Build für diese Lane"))?;

    // Rebuild the rune page. The keystone (its own field) sets the primary tree.
    // runes[].index: 0-2 are primary rows, 3-4 are secondary rows.
    let keystone = b["keystone"]
        .as_array()
        .and_then(|a| a.iter().max_by_key(|k| k["games"].as_i64().unwrap_or(0)));
    let (ks_id, primary_tree) = keystone
        .map(|k| {
            (
                k["keystone_id"].as_i64().unwrap_or(0),
                k["treeId"].as_i64().unwrap_or(0),
            )
        })
        .unwrap_or((0, 0));

    let runes = b["runes"].as_array().cloned().unwrap_or_default();
    let top_at = |idx: i64, tree: Option<i64>| -> Option<i64> {
        runes
            .iter()
            .filter(|r| r["index"].as_i64() == Some(idx))
            .filter(|r| tree.is_none_or(|t| r["treeId"].as_i64() == Some(t)))
            .max_by_key(|r| r["games"].as_i64().unwrap_or(0))
            .and_then(|r| r["runeId"].as_i64())
    };
    let mut page_runes = vec![ks_id];
    for idx in 0..3 {
        if let Some(id) = top_at(idx, Some(primary_tree)) {
            page_runes.push(id);
        }
    }
    // Secondary tree: the tree (not the primary one) with the most games under index 3+4
    let mut tree_games: HashMap<i64, i64> = HashMap::new();
    for r in runes
        .iter()
        .filter(|r| matches!(r["index"].as_i64(), Some(3) | Some(4)))
    {
        let t = r["treeId"].as_i64().unwrap_or(0);
        if t != primary_tree {
            *tree_games.entry(t).or_insert(0) += r["games"].as_i64().unwrap_or(0);
        }
    }
    let sec_tree = tree_games
        .into_iter()
        .max_by_key(|(_, g)| *g)
        .map(|(t, _)| t);
    let mut secondary = Vec::new();
    if let Some(t) = sec_tree {
        for idx in [3, 4] {
            if let Some(id) = top_at(idx, Some(t)) {
                secondary.push(id);
            }
        }
    }
    // Shards: the most popular choice per slot
    let shard = |key: &str| -> Option<i64> {
        b["shards"][key]
            .as_array()
            .and_then(|a| a.iter().max_by_key(|s| s["games"].as_i64().unwrap_or(0)))
            .and_then(|s| {
                s["shard_id"]
                    .as_str()
                    .and_then(|x| x.parse().ok())
                    .or_else(|| s["shard_id"].as_i64())
            })
    };
    let shards: Vec<i64> = ["offenseShard", "flexShard", "defenseShard"]
        .iter()
        .filter_map(|k| shard(k))
        .collect();

    let rate_rows = |arr: &Value, ids_key: &str, n: usize| -> Vec<Value> {
        arr.as_array()
            .map(|a| {
                let mut rows: Vec<&Value> = a.iter().collect();
                rows.sort_by_key(|x| -(x["games"].as_i64().unwrap_or(0)));
                rows.iter()
                    .take(n)
                    .map(|x| {
                        let ids = blitz_ids(x, ids_key);
                        json!({
                            "ids": ids,
                            "pickRate": f(&x["pick_rate"]),
                            "winRate": f(&x["win_rate"]),
                            "games": x["games"].as_i64().unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    // Skill order: numbers become letters. Priority is the order in which the
    // skills (excluding R) reach their fifth point.
    let skills = b["skillOrders"]
        .as_array()
        .and_then(|a| a.iter().max_by_key(|s| s["games"].as_i64().unwrap_or(0)))
        .map(|s| {
            let order: Vec<i64> = ids_vec(&s["skillOrder"]);
            let letters: Vec<&str> = order.iter().map(|&n| skill_letter(n)).collect();
            let mut counts: HashMap<i64, i64> = HashMap::new();
            let mut priority = Vec::new();
            for &n in &order {
                if n == 4 {
                    continue;
                }
                let c = counts.entry(n).or_insert(0);
                *c += 1;
                if *c == 5 {
                    priority.push(skill_letter(n));
                }
            }
            // Backfill for skills without a fifth point (short games): ordered by
            // observed points, descending, not in a fixed Q/W/E sequence.
            let mut rest: Vec<i64> = [1, 2, 3]
                .into_iter()
                .filter(|&n| !priority.contains(&skill_letter(n)))
                .collect();
            rest.sort_by_key(|n| -counts.get(n).copied().unwrap_or(0));
            for n in rest {
                priority.push(skill_letter(n));
            }
            json!({
                "priority": priority,
                "order": letters,
                "pickRate": f(&s["pick_rate"]),
                "winRate": f(&s["win_rate"]),
            })
        })
        .unwrap_or(Value::Null);

    // Situational and late items: options after the core (top core path)
    let mut late: Vec<i64> = Vec::new();
    if let Some(sit) = b["situationalItems"].as_array() {
        for x in sit.iter().take(8) {
            for id in ids_vec(&x["itemIds"]) {
                if !late.contains(&id) {
                    late.push(id);
                }
            }
        }
    }
    if late.is_empty() {
        if let Some(core_top) = b["coreItems"]
            .as_array()
            .and_then(|a| a.iter().max_by_key(|x| x["games"].as_i64().unwrap_or(0)))
            .and_then(|x| x["itemIds"].as_str())
        {
            if let Some(opts) = b["itemsAfterCore"][core_top]["1"].as_array() {
                for x in opts.iter().take(6) {
                    for id in ids_vec(&x["itemIds"]) {
                        if !late.contains(&id) {
                            late.push(id);
                        }
                    }
                }
            }
        }
    }

    // Boots: unlike op.gg, blitz has no dedicated boots field. Boots sit inside
    // the item paths. Collect known boot IDs from core and situational items and
    // take the rates of the strongest match. These are approximate: they are the
    // rates of the item row, not of the boots alone. Keep the top two by games.
    let mut boots_by_id: HashMap<i64, (i64, f64, f64)> = HashMap::new();
    for src in ["coreItems", "situationalItems"] {
        if let Some(rows) = b[src].as_array() {
            for x in rows {
                let games = x["games"].as_i64().unwrap_or(0);
                for id in blitz_ids(x, "itemIds") {
                    if BOOTS_IDS.contains(&id) {
                        let e = boots_by_id.entry(id).or_insert((
                            games,
                            f(&x["win_rate"]),
                            f(&x["pick_rate"]),
                        ));
                        if games > e.0 {
                            *e = (games, f(&x["win_rate"]), f(&x["pick_rate"]));
                        }
                    }
                }
            }
        }
    }
    let mut boots: Vec<Value> = boots_by_id
        .into_iter()
        .map(|(id, (games, wr, pr))| json!({ "ids": [id], "pickRate": pr, "winRate": wr, "games": games }))
        .collect();
    // Sort by games, descending. ID is the deterministic tiebreaker.
    boots.sort_by(|a, b| {
        b["games"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["games"].as_i64().unwrap_or(0))
            .then(
                a["ids"][0]
                    .as_i64()
                    .unwrap_or(0)
                    .cmp(&b["ids"][0].as_i64().unwrap_or(0)),
            )
    });
    boots.truncate(2);

    Ok(json!({
        "provider": "blitz.gg",
        "patch": b["patch"].as_str().unwrap_or(""),
        "position": blitz_pos_back(pos),
        "positions": ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"],
        "runePages": [{
            "runes": page_runes,
            "secondary": secondary,
            "shards": shards,
            "pickRate": f(&b["pick_rate"]),
            "winRate": f(&b["win_rate"]),
            "games": b["games"].as_i64().unwrap_or(0),
        }],
        "spells": rate_rows(&b["summonerSpells"], "summonerSpellIds", 2),
        "skills": skills,
        "starter": rate_rows(&b["startingItems"], "itemIds", 2),
        "boots": boots,
        "core": rate_rows(&b["coreItems"], "itemIds", 4),
        "late": late,
    }))
}

fn deeplol_lane(p: &str) -> &str {
    match p {
        "TOP" => "Top",
        "JUNGLE" => "Jungle",
        "MID" => "Middle",
        "ADC" => "Bot",
        "SUPPORT" => "Supporter",
        other => other,
    }
}

fn deeplol_lane_back(l: &str) -> &str {
    match l {
        "Top" => "TOP",
        "Jungle" => "JUNGLE",
        "Middle" => "MID",
        "Bot" => "ADC",
        "Supporter" => "SUPPORT",
        other => other,
    }
}

/// Candidate game versions as "Major.Minor", newest first (at most two).
/// deeplol often lags Data Dragon by hours to a day after a patch, so the
/// previous version serves as the fallback.
async fn game_version_candidates(cache: &RecCache) -> anyhow::Result<Vec<String>> {
    game_version_candidates_with(cache, || {
        get_json("https://ddragon.leagueoflegends.com/api/versions.json")
    })
    .await
}

const VERSION_LIST_KEY: &str = "auto:v3:ddg:versions";

// Successful lists stay fresh for 1 h; failures never refresh or serve an expired list.
async fn game_version_candidates_with<F, Fut>(
    cache: &RecCache,
    fetch: F,
) -> anyhow::Result<Vec<String>>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<Value>>,
{
    let lock = source_lock(VERSION_LIST_KEY);
    let _guard = lock.lock().await;
    if let Some(value) = cache_get(cache, VERSION_LIST_KEY) {
        if let Ok(versions) = serde_json::from_value::<Vec<String>>(value) {
            if !versions.is_empty() {
                return Ok(versions);
            }
        }
    }
    let v = fetch().await?;
    let mut out: Vec<String> = Vec::new();
    for s in v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str())
    {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() >= 2 {
            let mm = format!("{}.{}", parts[0], parts[1]);
            if !out.contains(&mm) {
                out.push(mm);
                if out.len() == 2 {
                    break;
                }
            }
        }
    }
    anyhow::ensure!(!out.is_empty(), "keine Patch-Version");
    cache_put(cache, VERSION_LIST_KEY.to_string(), json!(out));
    Ok(out)
}

async fn deeplol(
    cache: &RecCache,
    champion_id: i64,
    position: &str,
    tier: &str,
) -> anyhow::Result<Value> {
    // Patch fallback: if the current version fails (deeplol not updated yet), retry
    // with the previous version. Otherwise every champion comes back empty for
    // hours after each patch.
    let mut last = anyhow::anyhow!("keine Patch-Version");
    for ver in game_version_candidates(cache).await? {
        match deeplol_at(champion_id, position, tier, &ver).await {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

async fn deeplol_at(
    champion_id: i64,
    position: &str,
    tier: &str,
    ver: &str,
) -> anyhow::Result<Value> {
    let dtier = deeplol_tier(tier).replace('+', "%2B");
    let v = get_json(&format!(
        "https://b2c-api-cdn.deeplol.gg/champion/build?platform_id=KR&champion_id={champion_id}&game_version={ver}&tier={dtier}"
    ))
    .await?;
    let mut value = deeplol_normalize(&v, position, ver, tier)?;
    anyhow::ensure!(
        v["champion_id"].as_i64().is_none_or(|id| id == champion_id),
        "context-mismatch: deeplol champion"
    );
    value["championId"] = json!(champion_id);
    Ok(value)
}

/// Normalizes a deeplol `champion/build` response into the shared schema.
/// Pure (no network), so it is testable with fixtures.
fn deeplol_normalize(v: &Value, position: &str, ver: &str, tier: &str) -> anyhow::Result<Value> {
    let lanes = v["build_by_lane"]
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("unerwartetes Antwortformat"))?;

    // Available SR lanes (Aram excluded). The response only contains lanes that were played.
    let mut available: Vec<(&String, &Value)> =
        lanes.iter().filter(|(k, _)| k.as_str() != "Aram").collect();
    available.sort_by_key(|(_, l)| -(l["games"].as_i64().unwrap_or(0)));
    anyhow::ensure!(!available.is_empty(), "keine Lane-Daten");

    let want = deeplol_lane(position);
    let (lane_name, lane) = available
        .iter()
        .find(|(k, _)| position != "AUTO" && k.as_str() == want)
        .or_else(|| (position == "AUTO").then(|| available.first()).flatten())
        .ok_or_else(|| anyhow::anyhow!("keine Daten für die angefragte Lane"))?;

    let lst = lane["build_lst"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("keine Builds"))?;
    // lst[0] is used below. An empty list would panic on network data.
    anyhow::ensure!(!lst.is_empty(), "leere Build-Liste");

    // Rune pages from the top builds. main_build and sub_build carry the tree ID
    // at position 0.
    let mut rune_pages = Vec::new();
    for e in lst.iter().take(2) {
        let r = &e["rune"];
        let main = ids_vec(&r["main_build"]);
        let sub = ids_vec(&r["sub_build"]);
        if main.len() >= 2 {
            rune_pages.push(json!({
                "runes": main[1..].to_vec(),
                "secondary": if sub.len() >= 2 { sub[1..].to_vec() } else { vec![] },
                "shards": ids_vec(&r["stat_build"]),
                "pickRate": f(&e["pick_rate"]),
                "winRate": if f(&r["win_rate"]) > 0.0 { f(&r["win_rate"]) } else { f(&e["win_rate"]) },
                "games": e["games"].as_i64().unwrap_or(0),
            }));
        }
    }

    let top = &lst[0];
    let full_build = ids_vec(&top["item"]["build"]);
    let core: Vec<Value> = lst
        .iter()
        .take(3)
        .map(|e| {
            let ids = ids_vec(&e["item"]["build"]);
            json!({
                "ids": ids.iter().take(3).collect::<Vec<_>>(),
                "pickRate": f(&e["pick_rate"]),
                "winRate": f(&e["win_rate"]),
                "games": e["games"].as_i64().unwrap_or(0),
            })
        })
        .collect();
    let late: Vec<i64> = full_build.iter().skip(3).cloned().collect();

    let spells: Vec<Value> = lst
        .iter()
        .take(2)
        .map(|e| {
            json!({
                "ids": ids_vec(&e["spell"]["build"]),
                "pickRate": f(&e["spell"]["pick_rate"]),
                "winRate": f(&e["spell"]["win_rate"]),
            })
        })
        .collect();

    let skills = {
        let s = &top["skill"];
        let prio: Vec<&str> = ids_vec(&s["build"])
            .iter()
            .map(|&n| skill_letter(n))
            .collect();
        let order: Vec<&str> = ids_vec(&s["detail"])
            .iter()
            .map(|&n| skill_letter(n))
            .collect();
        json!({
            "priority": prio,
            "order": order,
            "pickRate": f(&s["pick_rate"]),
            "winRate": f(&s["win_rate"]),
        })
    };

    let starter = vec![json!({
        "ids": ids_vec(&top["start_item"]["build"]),
        "pickRate": f(&top["start_item"]["pick_rate"]),
        "winRate": f(&top["start_item"]["win_rate"]),
    })];
    let boots = top["boots"]["item"]
        .as_i64()
        .map(|id| {
            vec![json!({
                "ids": [id],
                "pickRate": f(&top["boots"]["pick_rate"]),
                "winRate": f(&top["boots"]["win_rate"]),
            })]
        })
        .unwrap_or_default();

    // Sample size: the sum of lane games is the real population size (never
    // averaged). Deeplol does not provide champion-wide header values here.
    let lanes_sum: i64 = available
        .iter()
        .map(|(_, lane)| lane["games"].as_i64().unwrap_or(0))
        .sum();
    let actual_deeplol_tier = deeplol_actual_tier(tier);

    let positions: Vec<&str> = available
        .iter()
        .map(|(k, _)| deeplol_lane_back(k))
        .collect();

    let mut value = json!({
        "provider": "deeplol",
        "patch": ver,
        "position": deeplol_lane_back(lane_name),
        "positions": positions,
        "runePages": rune_pages,
        "spells": spells,
        "skills": skills,
        "starter": starter,
        "boots": boots,
        "core": core,
        "late": late,
        "matchupData": deeplol_matchups(&v["match_up"], position),
    });
    value["metadata"] = json!({"region_actual":"KR", "tier_actual": actual_deeplol_tier, "queue_actual":"SR", "population": lanes_sum});
    Ok(value)
}

/// Deeplol KR matchups from the same build payload. Here `win_rate` is the
/// champion's own win rate against that opponent. strong_against is favorable,
/// weak_against is unfavorable. favored is the top 8 strong, counters the top 8
/// weak, and matchups the full deduplicated list sorted by games descending.
/// Synergy partners come as numeric IDs; the consumer joins them via the ChampMap
/// and drops IDs it cannot map. Pure and testable with fixtures.
fn deeplol_matchups(match_up: &Value, position: &str) -> Value {
    if position == "ARAM" {
        return json!({"synergies": [], "favored": [], "counters": [], "matchups": []});
    }
    let entry = |row: &Value| {
        json!({
            "championId": row["enemy_champion_id"],
            "winRate": f(&row["win_rate"]),
            "matchRate": f(&row["match_rate"]),
            "games": row["games"],
        })
    };
    let rows = |key: &str| -> Vec<Value> {
        match_up[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| {
                row["games"].as_i64().unwrap_or(0) >= 150
                    && row["enemy_champion_id"].as_i64().is_some_and(|id| id > 0)
            })
            .map(entry)
            .collect()
    };
    let mut strong = rows("strong_against");
    strong.sort_by(|a, b| f(&b["winRate"]).partial_cmp(&f(&a["winRate"])).unwrap());
    let mut weak = rows("weak_against");
    weak.sort_by(|a, b| f(&a["winRate"]).partial_cmp(&f(&b["winRate"])).unwrap());

    let mut matchups: Vec<Value> = strong.iter().chain(weak.iter()).cloned().collect();
    matchups.sort_by(|a, b| f(&b["games"]).partial_cmp(&f(&a["games"])).unwrap());
    let mut seen = HashSet::new();
    matchups.retain(|row| row["championId"].as_i64().is_some_and(|id| seen.insert(id)));

    let mut favored: Vec<Value> = strong.into_iter().take(8).collect();
    let mut counters: Vec<Value> = weak.into_iter().take(8).collect();
    favored.retain(|row| {
        matchups
            .iter()
            .any(|kept| kept["championId"] == row["championId"])
    });
    counters.retain(|row| {
        matchups
            .iter()
            .any(|kept| kept["championId"] == row["championId"])
    });

    let synergies: Vec<Value> = match_up["synergy_champion"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| {
            row["teams"].as_i64().is_some_and(|id| id > 0)
                && row["games"].as_i64().unwrap_or(0) >= 150
        })
        .map(|row| {
            json!({
                "championId": row["teams"],
                "position": deeplol_lane_back(row["lane"].as_str().unwrap_or("")),
                "winRate": f(&row["win_rate"]),
                "pickRate": f(&row["pick_rate"]),
                "games": row["games"],
            })
        })
        .collect();

    json!({"synergies": synergies, "favored": favored, "counters": counters, "matchups": matchups})
}

async fn probuildstats(slug: &str, champion_id: i64) -> anyhow::Result<Value> {
    // Slug candidates are tried in the same order as for the other slug providers.
    let mut html = None;
    for cand in slug_candidates(slug) {
        let url = format!("https://probuildstats.com/champion/{cand}");
        if let Ok(text) = get_text(&url).await {
            html = Some(text);
            break;
        }
    }
    let html = html.ok_or_else(|| anyhow::anyhow!("Seite nicht erreichbar"))?;

    // Extract the Apollo cache that the SSR HTML embeds as window.__APOLLO_STATE__.
    let idx = html
        .find("window.__APOLLO_STATE__")
        .ok_or_else(|| anyhow::anyhow!("Apollo-State nicht gefunden (Layout geändert?)"))?;
    let start = html[idx..]
        .find('{')
        .map(|i| idx + i)
        .ok_or_else(|| anyhow::anyhow!("Apollo-State unlesbar"))?;
    let end = html[start..]
        .find("</script>")
        .map(|i| start + i)
        .ok_or_else(|| anyhow::anyhow!("Apollo-State unlesbar"))?;
    let txt = html[start..end].trim().trim_end_matches(';');
    let state: Value = serde_json::from_str(txt)?;

    let root = state["ROOT_QUERY"]
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("ROOT_QUERY fehlt"))?;
    let match_list = root
        .iter()
        .find(|(k, _)| k.starts_with("getProChampionMatchList"))
        .map(|(_, v)| &v["matchList"])
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow::anyhow!("Match-Liste fehlt"))?;

    let matches: Vec<Value> = match_list
        .iter()
        .filter(|m| m["championId"].as_i64() == Some(champion_id) || champion_id == 0)
        .take(15)
        .map(|m| {
            let r = &m["runes"];
            // Item path: purchases only (type 1), in chronological order.
            let mut buys: Vec<(i64, i64)> = m["itemPath"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|e| e["type"].as_i64() == Some(1))
                        .filter_map(|e| Some((e["timestamp"].as_i64()?, e["itemId"].as_i64()?)))
                        .collect()
                })
                .unwrap_or_default();
            buys.sort_by_key(|(t, _)| *t);
            let item_path: Vec<i64> = buys.into_iter().map(|(_, id)| id).collect();
            // The skill order arrives as one string ("QWQEQ…") and is split per level.
            let skill_order: Vec<String> = m["skillOrders"]
                .as_str()
                .map(|s| s.chars().map(|c| c.to_string()).collect())
                .unwrap_or_default();
            json!({
                "matchId": m["matchId"],
                "win": m["win"],
                "name": m["proInfo"]["officialName"].as_str()
                    .or(m["normalizedName"].as_str()).unwrap_or("?"),
                "team": m["currentTeam"],
                "league": m["proLeague"],
                "kills": m["totalKills"],
                "deaths": m["totalDeaths"],
                "assists": m["totalAssists"],
                "cs": m["cs"],
                "gold": m["gold"],
                "durationSec": m["matchDuration"],
                "timestamp": m["matchTimestamp"],
                "opponentChampionId": m["opponentChampionId"],
                "spells": m["summonerSpells"],
                "runes": {
                    "primary": [r["perk0"], r["perk1"], r["perk2"], r["perk3"]],
                    "secondary": [r["perk4"], r["perk5"]],
                    "shards": m["statShards"],
                    "primaryStyle": r["primaryStyle"],
                    "subStyle": r["subStyle"],
                },
                "skillOrder": skill_order,
                // Empty item slots are reported as 0.
                "finalBuild": m["finalBuild"].as_array().map(|a| {
                    a.iter().filter_map(|x| x.as_i64()).filter(|&x| x > 0).collect::<Vec<_>>()
                }).unwrap_or_default(),
                "itemPath": item_path,
            })
        })
        .collect();

    // An empty match list is a valid result. Only transport and parser errors
    // take the error path; the UI renders empty lists on purpose.
    Ok(json!({ "source": "probuildstats.com", "matches": matches }))
}

// Offline fixture tests (default `cargo test`, no network) run the pure
// normalizers against hand-trimmed, recorded provider responses. They include
// the regression case of an empty deeplol build list, which must not panic.
// Live network tests (`#[ignore]`, run with `cargo test -- --ignored`) hit the
// real endpoints. They are flaky and stay out of the default suite.

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the structure every provider's normalized output must have.
    fn assert_rec(v: &Value, provider: &str) {
        assert!(
            !v["position"].as_str().unwrap_or("").is_empty() && v["position"] != "AUTO",
            "{provider}: Position nicht aufgelöst: {:?}",
            v["position"]
        );
        let pages = v["runePages"].as_array().expect("runePages fehlt");
        assert!(!pages.is_empty(), "{provider}: keine Runen-Seiten");
        let runes = pages[0]["runes"].as_array().unwrap();
        assert_eq!(runes.len(), 4, "{provider}: Primärrunen != 4: {runes:?}");
        assert_eq!(
            pages[0]["secondary"].as_array().unwrap().len(),
            2,
            "{provider}: Sekundärrunen != 2"
        );
        assert!(
            !v["spells"].as_array().unwrap().is_empty(),
            "{provider}: keine Spells"
        );
        let prio = v["skills"]["priority"].as_array().expect("skills fehlt");
        assert_eq!(prio.len(), 3, "{provider}: Skill-Priorität != 3: {prio:?}");
        assert!(
            !v["skills"]["order"].as_array().unwrap().is_empty(),
            "{provider}: keine Skill-Order"
        );
        let core = v["core"].as_array().unwrap();
        assert!(!core.is_empty(), "{provider}: kein Core-Build");
        assert!(
            core[0]["ids"].as_array().unwrap().len() >= 2,
            "{provider}: Core zu kurz"
        );
        assert!(
            !v["starter"].as_array().unwrap().is_empty(),
            "{provider}: keine Starter-Items"
        );
    }

    const OPGG_FIXTURE: &str = include_str!("fixtures/opgg.json");
    const OPGG_MAYHEM_FIXTURE: &str = include_str!("fixtures/opgg_aram_mayhem.json");
    const OPGG_ARAM_FIXTURE: &str = include_str!("fixtures/opgg_aram.json");
    const OPGG_ARENA_FIXTURE: &str = include_str!("fixtures/opgg_arena.json");
    const BLITZ_FIXTURE: &str = include_str!("fixtures/blitz.json");
    const DEEPLOL_FIXTURE: &str = include_str!("fixtures/deeplol.json");

    #[test]
    fn fixture_opgg_normalize() {
        let v: Value = serde_json::from_str(OPGG_FIXTURE).unwrap();
        let out = opgg_normalize(&v, "ADC");
        assert_rec(&out, "opgg/fixture");
        assert_eq!(out["provider"], "op.gg");
        assert_eq!(out["position"], "ADC");
        assert_eq!(out["patch"], "14.13");
        // op.gg supplies the boots directly.
        assert_eq!(out["boots"][0]["ids"][0], 3006);
    }

    #[test]
    fn fixture_blitz_normalize() {
        let v: Value = serde_json::from_str(BLITZ_FIXTURE).unwrap();
        let out = blitz_normalize(&v, "BOT").expect("blitz normalize");
        assert_rec(&out, "blitz/fixture");
        assert_eq!(out["provider"], "blitz.gg");
        assert_eq!(out["position"], "ADC");
        // blitz derives the boots from the item paths: 3006 sits in the core path
        // "3153,3006,3031", not in a hard-coded empty list.
        let boots = out["boots"].as_array().expect("boots fehlt");
        assert!(!boots.is_empty(), "blitz: Stiefel nicht abgeleitet");
        assert_eq!(boots[0]["ids"][0], 3006);
    }

    #[test]
    fn fixture_deeplol_normalize() {
        let v: Value = serde_json::from_str(DEEPLOL_FIXTURE).unwrap();
        let out = deeplol_normalize(&v, "ADC", "14.13", "emerald").expect("deeplol normalize");
        assert_eq!(out["metadata"]["region_actual"], "KR");
        assert_eq!(out["metadata"]["tier_actual"], "emerald");
        assert_rec(&out, "deeplol/fixture");
        assert_eq!(out["provider"], "deeplol");
        assert_eq!(out["position"], "ADC");
        assert_eq!(out["boots"][0]["ids"][0], 3006);
    }

    /// An empty deeplol `build_lst` must return an error instead of panicking.
    #[test]
    fn deeplol_empty_build_lst_does_not_panic() {
        let mut v: Value = serde_json::from_str(DEEPLOL_FIXTURE).unwrap();
        v["build_by_lane"]["Bot"]["build_lst"] = json!([]);
        let out = deeplol_normalize(&v, "ADC", "14.13", "emerald");
        assert!(
            out.is_err(),
            "leere build_lst muss Err liefern, nicht paniken"
        );
    }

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
        assert!(auto_cached(&cache, "resolved", &requested, false).is_none());
        cache.map.lock_recover().get_mut("resolved").unwrap().0 = now - 500;

        value["resolvedAt"] = json!(now);
        cache_put_resolved(&cache, "resolved".into(), value.clone());
        assert!(!cache.dirty.load(Ordering::Acquire));
        assert_eq!(std::fs::read(&path).unwrap(), disk_before);
        assert!(cache.map.lock_recover()["resolved"].0 >= now);
        assert_eq!(
            auto_cached(&cache, "resolved", &requested, false),
            Some(value.clone())
        );

        let restarted = RecCache::default();
        restarted.init_persistence(path.clone());
        assert!(auto_cached(&restarted, "resolved", &requested, false).is_none());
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

    /// Two cold callers at once fetch the version list once: the second waits for
    /// the first and reads its cached result.
    #[tokio::test]
    async fn concurrent_cold_version_lookups_fetch_once() {
        let cache = RecCache::default();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let fetch = || async {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok(json!(["16.19.1", "16.18.1"]))
        };
        let (a, b) = tokio::join!(
            game_version_candidates_with(&cache, fetch),
            game_version_candidates_with(&cache, fetch)
        );
        assert_eq!(a.unwrap(), b.unwrap());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn version_list_cache_rolls_over_after_one_hour() {
        let cache = RecCache::default();
        let calls = std::cell::Cell::new(0);
        let old = game_version_candidates_with(&cache, || async {
            calls.set(calls.get() + 1);
            Ok(json!(["16.18.2", "16.18.1", "16.17.1", "16.16.1"]))
        })
        .await
        .unwrap();
        assert_eq!(old, vec!["16.18", "16.17"]);
        let fetch_new = || async {
            calls.set(calls.get() + 1);
            Ok(json!(["16.19.1", "16.18.2", "16.17.1"]))
        };
        assert_eq!(
            game_version_candidates_with(&cache, fetch_new)
                .await
                .unwrap(),
            old
        );
        assert_eq!(current_patch(&cache).await, Some((16, 18)));
        assert_eq!(calls.get(), 1);

        cache
            .map
            .lock_recover()
            .get_mut(VERSION_LIST_KEY)
            .unwrap()
            .0 = now_secs() - TTL_SECS;
        assert_eq!(
            game_version_candidates_with(&cache, fetch_new)
                .await
                .unwrap(),
            vec!["16.19", "16.18"]
        );
        assert_eq!(current_patch(&cache).await, Some((16, 19)));
        assert_eq!(calls.get(), 2);
    }

    #[tokio::test]
    async fn version_list_fetch_failure_does_not_extend_freshness() {
        let cache = RecCache::default();
        let fail = || async { Err(anyhow::anyhow!("versions unavailable")) };
        assert!(game_version_candidates_with(&cache, fail).await.is_err());
        assert!(!cache.map.lock_recover().contains_key(VERSION_LIST_KEY));
        cache_put(&cache, "auto:v3:ddg".into(), json!("16.18"));
        assert_eq!(current_patch(&cache).await, Some((16, 18)));
        game_version_candidates_with(&cache, || async { Ok(json!(["16.18.1", "16.17.1"])) })
            .await
            .unwrap();
        cache
            .map
            .lock_recover()
            .get_mut(VERSION_LIST_KEY)
            .unwrap()
            .0 = now_secs() - TTL_SECS;
        let expired = cache.map.lock_recover()[VERSION_LIST_KEY].clone();
        assert!(game_version_candidates_with(&cache, fail).await.is_err());
        assert_eq!(cache.map.lock_recover()[VERSION_LIST_KEY], expired);
        assert!(cache_get(&cache, VERSION_LIST_KEY).is_none());
        assert!(
            game_version_candidates_with(&cache, || async { Ok(json!([])) })
                .await
                .is_err()
        );
        assert_eq!(cache.map.lock_recover()[VERSION_LIST_KEY], expired);
        assert_eq!(
            game_version_candidates_with(&cache, || async { Ok(json!(["16.19.1", "16.18.1"])) })
                .await
                .unwrap(),
            vec!["16.19", "16.18"]
        );
    }

    /// The blitz role vocabulary: the API answers with MIDDLE, BOTTOM and UTILITY.
    /// The reverse mapping must know all three, or AUTO search filters out every row.
    #[test]
    fn blitz_pos_back_maps_live_role_vocabulary() {
        assert_eq!(blitz_pos_back("MIDDLE"), "MID");
        assert_eq!(blitz_pos_back("BOTTOM"), "ADC");
        assert_eq!(blitz_pos_back("UTILITY"), "SUPPORT");
        assert_eq!(blitz_pos_back("JUNGLE"), "JUNGLE");
        assert_eq!(blitz_pos("ADC"), "BOT");
    }

    /// The live deeplol lane key is "Middle", not "Mid". Both directions must
    /// match it, or MID falls into the most-played fallback and gets the wrong label.
    #[test]
    fn deeplol_lane_maps_middle_both_directions() {
        assert_eq!(deeplol_lane("MID"), "Middle");
        assert_eq!(deeplol_lane_back("Middle"), "MID");
        assert_eq!(deeplol_lane("TOP"), "Top");
        assert_eq!(deeplol_lane_back("Top"), "TOP");
        assert_eq!(deeplol_lane("ADC"), "Bot");
        assert_eq!(deeplol_lane_back("Bot"), "ADC");
        assert_eq!(deeplol_lane("SUPPORT"), "Supporter");
        assert_eq!(deeplol_lane_back("Supporter"), "SUPPORT");
    }

    /// gold and all must never map to "All", which switches the API to ARAM. The
    /// provenance must name the Emerald+ bucket actually requested as emerald, never gold.
    #[test]
    fn deeplol_gold_maps_to_emerald_bucket_and_context() {
        assert_eq!(deeplol_tier("gold"), "Emerald+");
        assert_eq!(deeplol_tier("all"), "Emerald+");
        assert_eq!(deeplol_actual_tier("gold"), "emerald");
        assert_eq!(deeplol_actual_tier("all"), "emerald");
        assert_eq!(deeplol_actual_tier("diamond"), "diamond");
        assert_eq!(deeplol_actual_tier("challenger"), "master");
    }

    /// Deeplol matchups: a minimum-games guard, no KR-free numbers, favored is
    /// the top 8 strong matchups and counters the top 8 weak ones.
    #[test]
    fn deeplol_matchups_guards_and_envelope() {
        let payload = json!({
            "strong_against": [
                { "enemy_champion_id": 1, "games": 200, "win_rate": 0.6, "match_rate": 0.1 },
                { "enemy_champion_id": 2, "games": 20, "win_rate": 0.9, "match_rate": 0.1 },
                { "enemy_champion_id": 3, "games": 0, "win_rate": 0.9, "match_rate": 0.1 }
            ],
            "weak_against": [
                { "enemy_champion_id": 4, "games": 300, "win_rate": 0.4, "match_rate": 0.2 }
            ],
            "synergy_champion": [
                { "teams": 5, "lane": "Bot", "games": 400, "win_rate": 0.55, "pick_rate": 0.1, "synergy": 0.02 },
                { "teams": 0, "lane": "Top", "games": 900, "win_rate": 0.55, "pick_rate": 0.1, "synergy": 0.02 }
            ]
        });
        let out = deeplol_matchups(&payload, "MID");
        let ids = |key: &str| {
            out[key]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|row| row["championId"].as_i64())
                .collect::<Vec<_>>()
        };
        // ID 2 is below the 150-game guard; ID 3 has no games.
        assert_eq!(ids("favored"), vec![1]);
        assert_eq!(ids("counters"), vec![4]);
        assert_eq!(ids("matchups"), vec![4, 1]);
        // Synergy ID 0 cannot be mapped and is dropped; partner 5 stays.
        assert_eq!(ids("synergies"), vec![5]);
        assert_eq!(out["synergies"][0]["position"], "ADC");
        // ARAM always has an empty match_up, so no rows may be invented.
        let aram = deeplol_matchups(&json!({}), "ARAM");
        assert_eq!(aram["matchups"], json!([]));
    }

    /// Partial responses keep their valid sections. A fully empty response is
    /// not a successful build.
    #[test]
    fn sanitize_rec_drops_invalid_rows_and_rejects_empty_results() {
        let mut partial = json!({
            "provider": "x", "patch": "16.17", "position": "MID",
            "runePages": [{ "runes": [1,2,3], "secondary": [4,5], "shards": [6,7,8] },
                          { "runes": [1,2,3,0], "secondary": [4,5], "shards": [6,7,8] }],
            "spells": [{ "ids": [4, 7] }, { "ids": [4] }],
            "core": [{ "ids": [1, 2] }, { "ids": [] }],
            "late": [3, 0, 5]
        });
        sanitize_rec(&mut partial).expect("partial bleibt gültig");
        assert_eq!(partial["runePages"].as_array().unwrap().len(), 0);
        assert_eq!(partial["spells"].as_array().unwrap().len(), 1);
        assert_eq!(partial["core"].as_array().unwrap().len(), 1);
        assert_eq!(partial["late"], json!([3, 5]));

        let mut empty = json!({ "provider": "x", "core": [] });
        assert!(sanitize_rec(&mut empty).is_err());
    }

    /// A fresh, complete candidate with an exact context beats a stale one.
    /// Enrichment takes fields only from the same population (same region, tier,
    /// patch, queue and position).
    #[test]
    fn choose_candidate_prefers_fresh_complete_and_strict_enrichment() {
        let requested =
            json!({"championId":131,"queue":"SR","position":"MID","tier":"emerald","region":"EUW"});
        let base = json!({
            "provider": "a", "championId":131, "patch": "16.17", "position": "MID",
            "context": {"championId":131,"mode":"RIFT","queue":"SR","position":"MID","region":"EUW","tier":"emerald","patch":"16.17","population":"ranked-solo"},
            "fetchedAt": now_secs(),
            "core": [{ "ids": [1, 2], "games": 900 }],
            "starter": [{ "ids": [3] }],
            "skills": { "priority": ["Q","W","E"], "order": ["Q","W","Q","E","Q","R"] },
            "spells": [{ "ids": [4, 7] }],
            "runePages": [{ "runes": [1,2,3,4], "secondary": [5,6], "shards": [7,8,9] }],
            "boots": [{ "ids": [10] }],
            "late": [11]
        });
        let stale_other_region = json!({
            "provider": "b", "championId":131, "patch": "16.17", "position": "MID",
            "context": {"championId":131,"mode":"RIFT","queue":"SR","position":"MID","region":"KR","tier":"emerald","patch":"16.17","population":"ranked-solo"},
            "fetchedAt": now_secs().saturating_sub(2 * TTL_SECS),
            "core": [{ "ids": [1, 2], "games": 9000 }],
            "starter": [{ "ids": [3] }],
            "skills": { "priority": ["Q","W","E"], "order": ["Q","W","Q","E","Q","R"] },
            "spells": [{ "ids": [4, 7] }],
            "runePages": [{ "runes": [1,2,3,4], "secondary": [5,6], "shards": [7,8,9] }],
            "boots": [{ "ids": [10] }],
            "late": [11, 12]
        });
        let out = choose_candidate(
            vec![stale_other_region, base],
            &requested,
            false,
            Some((16, 17)),
        )
        .expect("Kandidat vorhanden");
        assert_eq!(out["provider"], "a", "frisch + kontextexakt gewinnt");
        // Enrichment refuses the stale KR donor, so late stays untouched.
        assert_eq!(out["late"], json!([11]));
        assert_eq!(out["requestedContext"], requested);
        assert_eq!(out["provenance"]["core"]["provider"], "a");
        assert_eq!(out["provenance"]["core"]["region"], "EUW");
    }

    /// In ARENA the rank-exact candidate (Lolalytics, diamond) wins, but its
    /// missing sections (core, skills) come from the all-rank source (op.gg),
    /// with the donor provenance shown. SR does not get this fill (see the strict
    /// test below): there the donor must come from the same population.
    #[test]
    fn choose_candidate_borrows_missing_sections_across_tiers_in_alt_modes() {
        let requested = json!({"championId":53,"queue":"ARENA","position":"ARENA","tier":"diamond","region":"EUW"});
        // Serves the requested rank but lacks core and skills. Lolalytics ARENA
        // has no core bucket and no skill priority.
        let tier_exact = json!({
            "provider": "lolalytics", "championId": 53, "patch": "16.19", "position": "ARENA",
            "context": {"championId":53,"mode":"ARENA","queue":"ARENA","position":null,"region":"EUW","tier":"diamond","patch":"16.19","modeVariant":null,"population":"ARENA"},
            "fetchedAt": now_secs(),
            "starter": [{ "ids": [223020] }],
            "boots": [{ "ids": [223111] }],
            "late": [223089]
        });
        // All-rank source with the missing sections (op.gg ARENA).
        let all_rank = json!({
            "provider": "op.gg", "championId": 53, "patch": "16.19", "position": "ARENA",
            "context": {"championId":53,"mode":"ARENA","queue":"ARENA","position":null,"region":"EUW","tier":"all","patch":"16.19","modeVariant":null,"population":"ARENA"},
            "fetchedAt": now_secs(),
            "core": [{ "ids": [223089, 223115], "games": 4200 }],
            "skills": { "priority": ["Q","W","E"], "order": ["Q","W","E","R"] }
        });
        let out = choose_candidate(
            vec![tier_exact, all_rank],
            &requested,
            false,
            Some((16, 19)),
        )
        .expect("Kandidat vorhanden");
        assert_eq!(
            out["provider"], "lolalytics",
            "rang-exakter Kandidat gewinnt"
        );
        assert_eq!(
            out["core"][0]["ids"],
            json!([223089, 223115]),
            "core aus all-rank-Spender"
        );
        assert!(
            out["skills"]["priority"]
                .as_array()
                .is_some_and(|p| p.len() == 3),
            "skills aus all-rank-Spender"
        );
        assert_eq!(out["provenance"]["core"]["provider"], "op.gg");
        assert_eq!(
            out["provenance"]["core"]["tier"], "all",
            "Spender-Rang bleibt deklariert"
        );
        assert_eq!(out["provenance"]["starter"]["provider"], "lolalytics");
        assert_eq!(out["sections"]["core"]["status"], "available");
        assert_eq!(out["sections"]["spells"]["status"], "not-applicable");
        assert_eq!(
            out["partial"],
            json!(false),
            "core+starter+skills machen ARENA vollständig"
        );
    }

    /// SR rejects donors from other ranks. Only the alt modes may borrow across
    /// ranks, so a missing section stays empty rather than filled from another
    /// rank population.
    #[test]
    fn choose_candidate_keeps_sr_strict_about_donor_tiers() {
        let requested =
            json!({"championId":131,"queue":"SR","position":"MID","tier":"emerald","region":"EUW"});
        let base = json!({
            "provider": "a", "championId": 131, "patch": "16.19", "position": "MID",
            "context": {"championId":131,"mode":"RIFT","queue":"SR","position":"MID","region":"EUW","tier":"emerald","patch":"16.19","modeVariant":null,"population":"ranked-solo"},
            "fetchedAt": now_secs(),
            "core": [{ "ids": [1, 2], "games": 500 }],
            "starter": [{ "ids": [3] }],
            "skills": { "priority": ["Q","W","E"], "order": ["Q","R"] },
            "spells": [{ "ids": [4, 7] }],
            "runePages": [{ "runes": [1,2,3,4], "secondary": [5,6], "shards": [7,8,9] }],
            "boots": [{ "ids": [10] }]
        });
        let other_tier = json!({
            "provider": "b", "championId": 131, "patch": "16.19", "position": "MID",
            "context": {"championId":131,"mode":"RIFT","queue":"SR","position":"MID","region":"EUW","tier":"gold","patch":"16.19","modeVariant":null,"population":"ranked-solo"},
            "fetchedAt": now_secs(),
            "late": [11, 12]
        });
        let out = choose_candidate(vec![base, other_tier], &requested, false, Some((16, 19)))
            .expect("Kandidat vorhanden");
        assert_eq!(out["provider"], "a");
        assert!(
            out.get("late")
                .is_none_or(|late| late.as_array().is_none_or(Vec::is_empty)),
            "SR-Fill aus fremdem Rang bleibt verboten"
        );
        assert!(out["provenance"].get("late").is_none());
        assert_eq!(out["sections"]["late"]["status"], "unavailable");
    }

    /// Alt modes donate only within the same population type. Only the rank is
    /// relaxed, so an item-tier pool never replaces a build population or the reverse.
    #[test]
    fn choose_candidate_rejects_cross_population_donors_in_alt_modes() {
        let requested = json!({"championId":131,"queue":"MAYHEM","position":"MAYHEM","tier":"all","region":"GLOBAL"});
        let tiers_only = json!({
            "provider": "blitz.gg", "championId": 131, "patch": "16.19", "position": "MAYHEM",
            "context": {"championId":131,"mode":"MAYHEM","queue":"MAYHEM","position":null,"region":"GLOBAL","tier":"all","patch":"16.19","modeVariant":null,"population":"champion-item-tiers"},
            "fetchedAt": now_secs(),
            "late": [223089],
            "itemRecommendations": [{ "id": 3089, "tier": "S", "metric": "provider-tier" }]
        });
        let other_population = json!({
            "provider": "op.gg", "championId": 131, "patch": "16.19", "position": "MAYHEM",
            "context": {"championId":131,"mode":"MAYHEM","queue":"MAYHEM","position":null,"region":"GLOBAL","tier":"all","patch":"16.19","modeVariant":null,"population":"provider-recommendation"},
            "fetchedAt": now_secs(),
            "core": [{ "ids": [1, 2] }]
        });
        let out = choose_candidate(
            vec![tiers_only, other_population],
            &requested,
            false,
            Some((16, 19)),
        )
        .expect("Kandidat vorhanden");
        assert_eq!(out["provider"], "blitz.gg");
        assert!(
            out.get("core")
                .is_none_or(|core| core.as_array().is_none_or(Vec::is_empty)),
            "fremde Population spendet keine Build-Reihen"
        );
        assert_eq!(
            out["provenance"]["itemRecommendations"]["provider"],
            "blitz.gg"
        );
        assert_eq!(out["sections"]["core"]["status"], "unavailable");
    }

    /// The combined response ages with its oldest section. A donor that is 50
    /// minutes old pulls the overall fetchedAt back, so auto_cached does not keep
    /// the combination fresh beyond the donor's TTL. The section provenance keeps
    /// the real donor time.
    #[test]
    fn choose_candidate_ages_composite_to_the_oldest_donor_section() {
        let requested = json!({"championId":53,"queue":"ARENA","position":"ARENA","tier":"diamond","region":"EUW"});
        let now = now_secs();
        let base = json!({
            "provider": "lolalytics", "championId": 53, "patch": "16.19", "position": "ARENA",
            "context": {"championId":53,"mode":"ARENA","queue":"ARENA","position":null,"region":"EUW","tier":"diamond","patch":"16.19","modeVariant":null,"population":"ARENA"},
            "fetchedAt": now,
            "starter": [{ "ids": [223020] }],
            "boots": [{ "ids": [223111] }],
            "late": [223089]
        });
        let older_donor = json!({
            "provider": "op.gg", "championId": 53, "patch": "16.19", "position": "ARENA",
            "context": {"championId":53,"mode":"ARENA","queue":"ARENA","position":null,"region":"EUW","tier":"all","patch":"16.19","modeVariant":null,"population":"ARENA"},
            "fetchedAt": now - (50 * 60),
            "core": [{ "ids": [223089, 223115], "games": 4200 }],
            "skills": { "priority": ["Q","W","E"], "order": ["Q","W","E","R"] }
        });
        let out = choose_candidate(vec![base, older_donor], &requested, false, Some((16, 19)))
            .expect("Kandidat vorhanden");
        assert_eq!(out["core"][0]["ids"], json!([223089, 223115]));
        assert_eq!(
            out["fetchedAt"],
            json!(now - (50 * 60)),
            "Gesamtalter folgt dem ältesten Abschnitt"
        );
        assert_eq!(
            out["provenance"]["core"]["fetchedAt"],
            json!(now - (50 * 60)),
            "Provenance behält die echte Spenderzeit"
        );
        assert_eq!(
            out["stale"],
            json!(false),
            "50 Minuten bleiben innerhalb der TTL frisch"
        );
    }

    /// Every canonical tier value, "all", and one unknown string per provider
    /// mapping. Unknown input must fall back to that provider's Emerald default
    /// and must not panic.
    #[test]
    fn opgg_normalize_arena_maps_prism_and_empty_runes() {
        let fixture = json!({
            "data": {
                "core_items": [{
                    "ids": [3078, 3047],
                    "pick_rate": 0.24,
                    "win": 144,
                    "play": 240
                }],
                "prism_items": [{
                    "ids": [447104],
                    "pick_rate": 0.18,
                    "win": 108,
                    "play": 180
                }],
                "skills": [{ "order": ["Q", "E", "W"] }],
                "skill_masteries": [{
                    "ids": ["Q", "E", "W"],
                    "pick_rate": 0.52,
                    "win": 312,
                    "play": 600,
                    "builds": []
                }]
            },
            "meta": { "version": "16.17" }
        });

        let out = opgg_normalize(&fixture, "ARENA");

        assert_eq!(out["prism"][0]["ids"][0], 447104);
        assert_eq!(out["runePages"], json!([]));
        assert_eq!(out["skills"]["order"], json!(["Q", "E", "W"]));
    }

    #[test]
    fn distinct_item_builds_keep_observed_samples_instead_of_summing_overlaps() {
        let rows = json!([
            {"ids":[1,2,3],"play":100,"win":60,"pick_rate":0.4},
            {"ids":[3,2,1],"play":90,"win":45,"pick_rate":0.3},
            {"ids":[1,2,3],"play":100,"win":60,"pick_rate":0.4}
        ]);
        let builds = distinct_item_builds(&rows, 4);
        assert_eq!(
            builds,
            vec![json!({"ids":[1,2,3],"games":100,"winRate":0.6,"pickRate":0.4})]
        );
    }

    #[test]
    fn distinct_item_builds_picks_visibly_different_sets() {
        let fixture: Value = serde_json::from_str(OPGG_MAYHEM_FIXTURE).unwrap();
        let builds = distinct_item_builds(&fixture["data"]["core_items"], 4);

        for (index, build) in builds.iter().enumerate() {
            let ids = ids_vec(&build["ids"]);
            for earlier in &builds[..index] {
                let earlier_ids = ids_vec(&earlier["ids"]);
                let shared = ids.iter().filter(|id| earlier_ids.contains(id)).count();
                assert!(
                    shared < ids.len().min(earlier_ids.len()),
                    "{ids:?} duplicates {earlier_ids:?}"
                );
            }
        }
    }

    #[test]
    fn distinct_item_builds_fills_limit_when_data_is_thin() {
        let thin = json!([
            { "ids": [1, 2], "play": 12, "win": 7, "pick_rate": 0.12 },
            { "ids": [1, 3], "play": 10, "win": 5, "pick_rate": 0.10 },
            { "ids": [1, 4], "play": 8, "win": 4, "pick_rate": 0.08 }
        ]);

        assert_eq!(distinct_item_builds(&thin, 4).len(), 3);
    }

    /// Variants stay as observed single rows, never summed samples.
    #[test]
    fn deduplicated_variants_retain_one_actual_source_row() {
        for fixture in [OPGG_ARAM_FIXTURE, OPGG_ARENA_FIXTURE, OPGG_MAYHEM_FIXTURE] {
            let raw: Value = serde_json::from_str(fixture).unwrap();
            for build in distinct_item_builds(&raw["data"]["core_items"], 4) {
                assert!(raw["data"]["core_items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["ids"] == build["ids"]
                        && row["play"] == build["games"]
                        && row["pick_rate"] == build["pickRate"]));
            }
        }
    }

    /// The overlap gate (`overlap >= 1.0`) is the only place that drops
    /// permutations and subsets or supersets of an already chosen build. Without
    /// it, selection fills the limit with the same item build, which is the
    /// reported bug. The fixtures do not catch this, because a disjoint candidate
    /// with a positive score always remains there.
    #[test]
    fn distinct_item_builds_never_repeats_the_same_item_picture() {
        let overlapping = json!([
            { "ids": [1, 2, 3], "play": 100, "win": 60, "pick_rate": 0.50 },
            // A pure reordering of the first row's items merges into that row.
            { "ids": [3, 2, 1], "play": 90, "win": 40, "pick_rate": 0.45 },
            // A subset and a superset of the same item build are both rejected.
            { "ids": [1, 2], "play": 80, "win": 30, "pick_rate": 0.40 },
            { "ids": [1, 2, 3, 4], "play": 70, "win": 35, "pick_rate": 0.35 },
            { "ids": [5, 6, 7], "play": 10, "win": 6, "pick_rate": 0.05 }
        ]);

        let builds = distinct_item_builds(&overlapping, 4);

        // The limit is 4 but only two distinct item builds exist. Show two builds
        // rather than padding the list with duplicates.
        assert_eq!(builds.len(), 2, "kein Auffüllen mit Dubletten: {builds:?}");
        assert_eq!(builds[0]["games"], 100);
        assert_eq!(builds[0]["pickRate"], 0.50);
        assert_eq!(ids_vec(&builds[1]["ids"]), vec![5, 6, 7]);
    }

    #[test]
    fn opgg_normalize_aram_and_arena_keep_mode_position() {
        let aram: Value = serde_json::from_str(OPGG_ARAM_FIXTURE).unwrap();
        let arena: Value = serde_json::from_str(OPGG_ARENA_FIXTURE).unwrap();

        let aram_out = opgg_normalize(&aram, "ARAM");
        assert_eq!(aram_out["position"], "ARAM");
        assert_eq!(aram_out["positions"], json!(["ARAM"]));
        assert_eq!(aram_out["core"].as_array().map(Vec::len), Some(4));

        let arena_out = opgg_normalize(&arena, "ARENA");
        assert_eq!(arena_out["position"], "ARENA");
        assert_eq!(arena_out["positions"], json!(["ARENA"]));
        assert_eq!(arena_out["core"].as_array().map(Vec::len), Some(4));
        // Prismatic stays a flat item list on purpose, with no item orders.
        assert_eq!(arena_out["prism"][0]["ids"][0], 447103);
    }

    #[test]
    fn opgg_normalize_mayhem_keeps_four_distinct_builds() {
        let fixture: Value = serde_json::from_str(OPGG_MAYHEM_FIXTURE).unwrap();
        let out = opgg_normalize(&fixture, "MAYHEM");

        assert_eq!(out["position"], "MAYHEM");
        assert_eq!(out["positions"], json!(["MAYHEM"]));
        assert_eq!(out["core"].as_array().map(Vec::len), Some(4));
        assert_eq!(out["core"][0]["ids"], json!([773074, 773153, 773065]));
    }

    #[test]
    fn opgg_mode_url_uses_the_mayhem_slug() {
        assert_eq!(
            opgg_mode_url("MAYHEM", "olaf", "emerald_plus", "GLOBAL"),
            "https://lol-api-champion.op.gg/api/GLOBAL/champions/aram_mayhem_classic/olaf/none?tier=emerald_plus"
        );
    }

    #[tokio::test]
    #[ignore = "live public mode source; run explicitly when the provider contract changes"]
    async fn live_opgg_mayhem_endpoint_contract() {
        // The route alone does not prove the mode: the page declares type:aram.
        // Do not expect builds from the empty legacy classic API.
        let error = opgg_mayhem_page("diana", "all", "GLOBAL")
            .await
            .expect_err("ordinary ARAM recommendations must fail Mayhem admission");
        assert_eq!(failure_reason(&error), "source-context-unverified");
    }

    #[tokio::test]
    #[ignore = "live Diana provider/resolver proof; external network required"]
    async fn live_diana_mode_adapters_keep_verified_partial_sections() {
        let cache = RecCache::default();
        let mayhem_request = json!({"championId":131,"queue":"MAYHEM","mode":"MAYHEM","modeVariant":null,"position":"MAYHEM","tier":"all","region":"GLOBAL"});
        let arena_request = json!({"championId":131,"queue":"ARENA","mode":"ARENA","modeVariant":null,"position":"ARENA","tier":"all","region":"GLOBAL"});
        let (mayhem, arena, arena_trends, current) = futures_util::join!(
            build_candidate(&cache, "blitz", "diana", &mayhem_request),
            build_candidate(&cache, "opgg", "diana", &arena_request),
            crate::lolalytics_direct::trends("diana", "ARENA", "GLOBAL", Some(131)),
            current_patch(&cache)
        );
        let mayhem = mayhem.unwrap_or_else(|| {
            panic!(
                "Mayhem adapter failed: {:?}",
                cache_get(
                    &cache,
                    &format!(
                        "{}:failure",
                        recommendation_cache_key(Some("blitz"), &mayhem_request)
                    )
                )
            )
        });
        let mayhem = choose_candidate(vec![mayhem], &mayhem_request, false, current)
            .expect("verified Mayhem identity admitted");
        let item_tiers = mayhem["itemRecommendations"]
            .as_array()
            .expect("real item tiers");
        assert!(
            !item_tiers.is_empty(),
            "public champion item-tier population is required"
        );
        assert!(item_tiers.iter().all(|row| row["championId"] == 131
            && row["mode"] == "MAYHEM"
            && row["metric"] == "provider-tier"
            && row["id"].as_i64().is_some_and(|id| id > 0)
            && matches!(row["tier"].as_str(), Some("S" | "A" | "B" | "C" | "D"))
            && row.get("pickRate").is_none()
            && row.get("winRate").is_none()));
        assert_eq!(mayhem["core"], json!([]));
        assert_eq!(mayhem["itemPopularity"], json!([]));
        assert_eq!(mayhem["sections"]["core"]["status"], "unavailable");
        assert_eq!(mayhem["sections"]["runePages"]["status"], "not-applicable");
        assert_eq!(
            mayhem["sections"]["itemPopularity"]["reason"],
            "no_item_statistics"
        );
        assert_eq!(mayhem["partial"], true);

        let arena = arena.unwrap_or_else(|| {
            panic!(
                "Arena adapter failed: {:?}",
                cache_get(
                    &cache,
                    &format!(
                        "{}:failure",
                        recommendation_cache_key(Some("opgg"), &arena_request)
                    )
                )
            )
        });
        let arena = choose_candidate(vec![arena], &arena_request, false, current)
            .expect("verified Arena identity admitted");
        assert_eq!(arena["championId"], 131);
        assert_eq!(arena["context"]["mode"], "ARENA");
        assert!(arena["context"]["role"].is_null());
        assert!(arena["core"].as_array().is_some_and(|rows| !rows.is_empty()
            && rows
                .iter()
                .all(|row| valid_ids(&row["ids"], 2, false) && row.get("winRate").is_none())));
        assert_eq!(arena["sections"]["runePages"]["status"], "not-applicable");
        let trends = arena_trends.expect("actual public Arena daily champion trends");
        assert_eq!(trends["championId"], 131);
        assert_eq!(trends["mode"], "ARENA");
        assert_eq!(trends["seriesKind"], "daily");
        assert_eq!(trends["context"]["tier"], "all");
        assert!(trends["metrics"]["winRate"]
            .as_array()
            .is_some_and(|points| !points.is_empty()
                && points.iter().all(|point| point["date"].as_str().is_some()
                    && (point["rate"].is_null()
                        || point["rate"]
                            .as_f64()
                            .is_some_and(|rate| (0.0..=100.0).contains(&rate))))));
        println!(
            "{}",
            json!({"championId":131,"currentAssetPatch":current,
            "mayhem":{"source":mayhem["provider"],"patch":mayhem["patch"],"patchStatus":mayhem["patchStatus"],
                "itemTierCount":item_tiers.len(),"sections":mayhem["sections"]},
            "arena":{"source":arena["provider"],"patch":arena["patch"],"patchStatus":arena["patchStatus"],
                "coreCount":arena["core"].as_array().map(Vec::len),"sections":arena["sections"]},
            "arenaTrends":{"source":trends["source"],"patch":trends["patch"],"kind":trends["seriesKind"],
                "points":trends["metrics"]["winRate"].as_array().map(Vec::len)}})
        );
    }

    #[tokio::test]
    #[ignore = "live op.gg endpoint; run explicitly when the provider contract changes"]
    async fn live_opgg_aram_and_arena_core_is_distinct() {
        for mode in ["ARAM", "ARENA"] {
            let out = opgg_aram("olaf", mode, "emerald", "GLOBAL")
                .await
                .unwrap_or_else(|error| panic!("{mode} liefert Olaf-Daten: {error}"));
            let core = out["core"].as_array().expect("core fehlt");
            assert!(core.len() >= 2, "{mode}: nur {} Build(s)", core.len());
            for (index, build) in core.iter().enumerate() {
                for earlier in &core[..index] {
                    assert_ne!(
                        ids_vec(&build["ids"]),
                        ids_vec(&earlier["ids"]),
                        "{mode}: doppeltes Itembild"
                    );
                }
            }
        }
    }

    #[test]
    fn opgg_tier_mapping() {
        assert_eq!(opgg_tier("gold"), "gold_plus");
        assert_eq!(opgg_tier("platinum"), "platinum_plus");
        assert_eq!(opgg_tier("emerald"), "emerald_plus");
        assert_eq!(opgg_tier("diamond"), "diamond_plus");
        assert_eq!(opgg_tier("master"), "master_plus");
        assert_eq!(opgg_tier("grandmaster"), "grandmaster");
        assert_eq!(opgg_tier("challenger"), "challenger");
        assert_eq!(opgg_tier("all"), "all");
        // Unknown values, including leftover old provider or tier names, fall back to Emerald+
        assert_eq!(opgg_tier("unbekannt"), "emerald_plus");
        assert_eq!(opgg_tier("entfernter-alt-provider"), "emerald_plus");
    }

    #[test]
    fn trends_parser_normalizes_all_four_series() {
        let page = r#"
          \"rateWin\":52.08,\"ratePick\":6.84,\"rateBan\":1.06,
          \"trendsDiffWin\":-4,\"trendsDiffPick\":5,\"trendsDiffBan\":6,
          \"data\":[{\"rank\":1,\"rate\":88.0,\"version\":\"16.15\"}],
          \"data\":[{\"rate\":1.86,\"rank\":25,\"version\":\"16.14\"},{\"rank\":31,\"version\":\"16.15\",\"rate\":1.06}],
          \"data\":[{\"version\":\"16.14\",\"rate\":51.82,\"rank\":13,\"created_at\":\"2026-07-27T22:38:14+09:00\"},{\"rate\":52.08,\"version\":\"16.15\",\"rank\":9,\"provider_html\":\"<b>ignored</b>\"}],
          \"data\":[{\"version\":\"16.14\",\"rate\":9.33,\"rank\":5},{\"version\":\"16.15\",\"rate\":6.84,\"rank\":10}],
          \"data\":[{\"game_length\":40,\"rate\":55.1,\"average\":50,\"rank\":3},{\"game_length\":0,\"rate\":50.9,\"average\":50,\"rank\":17},{\"game_length\":30,\"rate\":53.2,\"average\":50,\"rank\":6},{\"game_length\":25,\"rate\":52.99,\"average\":50,\"rank\":5},{\"game_length\":35,\"rate\":54.0,\"average\":50,\"rank\":4}]
        "#;
        let trends = parse_opgg_trends(page, "adc").expect("Trends-Fixture");
        assert_eq!(trends["source"], "op.gg");
        assert_eq!(trends["patch"], "16.15");
        assert_eq!(trends["position"], "ADC");
        assert_eq!(trends["summary"]["winRate"], 52.08);
        assert_eq!(trends["summary"]["rankDelta"]["winRate"], -4.0);
        assert_eq!(trends["metrics"]["winRate"].as_array().unwrap().len(), 2);
        assert_eq!(trends["metrics"]["pickRate"][1]["rank"], 10);
        assert_eq!(trends["metrics"]["banRate"][1]["rate"], 1.06);
        assert_eq!(trends["gameLength"].as_array().unwrap().len(), 5);
        assert_eq!(trends["gameLength"][0]["game_length"], 0);
        assert_eq!(trends["gameLength"][4]["game_length"], 40);
        assert!(trends["metrics"]["winRate"][1]
            .get("provider_html")
            .is_none());
        assert!(trends["metrics"]["winRate"][0].get("created_at").is_none());
    }

    #[test]
    fn trends_role_rejects_non_ranked_modes() {
        assert_eq!(trends_role("ADC").unwrap(), "adc");
        assert_eq!(trends_role("bottom").unwrap(), "adc");
        assert!(trends_role("AUTO").is_err());
        assert!(trends_role("ARAM").is_err());
    }

    #[test]
    fn trends_inputs_are_canonical_and_url_safe() {
        assert_eq!(trends_tier(Some(" Diamond ")), "diamond");
        assert_eq!(trends_tier(Some("veraltet")), "emerald");
        assert_eq!(trends_tier(None), "emerald");
        assert_eq!(trends_slug(" Aatrox ").unwrap(), "aatrox");
        assert!(trends_slug("aatrox?region=evil").is_err());
        assert!(trends_slug("../aatrox").is_err());
        assert!(trends_slug("").is_err());
    }

    #[test]
    fn trends_parser_rejects_missing_or_malformed_series() {
        let missing = r#"
          \"rateWin\":52,\"ratePick\":7,\"rateBan\":1,
          \"trendsDiffWin\":0,\"trendsDiffPick\":0,\"trendsDiffBan\":0,
          \"data\":[{\"version\":\"16.15\",\"rate\":52,\"rank\":1}],
          \"data\":[{\"version\":\"16.15\",\"rate\":7,\"rank\":2}],
          \"data\":[{\"version\":\"16.15\",\"rate\":1,\"rank\":3}]
        "#;
        assert!(parse_opgg_trends(missing, "top").is_err());

        let malformed = r#"
          \"rateWin\":152,\"ratePick\":7,\"rateBan\":1,
          \"trendsDiffWin\":0,\"trendsDiffPick\":0,\"trendsDiffBan\":0
        "#;
        assert!(parse_opgg_trends(malformed, "top").is_err());
    }

    #[ignore = "hits live OP.GG Trends pages; run explicitly with `cargo test live_champion_trends -- --ignored`"]
    #[tokio::test]
    async fn live_champion_trends_top_and_adc_match_contract() {
        for (slug, role, expected_position) in [("aatrox", "top", "TOP"), ("jinx", "adc", "ADC")] {
            let trends = opgg_champion_trends(slug, role, "emerald", "GLOBAL")
                .await
                .expect("live OP.GG Trends contract");
            assert_eq!(trends["source"], "op.gg");
            assert_eq!(trends["position"], expected_position);
            assert_eq!(trends["region"], "GLOBAL");
            assert_eq!(trends["tier"], "emerald");
            assert!(trends["population"].as_u64().unwrap_or(0) > 0);
            assert_eq!(trends["gameLength"].as_array().unwrap().len(), 5);
            for metric in ["winRate", "pickRate", "banRate"] {
                assert!(trends["metrics"][metric].as_array().unwrap().len() >= 2);
            }
        }
    }

    #[test]
    fn blitz_tier_mapping() {
        // blitz has no bucket below Platinum and no real "all", so gold, platinum and all map to Platinum+.
        assert_eq!(blitz_tier("gold"), "PLATINUM+");
        assert_eq!(blitz_tier("platinum"), "PLATINUM+");
        assert_eq!(blitz_tier("all"), "PLATINUM+");
        assert_eq!(blitz_tier("emerald"), "EMERALD+");
        assert_eq!(blitz_tier("diamond"), "DIAMOND+");
        assert_eq!(blitz_tier("master"), "MASTER+");
        // No Grandmaster or Challenger filter, so the highest bucket is Master+.
        assert_eq!(blitz_tier("grandmaster"), "MASTER+");
        assert_eq!(blitz_tier("challenger"), "MASTER+");
        // Unknown values fall back to Emerald+.
        assert_eq!(blitz_tier("unbekannt"), "EMERALD+");
    }

    #[test]
    fn deeplol_tier_mapping() {
        assert_eq!(deeplol_tier("all"), "Emerald+");
        // There is no gold bucket, so Emerald+ is the widest SR bucket. Never "All",
        // which switches the API to ARAM. The provenance says emerald.
        assert_eq!(deeplol_tier("gold"), "Emerald+");
        assert_eq!(deeplol_tier("platinum"), "Platinum+");
        assert_eq!(deeplol_tier("emerald"), "Emerald+");
        assert_eq!(deeplol_tier("diamond"), "Diamond+");
        assert_eq!(deeplol_tier("master"), "Master+");
        // No Grandmaster or Challenger filter, so the highest bucket is Master+.
        assert_eq!(deeplol_tier("grandmaster"), "Master+");
        assert_eq!(deeplol_tier("challenger"), "Master+");
        // Unknown values fall back to Emerald+.
        assert_eq!(deeplol_tier("unbekannt"), "Emerald+");
    }

    #[test]
    fn tier_list_ranked_uses_only_the_selected_role_stats() {
        let raw = json!({
            "data": [
                {
                    "id": 222,
                    "is_rip": false,
                    "average_stats": { "play": 9999, "win_rate": 0.9, "pick_rate": 0.9, "tier": 1, "rank": 1 },
                    "positions": [
                        { "name": "TOP", "stats": { "play": 10, "win_rate": 0.1, "pick_rate": 0.01, "tier_data": { "tier": 5, "rank": 50 } } },
                        { "name": "ADC", "stats": { "play": 800, "win_rate": 0.53, "pick_rate": 0.12, "tier_data": { "tier": 1, "rank": 2 } } }
                    ]
                },
                {
                    "id": 81,
                    "is_rip": false,
                    "average_stats": { "play": 5000, "win_rate": 0.7, "pick_rate": 0.2, "tier": 1, "rank": 1 },
                    "positions": [
                        { "name": "MID", "stats": { "play": 500, "win_rate": 0.51, "pick_rate": 0.02, "tier_data": { "tier": 2, "rank": 10 } } }
                    ]
                }
            ],
            "meta": { "version": "16.15", "cached_at": "2026-08-01 17:02:33" }
        });
        let out = normalize_tier_list(&raw, "SR", Some("ADC")).expect("ranked tier list");
        let champions = out["champions"].as_array().unwrap();
        assert_eq!(champions.len(), 1, "MID-only champion must be filtered out");
        assert_eq!(champions[0]["championId"], 222);
        assert_eq!(champions[0]["tier"], "S");
        assert_eq!(champions[0]["winRate"], 0.53);
        assert_eq!(champions[0]["games"], 800);
        assert_eq!(champions[0]["position"], "ADC");
        assert_eq!(out["patch"], "16.15");
    }

    #[test]
    fn tier_list_aram_uses_average_stats_without_position() {
        let raw = json!({
            "data": [{
                "id": 22,
                "is_rip": false,
                "average_stats": {
                    "play": 1200, "win_rate": 0.497, "pick_rate": 0.08,
                    "tier": 3, "rank": 77,
                    "tier_data": { "tier": 3, "rank": 77 }
                },
                "positions": null
            }],
            "meta": { "version": "16.15", "analyzed_at": "2026-08-01T10:00:00+02:00" }
        });
        let out = normalize_tier_list(&raw, "ARAM", None).expect("aram tier list");
        let champion = &out["champions"][0];
        assert_eq!(champion["tier"], "B");
        assert!(champion["position"].is_null());
        assert_eq!(out["position"], Value::Null);
        assert_eq!(out["updated"], "2026-08-01T10:00:00+02:00");
    }

    #[test]
    fn tier_list_arena_computes_rate_and_skips_retired_entries() {
        let raw = json!({
            "data": [
                {
                    "id": 86,
                    "is_rip": false,
                    "average_stats": {
                        "win": 40, "play": 100, "pick_rate": 0.12,
                        "tier": 2, "rank": 9,
                        "tier_data": { "tier": 2, "rank": 9 }
                    }
                },
                { "id": 60086, "is_rip": true, "average_stats": null }
            ],
            "meta": { "version": "16.15", "cached_at": "2026-08-01 17:26:33" }
        });
        let out = normalize_tier_list(&raw, "ARENA", None).expect("arena tier list");
        let champions = out["champions"].as_array().unwrap();
        assert_eq!(champions.len(), 1);
        assert_eq!(champions[0]["championId"], 86);
        assert_eq!(champions[0]["tier"], "A");
        assert_eq!(champions[0]["winRate"], 0.4);
        assert!(champions[0]["position"].is_null());
    }

    #[test]
    fn tier_list_response_matches_frontend_contract() {
        // Data contract with renderTierList() and loadTierList() in ui/main.js.
        // Renaming or removing a field breaks the frontend, so both must change
        // together. The test checks our normalized shape, not the raw op.gg reply.
        let raw = json!({
            "data": [{
                "id": 222,
                "is_rip": false,
                "average_stats": {
                    "play": 800, "win_rate": 0.53, "pick_rate": 0.12,
                    "tier_data": { "tier": 1, "rank": 2 }
                },
                "positions": [
                    { "name": "ADC", "stats": {
                        "play": 800, "win_rate": 0.53, "pick_rate": 0.12,
                        "tier_data": { "tier": 1, "rank": 2 }
                    } }
                ]
            }],
            "meta": { "version": "16.15", "cached_at": "2026-08-01 17:02:33" }
        });
        let out = normalize_tier_list(&raw, "SR", Some("ADC")).expect("tier list");
        // Fields the frontend reads directly (ui/main.js renderTierList):
        // tierListData.{champions,position,queue,source}, plus patch and updated for meta.
        for field in ["champions", "position", "queue", "source"] {
            assert!(
                out.get(field).is_some(),
                "Frontend-Vertragsfeld fehlt: {field}"
            );
        }
        assert_eq!(out["queue"], "SR");
        assert_eq!(out["position"], "ADC");
        assert!(out["source"].is_string());
        let entry = &out["champions"][0];
        assert!(entry["championId"].is_i64(), "championId muss Zahl sein");
        // Letter tier: renderTierList filters strictly on S, A, B, C and D.
        assert!(
            matches!(entry["tier"].as_str(), Some("S" | "A" | "B" | "C" | "D")),
            "tier muss Buchstabe S..D sein, ist {:?}",
            entry["tier"]
        );
        assert!(entry["winRate"].is_f64(), "winRate muss f64 sein");
        let rate = entry["winRate"].as_f64().unwrap();
        assert!(
            (0.0..=1.0).contains(&rate),
            "winRate als Anteil 0..1 (Frontend rechnet pct()), ist {rate}"
        );
        assert!(entry["rank"].is_i64());
        assert!(entry["games"].is_i64());
    }

    #[test]
    fn tier_list_queue_and_role_inputs_are_whitelisted() {
        assert_eq!(tier_queue("ranked").unwrap(), "SR");
        assert_eq!(tier_queue("aram").unwrap(), "ARAM");
        assert_eq!(tier_role(Some("bottom")).unwrap(), Some("ADC"));
        assert_eq!(tier_role(Some("utility")).unwrap(), Some("SUPPORT"));
        assert!(tier_queue("custom-url").is_err());
        assert!(tier_role(Some("ROAM")).is_err());
    }

    #[ignore = "hits live op.gg tier-list endpoints; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn live_tier_lists_are_mode_specific() {
        let (ranked, aram) = futures_util::future::join(
            get_json(
                "https://lol-api-champion.op.gg/api/GLOBAL/champions/ranked?tier=emerald_plus",
            ),
            get_json("https://lol-api-champion.op.gg/api/GLOBAL/champions/aram?tier=emerald_plus"),
        )
        .await;
        let arena = get_json("https://lol-api-champion.op.gg/api/GLOBAL/champions/arena")
            .await
            .expect("Arena tier endpoint");
        let ranked = normalize_tier_list(&ranked.expect("SR tier endpoint"), "SR", Some("ADC"))
            .expect("SR normalize");
        let aram = normalize_tier_list(&aram.expect("ARAM tier endpoint"), "ARAM", None)
            .expect("ARAM normalize");
        let arena = normalize_tier_list(&arena, "ARENA", None).expect("Arena normalize");
        assert!(!ranked["champions"].as_array().unwrap().is_empty());
        assert!(!aram["champions"].as_array().unwrap().is_empty());
        assert!(!arena["champions"].as_array().unwrap().is_empty());
        assert_eq!(ranked["position"], "ADC");
        assert!(aram["position"].is_null());
        assert!(arena["position"].is_null());
        assert_ne!(ranked["champions"], aram["champions"]);
        assert_ne!(aram["champions"], arena["champions"]);
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_opgg() {
        let v = opgg("jinx", "AUTO", "emerald", "GLOBAL")
            .await
            .expect("op.gg Abruf");
        assert_rec(&v, "opgg");
        assert_eq!(v["position"], "ADC");
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_opgg_modes() {
        for (position, label) in [("ARAM", "ARAM"), ("ARENA", "Arena")] {
            let v = opgg_aram("caitlyn", position, "emerald_plus", "GLOBAL")
                .await
                .unwrap_or_else(|err| panic!("op.gg {label}: {err}"));
            assert!(
                v["core"].as_array().is_some_and(|items| !items.is_empty()),
                "{label}: Core-Items leer"
            );
            assert!(!v["skills"].is_null(), "{label}: Skills fehlen");
        }
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_blitz() {
        let v = blitz(222, "AUTO", "emerald", "EUW")
            .await
            .expect("blitz Abruf");
        assert_rec(&v, "blitz");
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_deeplol() {
        let v = deeplol(&RecCache::default(), 222, "AUTO", "emerald")
            .await
            .expect("deeplol Abruf");
        assert_rec(&v, "deeplol");
        assert_eq!(v["position"], "ADC");
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_opgg_skill_order_fallback() {
        // op.gg has no top-level "skills" field, so Anivia's skill order must not come back empty.
        let v = opgg("anivia", "MID", "emerald", "GLOBAL")
            .await
            .expect("op.gg Anivia");
        assert!(
            !v["skills"]["order"].as_array().unwrap().is_empty(),
            "Skill-Order leer trotz Fallback"
        );
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_probuilds() {
        let v = probuildstats("jinx", 222).await.expect("probuildstats");
        let m = v["matches"].as_array().unwrap();
        assert!(!m.is_empty(), "keine Matches");
        let first = &m[0];
        assert!(!first["name"].as_str().unwrap_or("").is_empty());
        assert_eq!(first["runes"]["primary"].as_array().unwrap().len(), 4);
        assert_eq!(first["runes"]["secondary"].as_array().unwrap().len(), 2);
        assert!(!first["skillOrder"].as_array().unwrap().is_empty());
        assert!(!first["finalBuild"].as_array().unwrap().is_empty());
        assert!(!first["itemPath"].as_array().unwrap().is_empty());
        assert_eq!(first["spells"].as_array().unwrap().len(), 2);

        let empty = probuildstats("jinx", -1)
            .await
            .expect("keine Treffer sind kein Providerfehler");
        assert!(empty["matches"].as_array().is_some_and(Vec::is_empty));
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_synergies() {
        let v = opgg_synergies("jinx", "ADC", "emerald", "GLOBAL")
            .await
            .expect("Synergien");
        assert!(
            !v["synergies"].as_array().unwrap().is_empty(),
            "keine Synergien"
        );
        assert!(
            !v["counters"].as_array().unwrap().is_empty(),
            "keine Counter"
        );
        assert!(
            v["counters"]
                .as_array()
                .unwrap()
                .iter()
                .all(|counter| counter["position"] == "ADC"),
            "Counter müssen den lane-scoped Endpoint-Kontext erhalten"
        );
    }

    #[ignore = "hits live provider network; run explicitly with `cargo test -- --ignored`"]
    #[tokio::test]
    async fn test_slug_fallback_wukong() {
        // The Data Dragon ID "MonkeyKing" must fall back to "wukong" at the op.gg slug provider.
        let v = opgg("MonkeyKing", "AUTO", "emerald", "GLOBAL")
            .await
            .expect("op.gg Wukong");
        assert_rec(&v, "opgg/wukong");
    }

    const MAYHEM_CHAMP_FIXTURE: &str = r##"
      <nav><img src="/tier-icon/tier-s.svg"><span class="name">Nav-Decoy</span></nav>
      <section class="card-container augments">
        <div class="rarity"><span class="rarity-name">Prismatic Augments</span>
          <div class="augments-grid">
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container" style="--tier-color: var(--tier1)">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/goliath_large.webp" alt="Goliath" class="augment-img"/>
                  <img src="https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-s.svg" alt="Tier 1" class="tier-icon"/>
                </div>
                <div class="info"><span class="name type-caption--bold">Goliath</span></div>
              </div>
            </div>
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container" style="--tier-color: var(--tier2)">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/tapdancer_large.webp" alt="Tap Dancer" class="augment-img"/>
                  <img src="https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-a.svg" alt="Tier 2" class="tier-icon"/>
                </div>
                <div class="info"><span class="name type-caption--bold">Tap Dancer</span></div>
              </div>
            </div>
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container" style="--tier-color: var(--tier1)">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/goliath_large.webp" alt="Goliath" class="augment-img"/>
                  <img src="https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-s.svg" alt="Tier 1" class="tier-icon"/>
                </div>
                <div class="info"><span class="name type-caption--bold">Goliath</span></div>
              </div>
            </div>
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/mystery_large.webp" class="augment-img"/>
                </div>
                <div class="info"><span class="name type-caption--bold">No Tier Augment</span></div>
              </div>
            </div>
          </div>
        </div>
        <div class="rarity"><span class="rarity-name">Gold Augments</span>
          <div class="augments-grid">
            <div class="tooltip-trigger" tabindex="0">
              <div class="augment svelte-x">
                <div class="img-container" style="--tier-color: var(--tier3)">
                  <img src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/scopiestweapons_large.webp" alt="Scopiest Weapons" class="augment-img"/>
                  <img src="https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-b.svg" alt="Tier 3" class="tier-icon"/>
                </div>
                <div class="info"><span class="name type-caption--bold">Scopiest Weapons</span></div>
              </div>
            </div>
          </div>
        </div>
      </section>
      <div class="augment card-container aggregat-widget">
        <div class="img-container"><img src="https://cdn/x.webp"/></div>
        <h4 class="name">Aggregat Decoy</h4>
        <img src="/tier-icon/tier-a.svg"/>
      </div>
    "##;

    #[test]
    fn parses_blitz_champ_augments_and_ignores_decoys() {
        let parsed = parse_mayhem_champion_cards(MAYHEM_CHAMP_FIXTURE);
        // An augment without its own tier is kept but left unrated.
        // The nav decoy and the aggregate widget must not be picked up.
        let names: Vec<&str> = parsed.iter().map(|a| a["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            vec![
                "Goliath",
                "Tap Dancer",
                "Scopiest Weapons",
                "No Tier Augment"
            ],
            "{names:?}"
        );
        assert_eq!(parsed[0]["tier"], "S");
        assert_eq!(parsed[1]["tier"], "A");
        assert_eq!(parsed[2]["tier"], "B");
        assert!(
            parsed[3]["tier"].is_null(),
            "missing card tier cannot borrow from following widget"
        );
        assert!(parsed[0]["icon"].as_str().unwrap().starts_with("https://"));
        // The aggregate widget with card-container must not parse.
        assert!(!names.contains(&"Aggregat Decoy"));
    }

    #[test]
    fn mayhem_champion_unranked_card_does_not_borrow_following_widget_or_script_tier() {
        let html = r#"<div class="augment"><span class="name">Unrated</span></div>
          <script><div class="augment"><span class="name">Fake</span><img class="tier-icon" src="/tier-s.svg"></div></script>
          <div class="augment card-container"><img class="tier-icon" src="/tier-s.svg"></div>"#;
        let entries = parse_mayhem_champion_cards(html);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["name"], "Unrated");
        assert!(entries[0]["tier"].is_null());
    }

    #[test]
    fn synergy_response_matches_frontend_contract() {
        // Data contract with renderSynergies() in ui/main.js and
        // LolData.scopeMatchups() in ui/shared.js. Guards against renames or type
        // changes in the JSON that opgg_synergies() hands over.
        // The raw network test is ignored; this checks the normalized shape only.
        let synergies = json!([{
            "championId": 412, "position": "SUPPORT",
            "winRate": 0.545, "games": 3200
        }]);
        let favored = json!([{
            "championId": 81, "position": "ADC",
            "winRate": 0.583, "games": 2100
        }]);
        let counters = json!([{
            "championId": 236, "position": "ADC",
            "winRate": 0.441, "games": 1900
        }]);
        let out = matchup_envelope(
            "ADC",
            synergies.as_array().unwrap().clone(),
            [
                favored.as_array().unwrap().clone(),
                counters.as_array().unwrap().clone(),
            ]
            .concat(),
        );
        // Envelope: scopeMatchups reads .position, renderSynergies iterates
        // scoped.{synergies,counters}, and the draft board reads .matchups.
        assert!(out["position"].is_string(), "position fehlt/kein String");
        assert!(out["synergies"].is_array(), "synergies fehlt/kein Array");
        assert!(out["favored"].is_array(), "favored fehlt/kein Array");
        assert!(out["counters"].is_array(), "counters fehlt/kein Array");
        assert!(out["matchups"].is_array(), "matchups fehlt/kein Array");
        // Entries: the frontend's normalizeRole() expects item.position as a role
        // string (SUPPORT/ADC/…) and winRate as a fraction from 0 to 1 (pct()).
        for item in out["synergies"].as_array().unwrap() {
            assert!(item["championId"].is_i64(), "championId muss i64 sein");
            assert!(item["position"].is_string(), "position muss String sein");
            let rate = item["winRate"].as_f64().expect("winRate f64");
            assert!((0.0..=1.0).contains(&rate), "winRate Anteil 0..1: {rate}");
            assert!(item["games"].is_i64());
        }
        for item in out["favored"].as_array().unwrap() {
            assert!(item["championId"].is_i64());
            assert!(item["position"].is_string());
            assert!((0.0..=1.0).contains(&item["winRate"].as_f64().unwrap()));
            assert!(item["games"].is_i64());
        }
        for item in out["counters"].as_array().unwrap() {
            assert!(item["championId"].is_i64());
            // Counters keep their lane context. scopeMatchups filters on it strictly,
            // so a missing position silently drops the entry.
            assert!(item["position"].is_string());
            assert!((0.0..=1.0).contains(&item["winRate"].as_f64().unwrap()));
            assert!(item["games"].is_i64());
        }
    }

    #[test]
    fn matchup_envelope_keeps_full_lane_list_beyond_top_and_bottom_eight() {
        // 20 lane matchups with strictly rising win rates: favored takes the 8
        // highest, counters the 8 lowest. The four middle entries (IDs 9..=12) are
        // in neither list and only reachable through `matchups`. That is the usual
        // lane opponent on the draft board.
        let all: Vec<Value> = (1..=20)
            .map(|i| {
                json!({
                    "championId": i, "position": "MID",
                    "winRate": 0.40 + (i as f64) * 0.01,
                    "games": 100 * (21 - i),
                })
            })
            .collect();
        let out = matchup_envelope("MID", Vec::new(), all);
        let ids = |key: &str| -> Vec<i64> {
            out[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["championId"].as_i64().unwrap())
                .collect()
        };
        assert_eq!(ids("favored"), vec![20, 19, 18, 17, 16, 15, 14, 13]);
        assert_eq!(ids("counters"), vec![1, 2, 3, 4, 5, 6, 7, 8]);
        let full = ids("matchups");
        assert_eq!(full.len(), 20, "volle Lane-Liste bleibt erhalten");
        // Sorted by games, descending: ID 1 has the most games.
        assert_eq!(full[0], 1);
        for mid in 9..=12 {
            assert!(!ids("favored").contains(&mid) && !ids("counters").contains(&mid));
            assert!(full.contains(&mid), "Lane-Gegner {mid} nur ueber matchups");
        }
    }

    #[test]
    fn mayhem_champ_entry_matches_hub_renderer_contract() {
        // Data contract with renderMayhemHubTab() in ui/main.js (augment grid and
        // augment deep dive). The parser returns only {name, tier, icon}. winRate and
        // pickRate are deliberately not part of the schema, and the frontend shows "–".
        let html = MAYHEM_CHAMP_FIXTURE.replace(
            "winRate",
            "data-winrate", // The fixture never contains the word, so this is a no-op guard.
        );
        let entries = parse_mayhem_champion_cards(&html);
        assert!(!entries.is_empty(), "Fixture muss parsen");
        for entry in &entries {
            // The renderer uses a.name and an optional S..D tier (null shows "–").
            // a.icon is used only for https:// URLs; anything else gets the symbol fallback.
            assert!(entry["name"].is_string(), "name fehlt/kein String");
            assert!(
                entry["tier"].is_null()
                    || matches!(entry["tier"].as_str(), Some("S" | "A" | "B" | "C" | "D")),
                "tier muss S..D oder null sein (Frontend zeigt dann „–“), ist {:?}",
                entry["tier"]
            );
            assert!(entry["icon"].is_string(), "icon fehlt/kein String");
            let url = entry["icon"].as_str().unwrap_or_default();
            assert!(
                url.is_empty() || url.starts_with("https://"),
                "icon muss leer ODER https-URL sein, ist {url}"
            );
            // Explicitly negative: the schema must not carry invented stats.
            assert!(
                entry.get("winRate").is_none(),
                "Per-Champion-Schema enthaelt kein winRate — das duerfen nur erfundene Zahlen sein"
            );
            assert!(
                entry.get("pickRate").is_none(),
                "Per-Champion-Schema enthaelt kein pickRate"
            );
        }
    }

    #[test]
    fn sorts_by_tier_then_name() {
        let parsed = parse_mayhem_champion_cards(MAYHEM_CHAMP_FIXTURE);
        let ranks: Vec<u8> = parsed
            .iter()
            .map(|a| mm_tier_rank(a["tier"].as_str().unwrap_or("")))
            .collect();
        assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "{ranks:?}");
    }

    // `ist_transient` decides whether `get_with_retry` retries an error. The
    // classification is a pure function, tested here at the status boundaries
    // without contacting a provider.

    #[test]
    fn transient_status_selection() {
        use reqwest::StatusCode;
        // 5xx are server errors (backend overloaded) and are retried.
        assert!(ist_transient(Some(StatusCode::SERVICE_UNAVAILABLE))); // 503
        assert!(ist_transient(Some(StatusCode::INTERNAL_SERVER_ERROR))); // 500
        assert!(ist_transient(Some(StatusCode::BAD_GATEWAY))); // 502
        assert!(ist_transient(Some(StatusCode::GATEWAY_TIMEOUT))); // 504
                                                                   // 4xx are deterministic client errors and are never retried.
        assert!(!ist_transient(Some(StatusCode::NOT_FOUND))); // 404
        assert!(!ist_transient(Some(StatusCode::FORBIDDEN))); // 403
        assert!(!ist_transient(Some(StatusCode::UNAUTHORIZED))); // 401
        assert!(!ist_transient(Some(StatusCode::TOO_MANY_REQUESTS))); // 429
                                                                      // Success (2xx) is never retried.
        assert!(!ist_transient(Some(StatusCode::OK)));
        assert!(!ist_transient(Some(StatusCode::NO_CONTENT))); // 204
                                                               // No HTTP status (timeout or lost connection) counts as transient.
        assert!(ist_transient(None));
    }

    #[test]
    fn recommendation_variant_admission_rejects_missing_standard_and_foreign_sources() {
        let raw: Value =
            serde_json::from_str(include_str!("fixtures/provider-opgg-diana-arena-live.json"))
                .unwrap();
        let mut source = opgg_normalize(&raw, "ARENA");
        source["context"] = source_context(&source, "opgg", "ARENA", "all", "GLOBAL", false);
        source["fetchedAt"] = json!(now_secs());
        let mut requested = json!({"championId":131,"queue":"ARENA","mode":"ARENA","position":"ARENA","tier":"all","region":"GLOBAL","modeVariant":"variant-a"});
        assert!(
            source["context"]["modeVariant"].is_null(),
            "request cannot manufacture source variant proof"
        );
        for variant in [Value::Null, json!("standard"), json!("variant-b")] {
            let mut candidate = source.clone();
            candidate["context"]["modeVariant"] = variant;
            assert!(choose_candidate(vec![candidate], &requested, false, Some((16, 18))).is_none());
        }
        source["context"]["modeVariant"] = json!("variant-a");
        assert_eq!(
            choose_candidate(vec![source.clone()], &requested, false, Some((16, 18))).unwrap()
                ["context"]["modeVariant"],
            "variant-a"
        );
        requested["modeVariant"] = Value::Null;
        assert!(
            choose_candidate(vec![source.clone()], &requested, false, Some((16, 18))).is_none(),
            "unknown variant cannot borrow a named population"
        );
        source["context"]["modeVariant"] = Value::Null;
        assert!(choose_candidate(vec![source], &requested, false, Some((16, 18))).is_some());
    }

    #[tokio::test]
    async fn recommendation_variant_cache_keeps_independent_source_populations() {
        let raw: Value =
            serde_json::from_str(include_str!("fixtures/provider-opgg-diana-arena-live.json"))
                .unwrap();
        let cache = RecCache::default();
        let base = opgg_normalize(&raw, "ARENA");
        let mut requests = Vec::new();
        for variant in [
            Value::Null,
            json!("variant-a"),
            json!("variant-b"),
            json!("null"),
        ] {
            let requested = json!({"championId":131,"queue":"ARENA","mode":"ARENA","position":"ARENA","tier":"all","region":"GLOBAL","modeVariant":variant});
            let mut value = base.clone();
            value["metadata"] = json!({"modeVariant":variant});
            value["context"] = source_context(&value, "opgg", "ARENA", "all", "GLOBAL", false);
            value["fetchedAt"] = json!(now_secs());
            cache_put(
                &cache,
                recommendation_cache_key(Some("opgg"), &requested),
                value,
            );
            requests.push(requested);
        }
        for requested in &requests {
            let actual = build_candidate(&cache, "opgg", "diana", requested)
                .await
                .expect("same-variant cached source survives other variant writes");
            assert_eq!(actual["context"]["modeVariant"], requested["modeVariant"]);
            assert_eq!(actual["core"][0]["ids"], base["core"][0]["ids"]);
        }
        // Even a corrupted entry placed under the correct key must not bypass
        // admission on either the fresh or stale/error-cache return path.
        let requested = &requests[1];
        let key = recommendation_cache_key(Some("opgg"), requested);
        let mut unproven = base;
        unproven["context"] = source_context(&unproven, "opgg", "ARENA", "all", "GLOBAL", false);
        unproven["fetchedAt"] = json!(now_secs());
        cache_put(&cache, key.clone(), unproven);
        cache_put(
            &cache,
            format!("{key}:failure"),
            json!({"reason":"context-mismatch"}),
        );
        assert!(build_candidate(&cache, "opgg", "diana", requested)
            .await
            .is_none());
    }

    #[test]
    fn current_mayhem_page_cannot_relabel_aram_recommendations() {
        let page = include_str!("fixtures/provider-opgg-diana-mayhem-page.html");
        let error = parse_opgg_mayhem_page(page, "diana").unwrap_err();
        assert_eq!(failure_reason(&error), "source-context-unverified");
        assert!(parse_opgg_mayhem_page(page, "olaf").is_err());
    }

    #[test]
    fn genuine_mayhem_item_tiers_are_not_builds_or_purchase_statistics() {
        let raw: Value = serde_json::from_str(include_str!(
            "fixtures/provider-blitz-diana-mayhem-live.json"
        ))
        .unwrap();
        let mut value = blitz_mayhem_normalize(&raw, 131).unwrap();
        assert!(blitz_mayhem_normalize(&raw, 2).is_err());
        assert_eq!(value["itemPopularity"], json!([]));
        assert_eq!(value["core"], json!([]));
        assert_eq!(value["itemRecommendations"][0]["tier"], "S");
        assert_eq!(
            value["itemRecommendations"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["tier"],
            "D"
        );
        value["context"] = source_context(&value, "blitz", "MAYHEM", "emerald", "EUW", false);
        sanitize_rec(&mut value).unwrap();
        describe_sections(&mut value);
        assert_eq!(value["sections"]["runePages"]["status"], "not-applicable");
        assert_eq!(
            value["sections"]["itemRecommendations"]["status"],
            "available"
        );
        assert_eq!(value["sections"]["core"]["status"], "unavailable");
    }

    #[test]
    fn legacy_empty_mayhem_is_not_substituted_with_aram() {
        let raw: Value = serde_json::from_str(include_str!(
            "fixtures/provider-opgg-diana-mayhem-classic-empty.json"
        ))
        .unwrap();
        let mut value = opgg_normalize(&raw, "MAYHEM");
        assert!(sanitize_rec(&mut value).is_err());
        assert_eq!(value["patch"], "16.15");
    }

    #[test]
    fn arena_outcomes_are_removed_but_item_pick_rates_and_champion_stats_remain() {
        let raw: Value =
            serde_json::from_str(include_str!("fixtures/provider-opgg-diana-arena-live.json"))
                .unwrap();
        let mut value = opgg_normalize(&raw, "ARENA");
        value["stats"] = json!({"winRate":0.53});
        strip_restricted_outcomes(&mut value, "ARENA");
        for key in ["core", "starter", "boots", "prism", "itemPopularity"] {
            for row in value[key].as_array().unwrap() {
                assert!(row.get("winRate").is_none());
            }
        }
        assert_eq!(value["stats"]["winRate"], 0.53);
        assert_eq!(value["itemPopularity"][0]["id"], 223089);
        assert_eq!(value["itemPopularity"][0]["pickRate"], 0.0846);
    }

    #[test]
    fn foreign_champion_and_mode_are_rejected_before_selection_and_cache_reuse() {
        let requested = json!({"championId":131,"queue":"ARAM","position":"ARAM"});
        let base = json!({"provider":"correct","championId":131,"patch":"16.19","position":"ARAM",
            "context":{"championId":131,"queue":"ARAM","mode":"ARAM","position":null,"region":"GLOBAL","tier":"all","population":"ARAM","patch":"16.19"},
            "fetchedAt":now_secs(),"core":[{"ids":[1,2]}]});
        let mut other = base.clone();
        other["championId"] = json!(2);
        other["context"]["championId"] = json!(2);
        other["spells"] = json!([{"ids":[4,32]}]);
        let mut wrong_mode = base.clone();
        wrong_mode["context"]["queue"] = json!("SR");
        assert!(choose_candidate(
            vec![other.clone(), wrong_mode],
            &requested,
            false,
            Some((16, 19))
        )
        .is_none());
        let selected =
            choose_candidate(vec![base, other.clone()], &requested, false, Some((16, 19))).unwrap();
        assert_eq!(selected["provider"], "correct");
        assert!(selected["spells"].is_null());
        other["requestedContext"] = json!({"championId":2,"queue":"ARAM","position":"ARAM"});
        let cache = RecCache::default();
        cache_put(&cache, "wrong-key".into(), other);
        assert!(auto_cached(&cache, "wrong-key", &requested, false).is_none());
    }

    #[test]
    fn mayhem_and_arena_patch_age_and_unknown_patch_are_not_exempt() {
        for mode in ["MAYHEM", "ARENA"] {
            let requested = json!({"championId":131,"queue":mode,"position":mode});
            let mut value = json!({"championId":131,"patch":"16.9","position":mode,"fetchedAt":now_secs(),
                "context":{"championId":131,"queue":mode,"mode":mode,"position":null},"core":[{"ids":[1,2]}]});
            let result =
                choose_candidate(vec![value.clone()], &requested, false, Some((16, 19))).unwrap();
            assert_eq!(result["patchStatus"], "stale");
            assert_eq!(
                result["stale"], false,
                "fresh source on older patch is not an offline cache"
            );
            value["patch"] = json!("16.20");
            let ahead =
                choose_candidate(vec![value.clone()], &requested, false, Some((16, 19))).unwrap();
            assert_eq!(
                ahead["patchStatus"], "unknown",
                "newer source is neither older nor proven current"
            );
            assert_eq!(ahead["stale"], false);
            value["patch"] = Value::Null;
            assert_eq!(
                choose_candidate(vec![value], &requested, false, Some((16, 19))).unwrap()
                    ["patchStatus"],
                "unknown"
            );
        }
    }

    #[test]
    fn retry_after_is_bounded_and_accepts_http_dates() {
        let now = http_date_seconds("Wed, 23 Sep 2026 12:00:00 GMT").unwrap();
        assert_eq!(
            retry_after_seconds(Some("Wed, 23 Sep 2026 12:02:00 GMT"), now),
            120
        );
        assert_eq!(retry_after_seconds(Some("999999"), now), 3600);
        assert_eq!(retry_after_seconds(Some("0"), now), 30);
        assert_eq!(http_failure(429), "rate-limited");
        assert_eq!(http_failure(403), "forbidden");
        assert_eq!(http_failure(404), "not-found");
    }

    #[test]
    fn aram_api_trends_keep_mode_and_observed_percent_scale() {
        let raw: Value =
            serde_json::from_str(include_str!("fixtures/provider-opgg-diana-aram-live.json"))
                .unwrap();
        let value = opgg_api_trends(&raw, "ARAM");
        assert_eq!(value["mode"], "ARAM");
        assert!(value["position"].is_null());
        assert!(
            (value["metrics"]["winRate"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["rate"]
                .as_f64()
                .unwrap()
                - 48.48)
                .abs()
                < 1e-8
        );
        assert_eq!(
            opgg_api_trends(&json!({"data":{}}), "ARENA")["status"],
            "unavailable"
        );
    }

    #[test]
    fn trend_identity_rejects_wrong_raw_and_cached_champions() {
        let raw: Value =
            serde_json::from_str(include_str!("fixtures/provider-opgg-diana-aram-live.json"))
                .unwrap();
        assert!(checked_opgg_api_trends(&raw, "ARAM", Some(2)).is_err());
        let accepted = checked_opgg_api_trends(&raw, "ARAM", Some(131)).unwrap();
        assert_eq!(accepted["championId"], 131);
        let mut malformed = raw;
        malformed["data"]["summary"]["id"] = Value::Null;
        assert!(checked_opgg_api_trends(&malformed, "ARAM", Some(131)).is_err());
        let cache = RecCache::default();
        let key = trends_cache_key("diana", "ARAM", "all", "GLOBAL", Some(131));
        let mut wrong = accepted.clone();
        wrong["championId"] = json!(2);
        cache_put(&cache, key.clone(), wrong);
        assert!(cached_trends(&cache, &key, Some(131)).is_none());
        cache_put(&cache, key.clone(), accepted);
        assert_eq!(
            cached_trends(&cache, &key, Some(131)).unwrap()["championId"],
            131
        );
    }

    #[test]
    fn arena_rank_changes_reuse_only_the_actual_all_rank_population() {
        let raw: Value = serde_json::from_str(include_str!(
            "fixtures/provider-lolalytics-diana-arena-live.json"
        ))
        .unwrap();
        let cache = RecCache::default();
        let value = json!({"championId":raw["context"]["cid"],"mode":"ARENA",
            "context":{"championId":raw["context"]["cid"],"tier":raw["context"]["tier"]},
            "dates":raw["data"]["graph"]["dates"]});
        let emerald_key = trends_cache_key("diana", "ARENA", "emerald", "GLOBAL", Some(131));
        cache_put(&cache, emerald_key, value);
        let diamond_key = trends_cache_key("diana", "ARENA", "diamond", "GLOBAL", Some(131));
        let cached = cached_trends(&cache, &diamond_key, Some(131))
            .expect("same source population survives requested rank change");
        assert_eq!(cached["context"]["tier"], "all");
        assert_eq!(cached["dates"][0], "2026-09-23");
        let other_champion = trends_cache_key("diana", "ARENA", "diamond", "GLOBAL", Some(2));
        assert!(cached_trends(&cache, &other_champion, Some(2)).is_none());
        let other_region = trends_cache_key("diana", "ARENA", "diamond", "KR", Some(131));
        assert!(cached_trends(&cache, &other_region, Some(131)).is_none());
    }

    #[test]
    fn normalize_region_mapping() {
        assert_eq!(normalize_region(&Some("euw".into())), "EUW");
        assert_eq!(normalize_region(&Some("KR".into())), "KR");
        assert_eq!(normalize_region(&Some("na".into())), "NA");
        assert_eq!(normalize_region(&Some("global".into())), "GLOBAL");
        assert_eq!(normalize_region(&Some("unknown_region".into())), "GLOBAL");
        assert_eq!(normalize_region(&None), "GLOBAL");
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
}
