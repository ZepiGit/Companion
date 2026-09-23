//! Read-only Augment-Tiers for ARAM Mayhem and Arena.
//!
//! Blitz serves both lists as Svelte SSR HTML. The two modes intentionally use
//! separate URLs, cache entries, timestamps, and error states. No client
//! memory, input automation, or offered-augment detection is involved.

use crate::lock_ext::LockExt;
use futures_util::lock::Mutex as AsyncMutex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const ARAM_URL: &str = "https://blitz.gg/lol/aram-mayhem-augments";
const ARENA_URL: &str = "https://blitz.gg/lol/arena-augments";
const TTL_SECS: u64 = 24 * 3600;
const RETRY_SECS: u64 = 60;
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn empty_cache() -> Value {
    json!({
        "updated": 0,
        "aramUpdated": 0,
        "arenaUpdated": 0,
        "aram": [],
        "arena": [],
    })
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
}

impl Default for MayhemTiers {
    fn default() -> Self {
        Self {
            data: Mutex::new(empty_cache()),
            report: Mutex::new(RefreshReport::default()),
            path: Mutex::new(None),
            last_attempt: Mutex::new(0),
            refresh: AsyncMutex::new(()),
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

    fn store(&self, data: Value) {
        *self.data.lock_recover() = data.clone();
        if let Some(path) = self.path.lock_recover().clone() {
            if let Ok(serialized) = serde_json::to_string(&data) {
                let _ = std::fs::write(path, serialized);
            }
        }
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

        let aram = merge_pool(&mut data, "aram", aram_fresh, aram_result, now);
        let arena = merge_pool(&mut data, "arena", arena_fresh, arena_result, now);
        let updated = pool_updated(&data, "aram").max(pool_updated(&data, "arena"));
        data["updated"] = json!(updated);
        self.store(data);

        let report = RefreshReport { aram, arena };
        *self.report.lock_recover() = report.clone();
        report
    }

    /// Allgemeine Tierliste eines Modus (`"aram"` = Mayhem, `"arena"`) für die
    /// Karten-Badges, wenn die Champion-Seite ein Augment nicht führt.
    pub(crate) async fn pool(&self, name: &str) -> Vec<Value> {
        self.refresh_if_needed().await;
        self.data.lock_recover()[name]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
}

fn ensure_cache_shape(data: &mut Value) {
    if !data.is_object() {
        *data = empty_cache();
        return;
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
    pool_nonempty(data, pool) && now.saturating_sub(pool_updated(data, pool)) < TTL_SECS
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
    fetched: Option<anyhow::Result<Vec<Value>>>,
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
        Ok(entries) => {
            data[pool] = Value::Array(entries);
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
#[tauri::command]
pub async fn get_mayhem_tiers(state: State<'_, MayhemTiers>) -> Result<Value, String> {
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
pub async fn preload(app: AppHandle) {
    let state = app.state::<MayhemTiers>();
    let report = state.refresh_if_needed().await;
    let error = (!report.any_ready()).then(|| report.error_message());
    let _ = app.emit(
        "mayhem-tiers",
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
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(UA)
            .timeout(Duration::from_secs(20))
            .build()
            .expect("reqwest client")
    })
}

/// Fetch one mode and parse the current Svelte SSR cards. An empty parse is an
/// error, never a valid replacement for a previously cached pool.
async fn fetch_pool(url: &str) -> anyhow::Result<Vec<Value>> {
    let response = http()
        .get(url)
        .send()
        .await
        .map_err(|error| anyhow::anyhow!("{url}: {error}"))?;
    let status = response.status();
    anyhow::ensure!(status.is_success(), "{url}: HTTP {status}");
    let html = response
        .text()
        .await
        .map_err(|error| anyhow::anyhow!("{url}: HTML konnte nicht gelesen werden: {error}"))?;
    let augments = parse_svelte_cards(&html);
    anyhow::ensure!(
        !augments.is_empty(),
        "{url}: keine Augment-Karten im Svelte-SSR gefunden"
    );
    Ok(augments)
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(found) = tag.find(&needle) {
            let start = found + needle.len();
            let end = tag[start..].find(quote)? + start;
            return Some(&tag[start..end]);
        }
    }
    None
}

fn class_has(tag: &str, class_name: &str) -> bool {
    attr(tag, "class")
        .is_some_and(|classes| classes.split_ascii_whitespace().any(|c| c == class_name))
}

fn tag_ranges(html: &str, tag_name: &str) -> Vec<(usize, usize)> {
    let needle = format!("<{tag_name}");
    let mut ranges = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = html[cursor..].find(&needle) {
        let start = cursor + relative;
        let Some(relative_end) = html[start..].find('>') else {
            break;
        };
        let end = start + relative_end + 1;
        ranges.push((start, end));
        cursor = end;
    }
    ranges
}

fn decode_html(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        output.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest.find(';').filter(|index| *index <= 12) else {
            output.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "apos" | "#39" => Some('\''),
            "quot" => Some('"'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(character) = decoded {
            output.push(character);
        } else {
            output.push_str(&rest[..=semi]);
        }
        rest = &rest[semi + 1..];
    }
    output.push_str(rest);
    output
}

fn text_content(fragment: &str) -> String {
    let mut plain = String::with_capacity(fragment.len());
    let mut in_tag = false;
    for character in fragment.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => plain.push(character),
            _ => {}
        }
    }
    decode_html(plain.trim())
}

fn find_name(segment: &str) -> Option<String> {
    for (start, end) in tag_ranges(segment, "h4") {
        let tag = &segment[start..end];
        if !class_has(tag, "name") {
            continue;
        }
        let close = segment[end..].find("</h4>")? + end;
        let name = text_content(&segment[end..close]);
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

fn find_icon(segment: &str) -> String {
    for (start, end) in tag_ranges(segment, "img") {
        let tag = &segment[start..end];
        if class_has(tag, "augment-img") {
            return attr(tag, "src")
                .map(decode_html)
                .and_then(|url| crate::recommendations::approved_image_url(&url))
                .unwrap_or_default();
        }
    }
    String::new()
}

fn find_tier(segment: &str) -> Option<&'static str> {
    [
        ("tier-s.svg", "S"),
        ("tier-a.svg", "A"),
        ("tier-b.svg", "B"),
        ("tier-c.svg", "C"),
        ("tier-d.svg", "D"),
    ]
    .into_iter()
    .find_map(|(needle, tier)| segment.contains(needle).then_some(tier))
}

/// Parse only cards whose opening div contains both exact class tokens. This
/// avoids collecting navigation, champion, or related-content tier widgets.
fn parse_svelte_cards(html: &str) -> Vec<Value> {
    let cards: Vec<(usize, usize)> = tag_ranges(html, "div")
        .into_iter()
        .filter(|(start, end)| {
            let tag = &html[*start..*end];
            class_has(tag, "augment") && class_has(tag, "card-container")
        })
        .collect();
    let mut augments = Vec::new();
    let mut seen = HashSet::new();

    for (index, (start, content_start)) in cards.iter().copied().enumerate() {
        let end = cards
            .get(index + 1)
            .map(|(next_start, _)| *next_start)
            .unwrap_or(html.len());
        let opening = &html[start..content_start];
        let segment = &html[content_start..end];
        let Some(id) = attr(opening, "id").and_then(|value| value.parse::<i64>().ok()) else {
            continue;
        };
        let (Some(name), Some(tier)) = (find_name(segment), find_tier(segment)) else {
            continue;
        };
        if !seen.insert((id, name.clone())) {
            continue;
        }
        augments.push(json!({
            "id": id,
            "name": name,
            "tier": tier,
            // Current aggregate pages expose tier and ordering, but no honest
            // global WR/PR. Keep the existing schema without inventing rates.
            "winRate": 0.0,
            "pickRate": 0.0,
            "icon": find_icon(segment),
        }));
    }

    augments.sort_by(|a, b| {
        tier_rank(a["tier"].as_str().unwrap_or(""))
            .cmp(&tier_rank(b["tier"].as_str().unwrap_or("")))
            .then_with(|| {
                a["name"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["name"].as_str().unwrap_or(""))
            })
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

    const SVELTE_FIXTURE: &str = r#"
      <nav><img src="/tier-icon/tier-s.svg"><h4 class="name">Ignore me</h4></nav>
      <div id="11" class="card-container augment svelte-a">
        <img src="https://blitz-cdn.blitz.gg/one.webp" alt="It's Critical" class="augment-img svelte-b">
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
    fn parses_only_complete_svelte_augment_cards() {
        let parsed = parse_svelte_cards(SVELTE_FIXTURE);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0]["id"], 11);
        assert_eq!(parsed[0]["name"], "It's Critical");
        assert_eq!(parsed[0]["tier"], "S");
        assert_eq!(parsed[0]["icon"], "https://blitz-cdn.blitz.gg/one.webp");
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
            "arena": [],
        });
        assert!(!state.cached_fresh_at(now));
        state.data.lock().unwrap()["arena"] = json!([{"name":"B"}]);
        assert!(state.cached_fresh_at(now));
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
            Some(Ok(vec![json!({"id":3,"name":"Fresh ARAM"})])),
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
        let aram = aram.expect("ARAM Mayhem SSR");
        let arena = arena.expect("Arena SSR");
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
