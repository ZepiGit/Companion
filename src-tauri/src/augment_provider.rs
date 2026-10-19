//! Modusgetrennte Champion-Basisbewertungen, unabhängig von Auswahl-Evidenz.
use crate::data_dragon::{ChampInfo, ChampMap};
use crate::lock_ext::{LockExt, RwLockExt};
use futures_util::future::{BoxFuture, FutureExt, Shared};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const MAX_BODY: usize = 4_000_000;
const MAX_ENTRIES: usize = 32;
const MAX_INFLIGHT: usize = 2;
const TTL: Duration = Duration::from_secs(3600);
pub(crate) const SOURCE_MAX_AGE: u64 = 48 * 3600;
type Fetch = Shared<BoxFuture<'static, Result<Value, String>>>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Context {
    mode: String,
    champion_id: i64,
}

impl Context {
    fn new(
        champion_id: i64,
        slug: &str,
        mode: &str,
        _variant: Option<&str>,
    ) -> Result<Self, String> {
        let mode = match mode.trim().to_ascii_lowercase().as_str() {
            "mayhem" | "aram-mayhem" => "mayhem",
            "arena" => "arena",
            _ => return Err("Unbekannter Augment-Modus".into()),
        };
        let slug = slug.to_ascii_lowercase();
        if champion_id <= 0 || slug.is_empty() || !slug.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("Champion-ID oder kanonischer Slug ungültig".into());
        }
        Ok(Self {
            mode: mode.into(),
            champion_id,
        })
    }

    fn url(&self) -> String {
        let query = self.query();
        let base = format!("https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/{query}");
        if self.champion_id > 0 {
            format!("{base}?champion_id={}", self.champion_id)
        } else {
            base
        }
    }

    fn query(&self) -> String {
        let prefix = if self.mode == "arena" {
            "arena"
        } else {
            "aram_mayhem"
        };
        format!(
            "{prefix}_{}",
            if self.champion_id > 0 {
                "champion"
            } else {
                "augments"
            }
        )
    }
}

#[derive(PartialEq, Eq)]
struct FetchDiagnostic {
    patch: Option<String>,
    schema: Option<u64>,
    reason: String,
}

#[derive(Default)]
struct CacheInner {
    diagnostics: HashMap<Context, FetchDiagnostic>,
    // Pro Kontext bleibt nur der neueste Wert; dataVersion lebt im Payload.
    entries: HashMap<Context, (Instant, Value)>,
    pending: HashMap<Context, (u64, Fetch)>,
    next_request: u64,
}

