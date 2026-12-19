//! Riot Web API integration (Match-V5 and timeline) using a user-supplied key.
//!
//! This departs from the earlier design premise of "no Riot web API key"
//! (documented in the README). The LCU match-history endpoint returns only about
//! 50 games, and the LCU timeline has no gold data. With a personal Riot dev key
//! (developer.riotgames.com), `riot_backfill` fills the full history into the
//! existing `matches` table, and `get_match_v5_timeline` returns real gold curves
//! and kill events for the match detail.
//!
//! Architecture:
//! - Pure parsers (`parse_match_v5_row`, `parse_v5_timeline`) do no I/O and are
//!   tested against embedded fixtures.
//! - The network part makes its own GET. The X-Riot-Token is set per request and
//!   never on the shared builder, because the secret is request-scoped.
//! - The key and region live in AppStorage (`riotApiKey_v1` / `recRegion_v1`). The
//!   frontend writes them through the normal storage_set/remove commands. This
//!   module only reads them.
//!
//! Read-only toward Riot. The app never writes to the Riot API.

use crate::backend::Backend;
use crate::lock_ext::LockExt;
use crate::storage::Storage;
use serde_json::{json, Value};
use std::time::Duration;

/// AppStorage key for the Riot API key. The frontend writes it through storage_set.
const RIOT_KEY_STORAGE: &str = companion_core::prefs::keys::RIOT_API_KEY_V1;

/// Default number of match IDs per backfill run when the caller passes no count. Riot dev
/// keys allow 20 req/s and 100 req per 120 s. 100 IDs plus their match fetches stay well
/// within that. An abort leaves a partial sync, which is always visible.
const BACKFILL_BATCH: usize = 100;

/// Riot routing for each region: the cluster host (the account by-riot-id and
/// Match-V5 APIs share it) and the platform code for full Match-V5 IDs
/// (`<code>_<numeric id>`, for example EUW1_1234567890; the local matches table
/// stores only the numeric part). GLOBAL is an OP.GG concept and is not valid
/// here, so it falls back to europe/EUW1; the UI hides the backfill button for
/// GLOBAL, so this fallback is only defensive. The host must be the full host:
/// returning the bare cluster name made the URL builders produce
/// "https://europe/...".
fn riot_routing(region: &str) -> (&'static str, &'static str) {
    match region.to_ascii_uppercase().as_str() {
        "NA" => ("americas.api.riotgames.com", "NA1"),
        "BR" => ("americas.api.riotgames.com", "BR1"),
        "LAN" => ("americas.api.riotgames.com", "LA1"),
        "LAS" => ("americas.api.riotgames.com", "LA2"),
        "OCE" => ("americas.api.riotgames.com", "OC1"),
        "KR" => ("asia.api.riotgames.com", "KR"), // no numeric suffix
        "JP" => ("asia.api.riotgames.com", "JP1"),
        "SG" => ("asia.api.riotgames.com", "SG2"),
        "EUNE" => ("europe.api.riotgames.com", "EUN1"),
        "TR" => ("europe.api.riotgames.com", "TR1"),
        "RU" => ("europe.api.riotgames.com", "RU"),
        _ => ("europe.api.riotgames.com", "EUW1"), // EUW, and the GLOBAL fallback
    }
}

fn riot_cluster_host(region: &str) -> &'static str {
    riot_routing(region).0
}

fn riot_platform_code(region: &str) -> &'static str {
    riot_routing(region).1
}

/// Full Match-V5 ID ("EUW1_123..."). This is the only format the v5 API accepts.
/// Keep it pure so the ID format can be pinned by its own test.
fn riot_v5_match_id(platform_code: &str, game_id: i64) -> String {
    format!("{platform_code}_{game_id}")
}

/// Path suffix for by-riot-id. gameName and tagLine are two separate path segments.
/// Each is percent-encoded on its own (RFC 3986), and the "/" separator stays
/// literal. Encoding "name/tag" as one string would turn the separator into %2F,
/// merge the two segments, and Riot would return 404. The silent puuid fallback
/// used to hide that dead branch.
fn riot_by_riot_id_path(game_name: &str, tag_line: &str) -> String {
    format!(
        "{}/{}",
        crate::url::url_encode(game_name),
        crate::url::url_encode(tag_line)
    )
}

/// Reads the saved Riot key from AppStorage. `None` means no key is set. The UI
/// shows the key status accordingly.
fn riot_key(storage: &Storage) -> Option<String> {
    // A read error reads as no key.
    storage
        .raw_app_value(RIOT_KEY_STORAGE)
        .ok()
        .flatten()
        .filter(|key| !key.trim().is_empty())
}

/// The most a Riot Web API reply may hold once decoded. Match documents are a
/// few hundred KB and a long game's v5 timeline a few MB; the shared client
/// decodes gzip and brotli, so without a limit a small compressed reply could
/// grow until the allocation fails and takes the process down.
const MAX_RIOT_BODY: usize = 8 * 1024 * 1024;

/// GET against the Riot web API with X-Riot-Token. A 404 returns `Ok(None)`, the
/// same as lcu_get: a missing resource is not an error. 403, 429, and other
/// failures return a plain-text error for the UI.
async fn riot_get(url: &str, key: &str) -> Result<Option<Value>, String> {
    let response = crate::recommendations::http()
        .get(url)
        .header("X-Riot-Token", key)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("Riot API: {e}"))?;
    match response.status().as_u16() {
        200..=299 => {
            let body = crate::http::read_bounded(response, MAX_RIOT_BODY)
                .await
                .map_err(|error| match error {
                    crate::http::BodyError::TooLarge => "Riot API: Antwort zu groß".to_string(),
                    crate::http::BodyError::Transport(e) => format!("Riot API: {e}"),
                })?;
            let value =
                serde_json::from_slice::<Value>(&body).map_err(|e| format!("Riot API: {e}"))?;
            Ok(Some(value))
        }
        404 => Ok(None),
        403 => Err("Riot API: 403 — Key ungültig oder abgelaufen".into()),
        429 => Err("Riot API: 429 — Rate-Limit erreicht, später erneut versuchen".into()),
        code => Err(format!("Riot API: HTTP {code}")),
    }
}

