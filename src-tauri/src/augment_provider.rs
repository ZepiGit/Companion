//! Modusgetrennte Champion-Basisbewertungen, unabhängig von Auswahl-Evidenz.
use crate::data_dragon::{ChampInfo, ChampMap};
use crate::lock_ext::{LockExt, RwLockExt};
use futures_util::future::{BoxFuture, FutureExt, Shared};
use lol_companion::augment_tiers::parse_champion_tiers;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const MAX_BODY: usize = 4_000_000;
const MAX_ENTRIES: usize = 32;
const MAX_INFLIGHT: usize = 2;
const TTL: Duration = Duration::from_secs(3600);
type Fetch = Shared<BoxFuture<'static, Result<Value, String>>>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Context {
    mode: String,
    variant: String,
    champion_id: i64,
    slug: String,
}

impl Context {
    fn new(
        champion_id: i64,
        slug: &str,
        mode: &str,
        variant: Option<&str>,
    ) -> Result<Self, String> {
        let mode = match mode.trim().to_ascii_lowercase().as_str() {
            "mayhem" | "aram-mayhem" => "mayhem",
            "arena" => "arena",
            _ => return Err("Unbekannter Augment-Modus".into()),
        };
        let variant = variant.ok_or("augment_source_variant_unavailable")?;
        if variant != "standard"
            && !(mode == "mayhem" && variant == "kiwi-custom")
            && !(mode == "arena" && variant == "bravery")
        {
            return Err("Nicht verifizierte Modusvariante".into());
        }
        let slug = slug.to_ascii_lowercase();
        if champion_id <= 0 || slug.is_empty() || !slug.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("Champion-ID oder kanonischer Slug ungültig".into());
        }
        Ok(Self {
            mode: mode.into(),
            variant: variant.into(),
            champion_id,
            slug,
        })
    }

    fn url(&self) -> String {
        let path = if self.mode == "arena" {
            "arena"
        } else {
            "aram-mayhem"
        };
        format!("https://blitz.gg/lol/champions/{}/{path}", self.slug)
    }
}

#[derive(Default)]
struct CacheInner {
    // Pro Kontext bleibt nur der neueste Wert; dataVersion lebt im Payload.
    entries: HashMap<Context, (Instant, Value)>,
    pending: HashMap<Context, (u64, Fetch)>,
    next_request: u64,
}

impl CacheInner {
    fn get(&self, context: &Context) -> Option<Value> {
        let (at, value) = self.entries.get(context)?;
        (at.elapsed() < TTL).then(|| value.clone())
    }

    fn store(&mut self, context: Context, value: Value) {
        self.entries.remove(&context);
        while self.entries.len() >= MAX_ENTRIES {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(key, _)| key.clone());
            if let Some(key) = oldest {
                self.entries.remove(&key);
            } else {
                break;
            }
        }
        self.entries.insert(context, (Instant::now(), value));
    }
}

#[derive(Default)]
pub struct AugmentTierCache(Arc<Mutex<CacheInner>>);

async fn cached_fetch(
    cache: Arc<Mutex<CacheInner>>,
    context: Context,
    source: impl FnOnce() -> Fetch,
) -> Result<Value, String> {
    let (pending, start_driver) = {
        let mut state = cache.lock_recover();
        if let Some(value) = state.get(&context) {
            return Ok(value);
        }
        if let Some((_, pending)) = state.pending.get(&context) {
            (pending.clone(), false)
        } else {
            if state.pending.len() >= MAX_INFLIGHT {
                return Err("Champion-Tierabruf ausgelastet".into());
            }
            state.next_request += 1;
            let request = state.next_request;
            let output = source();
            let owner = Arc::downgrade(&cache);
            let key = context.clone();
            let pending = async move {
                let result = output.await;
                if let Some(cache) = owner.upgrade() {
                    let mut state = cache.lock_recover();
                    if state
                        .pending
                        .get(&key)
                        .is_some_and(|(id, _)| *id == request)
                    {
                        state.pending.remove(&key);
                        if let Ok(value) = &result {
                            state.store(key, value.clone());
                        }
                    }
                }
                result
            }
            .boxed()
            .shared();
            state.pending.insert(context, (request, pending.clone()));
            (pending, true)
        }
    };
    // Ein getrennter begrenzter Task beendet den Abruf auch nach Webview-Abbruch.
    if start_driver {
        let work = pending.clone();
        tauri::async_runtime::spawn(async move {
            let _ = work.await;
        });
    }
    pending.await
}

