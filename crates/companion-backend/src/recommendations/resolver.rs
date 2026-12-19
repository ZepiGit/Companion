//! Automatic provider selection: candidates, donors, freshness and the resolved result.

use super::*;
use crate::backend::Backend;
use crate::lock_ext::{LockExt, RwLockExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// Versioned namespace. Old manually chosen responses are not reused as
/// automatically verified results.
pub(super) const AUTO_EPOCH: &str = "auto:v3";

pub(super) const REC_SECTIONS: [&str; 7] = [
    "runePages",
    "spells",
    "skills",
    "starter",
    "boots",
    "core",
    "late",
];

pub(super) const SOURCE_TIMEOUT: Duration = Duration::from_secs(15);

/// How long a failed source stays in its `:failure` cooldown entry.
const FAILURE_TTL_SECS: u64 = 60;
/// How long a degraded (region/tier/queue differs) auto selection may still
/// be reused before a fresh resolution is attempted.
const DEGRADED_RECHECK_SECS: u64 = 300;
/// The context fields a resolved selection must match exactly.
const CONTEXT_MATCH_FIELDS: [&str; 3] = ["region", "tier", "queue"];

/// The cache key under `key` that records a failed fetch for `FAILURE_TTL_SECS`.
pub(super) fn failure_key(key: &str) -> String {
    format!("{key}:failure")
}

/// Cache key of a synergy response (the op.gg duo/counter envelope).
pub(super) fn syn_key(slug: &str, position: &str, tier: &str, region: &str) -> String {
    format!("syn:{slug}:{position}:{tier}:{region}")
}

/// Cache key of the synergy data published from a build payload.
pub(super) fn syn_data_key(slug: &str, position: &str, tier: &str, region: &str) -> String {
    format!("{AUTO_EPOCH}:syn-data:{slug}:{position}:{tier}:{region}")
}

/// Cache key of a lane-matchup-only response (no synergy lists).
pub(super) fn matchups_key(slug: &str, position: &str, tier: &str, region: &str) -> String {
    format!("matchups:{slug}:{position}:{tier}:{region}")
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
    // Only the rank is relaxed. The population type must match. An item
    // tier pool ("champion-item-tiers") donates no build rows into a
    // recommendation population.
    population_matches(
        base,
        donor,
        &[
            "mode",
            "modeVariant",
            "queue",
            "position",
            "region",
            "population",
        ],
    )
}

/// Selection order. is_current compares patches within the same namespace.
/// No mode is exempt from the freshness check, so stale data is never a first
/// choice. Sample sizes stay Option: null means unknown, never a synthetic 0.
type CandidateScore = (bool, bool, bool, bool, u8, usize, Option<u64>);

fn candidate_score(
    value: &Value,
    requested: &Value,
    kind: CandidateKind,
    current: Option<(u32, u32)>,
) -> CandidateScore {
    let context = &value["context"];
    let coverage = if kind.is_tier_list() {
        value["champions"].as_array().map_or(0, Vec::len)
    } else {
        REC_SECTIONS
            .iter()
            .filter(|section| section_present(value, section))
            .count()
    };
    // The largest single populated section is the last tie-break. Only ranks
    // with the same structure are comparable, never guesses across sources.
    let samples = value[if kind.is_tier_list() {
        "champions"
    } else {
        "core"
    }]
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
        if kind.is_tier_list() {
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
pub(super) async fn current_patch(cache: &RecCache) -> Option<(u32, u32)> {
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

pub(super) fn choose_candidate(
    mut candidates: Vec<Value>,
    requested: &Value,
    kind: CandidateKind,
    current: Option<(u32, u32)>,
) -> Option<Value> {
    candidates.retain(|value| candidate_compatible(value, requested, kind));
    candidates
        .sort_by_key(|value| std::cmp::Reverse(candidate_score(value, requested, kind, current)));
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
    if !kind.is_tier_list() {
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
    for key in CONTEXT_MATCH_FIELDS {
        base[key] = base["context"][key].clone();
    }
    base["selection"] = json!({"strategy":"automatic", "candidates":candidates.len()});
    Some(base)
}

pub(super) fn auto_cached(
    cache: &RecCache,
    key: &str,
    requested: &Value,
    kind: CandidateKind,
) -> Option<Value> {
    auto_cached_at(cache, key, requested, kind, now_secs())
}

// Only the cached snapshot carries source times. Rows from older caches
// without a timestamp cannot prove agreement, nor can a provider marked stale.
fn prepare_source_rows(value: &mut Value, now: u64) {
    let Some(rows) = value.get_mut("sources").and_then(Value::as_array_mut) else {
        return;
    };
    for row in rows {
        let fresh = candidate_fresh_at(row, now);
        if let Some(fields) = row.as_object_mut() {
            fields.remove("fetchedAt");
            fields.insert("stale".into(), Value::Bool(!fresh));
        }
    }
}

pub(super) fn auto_cached_at(
    cache: &RecCache,
    key: &str,
    requested: &Value,
    kind: CandidateKind,
    now: u64,
) -> Option<Value> {
    let mut value = cache_get(cache, key)?;
    if !candidate_fresh_at(&value, now)
        || value["partial"] == true
        || !candidate_compatible(&value, requested, kind)
    {
        return None;
    }
    // A degraded selection must not push out a source that has since recovered
    // for a full hour. The provider response itself stays cached.
    let degraded = CONTEXT_MATCH_FIELDS
        .iter()
        .any(|field| value["context"][field] != value["requestedContext"][field]);
    if degraded
        && now.saturating_sub(value["resolvedAt"].as_u64().unwrap_or(0)) >= DEGRADED_RECHECK_SECS
    {
        return None;
    }
    prepare_source_rows(&mut value, now);
    Some(value)
}

// Requests for the same identity share one fetch, coalesced behind the cache check.
static SOURCE_LOCKS: LazyLock<
    Mutex<HashMap<String, std::sync::Weak<futures_util::lock::Mutex<()>>>>,
> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The one weak table behind every keyed single-flight lock in this crate:
/// concurrent callers for a key share one lock, and the entry disappears once
/// the last waiter releases it, so the map does not grow with caller keys.
/// The table itself stays with the caller (its own static), only the
/// retain/upgrade/insert step is shared.
pub(crate) fn weak_keyed_lock(
    table: &Mutex<HashMap<String, std::sync::Weak<futures_util::lock::Mutex<()>>>>,
    key: &str,
) -> std::sync::Arc<futures_util::lock::Mutex<()>> {
    let mut locks = table.lock_recover();
    if let Some(lock) = locks.get(key).and_then(std::sync::Weak::upgrade) {
        return lock;
    }
    // Prune dead entries only on a miss, so the common hit path stays O(1).
    locks.retain(|_, lock| lock.strong_count() > 0);
    let lock = std::sync::Arc::new(futures_util::lock::Mutex::new(()));
    locks.insert(key.to_owned(), std::sync::Arc::downgrade(&lock));
    lock
}

pub(super) fn source_lock(key: &str) -> std::sync::Arc<futures_util::lock::Mutex<()>> {
    weak_keyed_lock(&SOURCE_LOCKS, key)
}

pub(super) fn recommendation_cache_key(source: Option<&str>, requested: &Value) -> String {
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

/// The stale entry under `key`, admitted for `requested` and marked stale.
fn stale_if_compatible(cache: &RecCache, key: &str, requested: &Value) -> Option<Value> {
    cache_get_stale_marked(cache, key)
        .filter(|value| candidate_compatible(value, requested, CandidateKind::Build))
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
        if candidate_fresh(&value) && candidate_compatible(&value, requested, CandidateKind::Build)
        {
            return Some(value);
        }
    }
    let error_key = failure_key(&key);
    if cache_get_ttl(cache, &error_key, FAILURE_TTL_SECS).is_some() {
        return stale_if_compatible(cache, &key, requested);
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
        value["context"] = source_context(&value, source, position, tier, region);
        anyhow::ensure!(
            candidate_compatible(&value, requested, CandidateKind::Build),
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
            stale_if_compatible(cache, &key, requested)
        }
    }
}

/// The Data Dragon locale the Arena page data names its items and augments
/// in: the chain the catalog commands use (`locale_v1`, then `uiLang_v1`,
/// then English), so the names match the item table the app shows.
fn arena_locale(backend: &Backend<'_>) -> &'static str {
    let stored = backend
        .storage
        .read_app_state_string(companion_core::prefs::keys::LOCALE_V1)
        .or_else(|| {
            backend
                .storage
                .read_app_state_string(companion_core::prefs::keys::UI_LANG_V1)
        });
    crate::static_data::map_locale(stored.as_deref().unwrap_or("en_US"))
}

/// Cache key of the Blitz Arena page data of one champion. The locale is
/// part of it because the rows carry display names.
fn arena_build_key(champion_id: i64, locale: &str) -> String {
    format!("{AUTO_EPOCH}:blitz-arena:v1:{champion_id}:{locale}")
}

/// Stamps a normalized Blitz Arena value with its context and fetch time and
/// admits it only for the requested champion and population.
fn admit_arena(mut value: Value, requested: &Value) -> anyhow::Result<Value> {
    let tier = requested["tier"].as_str().unwrap_or("all");
    let region = requested["region"].as_str().unwrap_or("GLOBAL");
    value["context"] = source_context(&value, "blitz", "ARENA", tier, region);
    anyhow::ensure!(
        candidate_compatible(&value, requested, CandidateKind::Build),
        "context-mismatch: Blitz Arena champion or mode"
    );
    value["fetchedAt"] = json!(now_secs());
    value["stale"] = json!(false);
    Ok(value)
}

/// The Blitz Arena page data (`arenaBuild` and the rank-1 skill order) under
/// the same rules as a build source: single flight per key, the one-hour
/// cache, a `:failure` cooldown, `SOURCE_TIMEOUT`, and the stale entry as
/// the fallback of a failed fetch.
async fn arena_candidate(
    cache: &RecCache,
    key: &str,
    locale: &str,
    requested: &Value,
) -> Option<Value> {
    let champion_id = requested["championId"].as_i64()?;
    let source_lock = source_lock(key);
    let _guard = source_lock.lock().await;
    if let Some(value) = cache_get(cache, key) {
        if candidate_fresh(&value) && candidate_compatible(&value, requested, CandidateKind::Build)
        {
            return Some(value);
        }
    }
    let error_key = failure_key(key);
    if cache_get_ttl(cache, &error_key, FAILURE_TTL_SECS).is_some() {
        return stale_if_compatible(cache, key, requested);
    }
    let result = match tokio::time::timeout(SOURCE_TIMEOUT, blitz_arena(champion_id, locale)).await
    {
        Ok(result) => result,
        Err(_) => Err(anyhow::anyhow!("timeout: source deadline")),
    }
    .and_then(|value| admit_arena(value, requested));
    match result {
        Ok(value) => {
            cache_put(cache, key.to_owned(), value.clone());
            Some(value)
        }
        Err(error) => {
            cache_put(
                cache,
                error_key,
                json!({"provider":"blitz-arena","status":"unavailable",
                "reason":failure_reason(&error),"observedAt":now_secs()}),
            );
            stale_if_compatible(cache, key, requested)
        }
    }
}

/// Arena enrichment is only meaningful when it belongs to the same patch as
/// the chosen build. The page has a separate cache and can lag the current
/// provider, so attaching it without this check would mix two populations.
fn arena_patch_matches_base(base: &Value, arena: &Value) -> bool {
    let Some(base_patch) = base["patch"].as_str().and_then(patch_number) else {
        return false;
    };
    let Some(arena_patch) = arena["patch"].as_str().and_then(patch_number) else {
        return false;
    };
    base_patch == arena_patch
}

/// Puts the Blitz Arena page data on a resolved answer, whichever provider
/// supplied the base. Its skill order replaces the base's: it is the order
/// the reference page shows next to these picks. The answer ages with the
/// page data like with a donor section, so the resolved cache cannot keep it
/// beyond its own TTL.
fn attach_arena_build(result: &mut Value, arena: &Value) {
    result["arenaBuild"] = arena["arenaBuild"].clone();
    let provenance = section_provenance(arena);
    if section_present(arena, "skills") {
        result["skills"] = arena["skills"].clone();
        result["provenance"]["skills"] = provenance.clone();
    }
    result["provenance"]["arenaBuild"] = provenance;
    if let (Some(base_at), Some(arena_at)) =
        (result["fetchedAt"].as_u64(), arena["fetchedAt"].as_u64())
    {
        result["fetchedAt"] = json!(base_at.min(arena_at));
    }
    // A stale page copy (the fallback of a failed fetch) marks the whole
    // answer stale, so it is labelled and never stored as resolved.
    if arena["stale"] == true {
        result["stale"] = json!(true);
    }
    result["partial"] = json!(!rec_complete(result));
    describe_sections(result);
}

/// The answer of one resolution: the chosen candidate with its donors, the
/// Blitz Arena page data alone when no build source was admitted, or the
/// unavailable answer. Admitted page data rides on whichever base wins.
fn resolve_answer(
    candidates: Vec<Value>,
    arena: Option<Value>,
    requested: &Value,
    current: Option<(u32, u32)>,
) -> Value {
    let arena = arena.filter(|arena| candidate_compatible(arena, requested, CandidateKind::Build));
    // Without a build source the page data is the base itself: the page then
    // shows the Arena picks instead of the no-source card, and the empty
    // build sections are described as unavailable rather than hidden behind
    // an "unavailable" answer.
    let chosen =
        choose_candidate(candidates, requested, CandidateKind::Build, current).or_else(|| {
            let arena = arena.clone()?;
            choose_candidate(vec![arena], requested, CandidateKind::Build, current)
        });
    let Some(mut result) = chosen else {
        let mut value = json!({"championId":requested["championId"],"position":requested["position"],"context":requested,"requestedContext":requested,
            "provider":null,"patch":null,"patchStatus":"unknown","status":"unavailable","partial":true,
            "core":[],"starter":[],"boots":[],"spells":[],"runePages":[],"skills":null,"late":[],"itemPopularity":[]});
        describe_sections(&mut value);
        return value;
    };
    if let Some(arena) = &arena {
        // A page from a different or unverified patch is not enrichment. The
        // chosen base remains intact, including its already verified skills.
        if arena_patch_matches_base(&result, arena) {
            attach_arena_build(&mut result, arena);
        } else {
            result["arenaPatchMismatch"] = json!(true);
        }
    }
    result
}

/// Whether a cached Arena answer can be reused as it is: it carries the page
/// data, or it records that the page was fetched but belongs to another patch
/// than the chosen base. Only an answer made while the page was unavailable
/// is resolved again.
fn arena_answer_settled(value: &Value) -> bool {
    value.get("arenaBuild").is_some() || value["arenaPatchMismatch"] == true
}

/// Automatic selection by patch, completeness, real context and sample size.
pub async fn fetch_recommendations(
    backend: &Backend<'_>,
    slug: String,
    champion_id: i64,
    position: String,
    tier: Option<String>,
    region: Option<String>,
    mode_variant: Option<String>,
) -> Result<Value, String> {
    let cache = backend.rec_cache;
    // Reads the persisted cache file off this thread on the first use.
    cache.ensure_loaded_async().await;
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
    // Arena also carries the Blitz page data (`arenaBuild`). The page has no
    // variants, so a variant-qualified request gets none.
    let arena_source = (position == "ARENA" && requested["modeVariant"].is_null()).then(|| {
        let locale = arena_locale(backend);
        (arena_build_key(champion_id, locale), locale)
    });
    // The page data names its picks in the locale, so the resolved answer
    // that carries it is kept per locale as well.
    let key = match &arena_source {
        Some((_, locale)) => format!("{}:{locale}", recommendation_cache_key(None, &requested)),
        None => recommendation_cache_key(None, &requested),
    };
    // An Arena answer without the page data (Blitz was down) is resolved
    // again: the per-source entries and failure cooldowns keep that cheap,
    // and a recovered page shows at once. A page that lags the base's patch
    // is not an outage; that answer is reused until its own entry expires.
    if let Some(value) = auto_cached(cache, &key, &requested, CandidateKind::Build)
        .filter(|value| arena_source.is_none() || arena_answer_settled(value))
    {
        return Ok(value);
    }
    let mut candidates = Vec::new();
    // Fetched next to the first build sources, so the page data adds no
    // round trip of its own.
    let arena_page = async {
        match &arena_source {
            Some((key, locale)) => arena_candidate(cache, key, locale, &requested).await,
            None => None,
        }
    };
    let mut arena = None;
    // Mayhem sources are admitted only with explicit mode evidence. The
    // public page may fail admission while genuine item-tier sections survive.
    if position == "MAYHEM" {
        let (opgg, blitz) = futures_util::join!(
            build_candidate(cache, "opgg", &slug, &requested),
            build_candidate(cache, "blitz", &slug, &requested)
        );
        candidates.extend(opgg);
        candidates.extend(blitz);
    } else {
        let (opgg, lola, page) = futures_util::join!(
            build_candidate(cache, "opgg", &slug, &requested),
            build_candidate(cache, "lolalytics", &slug, &requested),
            arena_page
        );
        candidates.extend(opgg);
        candidates.extend(lola);
        arena = page;
    }
    let sufficient = candidates.iter().any(|value| {
        candidate_fresh(value)
            && rec_complete(value)
            && CONTEXT_MATCH_FIELDS
                .iter()
                .all(|field| value["context"][field] == requested[field])
    });
    if !sufficient && position != "MAYHEM" {
        if rec_queue(&position) == "SR" {
            let (moba, deep, blitz) = futures_util::join!(
                build_candidate(cache, "mobalytics", &slug, &requested),
                build_candidate(cache, "deeplol", &slug, &requested),
                build_candidate(cache, "blitz", &slug, &requested)
            );
            candidates.extend(moba);
            candidates.extend(deep);
            candidates.extend(blitz);
        } else {
            candidates.extend(build_candidate(cache, "mobalytics", &slug, &requested).await);
        }
    }
    // Deeplol matchups already come from the build payload. Partner IDs from the
    // unspecific teams field are used only after the ChampMap join.
    let champions = backend.champions;
    for candidate in &candidates {
        // Legacy synergy requests have no variant argument. Never publish a
        // variant-qualified population under their unqualified cache keys.
        if !candidate["context"]["modeVariant"].is_null() {
            continue;
        }
        if let Some(mut matchups) = candidate.get("matchupData").cloned() {
            if let Some(rows) = matchups["synergies"].as_array_mut() {
                if !rows.is_empty() {
                    crate::data_dragon::ensure(backend).await;
                }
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
            let mut keys = vec![syn_data_key(&slug, &actual_position, tier, reg)];
            if actual_position != position {
                keys.push(syn_data_key(&slug, &position, tier, reg));
            }
            for syn_key in keys {
                cache_put_resolved(cache, syn_key, matchups.clone());
            }
        }
    }
    // The comparison snapshot reads the independent candidates before
    // `choose_candidate` merges them; afterwards no per-provider row can
    // be reconstructed. It ships inside this answer (and its cache entry),
    // so opening the comparison never fetches again.
    let sources = source_rows(&candidates, &requested);
    let current = current_patch(cache).await;
    let diagnostics: Vec<Value> = ["opgg", "lolalytics", "mobalytics", "deeplol", "blitz"]
        .iter()
        .map(|source| failure_key(&recommendation_cache_key(Some(source), &requested)))
        .chain(arena_source.iter().map(|(key, _)| failure_key(key)))
        .filter_map(|key| cache_get_ttl(cache, &key, FAILURE_TTL_SECS))
        .collect();
    let mut result = resolve_answer(candidates, arena, &requested, current);
    result["diagnostics"] = json!(diagnostics);
    result["resolvedAt"] = json!(now_secs());
    if !sources.is_empty() {
        result["sources"] = Value::Array(sources);
    }
    if result["stale"] != true {
        cache_put_resolved(cache, key, result.clone());
    }
    prepare_source_rows(&mut result, now_secs());
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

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
            CandidateKind::Build,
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
            CandidateKind::Build,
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
        let out = choose_candidate(
            vec![base, other_tier],
            &requested,
            CandidateKind::Build,
            Some((16, 19)),
        )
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
            CandidateKind::Build,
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
        let out = choose_candidate(
            vec![base, older_donor],
            &requested,
            CandidateKind::Build,
            Some((16, 19)),
        )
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

    #[tokio::test]
    #[ignore = "live Diana provider/resolver proof; external network required"]
    async fn live_diana_mode_adapters_keep_verified_partial_sections() {
        let cache = RecCache::default();
        let mayhem_request = json!({"championId":131,"queue":"MAYHEM","mode":"MAYHEM","modeVariant":null,"position":"MAYHEM","tier":"all","region":"GLOBAL"});
        let arena_request = json!({"championId":131,"queue":"ARENA","mode":"ARENA","modeVariant":null,"position":"ARENA","tier":"all","region":"GLOBAL"});
        let (mayhem, arena, arena_trends, current) = futures_util::join!(
            build_candidate(&cache, "blitz", "diana", &mayhem_request),
            build_candidate(&cache, "opgg", "diana", &arena_request),
            crate::lolalytics_direct::trends("diana", "GLOBAL", 131),
            current_patch(&cache)
        );
        let mayhem = mayhem.unwrap_or_else(|| {
            panic!(
                "Mayhem adapter failed: {:?}",
                cache_get(
                    &cache,
                    &failure_key(&recommendation_cache_key(Some("blitz"), &mayhem_request))
                )
            )
        });
        let mayhem = choose_candidate(vec![mayhem], &mayhem_request, CandidateKind::Build, current)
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
                    &failure_key(&recommendation_cache_key(Some("opgg"), &arena_request))
                )
            )
        });
        let arena = choose_candidate(vec![arena], &arena_request, CandidateKind::Build, current)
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

    #[test]
    fn recommendation_variant_admission_rejects_missing_standard_and_foreign_sources() {
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-opgg-diana-arena-live.json"
        ))
        .unwrap();
        let mut source = opgg_normalize(&raw, "ARENA");
        source["context"] = source_context(&source, "opgg", "ARENA", "all", "GLOBAL");
        source["fetchedAt"] = json!(now_secs());
        let mut requested = json!({"championId":131,"queue":"ARENA","mode":"ARENA","position":"ARENA","tier":"all","region":"GLOBAL","modeVariant":"variant-a"});
        assert!(
            source["context"]["modeVariant"].is_null(),
            "request cannot manufacture source variant proof"
        );
        for variant in [Value::Null, json!("standard"), json!("variant-b")] {
            let mut candidate = source.clone();
            candidate["context"]["modeVariant"] = variant;
            assert!(choose_candidate(
                vec![candidate],
                &requested,
                CandidateKind::Build,
                Some((16, 18))
            )
            .is_none());
        }
        source["context"]["modeVariant"] = json!("variant-a");
        assert_eq!(
            choose_candidate(
                vec![source.clone()],
                &requested,
                CandidateKind::Build,
                Some((16, 18))
            )
            .unwrap()["context"]["modeVariant"],
            "variant-a"
        );
        requested["modeVariant"] = Value::Null;
        assert!(
            choose_candidate(
                vec![source.clone()],
                &requested,
                CandidateKind::Build,
                Some((16, 18))
            )
            .is_none(),
            "unknown variant cannot borrow a named population"
        );
        source["context"]["modeVariant"] = Value::Null;
        assert!(choose_candidate(
            vec![source],
            &requested,
            CandidateKind::Build,
            Some((16, 18))
        )
        .is_some());
    }

    #[tokio::test]
    async fn recommendation_variant_cache_keeps_independent_source_populations() {
        let raw: Value = serde_json::from_str(include_str!(
            "../fixtures/provider-opgg-diana-arena-live.json"
        ))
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
            value["context"] = source_context(&value, "opgg", "ARENA", "all", "GLOBAL");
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
        unproven["context"] = source_context(&unproven, "opgg", "ARENA", "all", "GLOBAL");
        unproven["fetchedAt"] = json!(now_secs());
        cache_put(&cache, key.clone(), unproven);
        cache_put(
            &cache,
            failure_key(&key),
            json!({"reason":"context-mismatch"}),
        );
        assert!(build_candidate(&cache, "opgg", "diana", requested)
            .await
            .is_none());
    }

    fn arena_request() -> Value {
        json!({"championId":51,"mode":"ARENA","modeVariant":null,"role":null,"position":"ARENA","queue":"ARENA","tier":"all","region":"GLOBAL"})
    }

    /// The recorded caitlyn page data as `arena_candidate` stores it.
    fn arena_page() -> Value {
        admit_arena(blitz::caitlyn_arena_fixture(), &arena_request()).expect("fixture admitted")
    }

    /// An op.gg-style Arena base for the same champion and patch.
    fn arena_base() -> Value {
        json!({
            "provider": "op.gg", "championId": 51, "patch": "16.24", "position": "ARENA",
            "context": {"championId":51,"mode":"ARENA","queue":"ARENA","position":null,"role":null,"region":"GLOBAL","tier":"all","patch":"16.24","modeVariant":null,"population":"ARENA"},
            "fetchedAt": now_secs(),
            "core": [{ "ids": [223031, 223036], "games": 4200, "pickRate": 0.2 }],
            "starter": [{ "ids": [223006] }],
            "skills": { "priority": ["W","Q","E"], "order": ["W","Q","E","R"] }
        })
    }

    /// The page data rides on the base another provider supplied: the base
    /// keeps its build rows, the answer gains `arenaBuild` and the page's
    /// skill order, and both name Blitz as their source.
    #[test]
    fn arena_build_rides_on_another_providers_base() {
        let out = resolve_answer(
            vec![arena_base()],
            Some(arena_page()),
            &arena_request(),
            Some((16, 24)),
        );
        assert_eq!(out["provider"], "op.gg");
        assert_eq!(out["core"][0]["ids"], json!([223031, 223036]));
        assert_eq!(out["arenaBuild"]["starting"][0]["id"], 223006);
        assert_eq!(out["arenaBuild"]["prismatics"][1]["name"], "Shardblade");
        assert_eq!(out["skills"]["priority"], json!(["Q", "W", "E"]));
        assert_eq!(out["provenance"]["skills"]["provider"], "blitz.gg");
        assert_eq!(out["provenance"]["arenaBuild"]["provider"], "blitz.gg");
        assert_eq!(out["provenance"]["core"]["provider"], "op.gg");
        assert_eq!(out["sections"]["skills"]["status"], "available");
        assert!(out.get("status").is_none());
    }

    #[test]
    fn arena_build_does_not_mix_previous_patch_with_current_base() {
        let requested = arena_request();
        let mut old_page = arena_page();
        old_page["patch"] = json!("16.24");
        let mut current = arena_base();
        current["patch"] = json!("16.25");
        let out = resolve_answer(vec![current], Some(old_page), &requested, Some((16, 25)));
        assert!(out.get("arenaBuild").is_none());
        assert_eq!(out["skills"]["priority"], json!(["W", "Q", "E"]));
        // The page answered, so the answer is not re-resolved as an outage.
        assert!(arena_answer_settled(&out));
        let outage = resolve_answer(vec![arena_base()], None, &requested, Some((16, 24)));
        assert!(!arena_answer_settled(&outage));
    }

    #[test]
    fn arena_build_requires_verified_patch_on_both_sources() {
        let requested = arena_request();
        let mut page = arena_page();
        page["patch"] = Value::Null;
        let out = resolve_answer(vec![arena_base()], Some(page), &requested, Some((16, 24)));
        assert!(out.get("arenaBuild").is_none());
    }

    /// A failed page fetch leaves the base answer as it was, without
    /// `arenaBuild`, and a page for another champion is never attached.
    #[test]
    fn arena_build_is_omitted_when_blitz_fails_or_answers_another_champion() {
        let requested = arena_request();
        let plain = resolve_answer(vec![arena_base()], None, &requested, Some((16, 24)));
        assert!(plain.get("arenaBuild").is_none());
        assert_eq!(plain["provider"], "op.gg");
        assert_eq!(plain["skills"]["priority"], json!(["W", "Q", "E"]));
        let mut foreign = arena_page();
        foreign["championId"] = json!(222);
        foreign["context"]["championId"] = json!(222);
        let out = resolve_answer(
            vec![arena_base()],
            Some(foreign),
            &requested,
            Some((16, 24)),
        );
        assert!(out.get("arenaBuild").is_none());
        assert_eq!(out["skills"]["priority"], json!(["W", "Q", "E"]));
    }

    /// Without any build source the page data is the answer: it is not the
    /// "unavailable" answer the page hides, and the build sections it lacks
    /// are described honestly. Without the page data as well it is.
    #[test]
    fn arena_build_alone_is_an_answer_not_the_unavailable_card() {
        let requested = arena_request();
        let out = resolve_answer(Vec::new(), Some(arena_page()), &requested, Some((16, 24)));
        assert_eq!(out["provider"], "blitz.gg");
        assert!(out.get("status").is_none());
        assert_eq!(out["championId"], 51);
        assert_eq!(out["context"]["mode"], "ARENA");
        assert_eq!(out["arenaBuild"]["augments"][0]["name"], "Dual Wield");
        assert_eq!(out["sections"]["skills"]["status"], "available");
        assert_eq!(out["sections"]["core"]["status"], "unavailable");
        assert_eq!(out["sections"]["spells"]["status"], "not-applicable");
        assert_eq!(out["partial"], true);
        let none = resolve_answer(Vec::new(), None, &requested, Some((16, 24)));
        assert_eq!(none["status"], "unavailable");
        assert!(none.get("arenaBuild").is_none());
    }

    /// The stored page data and the resolved answer both keep `arenaBuild`
    /// through the cache, so a cached answer still shows it; a stale page
    /// copy marks the answer stale.
    #[test]
    fn arena_build_survives_the_resolved_cache_and_marks_stale_copies() {
        let requested = arena_request();
        let cache = RecCache::default();
        let mut out = resolve_answer(
            vec![arena_base()],
            Some(arena_page()),
            &requested,
            Some((16, 24)),
        );
        out["resolvedAt"] = json!(now_secs());
        cache_put_resolved(&cache, "arena-resolved".into(), out.clone());
        let cached = auto_cached(&cache, "arena-resolved", &requested, CandidateKind::Build)
            .expect("complete Arena answer is reused");
        assert_eq!(cached["arenaBuild"], out["arenaBuild"]);
        let mut stale = arena_page();
        stale["stale"] = json!(true);
        let out = resolve_answer(vec![arena_base()], Some(stale), &requested, Some((16, 24)));
        assert_eq!(out["stale"], true);
        assert!(out.get("arenaBuild").is_some());
    }

    /// The whole Arena resolution against the live sources: the page data
    /// must reach the answer, not only parse on its own. `--nocapture` prints
    /// the patches, so a patch split between the sources is visible.
    #[tokio::test]
    #[ignore = "live Arena providers; external network required"]
    async fn live_caitlyn_arena_answer_carries_the_page_data() {
        let cache = RecCache::default();
        let requested = arena_request();
        let page_key = arena_build_key(51, "en_US");
        let (opgg, lola, page, current) = futures_util::join!(
            build_candidate(&cache, "opgg", "caitlyn", &requested),
            build_candidate(&cache, "lolalytics", "caitlyn", &requested),
            arena_candidate(&cache, &page_key, "en_US", &requested),
            current_patch(&cache)
        );
        let candidates: Vec<Value> = opgg.into_iter().chain(lola).collect();
        println!(
            "current {current:?} · page {} · bases {:?}",
            page.as_ref().map_or(&Value::Null, |page| &page["patch"]),
            candidates
                .iter()
                .map(|value| format!("{}@{}", value["provider"], value["patch"]))
                .collect::<Vec<_>>()
        );
        let out = resolve_answer(candidates, page, &requested, current);
        println!(
            "answer {}@{} status {}",
            out["provider"], out["patch"], out["patchStatus"]
        );
        assert!(
            out["arenaBuild"]["augments"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty()),
            "the resolved Arena answer has no page data"
        );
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
            CandidateKind::Build,
            Some((16, 19))
        )
        .is_none());
        let selected = choose_candidate(
            vec![base, other.clone()],
            &requested,
            CandidateKind::Build,
            Some((16, 19)),
        )
        .unwrap();
        assert_eq!(selected["provider"], "correct");
        assert!(selected["spells"].is_null());
        other["requestedContext"] = json!({"championId":2,"queue":"ARAM","position":"ARAM"});
        let cache = RecCache::default();
        cache_put(&cache, "wrong-key".into(), other);
        assert!(auto_cached(&cache, "wrong-key", &requested, CandidateKind::Build).is_none());
    }
}