/// Upper bound for a plausible game duration in seconds (3 h). Longer values can
/// only come from the millisecond variant. The longest recorded pro game is far below this.
const MAX_PLAUSIBLE_GAME_SECS: i64 = 3 * 60 * 60;

/// Normalizes `info.gameDuration` to seconds. Riot changed the unit at patch 11.20:
/// before it was milliseconds, after it seconds. The backfill fetches old games on
/// purpose, and a duration 1000 times too large would silently skew every per-minute
/// rate in the profile (DPM, GPM, CS).
///
/// Before patch 11.20, gameDuration was in milliseconds. Only old versions that are
/// confirmed by gameVersion are converted. An oversized modern or undated value must
/// not enter the stats as a short game.
fn v5_game_duration_secs(info: &Value) -> Option<i64> {
    let raw = info["gameDuration"].as_i64()?;
    let old_units = info["gameVersion"]
        .as_str()
        .and_then(crate::recommendations::patch_number)
        .is_some_and(|version| version < (11, 20));
    let seconds = if old_units { raw / 1000 } else { raw };
    (1..=MAX_PLAUSIBLE_GAME_SECS)
        .contains(&seconds)
        .then_some(seconds)
}

/// Converts a Match-V5 detail (`/lol/match/v5/matches/{id}`) into the LCU match
/// format that `match_history::upsert_game` already accepts. The existing logic
/// (matches, match_participants, stats, profile, pick advisor) then works without a
/// second table layout.
///
/// Every participant the API returns is kept. Accounts are matched only during the
/// upsert, by their real PUUID. No synthetic row is added.
fn parse_match_v5_row(match_detail: &Value) -> Value {
    let info = &match_detail["info"];
    let game_id = match_detail["metadata"]["matchId"]
        .as_str()
        .and_then(|id| id.rsplit_once('_'))
        .and_then(|(_, tail)| tail.parse::<i64>().ok());
    let mut identities = Vec::new();
    let mut participants = Vec::new();
    for p in info["participants"].as_array().into_iter().flatten() {
        let mut stats = serde_json::Map::new();
        for field in [
            "win",
            "kills",
            "deaths",
            "assists",
            "champLevel",
            "item0",
            "item1",
            "item2",
            "item3",
            "item4",
            "item5",
            "item6",
            "totalDamageDealt",
            "totalDamageTaken",
            "goldEarned",
            "neutralMinionsKilled",
            "visionScore",
            "playerSubteamId",
            "subteamPlacement",
            "placement",
        ] {
            if let Some(value) = p.get(field).filter(|v| !v.is_null()) {
                stats.insert(field.into(), value.clone());
            }
        }
        for (target, source, legacy) in [
            (
                "totalDamageDealtToChampions",
                "totalDamageDealtToChampions",
                "damageDealtToChampions",
            ),
            ("totalMinionsKilled", "totalMinionsKilled", "minionsKilled"),
        ] {
            if let Some(value) = p
                .get(source)
                .filter(|v| !v.is_null())
                .or_else(|| p.get(legacy).filter(|v| !v.is_null()))
            {
                stats.insert(target.into(), value.clone());
            }
        }
        identities.push(json!({
            "participantId": p["participantId"],
            "player": {
                "puuid": p["puuid"],
                "gameName": p["riotIdGameName"],
                "tagLine": p["riotIdTagline"],
                "summonerName": p["summonerName"],
                "profileIcon": p["profileIcon"],
            }
        }));
        participants.push(json!({
            "participantId": p["participantId"],
            "championId": p["championId"],
            "teamId": p["teamId"],
            "playerSubteamId": p["playerSubteamId"],
            "placement": p["placement"],
            "spell1Id": p["summoner1Id"],
            "spell2Id": p["summoner2Id"],
            "timeline": { "role": p["teamPosition"], "lane": p["teamPosition"] },
            "perks": p["perks"],
            "stats": stats,
        }));
    }
    json!({
        "gameId": game_id,
        "gameCreation": info["gameCreation"],
        "gameDuration": v5_game_duration_secs(info),
        "gameVersion": info["gameVersion"],
        "gameMode": info["gameMode"],
        "queueId": info["queueId"],
        "participantIdentities": identities,
        "participants": participants,
    })
}