fn http() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(crate::recommendations::UA)
                .timeout(Duration::from_secs(12))
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    let url = attempt.url();
                    if attempt.previous().len() < 3
                        && url.scheme() == "https"
                        && url.host_str() == Some("blitz.gg")
                        && url.port_or_known_default() == Some(443)
                        && url.username().is_empty()
                        && url.password().is_none()
                    {
                        attempt.follow()
                    } else {
                        attempt.stop()
                    }
                }))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub(crate) fn fingerprint(html: &str) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in html.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    format!("html-fnv1a64-{hash:016x}")
}

fn envelope(context: &Context, champion: &ChampInfo, html: &str) -> Result<Value, String> {
    let augments = parse_champion_tiers(html, &context.mode)?;
    if augments.is_empty() {
        return Err("Keine Champion-Tierkarten im verifizierten HTML-Abschnitt".into());
    }
    Ok(json!({
        "source":"blitz.gg", "sourceUrl":context.url(), "mode":context.mode,
        "modeVariant":context.variant, "championId":context.champion_id,
        "championName":champion.name, "slug":context.slug,
        "scope":"champion-base-only", "scale":["S","A","B","C","D"],
        "sourcePatch":null, "region":null, "dataVersion":fingerprint(html),
        "ttlSeconds":TTL.as_secs(),
        "evaluatedAtUnixSeconds":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),
        "coverage":"published-subset", "status":"available", "augments":augments
    }))
}