impl CacheInner {
    fn get(&self, context: &Context) -> Option<Value> {
        let (at, value) = self.entries.get(context)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let source_fresh = value["metadataSchema"] != 3
            || value["sourceGeneratedAtUnixSeconds"]
                .as_u64()
                .and_then(|generated| now.checked_sub(generated))
                .is_some_and(|age| age < SOURCE_MAX_AGE);
        // Der Metadatenjoin kann nach dem GET noch warten. Die spätere Cache-
        // Einfügung darf deshalb die Abruffrist des Envelopes nicht verlängern.
        let retrieval_fresh = value["metadataSchema"] != 3
            || value["retrievedAtUnixSeconds"]
                .as_u64()
                .and_then(|retrieved| now.checked_sub(retrieved))
                .zip(value["ttlSeconds"].as_u64())
                .is_some_and(|(age, ttl)| age < ttl);
        (at.elapsed() < TTL && source_fresh && retrieval_fresh).then(|| value.clone())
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
                    let diagnostic = match &result {
                        Ok(value) => FetchDiagnostic {
                            patch: value["sourcePatch"].as_str().map(str::to_owned),
                            schema: value["metadataSchema"].as_u64(),
                            reason: "accepted".into(),
                        },
                        Err(error) => FetchDiagnostic {
                            patch: None,
                            schema: None,
                            reason: provider_error_reason(error).into(),
                        },
                    };
                    let mut state = cache.lock_recover();
                    let changed = state.diagnostics.get(&key) != Some(&diagnostic);
                    if changed {
                        if state.diagnostics.len() >= MAX_ENTRIES {
                            state.diagnostics.clear();
                        }
                        state.diagnostics.insert(
                            key.clone(),
                            FetchDiagnostic {
                                patch: diagnostic.patch.clone(),
                                schema: diagnostic.schema,
                                reason: diagnostic.reason.clone(),
                            },
                        );
                    }
                    if state
                        .pending
                        .get(&key)
                        .is_some_and(|(id, _)| *id == request)
                    {
                        state.pending.remove(&key);
                        if let Ok(value) = &result {
                            state.store(key.clone(), value.clone());
                        }
                    }
                    drop(state);
                    if changed {
                        if result.is_ok() {
                            tracing::info!(mode = %key.mode, champion_id = key.champion_id,
                                patch = ?diagnostic.patch, schema = ?diagnostic.schema,
                                reason = %diagnostic.reason, "Augment-Providerabruf");
                        } else {
                            tracing::warn!(mode = %key.mode, champion_id = key.champion_id,
                                reason = %diagnostic.reason, "Augment-Providerabruf abgelehnt");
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
                        && url.host_str() == Some("data.v2.iesdev.com")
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

/// Der Anbieter liefert UTC mit optionalen Sekundenbruchteilen. Keine neue
/// Zeitbibliothek nur für diesen eng begrenzten, validierten Quellenvertrag.
pub(crate) fn generated_at(value: &str) -> Option<u64> {
    let (date, time) = value.strip_suffix('Z')?.split_once('T')?;
    let (clock, fraction) = time
        .split_once('.')
        .map_or((time, None), |(clock, fraction)| (clock, Some(fraction)));
    if date.len() != 10
        || clock.len() != 8
        || fraction.is_some_and(|fraction| {
            fraction.is_empty()
                || fraction.len() > 9
                || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return None;
    }
    let date: Vec<u32> = date
        .split('-')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let time: Vec<u32> = clock
        .split(':')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    if date.len() != 3 || time.len() != 3 {
        return None;
    }
    let (year, month, day) = (date[0], date[1], date[2]);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1970..=2100).contains(&year)
        || !(1..=12).contains(&month)
        || day == 0
        || day > days[(month - 1) as usize]
        || time[0] >= 24
        || time[1] >= 60
        || time[2] >= 60
    {
        return None;
    }
    let leap_before = |year: u32| year / 4 - year / 100 + year / 400;
    let elapsed = (year - 1970) * 365 + leap_before(year - 1) - leap_before(1969)
        + days[..(month - 1) as usize].iter().sum::<u32>()
        + day
        - 1;
    Some(u64::from(elapsed) * 86400 + u64::from(time[0] * 3600 + time[1] * 60 + time[2]))
}

fn source_id(value: &Value) -> Option<i64> {
    let id = value.as_i64().or_else(|| value.as_str()?.parse().ok())?;
    (1..=1_000_000).contains(&id).then_some(id)
}

/// Numerische Blitz-Tier-ID: nur eine ganzzahlige JSON-Zahl 1..=5 (Strings,
/// Brüche und 0/6+ bleiben unbekannt und werden niemals zu D).
fn tier_id(value: &Value) -> Option<u8> {
    value
        .as_i64()
        .filter(|id| (1..=5).contains(id))
        .map(|id| id as u8)
}

fn tier(value: &Value) -> Option<&'static str> {
    match tier_id(value)? {
        1 => Some("S"),
        2 => Some("A"),
        3 => Some("B"),
        4 => Some("C"),
        _ => Some("D"),
    }
}

/// Anbieteranteil unverändert durchreichen: nur endlich und in `[0,1]`. Fehlend
/// oder ungültig wird `None` (nie 0); ein echtes 0 bleibt `Some(0.0)`.
fn pick_rate(value: Option<f64>) -> Option<f64> {
    value.filter(|x| x.is_finite() && (0.0..=1.0).contains(x))
}

/// Ausschließlich das belegte Augment-Modell; Champion-Gesamttier, Items und
/// stage/top_champion-Statistiken sind keine Bewertungen angebotener Augments.
fn envelope(
    context: &Context,
    champion: &ChampInfo,
    body: &Value,
    now: u64,
) -> Result<Value, String> {
    if body["meta"]["game"] != "lol" || body["meta"]["query"] != context.query() {
        return Err("augment_source_context_mismatch".into());
    }
    let generated = body["meta"]["generated_at"]
        .as_str()
        .and_then(generated_at)
        .ok_or("augment_source_timestamp_invalid")?;
    if generated > now || now - generated >= SOURCE_MAX_AGE {
        return Err("augment_source_stale".into());
    }
    let rows = body["data"]
        .as_array()
        .filter(|rows| !rows.is_empty() && rows.len() <= 10_000)
        .ok_or("augment_source_rows_invalid")?;
    let mut patch = None;
    // Label, numerische Tier-ID und Pickrate gehören zur selben Quellrow und
    // werden pro numerischer ID gemeinsam geführt (None = alles unbekannt).
    let mut augments = HashMap::<i64, Option<(&'static str, u8, Option<f64>)>>::new();
    let mut insert = |id: i64, rated: Option<(&'static str, u8, Option<f64>)>| {
        // Jeder doppelte numerische Schlüssel bleibt unbewertet; auch gleiche
        // Werte sind keine Rechtfertigung für einen mehrdeutigen Join.
        augments
            .entry(id)
            .and_modify(|old| *old = None)
            .or_insert(rated);
    };
    for row in rows {
        let current = row["patch"]
            .as_str()
            .filter(|patch| crate::augment_catalog::valid_patch(patch))
            .ok_or("augment_source_patch_invalid")?;
        if patch.is_some_and(|patch| patch != current) {
            return Err("augment_source_patch_ambiguous".into());
        }
        patch = Some(current);
        if context.champion_id > 0 {
            if rows.len() != 1 || source_id(&row["champion_id"]) != Some(context.champion_id) {
                return Err("augment_source_champion_mismatch".into());
            }
            let entries = row["data"]["augments"]
                .as_object()
                .filter(|entries| entries.len() <= 10_000)
                .ok_or("augment_source_model_invalid")?;
            for (key, value) in entries {
                let id =
                    source_id(&Value::String(key.clone())).ok_or("augment_source_id_invalid")?;
                // Nur Arena-Championobjekte liefern hier eine belegte Pickrate;
                // Mayhem und allgemeine Tiers bleiben ohne PR.
                let rate = if context.mode == "arena" {
                    pick_rate(
                        value
                            .as_object()
                            .and_then(|object| object.get("pick_rate"))
                            .and_then(Value::as_f64),
                    )
                } else {
                    None
                };
                insert(
                    id,
                    tier(&value["tier"])
                        .zip(tier_id(&value["tier"]))
                        .map(|(label, tier_id)| (label, tier_id, rate)),
                );
            }
        } else {
            let id = source_id(&row["augment_id"]).ok_or("augment_source_id_invalid")?;
            if !row["stats"].is_object() {
                return Err("augment_source_model_invalid".into());
            }
            // `stats.pick_rate` wird bewusst nicht übernommen: allgemeine
            // Modusbewertungen tragen keine Pickrate.
            insert(
                id,
                tier(&row["stats"]["tier"])
                    .zip(tier_id(&row["stats"]["tier"]))
                    .map(|(label, tier_id)| (label, tier_id, None)),
            );
        }
    }
    if augments.is_empty() {
        return Err("augment_source_empty".into());
    }
    let champion_scope = context.champion_id > 0;
    let mut entries: Vec<_> = augments
        .into_iter()
        .map(|(id, rated)| {
            let (tier, tier_id, pick_rate) = match rated {
                Some((tier, tier_id, pick_rate)) => (Some(tier), Some(tier_id), pick_rate),
                None => (None, None, None),
            };
            json!({"id":id,"tier":tier,"tierId":tier_id,"pickRate":pick_rate})
        })
        .collect();
    entries.sort_by_key(|entry| entry["id"].as_i64());
    Ok(json!({
        "metadataSchema":3,"source":"blitz.gg","sourceUrl":context.url(),"mode":context.mode,
        "modeVariant":null,"sourceVariant":null,"sourcePopulation":if champion_scope {"champion-mode"} else {"mode"},
        "championId":if champion_scope {Some(context.champion_id)} else {None},"championName":if champion_scope {Some(&champion.name)} else {None},
        "slug":if champion_scope {Some(&champion.slug)} else {None},"scope":if champion_scope {"champion-base-only"} else {"mode"},
        "applicability":"base-only","scale":["S","A","B","C","D"],"sourcePatch":patch,"region":null,
        "sourceGeneratedAtUnixSeconds":generated,"retrievedAtUnixSeconds":now,"evaluatedAtUnixSeconds":now,
        "sourceMaxAgeSeconds":SOURCE_MAX_AGE,"ttlSeconds":TTL.as_secs(),"dataVersion":fingerprint(&body.to_string()),
        "coverage":"published-subset","status":"available","augments":entries
    }))
}

fn provider_error_reason(error: &str) -> &str {
    // Nur eigene kontrollierte Fehlercodes/-texte, niemals reqwest-URLs,
    // Antwortkörper oder Accountdaten in die dauerhafte Diagnose übernehmen.
    if error.starts_with("augment_")
        && error
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
    {
        error
    } else if error.starts_with("blitz.gg: HTTP ") {
        "http_status"
    } else if error == "Tierseite überschreitet Größenlimit" {
        "body_too_large"
    } else if error == "Augmentquelle enthält ungültiges JSON" {
        "invalid_json"
    } else {
        "transport_or_client_error"
    }
}

async fn fetch(context: Context, champion: ChampInfo) -> Result<Value, String> {
    let mut response = http()?
        .get(context.url())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let expected = reqwest::Url::parse(&context.url()).map_err(|e| e.to_string())?;
    if response.url() != &expected {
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
    let body: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Augmentquelle enthält ungültiges JSON")?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut result = envelope(&context, &champion, &body, now)?;
    let patch = result["sourcePatch"]
        .as_str()
        .ok_or("augment_source_patch_invalid")?;
    let catalog = crate::augment_catalog::mode_entries(&context.mode, patch, None)
        .await
        .ok_or("augment_mode_catalog_unavailable")?;
    let names = crate::augment_catalog::names_by_id(&catalog);
    let rows = result["augments"]
        .as_array_mut()
        .ok_or("augment_source_rows_invalid")?;
    rows.retain_mut(|row| {
        let Some(name) = row["id"].as_i64().and_then(|id| names.get(&id)) else {
            return false;
        };
        row["name"] = json!(name);
        true
    });
    if rows.is_empty() {
        return Err("augment_source_join_empty".into());
    }
    Ok(result)
}

pub(crate) async fn general_tiers(app: &AppHandle, mode: &str) -> Result<Value, String> {
    let mut context = Context::new(1, "mode", mode, None)?;
    context.champion_id = 0;
    let cache = app.state::<AugmentTierCache>().0.clone();
    cached_fetch(cache, context.clone(), move || {
        fetch(context, ChampInfo::default()).boxed().shared()
    })
    .await
}

/// Champion-Modell eines Modus über denselben begrenzten Cache wie der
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
pub(crate) fn normalize_sample(
    body: &Value,
    champion_id: i64,
    mode: &str,
    now: u64,
) -> Result<Value, String> {
    let mut context = Context::new(champion_id.max(1), "fixture", mode, None)?;
    context.champion_id = champion_id;
    envelope(&context, &ChampInfo::default(), body, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_diagnostics_never_log_transport_details_or_untrusted_error_suffixes() {
        assert_eq!(
            provider_error_reason("augment_source_patch_invalid"),
            "augment_source_patch_invalid"
        );
        assert_eq!(
            provider_error_reason("request failed for https://example.invalid/private"),
            "transport_or_client_error"
        );
        assert_eq!(
            provider_error_reason("augment_error: private response"),
            "transport_or_client_error"
        );
        assert_eq!(
            provider_error_reason("blitz.gg: HTTP 503 Service Unavailable"),
            "http_status"
        );
    }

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
        assert!(data["sourcePatch"]
            .as_str()
            .is_some_and(crate::augment_catalog::valid_patch));
    }
    #[tokio::test]
    #[ignore = "Öffentliche Blitz-Mayhem-JSON-Quelle; separat vom deterministischen Gate prüfen"]
    async fn live_champion_source_mayhem() {
        assert_live_source("mayhem").await;
    }
    #[tokio::test]
    #[ignore = "Öffentliche Blitz-Arena-JSON-Quelle; separat vom deterministischen Gate prüfen"]
    async fn live_champion_source_arena() {
        assert_live_source("arena").await;
    }
    #[tokio::test]
    #[ignore = "Öffentliche Blitz-Modus-JSON-Quellen; separat vom deterministischen Gate prüfen"]
    async fn live_general_json_sources_join_only_explicit_mode_metadata() {
        for mode in ["arena", "mayhem"] {
            let mut context = context(mode);
            context.champion_id = 0;
            let result = fetch(context, ChampInfo::default()).await.unwrap();
            assert_eq!(result["sourcePopulation"], "mode");
            assert!(result["championId"].is_null());
            assert!(result["augments"].as_array().unwrap().len() > 100);
        }
    }
    #[test]
    fn source_cache_is_bound_to_mode_and_champion_without_invented_variants() {
        assert_eq!(context("mayhem"), context("aram-mayhem"));
        assert_ne!(context("mayhem"), context("arena"));
        for variant in [None, Some("standard"), Some("bravery"), Some("kiwi-custom")] {
            assert_eq!(
                context("arena"),
                Context::new(222, "Jinx", "arena", variant).unwrap()
            );
        }
        assert!(Context::new(222, "Jinx", "ARAM", None).is_err());
        assert!(Context::new(222, "../Jinx", "arena", None).is_err());
        assert_eq!(context("arena").url(),"https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_champion?champion_id=222");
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

    #[test]
    fn fresh_cache_insertion_cannot_extend_expired_envelope_retrieval_ttl() {
        let mut cache = CacheInner::default();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut value = json!({"metadataSchema":3,"sourceGeneratedAtUnixSeconds":now-7200,
            "retrievedAtUnixSeconds":now-3600,"ttlSeconds":3600});
        cache.store(context("arena"), value.clone());
        assert!(
            cache.get(&context("arena")).is_none(),
            "frischer Cache-Instant darf abgelaufene GET-Daten nicht wiederbeleben"
        );
        value["retrievedAtUnixSeconds"] = json!(now - 1);
        cache.store(context("arena"), value.clone());
        assert!(cache.get(&context("arena")).is_some());
        value["retrievedAtUnixSeconds"] = json!(now + 60);
        cache.store(context("arena"), value);
        assert!(
            cache.get(&context("arena")).is_none(),
            "zukünftige Abrufzeit ist keine frische Quelle"
        );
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
    fn fixture() -> Value {
        serde_json::from_str(include_str!("fixtures/blitz-json-regressions.json")).unwrap()
    }

    #[test]
    fn real_json_champion_tier_wins_over_general_without_using_champion_or_item_tier() {
        let fixtures = fixture();
        let now = generated_at(
            fixtures["jinxMayhem"]["meta"]["generated_at"]
                .as_str()
                .unwrap(),
        )
        .unwrap()
            + 1;
        let champion = envelope(
            &context("mayhem"),
            &ChampInfo::default(),
            &fixtures["jinxMayhem"],
            now,
        )
        .unwrap();
        let mut general = context("mayhem");
        general.champion_id = 0;
        let general = envelope(
            &general,
            &ChampInfo::default(),
            &fixtures["generalMayhem"],
            now,
        )
        .unwrap();
        assert_eq!(champion["augments"][0]["id"], 1038);
        assert_eq!(champion["augments"][0]["tier"], "S");
        assert_eq!(champion["augments"][0]["tierId"], 1);
        assert_eq!(champion["augments"][0].get("pickRate"), Some(&Value::Null));
        assert_eq!(general["augments"][0]["tier"], "A");
        assert_eq!(general["augments"][0]["tierId"], 2);
        assert_eq!(general["augments"][0].get("pickRate"), Some(&Value::Null));
        assert_eq!(champion["sourcePopulation"], "champion-mode");
        assert!(champion["sourceVariant"].is_null());
        assert_eq!(champion["sourcePatch"], "16.20");
        assert_ne!(
            champion["sourceGeneratedAtUnixSeconds"],
            champion["retrievedAtUnixSeconds"]
        );
        assert!(!champion.to_string().contains("winRate"));
    }

    #[test]
    fn wrong_model_champion_patch_and_stale_generation_are_rejected() {
        let body = fixture()["jinxMayhem"].clone();
        let now = generated_at(body["meta"]["generated_at"].as_str().unwrap()).unwrap();
        for (path, value) in [
            (vec!["meta", "query"], json!("arena_champion")),
            (vec!["meta", "game"], json!("valorant")),
        ] {
            let mut wrong = body.clone();
            wrong[path[0]][path[1]] = value;
            assert!(envelope(&context("mayhem"), &ChampInfo::default(), &wrong, now).is_err());
        }
        let mut wrong = body.clone();
        wrong["data"][0]["champion_id"] = json!("266");
        assert!(envelope(&context("mayhem"), &ChampInfo::default(), &wrong, now).is_err());
        wrong = body.clone();
        wrong["data"][0]["patch"] = json!("../16.20");
        assert!(envelope(&context("mayhem"), &ChampInfo::default(), &wrong, now).is_err());
        wrong = body.clone();
        wrong["data"][0]["data"] = json!({"tier":1,"items":{"1038":{"tier":1}}});
        assert!(envelope(&context("mayhem"), &ChampInfo::default(), &wrong, now).is_err());
        assert!(envelope(
            &context("mayhem"),
            &ChampInfo::default(),
            &body,
            now + SOURCE_MAX_AGE
        )
        .is_err());
        assert!(envelope(&context("mayhem"), &ChampInfo::default(), &body, now - 1).is_err());
    }

    #[test]
    fn explicit_unknown_tiers_remain_rows_and_duplicate_numeric_ids_stay_unrated() {
        let mut body = fixture()["jinxMayhem"].clone();
        let now = generated_at(body["meta"]["generated_at"].as_str().unwrap()).unwrap();
        for unknown in [json!(0), json!(6), Value::Null, json!("1"), json!(7)] {
            body["data"][0]["data"]["augments"]["1038"]["tier"] = unknown;
            let normalized =
                envelope(&context("mayhem"), &ChampInfo::default(), &body, now).unwrap();
            assert_eq!(normalized["augments"].as_array().unwrap().len(), 1);
            assert!(normalized["augments"][0]["tier"].is_null());
        }
        body["data"][0]["data"]["augments"] = json!({"1038":{"tier":1},"01038":{"tier":1}});
        assert!(
            envelope(&context("mayhem"), &ChampInfo::default(), &body, now).unwrap()["augments"][0]
                ["tier"]
                .is_null()
        );
    }

    #[test]
    fn arena_pick_rate_preserves_fraction_boundaries_and_rejects_invalid_values() {
        // Gekürzter Kontrollausschnitt, aus docs/research/overlays/2026-10-16/
        // spec-augments.md §4.1 rekonstruiert; kein neuer vollständiger Netzabruf.
        let body = fixture()["aatroxArenaPickRate"].clone();
        let now = generated_at(body["meta"]["generated_at"].as_str().unwrap()).unwrap() + 1;
        let original = normalize_sample(&body, 266, "arena", now).unwrap();
        assert_eq!(original["augments"][0]["id"], 310);
        assert_eq!(original["augments"][0]["tier"], "S");
        assert_eq!(original["augments"][0]["tierId"], 1);
        // Vergleich gegen den geparsten Quellwert: serde_json rundet ohne
        // `float_roundtrip` nicht immer exakt wie ein Rust-Literal.
        let source = &body["data"][0]["data"]["augments"]["310"]["pick_rate"];
        assert!(source.is_f64());
        assert_eq!(&original["augments"][0]["pickRate"], source);
        for value in [
            json!(0),
            json!(1),
            Value::Null,
            json!("0.0959"),
            json!(true),
            json!({}),
            json!([]),
            json!(-0.01),
            json!(1.01),
        ] {
            let mut changed = body.clone();
            changed["data"][0]["data"]["augments"]["310"]["pick_rate"] = value.clone();
            let normalized = normalize_sample(&changed, 266, "arena", now).unwrap();
            let row = &normalized["augments"][0];
            assert_eq!(row["tier"], "S");
            assert_eq!(row["tierId"], 1);
            assert_eq!(
                row["pickRate"].as_f64(),
                value.as_f64().filter(|x| (0.0..=1.0).contains(x))
            );
            assert!(row.get("pickRate").is_some());
        }
        let mut missing = body.clone();
        missing["data"][0]["data"]["augments"]["310"] = json!({"tier":1});
        let normalized = normalize_sample(&missing, 266, "arena", now).unwrap();
        assert_eq!(normalized["augments"][0]["tier"], "S");
        assert_eq!(normalized["augments"][0]["tierId"], 1);
        assert_eq!(normalized["augments"][0]["pickRate"], Value::Null);
        for value in [Value::Null, json!(true), json!(1), json!("S"), json!([])] {
            missing["data"][0]["data"]["augments"]["310"] = value;
            let normalized = normalize_sample(&missing, 266, "arena", now).unwrap();
            assert_eq!(
                normalized["augments"][0],
                json!({"id":310,"tier":null,"tierId":null,"pickRate":null})
            );
        }
        assert_eq!(pick_rate(None), None);
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01, 1.01] {
            assert_eq!(pick_rate(Some(value)), None);
        }
        assert_eq!(pick_rate(Some(0.0)), Some(0.0));
        assert_eq!(pick_rate(Some(1.0)), Some(1.0));
    }

    #[test]
    fn numeric_tier_and_duplicate_identity_keep_all_statistics_together() {
        let mut body = fixture()["aatroxArenaPickRate"].clone();
        let now = generated_at(body["meta"]["generated_at"].as_str().unwrap()).unwrap() + 1;
        for (id, label) in [(1, "S"), (2, "A"), (3, "B"), (4, "C"), (5, "D")] {
            body["data"][0]["data"]["augments"]["310"]["tier"] = json!(id);
            let normalized = normalize_sample(&body, 266, "arena", now).unwrap();
            assert_eq!(normalized["augments"][0]["tier"], label);
            assert_eq!(normalized["augments"][0]["tierId"], id);
        }
        for invalid in [
            json!(0),
            json!(6),
            json!(1.0),
            json!(1.5),
            json!("1"),
            Value::Null,
            json!(true),
            json!({}),
            json!([]),
        ] {
            body["data"][0]["data"]["augments"]["310"]["tier"] = invalid;
            let normalized = normalize_sample(&body, 266, "arena", now).unwrap();
            assert_eq!(
                normalized["augments"][0],
                json!({"id":310,"tier":null,"tierId":null,"pickRate":null})
            );
        }
        // Auch ein dritter, gültiger Alias darf die dauerhaft vergiftete ID
        // nicht wieder bewerten; identische Werte sind ebenfalls mehrdeutig.
        for tiers in [[1, 1, 1], [1, 2, 3]] {
            body["data"][0]["data"]["augments"] = json!({
                "1038":{"tier":tiers[0],"pick_rate":0.1},
                "01038":{"tier":tiers[1],"pick_rate":0.1},
                "001038":{"tier":tiers[2],"pick_rate":0.9}
            });
            let normalized = normalize_sample(&body, 266, "arena", now).unwrap();
            assert_eq!(
                normalized["augments"],
                json!([{"id":1038,"tier":null,"tierId":null,"pickRate":null}])
            );
        }
    }

    #[test]
    fn mayhem_and_general_sources_never_publish_pick_rate() {
        let fixtures = fixture();
        let mut mayhem = fixtures["jinxMayhem"].clone();
        let now = generated_at(mayhem["meta"]["generated_at"].as_str().unwrap()).unwrap() + 1;
        mayhem["data"][0]["data"]["augments"]["1038"]["pick_rate"] = json!(0.4);
        let normalized = normalize_sample(&mayhem, 222, "mayhem", now).unwrap();
        assert_eq!(
            normalized["augments"][0],
            json!({"id":1038,"tier":"S","tierId":1,"pickRate":null})
        );
        for mode in ["arena", "mayhem"] {
            let mut general = fixtures["generalMayhem"].clone();
            general["meta"]["query"] = json!(if mode == "arena" {
                "arena_augments"
            } else {
                "aram_mayhem_augments"
            });
            general["data"][0]["stats"]["pick_rate"] = json!(0.4);
            let normalized = normalize_sample(&general, 0, mode, now).unwrap();
            assert_eq!(
                normalized["augments"][0],
                json!({"id":1038,"tier":"A","tierId":2,"pickRate":null})
            );
            let mut duplicate = general["data"][0].clone();
            duplicate["augment_id"] = json!("01038");
            general["data"]
                .as_array_mut()
                .unwrap()
                .push(duplicate.clone());
            duplicate["augment_id"] = json!("001038");
            general["data"].as_array_mut().unwrap().push(duplicate);
            let normalized = normalize_sample(&general, 0, mode, now).unwrap();
            assert_eq!(
                normalized["augments"],
                json!([{"id":1038,"tier":null,"tierId":null,"pickRate":null}])
            );
        }
        let arena = &fixtures["jinxArena"];
        let now = generated_at(arena["meta"]["generated_at"].as_str().unwrap()).unwrap() + 1;
        let normalized = normalize_sample(arena, 222, "arena", now).unwrap();
        assert_eq!(
            normalized["augments"][0],
            json!({"id":1325,"tier":"A","tierId":2,"pickRate":null})
        );
    }

    #[test]
    fn utc_timestamp_checks_calendar_and_fractional_seconds() {
        assert_eq!(generated_at("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            generated_at("2026-10-10T10:13:57.013598Z"),
            Some(1791627237)
        );
        assert!(generated_at("2026-02-30T10:00:00Z").is_none());
        assert!(generated_at("2026-10-10T25:00:00Z").is_none());
    }
}