/// Reduces a V5 timeline (`/lol/match/v5/matches/{id}/timeline`) to the frontend
/// contract: one gold curve per participantId (`gold: [{t, g}]`, seconds to gold
/// total) plus kill events with killer, victim, and assists. It is kept minimal and
/// includes only what the gold curve view draws.
fn parse_v5_timeline(timeline: &Value) -> Value {
    use std::collections::BTreeMap;

    let frames = timeline["info"]["frames"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut gold: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
    let mut events: BTreeMap<String, Vec<Value>> = BTreeMap::new();

    for frame in frames {
        let timestamp = frame["timestamp"].as_i64().unwrap_or(0);
        // Round milliseconds to seconds rather than truncating. Truncation would shift
        // the frame boundaries visibly against Riot's own display.
        let secs = (timestamp + 500) / 1000;
        if let Some(participants) = frame["participantFrames"].as_object() {
            for (pid, data) in participants {
                let total_gold = data["totalGold"].as_i64().unwrap_or(0);
                gold.entry(pid.clone())
                    .or_default()
                    .push((secs, total_gold));
            }
        }
        for event in frame["events"].as_array().into_iter().flatten() {
            let event_type = event["type"].as_str().unwrap_or("");
            if event_type != "CHAMPION_KILL" {
                continue;
            }
            let victim = event["victimId"].as_i64().unwrap_or(0);
            if victim <= 0 {
                continue;
            }
            let entry = json!({
                "t": event["timestamp"].as_i64().unwrap_or(0) / 1000,
                "type": "kill",
                "killerId": event["killerId"].as_i64(),
                "victimId": victim,
                "assists": event["assistingParticipantIds"].as_array()
                    .map(|a| a.iter().filter_map(|x| x.as_i64()).collect::<Vec<_>>())
                    .unwrap_or_default(),
            });
            events.entry(victim.to_string()).or_default().push(entry);
        }
    }

    // Attribute kill events to the killer, since the curve marks kills on the killer's
    // own line. They were first attributed to the victim above, so re-key them here.
    let mut kills_by_participant: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for victim_events in events.values() {
        for event in victim_events {
            if let Some(killer) = event["killerId"].as_i64() {
                if killer > 0 {
                    kills_by_participant
                        .entry(killer.to_string())
                        .or_default()
                        .push(event.clone());
                }
            }
        }
    }

    let mut participants = serde_json::Map::new();
    let mut pids: Vec<String> = gold.keys().cloned().collect();
    pids.sort_by_key(|pid| pid.parse::<i64>().unwrap_or(0));
    for pid in pids {
        let gold_points: Vec<Value> = gold
            .get(&pid)
            .map(|points| {
                points
                    .iter()
                    .map(|(t, g)| json!({ "t": t, "g": g }))
                    .collect()
            })
            .unwrap_or_default();
        let kills = kills_by_participant.remove(&pid).unwrap_or_default();
        participants.insert(
            pid,
            json!({
                "gold": gold_points,
                "events": kills,
            }),
        );
    }
    json!({ "participants": Value::Object(participants) })
}

/// A completion proof is valid only for the exact platform-prefixed ID and account that
/// produced the response. Structural checks keep a truncated or unrelated V5 body from
/// earning a proof that would suppress a future request.
fn complete_v5_detail(detail: &Value, match_id: &str, puuid: &str) -> bool {
    if detail["metadata"]["matchId"].as_str() != Some(match_id) {
        return false;
    }
    let Some(participants) = detail["info"]["participants"].as_array() else {
        return false;
    };
    participants.iter().all(|participant| {
        participant["participantId"].as_i64().is_some()
            && participant["puuid"]
                .as_str()
                .is_some_and(|value| !value.is_empty())
    }) && participants
        .iter()
        .any(|participant| participant["puuid"].as_str() == Some(puuid))
}

fn v5_completion_exists(
    conn: &rusqlite::Connection,
    match_id: &str,
    puuid: &str,
) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM riot_match_v5_complete WHERE match_id = ?1 AND puuid = ?2)",
    )?
    .query_row(rusqlite::params![match_id, puuid], |row| row.get(0))
}

/// Stores one match and, when `proven_id` names it as complete, its completion proof in one
/// transaction, so a failed row leaves no partial match or false skip marker behind. A
/// detail that is not provably complete is stored all the same and fetched again by the
/// next backfill. The caller shapes the JSON before taking the storage lock.
fn store_backfill_match(
    conn: &rusqlite::Connection,
    puuid: &str,
    game: &Value,
    proven_id: Option<&str>,
) -> Result<crate::match_history::UpsertOutcome, String> {
    let transaction = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let outcome =
        crate::match_history::upsert_game(&transaction, puuid, game).map_err(|e| e.to_string())?;
    if let Some(match_id) =
        proven_id.filter(|_| outcome != crate::match_history::UpsertOutcome::Rejected)
    {
        transaction
            .prepare_cached(
                "INSERT INTO riot_match_v5_complete (match_id, puuid) VALUES (?1, ?2) ON CONFLICT(match_id, puuid) DO NOTHING",
            )
            .map_err(|error| error.to_string())?
            .execute(rusqlite::params![match_id, puuid])
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|e| e.to_string())?;
    Ok(outcome)
}