async fn fetch(context: Context, champion: ChampInfo) -> Result<Value, String> {
    // Die öffentlichen Seiten belegen keine getrennte Variantenpopulation.
    if context.variant != "standard" {
        return Err("augment_source_variant_unavailable".into());
    }
    let mut response = http()?
        .get(context.url())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let expected = reqwest::Url::parse(&context.url()).map_err(|e| e.to_string())?;
    if !response
        .url()
        .path()
        .trim_end_matches('/')
        .eq_ignore_ascii_case(expected.path())
    {
        return Err("augment_source_context_mismatch".into());
    }
    if !response.status().is_success() {
        return Err(format!("blitz.gg: HTTP {}", response.status()));
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_BODY as u64)
    {
        return Err("Tierseite überschreitet Größenlimit".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len().saturating_add(chunk.len()) > MAX_BODY {
            return Err("Tierseite überschreitet Größenlimit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let html = String::from_utf8(bytes).map_err(|_| "Tierseite enthält ungültiges UTF-8")?;
    envelope(&context, &champion, &html)
}

/// Champion-Tierseite eines Modus über denselben begrenzten Cache wie der
/// Command; auch vom Karten-Overlay genutzt.
pub(crate) async fn champion_tiers(
    app: &AppHandle,
    champion_id: i64,
    mode: &str,
    mode_variant: Option<&str>,
) -> Result<Value, String> {
    let champion = app
        .state::<ChampMap>()
        .read_recover()
        .get(&champion_id)
        .cloned()
        .ok_or("Champion-ID nicht verifiziert")?;
    let context = Context::new(champion_id, &champion.slug, mode, mode_variant)?;
    let cache = app.state::<AugmentTierCache>().0.clone();
    cached_fetch(cache, context.clone(), move || {
        fetch(context, champion).boxed().shared()
    })
    .await
}

#[tauri::command]
pub async fn fetch_champion_augment_tiers(
    app: AppHandle,
    champion_id: i64,
    mode: String,
    mode_variant: Option<String>,
) -> Result<Value, String> {
    champion_tiers(&app, champion_id, &mode, mode_variant.as_deref()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn context(mode: &str) -> Context {
        Context::new(222, "Jinx", mode, Some("standard")).unwrap()
    }
    async fn assert_live_source(mode: &str) {
        let champion = ChampInfo {
            name: "Jinx".into(),
            slug: "Jinx".into(),
            ..Default::default()
        };
        let data = fetch(context(mode), champion)
            .await
            .expect("öffentliche Champion-Tiers");
        assert_eq!(data["mode"], mode);
        assert_eq!(data["championId"], 222);
        assert!(data["augments"].as_array().unwrap().len() >= 3);
        assert!(data["sourcePatch"].is_null());
    }
    #[tokio::test]
    #[ignore = "Öffentliche Blitz-Mayhem-Seite; separat vom deterministischen Gate prüfen"]
    async fn live_champion_source_mayhem() {
        assert_live_source("mayhem").await;
    }
    #[tokio::test]
    #[ignore = "Öffentliche Blitz-Arena-Seite; separat vom deterministischen Gate prüfen"]
    async fn live_champion_source_arena() {
        assert_live_source("arena").await;
    }
    #[test]
    fn modes_and_variants_are_distinct_and_checked() {
        assert_eq!(context("mayhem"), context("aram-mayhem"));
        assert_ne!(context("mayhem"), context("arena"));
        assert_ne!(
            context("mayhem"),
            Context::new(222, "Jinx", "mayhem", Some("kiwi-custom")).unwrap()
        );
        assert!(Context::new(222, "Jinx", "arena", None).is_err());
        assert!(Context::new(222, "Jinx", "arena", Some("unknown")).is_err());
        assert!(Context::new(222, "Jinx", "ARAM", None).is_err());
        assert!(Context::new(222, "../Jinx", "arena", Some("standard")).is_err());
    }
    #[tokio::test]
    async fn unproven_variant_never_requests_or_relabels_standard_source() {
        let ctx = Context::new(222, "Jinx", "arena", Some("bravery")).unwrap();
        let error = fetch(
            ctx,
            ChampInfo {
                name: "Jinx".into(),
                slug: "Jinx".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error, "augment_source_variant_unavailable");
    }
    #[test]
    fn cache_does_not_cross_champion_or_mode() {
        let mut cache = CacheInner::default();
        cache.store(context("mayhem"), json!({"dataVersion":"v1"}));
        assert!(cache.get(&context("mayhem")).is_some());
        assert!(cache.get(&context("arena")).is_none());
        assert!(cache
            .get(&Context::new(103, "Ahri", "mayhem", Some("standard")).unwrap())
            .is_none());
        cache.store(context("mayhem"), json!({"dataVersion":"v2"}));
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.get(&context("mayhem")).unwrap()["dataVersion"], "v2");
    }
    #[test]
    fn cache_is_bounded_and_expires() {
        let mut cache = CacheInner::default();
        for id in 1..=40 {
            cache.store(
                Context::new(id, "Jinx", "arena", Some("standard")).unwrap(),
                json!({"dataVersion":"v"}),
            );
        }
        assert_eq!(cache.entries.len(), MAX_ENTRIES);
        // Ersetzen bei vollem Cache darf keinen zweiten Kontext verdrängen.
        let newest = Context::new(40, "Jinx", "arena", Some("standard")).unwrap();
        cache.store(newest.clone(), json!({"dataVersion":"updated"}));
        assert_eq!(cache.entries.len(), MAX_ENTRIES);
        assert_eq!(cache.get(&newest).unwrap()["dataVersion"], "updated");
        assert!(cache
            .get(&Context::new(9, "Jinx", "arena", Some("standard")).unwrap())
            .is_some());
        for (at, _) in cache.entries.values_mut() {
            *at = Instant::now() - TTL - Duration::from_secs(1);
        }
        assert!(cache
            .get(&Context::new(40, "Jinx", "arena", Some("standard")).unwrap())
            .is_none());
    }
    #[tokio::test]
    async fn simultaneous_requests_share_one_network_future() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let calls = Arc::new(AtomicUsize::new(0));
        let cache = Arc::new(Mutex::new(CacheInner::default()));
        let requests = (0..12).map(|_| {
            let calls = calls.clone();
            let cache = cache.clone();
            async move {
                cached_fetch(cache, context("arena"), move || {
                    async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(30)).await;
                        Ok(json!({"dataVersion":"one"}))
                    }
                    .boxed()
                    .shared()
                })
                .await
            }
        });
        assert!(futures_util::future::join_all(requests)
            .await
            .iter()
            .all(Result::is_ok));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(cache.lock_recover().pending.is_empty());
    }
    #[tokio::test]
    async fn failed_requests_release_capacity() {
        let cache = Arc::new(Mutex::new(CacheInner::default()));
        assert!(cached_fetch(cache.clone(), context("arena"), || async {
            Err("offline".into())
        }
        .boxed()
        .shared())
        .await
        .is_err());
        assert!(cache.lock_recover().pending.is_empty());
        assert!(cached_fetch(cache, context("arena"), || async {
            Ok(json!({"dataVersion":"retry"}))
        }
        .boxed()
        .shared())
        .await
        .is_ok());
    }
    #[test]
    fn unknown_patch_is_not_relabelled_as_current_game_patch() {
        let html = r#"<div class="augment"><span class="name">One</span><img class="tier-icon" src="/tier-a.svg"></div>"#;
        let data = envelope(
            &context("mayhem"),
            &ChampInfo {
                name: "Jinx".into(),
                ..Default::default()
            },
            html,
        )
        .unwrap();
        assert!(data["sourcePatch"].is_null());
        assert_eq!(data["championId"], 222);
        assert_eq!(data["coverage"], "published-subset");
        assert_ne!(fingerprint(html), fingerprint("other"));
        assert!(!data.to_string().contains("winRate"));
    }
}