/// Match-V5 backfill: pulls the match history from the Riot web API into the local
/// DB. It uses the player's Riot ID (gameName#tagLine from the summoner event) and the
/// currently selected region. Writes go through the existing `upsert_game` into the
/// `matches` table, so the stats, profile, and pick advisor pick them up right away.
pub async fn riot_backfill(
    backend: &Backend<'_>,
    region: String,
    count: Option<u32>,
) -> Result<Value, String> {
    let storage = backend.storage;
    let app_state = backend.state;
    let Some(key) = riot_key(storage) else {
        return Err("Kein Riot-API-Key gesetzt (Settings → App)".into());
    };

    // Identity: puuid and Riot ID from the last summoner event.
    let (puuid, game_name, tag_line) = {
        let runtime = app_state.runtime.lock_recover();
        let summoner = runtime.summoner.clone().unwrap_or(Value::Null);
        (
            summoner["puuid"].as_str().unwrap_or("").to_string(),
            summoner["gameName"].as_str().unwrap_or("").to_string(),
            summoner["tagLine"].as_str().unwrap_or("").to_string(),
        )
    };
    if puuid.is_empty() {
        return Err("Kein eingeloggter Account bekannt (Client verbinden)".into());
    }

    // The account (by-riot-id) and Match-V5 APIs share the same cluster hosts, so one
    // host serves all backfill calls.
    let cluster = riot_cluster_host(&region);

    // Resolve the account PUUID from the Riot ID, since the match list is keyed by PUUID.
    // If that fails, the known LCU puuid is the fallback, which refers to the same
    // account. gameName and tagLine are two separate path segments. Each is
    // percent-encoded on its own (RFC 3986, via the local url_encode), and the "/"
    // separator stays literal (riot_by_riot_id_path).
    let account_puuid = match riot_get(
        &format!(
            "https://{cluster}/riot/account/v1/accounts/by-riot-id/{}",
            riot_by_riot_id_path(&game_name, &tag_line)
        ),
        &key,
    )
    .await
    {
        Ok(Some(account)) => account["puuid"].as_str().unwrap_or(&puuid).to_string(),
        _ => puuid.clone(),
    };

    // Fetch the match ID list in pages of 100. The dev key rate limits are loose here.
    let want = count.unwrap_or(BACKFILL_BATCH as u32).min(500);
    let mut match_ids: Vec<String> = Vec::new();
    let mut list_error = None;
    let mut start = 0usize;
    while match_ids.len() < want as usize {
        let url = format!(
            "https://{cluster}/lol/match/v5/matches/by-puuid/{}/ids?start={start}&count=100",
            account_puuid,
        );
        match id_list_page(riot_get(&url, &key).await) {
            Ok(ids) if ids.is_empty() => break,
            Ok(ids) => {
                match_ids.extend(ids);
                start += 100;
                // Respect the rate limit (dev key: 100 req per 2 min). Pause briefly
                // between list pages.
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            Err(error) => {
                list_error = Some(error);
                break;
            }
        }
    }
    match_ids.truncate(want as usize);
    if match_ids.is_empty() {
        let mut answer = json!({ "synced": 0, "total": 0, "stoppedAt": 0 });
        if let Some(error) = list_error {
            // A refused or failed list is not "already up to date".
            answer["error"] = json!(error);
        }
        return Ok(answer);
    }

    // Fetch the details and write them through upsert_game, one transaction per match.
    // A partial sync stays consistent when it is aborted. A durable completion proof lets
    // later manual backfills skip only validated details; skipped IDs do not consume a
    // request or a throttle delay. The database steps run on the blocking pool: the
    // window's command is polled on the UI thread, and each step can wait up to
    // SQLite's busy timeout on a foreign file lock.
    let mut synced = 0i64;
    for (index, match_id) in match_ids.iter().enumerate() {
        let complete = {
            let (match_id, puuid) = (match_id.clone(), account_puuid.clone());
            storage
                .with_connection_blocking(move |conn| {
                    v5_completion_exists(conn, &match_id, &puuid).map_err(|error| error.to_string())
                })
                .await
        };
        match complete {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => {
                return Ok(json!({
                    "synced": synced,
                    "total": match_ids.len(),
                    "stoppedAt": index,
                    "error": error,
                }));
            }
        }
        let url = format!("https://{cluster}/lol/match/v5/matches/{match_id}");
        match riot_get(&url, &key).await {
            Ok(Some(detail)) => {
                // Every answered detail is stored as before; only a complete one earns
                // the proof that lets a later run skip it.
                let proven_id =
                    complete_v5_detail(&detail, match_id, &account_puuid).then(|| match_id.clone());
                let lcu_shaped = parse_match_v5_row(&detail);
                let puuid = account_puuid.clone();
                let outcome = storage
                    .with_connection_blocking(move |conn| {
                        store_backfill_match(conn, &puuid, &lcu_shaped, proven_id.as_deref())
                    })
                    .await;
                match outcome {
                    Ok(crate::match_history::UpsertOutcome::Inserted) => synced += 1,
                    Ok(_) => {}
                    // A failed write stops the run like a failed fetch: the
                    // games before it are stored, and the user can resume.
                    Err(error) => {
                        return Ok(json!({
                            "synced": synced,
                            "total": match_ids.len(),
                            "stoppedAt": index,
                            "error": error,
                        }));
                    }
                }
            }
            Err(error) => {
                // On error, return the partial result. Rows already written stay, and the
                // user can resume because upsert_game is idempotent.
                return Ok(json!({
                    "synced": synced,
                    "total": match_ids.len(),
                    "stoppedAt": index,
                    "error": error,
                }));
            }
            // A 404 was a request too, so it takes the pause below.
            Ok(None) => {}
        }
        // Dev key limit: 20 req/s. A 60 ms pause keeps the rate well below that.
        tokio::time::sleep(Duration::from_millis(60)).await;
    }

    let total = storage
        .with_connection_blocking(move |conn| crate::match_history::count_for(conn, &account_puuid))
        .await
        .unwrap_or(0);

    let mut answer = json!({ "synced": synced, "total": total, "stoppedAt": match_ids.len() });
    if let Some(error) = list_error {
        // A later list page failed: the games of the earlier pages are stored,
        // but the history is not complete.
        answer["error"] = json!(error);
    }
    Ok(answer)
}

/// One page of the Match-V5 id list. An empty page (or a 404, or a body that is
/// not a list) ends the list; an error (403 for a lapsed key, 429, transport)
/// is passed on, so the backfill can report it instead of "nothing new".
fn id_list_page(page: Result<Option<Value>, String>) -> Result<Vec<String>, String> {
    Ok(match page? {
        Some(Value::Array(ids)) => ids
            .iter()
            .filter_map(|id| id.as_str().map(String::from))
            .collect(),
        _ => Vec::new(),
    })
}

/// V5 timeline of a match for the gold curve view. It reads through the v5 cache in
/// its own table (migration v7). The live fetch runs only on a cache miss, and only
/// when a key is set.
pub async fn get_match_v5_timeline(
    backend: &Backend<'_>,
    game_id: i64,
) -> Result<Option<Value>, String> {
    let storage = backend.storage;

    // Cache hit: the reduced frontend contract is already stored.
    if let Ok(Some(cached)) = storage.cached_v5_timeline(game_id) {
        return Ok(Some(cached));
    }

    // No key means None on purpose. The UI hides the gold panel and nothing breaks.
    let Some(key) = riot_key(storage) else {
        return Ok(None);
    };

    // Region comes from AppStorage (recRegion_v1). The frontend writes it when the
    // region is selected. GLOBAL is not a Riot concept, so it falls back to europe. The
    // UI shows a "choose region" hint.
    let region = storage
        .raw_app_value(companion_core::prefs::keys::REC_REGION_V1)
        .ok()
        .flatten()
        .unwrap_or_default();
    let cluster = riot_cluster_host(&region);
    let platform_code = riot_platform_code(&region);

    // Rebuild the match ID with its region prefix. The v5 API needs the full ID in the
    // form `<code>_<number>` (for example EUW1_1234567890). The local table stores only
    // the numeric part. The region host and timestamp are not enough to resolve it
    // through the match list query. So the full ID is built from game_id and the Riot
    // platform of the region. This assumes the local player's platform matches the
    // game's region. Building it as "matches/{cluster}/{game_id}" produced an invalid
    // ID and always returned 404.
    let url = format!(
        "https://{cluster}/lol/match/v5/matches/{}/timeline",
        riot_v5_match_id(platform_code, game_id)
    );
    match riot_get(&url, &key).await {
        Ok(Some(timeline)) => {
            let parsed = parse_v5_timeline(&timeline);
            // The cache is an optimization: the parsed timeline is still the
            // answer. A failed write is logged, since every later call then
            // misses the cache and spends a request of the personal key again.
            if let Err(error) = storage.cache_v5_timeline(game_id, &parsed) {
                tracing::warn!(%error, game_id, "v5 timeline cache write failed");
            }
            Ok(Some(parsed))
        }
        Ok(None) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V5_MATCH_FIXTURE: &str = r#"{
        "metadata": { "matchId": "EUW1_1234567890" },
        "info": {
            "gameCreation": 1717171717171,
            "gameDuration": 1845,
            "gameMode": "CLASSIC",
            "queueId": 420,
            "participants": [
                {
                    "participantId": 4, "teamId": 100,
                    "riotIdGameName": "ActualOwn", "riotIdTagline": "EUW",
                    "puuid": "ME",
                    "championId": 103,
                    "win": true,
                    "kills": 11, "deaths": 2, "assists": 7,
                    "champLevel": 17,
                    "item0": 3157, "item1": 4645, "item2": 3020,
                    "item3": 3089, "item4": 0, "item5": 0, "item6": 3363,
                    "summoner1Id": 4, "summoner2Id": 12,
                    "teamPosition": "MIDDLE",
                    "totalDamageDealt": 210000,
                    "totalDamageTaken": 19000,
                    "damageDealtToChampions": 34000,
                    "goldEarned": 14200,
                    "minionsKilled": 190,
                    "neutralMinionsKilled": 12,
                    "visionScore": 33
                },
                {
                    "participantId": 8, "teamId": 200,
                    "riotIdGameName": "ActualOther", "riotIdTagline": "NA1",
                    "puuid": "OTHER",
                    "championId": 222,
                    "win": false,
                    "kills": 1, "deaths": 9, "assists": 3
                }
            ]
        }
    }"#;

    const V5_TIMELINE_FIXTURE: &str = r#"{
        "info": { "frames": [
            {
                "timestamp": 60000,
                "participantFrames": {
                    "1": { "totalGold": 1500 },
                    "2": { "totalGold": 1200 }
                },
                "events": []
            },
            {
                "timestamp": 120000,
                "participantFrames": {
                    "1": { "totalGold": 3200 },
                    "2": { "totalGold": 2400 }
                },
                "events": [
                    {
                        "type": "CHAMPION_KILL",
                        "timestamp": 115000,
                        "killerId": 1,
                        "victimId": 2,
                        "assistingParticipantIds": [3]
                    }
                ]
            }
        ] }
    }"#;

    #[test]
    fn a_failed_id_list_page_is_an_error_not_the_end_of_the_list() {
        assert_eq!(
            id_list_page(Err("Riot API: 403 — Key ungültig oder abgelaufen".into())),
            Err("Riot API: 403 — Key ungültig oder abgelaufen".to_owned())
        );
        assert_eq!(
            id_list_page(Ok(Some(json!(["EUW1_1", 2, "EUW1_3"])))),
            Ok(vec!["EUW1_1".to_owned(), "EUW1_3".to_owned()])
        );
        assert_eq!(id_list_page(Ok(Some(json!([])))), Ok(Vec::new()));
        assert_eq!(id_list_page(Ok(None)), Ok(Vec::new()));
        assert_eq!(id_list_page(Ok(Some(json!({})))), Ok(Vec::new()));
    }

    #[test]
    fn v5_game_duration_is_normalized_to_seconds() {
        // Post-11.20, or without a version: plausible seconds stay unchanged.
        assert_eq!(
            v5_game_duration_secs(&json!({ "gameDuration": 1845 })),
            Some(1845)
        );
        // Pre-11.20 response: milliseconds become seconds. Without this, a 30-minute game
        // would enter the profile rates as 1_845_000 s, which makes DPM, GPM, and CS per
        // minute nearly zero.
        assert_eq!(
            v5_game_duration_secs(&json!({ "gameDuration": 1_845_000, "gameVersion": "11.19.1" })),
            Some(1845)
        );
        // The limit itself still counts as seconds (a 3 h marathon game).
        assert_eq!(
            v5_game_duration_secs(&json!({ "gameDuration": MAX_PLAUSIBLE_GAME_SECS })),
            Some(MAX_PLAUSIBLE_GAME_SECS)
        );
        // A missing field produces no value. Nothing is invented.
        assert_eq!(v5_game_duration_secs(&json!({})), None);
    }

    #[test]
    fn parse_match_v5_row_maps_own_participant_into_lcu_shape() {
        let detail: Value = serde_json::from_str(V5_MATCH_FIXTURE).unwrap();
        let shaped = parse_match_v5_row(&detail);
        // gameId comes from the numeric suffix of the match ID.
        assert_eq!(shaped["gameId"].as_i64(), Some(1234567890));
        assert_eq!(shaped["gameDuration"].as_i64(), Some(1845));
        assert_eq!(shaped["queueId"].as_i64(), Some(420));
        let own = &shaped["participants"][0];
        assert_eq!(own["championId"].as_i64(), Some(103));
        assert_eq!(own["stats"]["win"].as_bool(), Some(true));
        assert_eq!(own["stats"]["kills"].as_i64(), Some(11));
        assert_eq!(
            own["stats"]["totalDamageDealtToChampions"].as_i64(),
            Some(34000)
        );
        assert_eq!(own["stats"]["goldEarned"].as_i64(), Some(14200));
        assert_eq!(own["spell1Id"].as_i64(), Some(4));
        assert_eq!(own["timeline"]["role"].as_str(), Some("MIDDLE"));
        // The fixture carries no gameVersion: the key stays null, never invented.
        assert!(shaped["gameVersion"].is_null());
        let mut versioned = detail.clone();
        versioned["info"]["gameVersion"] = json!("16.24.735.1234");
        assert_eq!(
            parse_match_v5_row(&versioned)["gameVersion"].as_str(),
            Some("16.24.735.1234")
        );
    }

    #[test]
    fn v5_maps_every_actual_identity_and_rejects_an_absent_account() {
        let detail: Value = serde_json::from_str(V5_MATCH_FIXTURE).unwrap();
        let shaped = parse_match_v5_row(&detail);
        let parsed = crate::profile_parser::parse_match_detail(&shaped);
        let parts = parsed["participants"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["participantId"], 4);
        assert_eq!(parts[1]["participantId"], 8);
        assert_eq!(parts[0]["teamId"], 100);
        assert_eq!(parts[1]["teamId"], 200);
        assert_eq!(parts[0]["name"], "ActualOwn #EUW");
        assert_eq!(parts[1]["name"], "ActualOther #NA1");
        assert_eq!(parts[1]["puuid"], "OTHER");
        assert_eq!(parts[1]["kills"], 1);
        assert!(parts[1].get("cs").is_none());
        assert!(parts[1].get("damageDealt").is_none());
        let conn = crate::storage::test_connection();
        assert_eq!(
            crate::match_history::upsert_game(&conn, "SOMEONE-ELSE", &shaped).unwrap(),
            crate::match_history::UpsertOutcome::Rejected
        );
        assert_eq!(
            crate::match_history::upsert_game(&conn, "ME", &shaped).unwrap(),
            crate::match_history::UpsertOutcome::Inserted
        );
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM match_participants", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
    }

    fn stored_rows(conn: &rusqlite::Connection) -> Vec<Vec<rusqlite::types::Value>> {
        let mut rows = Vec::new();
        for table in ["matches", "match_participants"] {
            let mut statement = conn
                .prepare(&format!("SELECT * FROM {table} ORDER BY game_id, puuid"))
                .unwrap();
            rows.extend(
                statement
                    .query_map([], |row| {
                        (0..row.as_ref().column_count())
                            // Separate writes can cross a wall-clock second.
                            .filter(|&i| !matches!(row.as_ref().column_name(i), Ok("created_at")))
                            .map(|i| row.get::<_, rusqlite::types::Value>(i))
                            .collect::<rusqlite::Result<Vec<_>>>()
                    })
                    .unwrap()
                    .map(Result::unwrap),
            );
        }
        rows
    }

    #[test]
    fn backfill_transaction_matches_direct_upsert_rows_and_outcomes() {
        use crate::match_history::{upsert_game, UpsertOutcome};

        let direct = crate::storage::test_connection();
        let transactional = crate::storage::test_connection();
        let detail: Value = serde_json::from_str(V5_MATCH_FIXTURE).unwrap();
        let game = parse_match_v5_row(&detail);
        let mut sparse_detail = detail.clone();
        sparse_detail["info"]["participants"][0]["kills"] = Value::Null;
        sparse_detail["info"]["participants"][0]["goldEarned"] = json!(15000);
        let sparse = parse_match_v5_row(&sparse_detail);
        for (puuid, game, source, expected) in [
            ("ME", &game, &detail, UpsertOutcome::Inserted),
            ("ME", &sparse, &sparse_detail, UpsertOutcome::Updated),
            ("ABSENT", &game, &detail, UpsertOutcome::Rejected),
        ] {
            assert_eq!(upsert_game(&direct, puuid, game).unwrap(), expected);
            assert_eq!(
                store_backfill_match(
                    &transactional,
                    puuid,
                    &parse_match_v5_row(source),
                    Some("EUW1_1234567890"),
                )
                .unwrap(),
                expected
            );
            assert_eq!(stored_rows(&transactional), stored_rows(&direct));
        }
        assert!(!v5_completion_exists(&transactional, "EUW1_1234567890", "ABSENT").unwrap());
    }

    #[test]
    fn backfill_transaction_rolls_back_only_failed_match_and_can_resume() {
        use crate::match_history::UpsertOutcome;

        let conn = crate::storage::test_connection();
        let detail: Value = serde_json::from_str(V5_MATCH_FIXTURE).unwrap();
        let mut previous_detail = detail.clone();
        previous_detail["metadata"]["matchId"] = json!("EUW1_1234567889");
        store_backfill_match(
            &conn,
            "ME",
            &parse_match_v5_row(&previous_detail),
            Some("EUW1_1234567889"),
        )
        .unwrap();
        let before = stored_rows(&conn);
        conn.execute_batch(
            "CREATE TRIGGER fail_participant BEFORE INSERT ON match_participants
             WHEN NEW.game_id = 1234567890 AND NEW.puuid = 'OTHER'
             BEGIN SELECT RAISE(ABORT, 'injected participant failure'); END;",
        )
        .unwrap();

        let error = store_backfill_match(
            &conn,
            "ME",
            &parse_match_v5_row(&detail),
            Some("EUW1_1234567890"),
        )
        .unwrap_err();
        assert!(error.contains("injected participant failure"));
        assert!(conn.is_autocommit());
        assert_eq!(stored_rows(&conn), before);
        assert!(!v5_completion_exists(&conn, "EUW1_1234567890", "ME").unwrap());
        assert!(v5_completion_exists(&conn, "EUW1_1234567889", "ME").unwrap());

        conn.execute_batch("DROP TRIGGER fail_participant").unwrap();
        assert_eq!(
            store_backfill_match(
                &conn,
                "ME",
                &parse_match_v5_row(&detail),
                Some("EUW1_1234567890")
            )
            .unwrap(),
            UpsertOutcome::Inserted
        );
        assert_eq!(
            store_backfill_match(
                &conn,
                "ME",
                &parse_match_v5_row(&detail),
                Some("EUW1_1234567890")
            )
            .unwrap(),
            UpsertOutcome::Updated
        );
        assert_eq!(stored_rows(&conn).len(), 6);
    }

    #[test]
    fn v5_completion_proof_requires_matching_complete_account_and_platform() {
        let detail: Value = serde_json::from_str(V5_MATCH_FIXTURE).unwrap();
        assert!(complete_v5_detail(&detail, "EUW1_1234567890", "ME"));
        assert!(!complete_v5_detail(&detail, "NA1_1234567890", "ME"));
        assert!(!complete_v5_detail(
            &detail,
            "EUW1_1234567890",
            "OTHER-ACCOUNT"
        ));
        let mut sparse = detail.clone();
        sparse["info"]["participants"][1]["puuid"] = Value::Null;
        assert!(!complete_v5_detail(&sparse, "EUW1_1234567890", "ME"));
        sparse["info"]["participants"][1]["puuid"] = json!("");
        assert!(!complete_v5_detail(&sparse, "EUW1_1234567890", "ME"));
        let mut unnumbered = detail.clone();
        unnumbered["info"]["participants"][1]["participantId"] = Value::Null;
        assert!(!complete_v5_detail(&unnumbered, "EUW1_1234567890", "ME"));
        sparse["info"]["participants"] = json!([]);
        assert!(!complete_v5_detail(&sparse, "EUW1_1234567890", "ME"));
    }

    #[test]
    fn v5_completion_proof_is_scoped_to_match_and_account() {
        let conn = crate::storage::test_connection();
        let detail: Value = serde_json::from_str(V5_MATCH_FIXTURE).unwrap();
        // An incomplete detail is stored, but stays open for the next backfill.
        let mut partial = detail.clone();
        partial["info"]["participants"][1]["puuid"] = Value::Null;
        assert_eq!(
            store_backfill_match(&conn, "ME", &parse_match_v5_row(&partial), None).unwrap(),
            crate::match_history::UpsertOutcome::Inserted
        );
        assert!(!v5_completion_exists(&conn, "EUW1_1234567890", "ME").unwrap());
        assert_eq!(
            store_backfill_match(
                &conn,
                "ME",
                &parse_match_v5_row(&detail),
                Some("EUW1_1234567890")
            )
            .unwrap(),
            crate::match_history::UpsertOutcome::Updated
        );
        assert!(v5_completion_exists(&conn, "EUW1_1234567890", "ME").unwrap());
        assert!(!v5_completion_exists(&conn, "EUW1_1234567890", "OTHER").unwrap());
        assert!(!v5_completion_exists(&conn, "NA1_1234567890", "ME").unwrap());
    }

    #[test]
    fn v5_completion_proof_rolls_back_with_failed_proof_write() {
        let conn = crate::storage::test_connection();
        let detail: Value = serde_json::from_str(V5_MATCH_FIXTURE).unwrap();
        conn.execute_batch(
            "CREATE TRIGGER fail_v5_proof BEFORE INSERT ON riot_match_v5_complete
             BEGIN SELECT RAISE(ABORT, 'injected proof failure'); END;",
        )
        .unwrap();
        let error = store_backfill_match(
            &conn,
            "ME",
            &parse_match_v5_row(&detail),
            Some("EUW1_1234567890"),
        )
        .unwrap_err();
        assert!(error.contains("injected proof failure"));
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM matches WHERE game_id = 1234567890",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM riot_match_v5_complete", [], |row| row
                .get::<_, i64>(0),)
                .unwrap(),
            0
        );
    }

    #[test]
    fn v5_preserves_arena_subteams_placement_perks_and_historical_items() {
        let participants: Vec<Value> = (1..=6).map(|pid| json!({
            "participantId": pid, "puuid": format!("player-{pid}"),
            "riotIdGameName": format!("Player {pid}"), "riotIdTagline": "EUW",
            "teamId": 100, "playerSubteamId": (pid + 1) / 2,
            "subteamPlacement": (pid + 1) / 2, "win": pid <= 4,
            "championId": 103, "item0": 999999, "item1": 0,
            "perks": { "styles": [
                { "description": "primaryStyle", "style": 8000, "selections": [{ "perk": 8005 }] },
                { "description": "subStyle", "style": 8100, "selections": [{ "perk": 8126 }, { "perk": 8138 }] }
            ], "statPerks": { "offense": 5008, "flex": 5008, "defense": 5001 } }
        })).collect();
        let shaped = parse_match_v5_row(&json!({ "metadata": { "matchId": "EUW1_42" }, "info": {
            "queueId": 1700, "gameMode": "CHERRY", "participants": participants
        } }));
        let parsed = crate::profile_parser::parse_match_detail(&shaped);
        let parts = parsed["participants"].as_array().unwrap();
        assert_eq!(
            parts.len(),
            6,
            "historical format is not forced to ten or sixteen players"
        );
        for (i, part) in parts.iter().enumerate() {
            assert_eq!(part["subteamId"], json!((i + 2) / 2));
            assert_eq!(part["placement"], json!((i + 2) / 2));
            assert_eq!(
                part["win"],
                json!(i < 4),
                "placement 2 can still be an actual win"
            );
            assert_eq!(part["items"], json!([999999]));
            assert_eq!(part["runes"]["primary"], json!([8005]));
            assert_eq!(part["runes"]["secondary"], json!([8126, 8138]));
            assert_eq!(part["runes"]["shards"], json!([5008, 5008, 5001]));
            assert!(part.get("kills").is_none());
        }
    }

    #[test]
    fn v5_rejects_implausible_durations_instead_of_turning_them_into_short_games() {
        for raw in [-1, 0, 10801, 12000, 60000, 1_845_000, 60000 * 181] {
            assert_eq!(
                v5_game_duration_secs(&json!({ "gameDuration": raw })),
                None,
                "{raw}"
            );
        }
    }

    #[test]
    fn parse_v5_timeline_reduces_to_gold_curve_and_kill_events() {
        let timeline: Value = serde_json::from_str(V5_TIMELINE_FIXTURE).unwrap();
        let parsed = parse_v5_timeline(&timeline);
        let p1 = &parsed["participants"]["1"];
        let gold = p1["gold"].as_array().unwrap();
        assert_eq!(gold.len(), 2);
        // Seconds are rounded (60 s and 120 s frames), and gold grows monotonically.
        assert_eq!(gold[0]["t"].as_i64(), Some(60));
        assert_eq!(gold[0]["g"].as_i64(), Some(1500));
        assert_eq!(gold[1]["t"].as_i64(), Some(120));
        assert_eq!(gold[1]["g"].as_i64(), Some(3200));
        // The kill event lands on the KILLER (participant 1), not the victim.
        let kills = p1["events"].as_array().unwrap();
        assert_eq!(kills.len(), 1);
        assert_eq!(kills[0]["type"].as_str(), Some("kill"));
        assert_eq!(kills[0]["killerId"].as_i64(), Some(1));
        assert_eq!(kills[0]["victimId"].as_i64(), Some(2));
        assert_eq!(kills[0]["assists"].as_array().unwrap().len(), 1);
        // Participant 2 has gold but NO kill events, because they were the victim.
        assert!(
            parsed["participants"]["2"]["gold"]
                .as_array()
                .unwrap()
                .len()
                == 2
        );
        assert!(parsed["participants"]["2"]["events"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn parse_v5_timeline_skips_non_kill_events_and_missing_frames() {
        let empty = json!({ "info": { "frames": [] } });
        let parsed = parse_v5_timeline(&empty);
        assert!(parsed["participants"].as_object().unwrap().is_empty());

        let non_kill = json!({ "info": { "frames": [
            { "timestamp": 60000,
              "participantFrames": { "1": { "totalGold": 1000 } },
              "events": [
                { "type": "ITEM_PURCHASED", "timestamp": 65000, "participantId": 1, "itemId": 1055 }
              ] }
        ] } });
        let parsed = parse_v5_timeline(&non_kill);
        assert_eq!(
            parsed["participants"]["1"]["events"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        assert_eq!(
            parsed["participants"]["1"]["gold"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn riot_region_routing_is_stable() {
        // Cluster hosts per region group. An earlier version returned only the bare
        // cluster name ("europe"), which made the URLs "https://europe/...".
        assert_eq!(riot_cluster_host("EUW"), "europe.api.riotgames.com");
        assert_eq!(riot_cluster_host("na"), "americas.api.riotgames.com");
        assert_eq!(riot_cluster_host("KR"), "asia.api.riotgames.com");
        // GLOBAL is not a Riot concept, so it falls back to europe defensively.
        assert_eq!(riot_cluster_host("GLOBAL"), "europe.api.riotgames.com");
        assert_eq!(riot_cluster_host("EUNE"), "europe.api.riotgames.com");
        assert_eq!(riot_cluster_host("LAN"), "americas.api.riotgames.com");
        assert_eq!(riot_cluster_host("OCE"), "americas.api.riotgames.com");
        assert_eq!(riot_cluster_host("SG"), "asia.api.riotgames.com");
    }

    #[test]
    fn riot_platform_codes_match_v5_id_format() {
        assert_eq!(riot_platform_code("EUW"), "EUW1");
        assert_eq!(riot_platform_code("EUNE"), "EUN1");
        assert_eq!(riot_platform_code("NA"), "NA1");
        assert_eq!(riot_platform_code("BR"), "BR1");
        assert_eq!(riot_platform_code("LAN"), "LA1");
        assert_eq!(riot_platform_code("LAS"), "LA2");
        assert_eq!(riot_platform_code("OCE"), "OC1");
        assert_eq!(riot_platform_code("KR"), "KR");
        assert_eq!(riot_platform_code("JP"), "JP1");
        assert_eq!(riot_platform_code("SG"), "SG2");
        assert_eq!(riot_platform_code("TR"), "TR1");
        assert_eq!(riot_platform_code("RU"), "RU");
        // GLOBAL fallback: the EUW platform is the EU assumption, as for the host.
        assert_eq!(riot_platform_code("GLOBAL"), "EUW1");
        // Case does not matter (to_ascii_uppercase).
        assert_eq!(riot_platform_code("euw"), "EUW1");
    }

    #[test]
    fn riot_v5_match_id_is_code_underscore_numeric() {
        // v5 IDs are only ever `<code>_<number>`. "europe/123" returned 404.
        assert_eq!(riot_v5_match_id("EUW1", 1234567890), "EUW1_1234567890");
        assert_eq!(riot_v5_match_id("NA1", 42), "NA1_42");
    }

    #[test]
    fn riot_by_riot_id_path_keeps_literal_separator_and_encodes_segments() {
        // Two separate segments: special characters are percent-encoded per segment
        // ("R GAPI" becomes "R%20GAPI"), and the separator stays a LITERAL slash. A
        // shared url_encode would turn it into %2F and merge the segments into one
        // (Riot: 404). The puuid fallback used to hide that.
        assert_eq!(riot_by_riot_id_path("R GAPI", "EUW"), "R%20GAPI/EUW");
        // Dots and spaces in gameName too. tagLine stays encoded for special
        // characters, and the separator is again literal.
        assert_eq!(riot_by_riot_id_path("Mr. Smith", "1x9"), "Mr.%20Smith/1x9");
        // Unreserved characters are left as they are.
        assert_eq!(riot_by_riot_id_path("Faker", "KR1"), "Faker/KR1");
    }
}
