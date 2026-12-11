//! Game watcher: the backend module that follows the League client and the game.
//!
//! Strictly read-only: no writes to the League client, no memory reads, no
//! injection. It opens only local HTTPS and WebSocket connections to Riot's own
//! local APIs (LCU and Live Client Data). Vanguard-safe.
//!
//! Events to the frontend (full payloads are in the README and at the emit sites):
//!   "status"       { source, state }            connection state
//!   "summoner"     { puuid, gameName, tagLine, level, profileIconId }
//!                  logged-in player; on connect and on reconnect
//!   "gameflow"     { phase }                    Lobby/ChampSelect/InProgress/...
//!   "champ-select" { active, seq, championId, name, enemies, position, role,
//!                    mode, gameMode, queueId, mapId, gameId, gamePatch,
//!                    contextGeneration, myTeam, theirTeam, ... }
//!                  mode: RIFT/ARAM/MAYHEM/ARENA/UNKNOWN from the active context,
//!                  never from bench or browse settings. Replay is identical.
//!   "live"         { inGame, gameTime, gameMode, mode, queueId, mapId, gameId,
//!                    gamePatch, contextGeneration, sessionKey, championId,
//!                    gold, champion, items, inventory, team, role, position,
//!                    players, events, abilities }
//!                  IDs and patch unknown: null. sessionKey is local, not a Riot ID.
//!                  role/position: TOP/JUNGLE/MID/ADC/SUPPORT only in Rift,
//!                  otherwise null. players[].position follows the same rule.
//!                  Cross-API fallback only when the gameId is identical and positive.
//!                  Game end: only { inGame: false }
use crate::backend::Backend;
use crate::data_dragon::ChampMap;
use crate::host::Handle;
use crate::lcu_client::*;
use crate::live_client::*;
use crate::local_http::{local_client, url_encode};
use crate::lock_ext::LockExt;
use crate::match_history::LcuReader;
use crate::profile_parser::{
    build_foreign_profile, insert_summoner_identity, parse_mastery_top5, parse_match_detail,
    parse_profile_matches, ranked_queue,
};
use crate::state::{AppState, Lcu};
use crate::storage::Storage;
use base64::Engine;
use companion_ipc::EventName;
use rusqlite::params;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Sends a status update to the frontend. For source "lcu" it is deduplicated: the
/// watcher loop calls it every few seconds while idle (no client, no game) with the
/// same state ("client_offline"). Without dedupe, every tick would wake the WebView
/// although nothing changed. Only "lcu" is affected, since it is the only continuous
/// poll source among the events.
pub(crate) fn emit_status(app: &Handle, source: &str, status: &str) {
    if source == "lcu" {
        let app_state = app.backend().state;
        let changed = {
            let mut runtime = app_state.runtime.lock_recover();
            if runtime.lcu_status.as_deref() == Some(status) {
                false
            } else {
                runtime.lcu_status = Some(status.to_string());
                true
            }
        };
        if changed {
            let _ = app.backend().events.publish_sync(
                EventName::Status,
                json!({ "source": source, "state": status }),
            );
        }
        return;
    }
    let _ = app.backend().events.publish_sync(
        EventName::Status,
        json!({ "source": source, "state": status }),
    );
}

/// Whether a match is running. The live poll maintains this. Drag mode uses it so
/// the overlay is not wrongly hidden after a move.
pub fn in_game(state: &AppState) -> bool {
    state.in_game.load(std::sync::atomic::Ordering::Relaxed)
}

/// Basic-auth header value ("riot:<token>" in base64) for local REST calls to the LCU.
pub(crate) fn lcu_auth(lcu: &Lcu) -> String {
    base64::engine::general_purpose::STANDARD.encode(format!("riot:{}", lcu.token))
}

async fn lcu_response(request: reqwest::RequestBuilder) -> Result<Option<Value>, String> {
    let response = request.send().await.map_err(|error| error.to_string())?;
    let status = response.status();
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        let detail = String::from_utf8_lossy(&bytes);
        let detail = detail.trim();
        return Err(if detail.is_empty() {
            format!("LCU-HTTP-Fehler {status}")
        } else {
            format!("LCU-HTTP-Fehler {status}: {detail}")
        });
    }
    if bytes.is_empty() {
        return Ok(None);
    }
    // Success is decided by the HTTP status. Some LCU endpoints correctly answer
    // with 204 or with an empty or non-JSON body.
    Ok(serde_json::from_slice(&bytes).ok())
}

pub(crate) async fn lcu_post(lcu: &Lcu, path: &str, body: &Value) -> Result<Option<Value>, String> {
    lcu_response(
        local_client()
            .post(format!("https://127.0.0.1:{}{}", lcu.port, path))
            .header("Authorization", format!("Basic {}", lcu_auth(lcu)))
            .json(body),
    )
    .await
}

pub(crate) async fn lcu_delete(lcu: &Lcu, path: &str) -> Result<Option<Value>, String> {
    lcu_response(
        local_client()
            .delete(format!("https://127.0.0.1:{}{}", lcu.port, path))
            .header("Authorization", format!("Basic {}", lcu_auth(lcu))),
    )
    .await
}

pub(crate) async fn lcu_patch(
    lcu: &Lcu,
    path: &str,
    body: &Value,
) -> Result<Option<Value>, String> {
    lcu_response(
        local_client()
            .patch(format!("https://127.0.0.1:{}{}", lcu.port, path))
            .header("Authorization", format!("Basic {}", lcu_auth(lcu)))
            .json(body),
    )
    .await
}

type LcuFuture<'a> = Pin<Box<dyn Future<Output = Result<Option<Value>, String>> + Send + 'a>>;

trait LcuWriteApi {
    fn get<'a>(&'a self, path: &'a str) -> LcuFuture<'a>;
    fn post<'a>(&'a self, path: &'a str, body: &'a Value) -> LcuFuture<'a>;
    fn delete<'a>(&'a self, path: &'a str) -> LcuFuture<'a>;
    fn patch<'a>(&'a self, path: &'a str, body: &'a Value) -> LcuFuture<'a>;
}

struct HttpLcuWriteApi<'a> {
    lcu: &'a Lcu,
}

impl LcuWriteApi for HttpLcuWriteApi<'_> {
    fn get<'a>(&'a self, path: &'a str) -> LcuFuture<'a> {
        Box::pin(async move {
            lcu_get(self.lcu, path)
                .await
                .ok_or_else(|| format!("LCU-GET fehlgeschlagen: {path}"))
                .map(Some)
        })
    }

    fn post<'a>(&'a self, path: &'a str, body: &'a Value) -> LcuFuture<'a> {
        Box::pin(lcu_post(self.lcu, path, body))
    }

    fn delete<'a>(&'a self, path: &'a str) -> LcuFuture<'a> {
        Box::pin(lcu_delete(self.lcu, path))
    }

    fn patch<'a>(&'a self, path: &'a str, body: &'a Value) -> LcuFuture<'a> {
        Box::pin(lcu_patch(self.lcu, path, body))
    }
}

/// The LCU access of the match-history sync, backed by the watcher's credential lookup.
pub struct WatcherLcu<'a>(pub &'a AppState);

impl LcuReader for WatcherLcu<'_> {
    async fn fetch(&self, path: &str) -> Option<Value> {
        lcu_fetch(self.0, path).await
    }

    async fn fetch_detail(&self, path: &str) -> crate::match_history::DetailFetch {
        match lcu_detail_fetch(self.0, path).await {
            crate::lcu_client::DetailFetch::Available(detail) => {
                crate::match_history::DetailFetch::Available(detail)
            }
            crate::lcu_client::DetailFetch::Permanent => {
                crate::match_history::DetailFetch::Permanent
            }
            crate::lcu_client::DetailFetch::Transient => {
                crate::match_history::DetailFetch::Transient
            }
        }
    }
}

/// Ad-hoc GET against the LCU for other modules (match_history) that do not hold the
/// credentials themselves. It reads `AppState::current_lcu` and delegates to `lcu_get`.
/// `None` means the client is not connected or the request failed. The lock is held
/// only while the credentials are cloned, never across an await.
pub(crate) async fn lcu_fetch(state: &AppState, path: &str) -> Option<Value> {
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        guard.as_ref().cloned()?
    };
    lcu_get(&lcu, path).await
}

/// Match-detail backfill with classification (match_history). `Permanent` only for a
/// 404 from the endpoint. Not connected, transport errors, 5xx/429 and broken JSON are
/// `Transient`. The lock is held only while the credentials are cloned, never across
/// an await.
pub(crate) async fn lcu_detail_fetch(
    state: &AppState,
    path: &str,
) -> crate::lcu_client::DetailFetch {
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        guard.as_ref().cloned()
    };
    let Some(lcu) = lcu else {
        return crate::lcu_client::DetailFetch::Transient;
    };
    crate::lcu_client::lcu_detail_fetch(&lcu, path).await
}

/// Fetches the match history window page by page and merges it into ONE LCU response.
/// Each call returns only about 20 games, the page size the client itself uses, so a
/// 100-game window needs five pages (0–19, 20–39, 40–59, 60–79, 80–99). The first page
/// provides the structure, and later pages are appended to its `games.games`.
/// parse_profile_matches does not notice the merge. An empty or short page means the
/// history has ended.
async fn fetch_matches_window(lcu: &Lcu, puuid: &str, total: usize) -> Option<Value> {
    merge_match_pages(total, |start, end| {
        let path = format!(
            "/lol-match-history/v1/products/lol/{puuid}/matches?begIndex={start}&endIndex={end}"
        );
        async move { lcu_get(lcu, &path).await }
    })
    .await
}

/// The paging and merging of [`fetch_matches_window`] over any page source, which gets
/// the inclusive index range of each page. The LCU serves the history through Riot's
/// backend, so a later page can time out or fail on its own: a failed page ends the
/// window with the games merged so far, and only a failed first page leaves nothing.
async fn merge_match_pages<F, Fut>(total: usize, mut fetch_page: F) -> Option<Value>
where
    F: FnMut(usize, usize) -> Fut,
    Fut: Future<Output = Option<Value>>,
{
    const PAGE: usize = 20;
    let mut merged: Option<Value> = None;
    let mut start = 0usize;
    while start < total {
        let end = (start + PAGE - 1).min(total - 1);
        let Some(page) = fetch_page(start, end).await else {
            break;
        };
        let is_full_page = page["games"]["games"]
            .as_array()
            .is_some_and(|g| g.len() == end - start + 1);
        match merged.as_mut() {
            None => merged = Some(page),
            Some(m) => {
                if let (Some(arr), Some(more)) = (
                    m.pointer_mut("/games/games").and_then(Value::as_array_mut),
                    page.pointer("/games/games").and_then(Value::as_array),
                ) {
                    arr.extend(more.iter().cloned());
                }
            }
        }
        if !is_full_page {
            break;
        }
        start = end + 1;
    }
    merged
}

/// Full summoner profile (identity, solo/flex rank, top-5 mastery, last 100 matches)
/// for the profile view. Reads the current LCU credentials. If the client is not
/// connected, it returns Value::Null, which the frontend treats as "disconnected".
/// The degradation rule applies throughout: a missing field is omitted, never
/// invented, and unranked queues are dropped. The three independent requests run
/// concurrently (futures join3). The lock is never held across an await.
pub async fn fetch_profile(state: &AppState) -> Value {
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        match guard.as_ref() {
            Some(l) => l.clone(),
            None => return Value::Null,
        }
    };

    // Identity first. It provides summonerId (mastery) and puuid (matches).
    let Some(summoner) = lcu_get(&lcu, "/lol-summoner/v1/current-summoner").await else {
        return Value::Null;
    };
    let summoner_id = summoner["summonerId"].as_i64().unwrap_or(0);
    let puuid = summoner["puuid"].as_str().unwrap_or("").to_string();

    // Bind the paths first. The futures are awaited only in join3, and an inline
    // format! passed as a &str would be dropped too early.
    let mastery_new = format!("/lol-champion-mastery/v1/{summoner_id}/champion-mastery");
    let mastery_old = format!("/lol-collections/v1/inventories/{summoner_id}/champion-mastery");

    // Mastery: the new endpoint first, the old one as fallback (same order as the
    // loading screen path).
    let mastery_fut = async {
        match lcu_get(&lcu, &mastery_new).await {
            Some(v) if v.is_array() => Some(v),
            _ => lcu_get(&lcu, &mastery_old).await,
        }
    };
    let ranked_fut = lcu_get(&lcu, "/lol-ranked/v1/current-ranked-stats");
    // 100-game profile window, merged page by page through the helper.
    let matches_fut = fetch_matches_window(&lcu, &puuid, 100);
    let (ranked, mastery, matches) =
        futures_util::future::join3(ranked_fut, mastery_fut, matches_fut).await;

    let mut out = serde_json::Map::new();
    insert_summoner_identity(&mut out, &summoner);

    if let Some(ranked) = ranked {
        let mut r = serde_json::Map::new();
        if let Some(queues) = ranked["queues"].as_array() {
            for queue in queues {
                let key = match queue["queueType"].as_str() {
                    Some("RANKED_SOLO_5x5") => "solo",
                    Some("RANKED_FLEX_SR") => "flex",
                    _ => continue,
                };
                if let Some(entry) = ranked_queue(queue) {
                    r.insert(key.into(), entry);
                }
            }
        }
        if !r.is_empty() {
            out.insert("ranked".into(), Value::Object(r));
        }
    }

    // Top 5 mastery by points. The LCU order is not guaranteed.
    if let Some(mastery) = mastery.as_ref() {
        let list = parse_mastery_top5(mastery);
        if !list.is_empty() {
            out.insert("mastery".into(), json!(list));
        }
    }

    if let Some(list) = matches.map(|mh| parse_profile_matches(&mh, &puuid)) {
        if !list.is_empty() {
            out.insert("matches".into(), json!(list));
        }
    }

    Value::Object(out)
}

/// Records rank snapshots for the player's own profile (LP history, storage migration v6).
/// Queue keys are the short profile keys "solo" and "flex", the same strings the
/// frontend uses in get_rank_history. Only the player's OWN profile writes snapshots.
/// Other players' profiles (summoner search) must not be recorded. Errors are ignored
/// on purpose. This is a best-effort log, and the profile view must never fail because
/// of it.
fn record_rank_snapshots(backend: &Backend<'_>, profile: &Value) {
    let Some(puuid) = profile["puuid"].as_str().filter(|p| !p.is_empty()) else {
        return;
    };
    for key in ["solo", "flex"] {
        let entry = &profile["ranked"][key];
        if !entry.is_object() {
            continue;
        }
        let _ = crate::match_history::record_rank_snapshot(
            backend.storage,
            puuid,
            key,
            entry["tier"].as_str().map(str::to_string),
            entry["division"].as_str().map(str::to_string),
            entry["lp"].as_i64(),
            entry["wins"].as_i64(),
            entry["losses"].as_i64(),
        );
    }
}

/// Command: fetch the summoner profile for the profile view. A thin wrapper
/// around `fetch_profile`. Null means the client is not connected. The current rank is
/// also logged as a snapshot, and the backend deduplicates it.
pub async fn get_profile(backend: &Backend<'_>) -> Option<Value> {
    match fetch_profile(backend.state).await {
        Value::Null => None,
        val => {
            record_rank_snapshots(backend, &val);
            Some(val)
        }
    }
}

/// Detail data for one match: all participants of both teams with stats, items, spells
/// and runes, for the expandable match row in the profile. Reads the current LCU
/// credentials. If the client is not connected, or the LCU has no game for this gameId,
/// it returns Value::Null, which the frontend treats as "unavailable".
/// It only does the network part; parse_match_detail does the parsing. The lock is never
/// held across an await (see fetch_profile).
pub async fn fetch_match_detail(state: &AppState, game_id: i64) -> Value {
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        match guard.as_ref() {
            Some(l) => l.clone(),
            None => return Value::Null,
        }
    };
    let path = format!("/lol-match-history/v1/games/{game_id}");
    // lcu_get does not check the HTTP status. For an unknown gameId the LCU answers with
    // a JSON error object (RPC_ERROR), not with None. Only the presence of
    // "participants" makes the response a real game.
    match lcu_get(&lcu, &path).await {
        Some(game) if game.get("participants").is_some() => parse_match_detail(&game),
        _ => Value::Null,
    }
}

/// Command: fetch the detail data for one match. A thin wrapper around
/// `fetch_match_detail`. Null means the client is not connected or the game was not
/// found. The command binding camelCases the arguments, so the frontend calls
/// invoke("get_match_detail", { gameId }).
pub async fn get_match_detail(backend: &Backend<'_>, game_id: i64) -> Option<Value> {
    match fetch_match_detail(backend.state, game_id).await {
        Value::Null => None,
        val => Some(val),
    }
}

/// Maps the item and skill timeline of a match (from /lol-match-history/v1/game-
/// timelines/{gameId}) to a fixed frontend contract. Pure and testable, with no I/O.
/// The network part lives in fetch_match_timeline. The source is frames[].events[].
/// Only item purchases and sales and normal skill level-ups count. ITEM_UNDO reverts
/// the last matching item entry of the same participant. A missing or non-positive
/// itemId, participantId or timestamp skips the event. Participants with no events
/// left are dropped. Contract:
///   { "participants": { "<participantId>": {
///       "items":  [ { "t": <ms>, "itemId": <i64>, "kind": "buy"|"sell" } ],
///       "skills": [ { "t": <ms>, "slot": <1..4> } ] } } }
/// With no usable events, the result is an empty participants object, not Null. Null
/// means "not available", and only the network part returns it.
pub(crate) fn parse_match_timeline(timeline: &Value) -> Value {
    // Running (items, skills) lists per participant. The BTreeMap keeps participants
    // sorted. The contract's string key is built only on output. Only ITEM_PURCHASED,
    // ITEM_SOLD and SKILL_LEVEL_UP create a participant entry. ITEM_UNDO alone never does.
    let mut by_pid: std::collections::BTreeMap<i64, (Vec<Value>, Vec<Value>)> =
        std::collections::BTreeMap::new();

    if let Some(frames) = timeline["frames"].as_array() {
        // Frames and the events inside them are already in time order. Appending
        // keeps that order (t ascending), so nothing is re-sorted.
        for frame in frames {
            let Some(events) = frame["events"].as_array() else {
                continue;
            };
            for ev in events {
                let Some(typ) = ev["type"].as_str() else {
                    continue;
                };
                // participantId and timestamp are required (> 0) for every usable event.
                // If either is missing or <= 0, the event is skipped.
                let pid = ev["participantId"].as_i64().unwrap_or(0);
                let t = ev["timestamp"].as_i64().unwrap_or(0);
                if pid <= 0 || t <= 0 {
                    continue;
                }
                match typ {
                    "ITEM_PURCHASED" | "ITEM_SOLD" => {
                        let item_id = ev["itemId"].as_i64().unwrap_or(0);
                        if item_id <= 0 {
                            continue;
                        }
                        let kind = if typ == "ITEM_PURCHASED" {
                            "buy"
                        } else {
                            "sell"
                        };
                        by_pid
                            .entry(pid)
                            .or_default()
                            .0
                            .push(json!({ "t": t, "itemId": item_id, "kind": kind }));
                    }
                    "ITEM_UNDO" => {
                        // Creates no entry. It reverts the last matching item entry of the
                        // same participant. beforeId > 0 targets the last "buy" with
                        // itemId == beforeId. Otherwise, afterId > 0 targets the last
                        // "sell" with itemId == afterId. If nothing matches, the event is ignored.
                        let before = ev["beforeId"].as_i64().unwrap_or(0);
                        let after = ev["afterId"].as_i64().unwrap_or(0);
                        let target = if before > 0 {
                            Some((before, "buy"))
                        } else if after > 0 {
                            Some((after, "sell"))
                        } else {
                            None
                        };
                        if let (Some((item_id, kind)), Some((items, _))) =
                            (target, by_pid.get_mut(&pid))
                        {
                            if let Some(idx) = items.iter().rposition(|e| {
                                e["itemId"].as_i64() == Some(item_id)
                                    && e["kind"].as_str() == Some(kind)
                            }) {
                                items.remove(idx);
                            }
                        }
                    }
                    "SKILL_LEVEL_UP" => {
                        // Only regular skill level-ups count. EVOLVE (Kai'Sa, Kha'Zix)
                        // and other special forms are dropped.
                        if ev["levelUpType"].as_str() != Some("NORMAL") {
                            continue;
                        }
                        let slot = ev["skillSlot"].as_i64().unwrap_or(0);
                        if !(1..=4).contains(&slot) {
                            continue;
                        }
                        by_pid
                            .entry(pid)
                            .or_default()
                            .1
                            .push(json!({ "t": t, "slot": slot }));
                    }
                    _ => {}
                }
            }
        }
    }

    let mut participants = serde_json::Map::new();
    for (pid, (items, skills)) in by_pid {
        // Drop participants whose entries were all removed, for example by an undo.
        if items.is_empty() && skills.is_empty() {
            continue;
        }
        participants.insert(pid.to_string(), json!({ "items": items, "skills": skills }));
    }
    json!({ "participants": Value::Object(participants) })
}

/// Item and skill timeline of a match for the expandable match details. The live fetch
/// goes to the LCU. A cached snapshot stays usable when the client is not connected or
/// returns no `frames`.
pub async fn fetch_match_timeline(storage: &Storage, state: &AppState, game_id: i64) -> Value {
    let cached = || {
        storage
            .cached_match_timeline(game_id)
            .ok()
            .flatten()
            .map(|participants| json!({ "participants": participants }))
            .unwrap_or(Value::Null)
    };
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        match guard.as_ref() {
            Some(l) => l.clone(),
            None => return cached(),
        }
    };
    let path = format!("/lol-match-history/v1/game-timelines/{game_id}");
    // lcu_get does not check the HTTP status. For an unknown gameId the LCU answers with
    // an error object that has no "frames". Only a present frames array makes the
    // response a real timeline.
    match lcu_get(&lcu, &path).await {
        Some(tl) if tl["frames"].is_array() => {
            let parsed = parse_match_timeline(&tl);
            let _ = storage.cache_match_timeline(game_id, &parsed["participants"]);
            parsed
        }
        _ => cached(),
    }
}

/// Command: fetch the item and skill timeline of a match. A thin wrapper around
/// `fetch_match_timeline`. Null means the client is not connected or the timeline is not
/// available. The command binding camelCases the arguments, so the frontend calls
/// invoke("get_match_timeline", { gameId }).
pub async fn get_match_timeline(backend: &Backend<'_>, game_id: i64) -> Option<Value> {
    match fetch_match_timeline(backend.storage, backend.state, game_id).await {
        Value::Null => None,
        val => Some(val),
    }
}

/// Maps an LCU summoner or alias lookup result to the compact search result shape:
/// { puuid, gameName, tagLine, displayName, profileIconId, summonerLevel }. Pure and
/// testable. Accepts a single object or an array, and uses the first element of an
/// array because an alias lookup can return a list. It also accepts the nested alias
/// form ({ alias: { gameName, tagLine } }). Without a usable puuid it returns
/// Value::Null. For a miss, the LCU returns an RPC_ERROR object (lcu_get does not check
/// the HTTP status), so only a real puuid makes a hit. A missing field stays omitted.
pub(crate) fn parse_summoner_search(v: &Value) -> Value {
    // For array responses (an alias lookup can return a list), use the first element.
    let s = match v.as_array() {
        Some(arr) => match arr.first() {
            Some(first) => first,
            None => return Value::Null,
        },
        None => v,
    };
    let Some(puuid) = s["puuid"].as_str().filter(|p| !p.is_empty()) else {
        return Value::Null;
    };
    let mut out = serde_json::Map::new();
    out.insert("puuid".into(), json!(puuid));
    // gameName comes directly or from the nested alias form.
    let game_name = s["gameName"]
        .as_str()
        .filter(|x| !x.is_empty())
        .or_else(|| s["alias"]["gameName"].as_str().filter(|x| !x.is_empty()));
    if let Some(g) = game_name {
        out.insert("gameName".into(), json!(g));
    }
    if let Some(t) = s["tagLine"]
        .as_str()
        .filter(|x| !x.is_empty())
        .or_else(|| s["alias"]["tagLine"].as_str().filter(|x| !x.is_empty()))
    {
        out.insert("tagLine".into(), json!(t));
    }
    // displayName: use the explicit value if present. Otherwise fall back to the resolved
    // gameName, which is the usual display name. Nothing is invented.
    if let Some(d) = s["displayName"]
        .as_str()
        .filter(|x| !x.is_empty())
        .or(game_name)
    {
        out.insert("displayName".into(), json!(d));
    }
    if let Some(i) = s["profileIconId"].as_i64() {
        out.insert("profileIconId".into(), json!(i));
    }
    if let Some(l) = s["summonerLevel"].as_i64() {
        out.insert("summonerLevel".into(), json!(l));
    }
    Value::Object(out)
}

/// Network part of search_summoner: looks up another summoner from the user's input.
/// With '#', the input is a Riot ID (gameName#tagLine) and uses an alias lookup.
/// Without '#', it first tries the legacy name search. If that finds nothing usable, it
/// tries once more as an alias lookup with the logged-in player's tag line, a platform
/// default that is cheap to derive. Query parameters are percent-encoded. The lock is
/// never held across an await (the credentials are cloned first, see fetch_profile).
/// Null means the client is disconnected or nothing was found.
pub async fn fetch_summoner_search(state: &AppState, query: String) -> Value {
    let query = query.trim();
    if query.is_empty() {
        return Value::Null;
    }
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        match guard.as_ref() {
            Some(l) => l.clone(),
            None => return Value::Null,
        }
    };

    // Riot ID (gameName#tagLine): direct alias lookup.
    if let Some((game, tag)) = query.split_once('#') {
        let (game, tag) = (game.trim(), tag.trim());
        if game.is_empty() || tag.is_empty() {
            return Value::Null;
        }
        let path = format!(
            "/lol-summoner/v1/alias/lookup?gameName={}&tagLine={}",
            url_encode(game),
            url_encode(tag)
        );
        return match lcu_get(&lcu, &path).await {
            Some(v) => parse_summoner_search(&v),
            None => Value::Null,
        };
    }

    // Plain name: try the legacy name search first.
    let legacy_path = format!("/lol-summoner/v1/summoners?name={}", url_encode(query));
    if let Some(v) = lcu_get(&lcu, &legacy_path).await {
        let hit = parse_summoner_search(&v);
        if !hit.is_null() {
            return hit;
        }
    }

    // Nothing usable: alias lookup with the logged-in player's tag line as the platform
    // default. That costs one cheap current-summoner call. If the tag line is missing,
    // give up rather than invent one.
    if let Some(me) = lcu_get(&lcu, "/lol-summoner/v1/current-summoner").await {
        if let Some(tag) = me["tagLine"].as_str().filter(|t| !t.is_empty()) {
            let path = format!(
                "/lol-summoner/v1/alias/lookup?gameName={}&tagLine={}",
                url_encode(query),
                url_encode(tag)
            );
            if let Some(v) = lcu_get(&lcu, &path).await {
                return parse_summoner_search(&v);
            }
        }
    }

    Value::Null
}

/// Command: search for another summoner by Riot ID or name. A thin wrapper around
/// `fetch_summoner_search`. Null means the client is disconnected or nothing was found.
/// The command binding camelCases the arguments, so the frontend calls
/// invoke("search_summoner", { query }).
pub async fn search_summoner(backend: &Backend<'_>, query: String) -> Option<Value> {
    match fetch_summoner_search(backend.state, query).await {
        Value::Null => None,
        val => Some(val),
    }
}

/// Network part of get_profile_for: fetches the profile for any puuid (identity, rank,
/// mastery, last 20 matches) and shapes it with build_foreign_profile. Like
/// fetch_profile, it fetches identity first. That gives the summonerId, which mastery
/// lookups need for other players (as on the loading screen), and it confirms the
/// summoner exists. If the identity response has no puuid marker (RPC_ERROR or unknown,
/// since lcu_get does not check the HTTP status, see fetch_match_detail), it returns
/// Value::Null. The other three requests run concurrently (join3). The lock is never
/// held across an await.
pub async fn fetch_foreign_profile(state: &AppState, puuid: String) -> Value {
    if puuid.is_empty() {
        return Value::Null;
    }
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        match guard.as_ref() {
            Some(l) => l.clone(),
            None => return Value::Null,
        }
    };

    // The puuid arrives as a raw command argument from the frontend. Encode it so
    // a crafted "/", "?" or "#" cannot redirect the LCU path.
    let puuid = url_encode(&puuid);

    // Identity first. It gives the summonerId (mastery) and gates the rest. Without a
    // puuid marker the response is an error object, not a summoner.
    let summoner_path = format!("/lol-summoner/v2/summoners/puuid/{puuid}");
    let summoner = match lcu_get(&lcu, &summoner_path).await {
        Some(s) if s["puuid"].as_str().is_some_and(|p| !p.is_empty()) => s,
        _ => return Value::Null,
    };
    let summoner_id = summoner["summonerId"].as_i64().unwrap_or(0);

    // Bind the paths first, as in fetch_profile. The futures are awaited only in join3,
    // and an inline format! passed as a &str would be dropped too early.
    let mastery_new = format!("/lol-champion-mastery/v1/{summoner_id}/champion-mastery");
    let mastery_old = format!("/lol-collections/v1/inventories/{summoner_id}/champion-mastery");
    let ranked_path = format!("/lol-ranked/v1/ranked-stats/{puuid}");

    // Mastery: the new endpoint first, the old one as fallback (as in fetch_profile).
    let mastery_fut = async {
        match lcu_get(&lcu, &mastery_new).await {
            Some(v) if v.is_array() => Some(v),
            _ => lcu_get(&lcu, &mastery_old).await,
        }
    };
    let ranked_fut = lcu_get(&lcu, &ranked_path);
    // Same 100-game profile window as the own profile. The helper merges the 20-game
    // pages, and missing pages yield fewer games.
    let matches_fut = fetch_matches_window(&lcu, &puuid, 100);
    let (ranked, mastery, matches) =
        futures_util::future::join3(ranked_fut, mastery_fut, matches_fut).await;

    build_foreign_profile(
        &summoner,
        ranked.as_ref(),
        mastery.as_ref(),
        matches.as_ref(),
        &puuid,
    )
}

/// Command: fetch another summoner's profile by puuid. A thin wrapper around
/// `fetch_foreign_profile`. Null means the client is disconnected or the summoner was not
/// found. The command binding camelCases the arguments, so the frontend calls
/// invoke("get_profile_for", { puuid }).
pub async fn get_profile_for(backend: &Backend<'_>, puuid: String) -> Option<Value> {
    match fetch_foreign_profile(backend.state, puuid).await {
        Value::Null => None,
        val => Some(val),
    }
}

/// Wait before the next lockfile check when no League client is running. It grows with
/// idle time, from 5 s up to a 30 s cap. With the app in the tray and League closed, this
/// stops it from probing 36 paths (LOCKFILE_DRIVES × LOCKFILE_SUBDIRS) every 5 seconds
/// for hours. The caller resets the streak once a lockfile is found, so the next
/// disappearance starts again at 5 s and a client restart is still noticed quickly.
pub(crate) fn lcu_idle_backoff(idle_streak: u32) -> Duration {
    // Cap the streak first, then multiply. With a large streak, `5 * (1 + streak / 3)`
    // would overflow u32 before the outer `.min(30)` applies. In release that wraps
    // silently to a far too short pause. In debug it panics with "attempt to multiply
    // with overflow". The streak cap of 60 matches the 30 s target cap exactly.
    let streak = idle_streak.min(60);
    let secs = (5 * (1 + streak / 3)).min(30);
    Duration::from_secs(secs as u64)
}

/// Syncs the match history in the background and reports the result to the frontend.
/// Event "match-history", with the same payload as `match_history::sync`.
///
/// The delay is required. When the phase switches to `EndOfGame`, the match may not yet
/// be in the LCU match history. An immediate fetch would then return the list from
/// BEFORE the game. The sync therefore retries at increasing delays and stops once an
/// attempt brings something new. If no attempt adds anything (custom game, ARAM remake,
/// aborted match), it stops without inventing data.
pub(crate) fn spawn_history_sync(app: &Handle) {
    let app = app.clone();
    app.runtime().spawn(async move {
        for delay in [5u64, 15, 30] {
            tokio::time::sleep(Duration::from_secs(delay)).await;
            let storage = app.backend().storage;
            let app_state = app.backend().state;
            match crate::match_history::sync(storage, &WatcherLcu(app_state)).await {
                Ok(res) => {
                    let synced = res["synced"].as_i64().unwrap_or(0);
                    if synced > 0 {
                        let _ = app
                            .backend()
                            .events
                            .publish_sync(EventName::MatchHistory, res);
                        return;
                    }
                }
                Err(error) => {
                    let _ = app
                        .backend()
                        .events
                        .publish_sync(EventName::MatchHistory, json!({ "error": error }));
                    return;
                }
            }
        }
    });
}

/// Wait before the next live client poll while no game is running. It grows with the
/// number of consecutive failures, from 1 s up to a 5 s cap. Without that, the poll would
/// hit the dead endpoint every second forever (port 2999 exists only during a running
/// match). While a game runs, the usual 1-second interval stays in place and the live
/// data is unaffected.
pub(crate) fn live_poll_backoff(idle_streak: u32) -> Duration {
    // Cap the streak first (see lcu_idle_backoff). `1 + streak / 3` alone cannot overflow,
    // but without a cap it grows without bound and the first pause after a streak reset
    // becomes hard to predict.
    let streak = idle_streak.min(15);
    let secs = (1 + streak / 3).min(5);
    Duration::from_secs(secs as u64)
}

fn validate_rune_import(
    name: &str,
    primary_style: i64,
    sub_style: i64,
    perks: &[i64],
) -> Result<(), String> {
    if !name.starts_with("Companion:") || name.len() > 128 {
        return Err("Ungueltiger Companion-Runenseitenname".into());
    }
    if primary_style <= 0 || sub_style <= 0 || primary_style == sub_style {
        return Err("Ungueltige Runenstile".into());
    }
    if perks.len() != 9 || perks.iter().any(|perk| *perk <= 0) {
        return Err("Eine vollstaendige Runenseite mit 9 Perks wird erwartet".into());
    }
    Ok(())
}

fn companion_page_ids(pages: &Value) -> Result<Vec<i64>, String> {
    let pages = pages
        .as_array()
        .ok_or("LCU lieferte keine gueltige Runenseitenliste")?;
    Ok(pages
        .iter()
        .filter(|page| {
            page["name"]
                .as_str()
                .is_some_and(|name| name.starts_with("Companion:"))
        })
        .filter_map(|page| page["id"].as_i64())
        .collect())
}

fn replacement_page_id(
    pages: &Value,
    previous_ids: &[i64],
    name: &str,
    primary_style: i64,
    sub_style: i64,
    perks: &[i64],
) -> Option<i64> {
    pages.as_array()?.iter().find_map(|page| {
        let id = page["id"].as_i64()?;
        let selected = page["selectedPerkIds"].as_array()?;
        let selected: Vec<i64> = selected.iter().filter_map(Value::as_i64).collect();
        (!previous_ids.contains(&id)
            && page["name"].as_str() == Some(name)
            && page["primaryStyleId"].as_i64() == Some(primary_style)
            && page["subStyleId"].as_i64() == Some(sub_style)
            && selected == perks)
            .then_some(id)
    })
}

async fn import_runes_with(
    api: &impl LcuWriteApi,
    name: &str,
    primary_style: i64,
    sub_style: i64,
    perks: &[i64],
) -> Result<(), String> {
    validate_rune_import(name, primary_style, sub_style, perks)?;
    let old_pages = api
        .get("/lol-perks/v1/pages")
        .await?
        .ok_or("Leere Runenseitenantwort")?;
    let old_ids = companion_page_ids(&old_pages)?;

    // Create the replacement first. Until a second GET confirms it, every existing
    // Companion page stays untouched.
    let body = serde_json::json!({
        "name": name,
        "primaryStyleId": primary_style,
        "subStyleId": sub_style,
        "selectedPerkIds": perks,
        "current": true
    });
    api.post("/lol-perks/v1/pages", &body).await?;

    let verified_pages = api
        .get("/lol-perks/v1/pages")
        .await?
        .ok_or("Leere Runenseitenantwort nach dem Anlegen")?;
    let replacement_id = replacement_page_id(
        &verified_pages,
        &old_ids,
        name,
        primary_style,
        sub_style,
        perks,
    )
    .ok_or("Neue Runenseite konnte nicht verifiziert werden")?;

    for id in old_ids.into_iter().filter(|id| *id != replacement_id) {
        api.delete(&format!("/lol-perks/v1/pages/{id}")).await?;
    }
    Ok(())
}

async fn import_spells_with(
    api: &impl LcuWriteApi,
    spell1: i64,
    spell2: i64,
) -> Result<(), String> {
    if spell1 <= 0 || spell2 <= 0 || spell1 == spell2 {
        return Err("Zwei unterschiedliche gueltige Beschwoererzauber werden erwartet".into());
    }
    let body = serde_json::json!({
        "spell1Id": spell1,
        "spell2Id": spell2
    });
    api.patch("/lol-champ-select/v1/session/my-selection", &body)
        .await?;
    Ok(())
}

pub async fn import_runes(
    backend: &Backend<'_>,
    name: String,
    primary_style: i64,
    sub_style: i64,
    perks: Vec<i64>,
) -> Result<(), String> {
    let lcu = {
        let state = backend.state;
        let guard = state.current_lcu.lock_recover();
        guard.clone()
    };
    let lcu = lcu.ok_or("LCU nicht verbunden")?;

    import_runes_with(
        &HttpLcuWriteApi { lcu: &lcu },
        &name,
        primary_style,
        sub_style,
        &perks,
    )
    .await
}

pub async fn import_spells(backend: &Backend<'_>, spell1: i64, spell2: i64) -> Result<(), String> {
    let lcu = {
        let state = backend.state;
        let guard = state.current_lcu.lock_recover();
        guard.clone()
    };
    let lcu = lcu.ok_or("LCU nicht verbunden")?;

    import_spells_with(&HttpLcuWriteApi { lcu: &lcu }, spell1, spell2).await
}

/// Season constants: patch 16.x is season 2026. The LCU's `prevSeasonEnd*` fields
/// refer to the end of the previous season (2025). Update these at each season
/// change. The LCU provides no multi-season history, so this is the most that is
/// available without a Riot Web API key. OP.GG uses its own databases for that.
const CURRENT_SEASON: &str = "2026";
const PREVIOUS_SEASON: &str = "2025";

/// Splits a ranked-stats response into season ranks per queue: the current rank and
/// the previous-season end. Unranked queues and entries without a tier are dropped.
/// Nothing is invented.
fn parse_season_ranks(ranked: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(queues) = ranked["queues"].as_array() else {
        return out;
    };
    for queue in queues {
        let key = match queue["queueType"].as_str() {
            Some("RANKED_SOLO_5x5") => "solo",
            Some("RANKED_FLEX_SR") => "flex",
            _ => continue,
        };
        let tier = queue["tier"].as_str().unwrap_or("");
        if !tier.is_empty() && tier != "NONE" && tier != "UNRANKED" {
            let mut e = serde_json::Map::new();
            e.insert("queue".into(), json!(key));
            e.insert("season".into(), json!(CURRENT_SEASON));
            e.insert("tier".into(), json!(tier));
            if let Some(d) = queue["division"]
                .as_str()
                .filter(|x| !x.is_empty() && *x != "NA")
            {
                e.insert("division".into(), json!(d));
            }
            if let Some(w) = queue["wins"].as_i64() {
                e.insert("wins".into(), json!(w));
            }
            if let Some(l) = queue["losses"].as_i64() {
                e.insert("losses".into(), json!(l));
            }
            e.insert("current".into(), json!(true));
            out.push(Value::Object(e));
        }
        if let Some(pt) = queue["previousSeasonEndTier"]
            .as_str()
            .filter(|x| !x.is_empty() && *x != "NONE" && *x != "UNRANKED")
        {
            let mut e = serde_json::Map::new();
            e.insert("queue".into(), json!(key));
            e.insert("season".into(), json!(PREVIOUS_SEASON));
            e.insert("tier".into(), json!(pt));
            if let Some(pd) = queue["previousSeasonEndDivision"]
                .as_str()
                .filter(|x| !x.is_empty() && *x != "NA")
            {
                e.insert("division".into(), json!(pd));
            }
            e.insert("current".into(), json!(false));
            out.push(Value::Object(e));
        }
    }
    out
}

/// Riot ID (gameName, tagLine) from a summoner response. Both parts must be present,
/// otherwise there is no archive lookup. Nothing is guessed.
fn riot_id_of(summoner: Option<&Value>) -> Option<(String, String)> {
    let s = summoner?;
    let game = s["gameName"].as_str().filter(|g| !g.is_empty())?;
    let tag = s["tagLine"].as_str().filter(|t| !t.is_empty())?;
    Some((game.to_string(), tag.to_string()))
}

/// Calendar year (UTC) of a Unix timestamp in seconds, without a chrono dependency.
/// Seasons follow calendar years and start in January. The day count since the epoch
/// is split using Howard Hinnant's `civil_from_days` algorithm.
fn unix_year(ts: i64) -> i64 {
    let days = ts.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11], March-based
                                  // mp >= 10 is January or February, which belong to the following year.
    y + i64::from(mp >= 10)
}

/// Older season end ranks from the local rank snapshot history (`rank_history`,
/// migration v6). The LCU provides only the current rank and the previous-season end.
/// Earlier years are known only from this local history. Without a Riot Web API key,
/// that is the most available. OP.GG uses its own databases for that. Per queue and
/// calendar year, the LATEST placed snapshot is the season's end rank. Everything from
/// the previous season onward comes from the LCU response. Expects entries sorted
/// ascending by `capturedAt`.
fn older_season_ends_from_history(entries: &[Value]) -> Vec<Value> {
    let prev_year: i64 = PREVIOUS_SEASON.parse().unwrap_or(i64::MAX);
    // Maps (queue, year) to the latest entry. Ascending order means insert
    // overwrites with the newer snapshot.
    let mut latest: std::collections::HashMap<(String, i64), &Value> =
        std::collections::HashMap::new();
    for e in entries {
        let Some(ts) = e["capturedAt"].as_i64() else {
            continue;
        };
        let year = unix_year(ts);
        if year >= prev_year {
            continue;
        }
        let tier = e["tier"].as_str().unwrap_or("");
        if tier.is_empty() || tier == "NONE" || tier == "UNRANKED" {
            continue;
        }
        let Some(queue) = e["queue"].as_str().filter(|q| *q == "solo" || *q == "flex") else {
            continue;
        };
        latest.insert((queue.to_string(), year), e);
    }
    let mut out: Vec<Value> = latest
        .into_iter()
        .map(|((queue, year), e)| {
            let mut m = serde_json::Map::new();
            m.insert("queue".into(), json!(queue));
            m.insert("season".into(), json!(year.to_string()));
            m.insert("tier".into(), json!(e["tier"]));
            if let Some(d) = e["division"]
                .as_str()
                .filter(|x| !x.is_empty() && *x != "NA")
            {
                m.insert("division".into(), json!(d));
            }
            if let Some(w) = e["wins"].as_i64() {
                m.insert("wins".into(), json!(w));
            }
            if let Some(l) = e["losses"].as_i64() {
                m.insert("losses".into(), json!(l));
            }
            m.insert("current".into(), json!(false));
            Value::Object(m)
        })
        .collect();
    // Seasons in descending order (2024 before 2023), matching the LCU order of
    // "current first". The frontend reverses this for chronological display.
    out.sort_by(|a, b| {
        let sa = a["season"]
            .as_str()
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let sb = b["season"]
            .as_str()
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        sb.cmp(&sa).then_with(|| {
            a["queue"]
                .as_str()
                .unwrap_or("")
                .cmp(b["queue"].as_str().unwrap_or(""))
        })
    });
    out
}

/// Season ranks for the profile: solo and flex, the current rank, the previous-season
/// end, and every earlier season placement. Sources are the public archive (op.gg,
/// keyless) and, where that is silent, the local snapshot history. `puuid = None`
/// means the player's own account (current-ranked-stats). Otherwise it uses
/// ranked-stats/{puuid}. Always returns an array. An empty array means no ranked data
/// is known, and the frontend hides the row.
pub async fn get_season_ranks(backend: &Backend<'_>, puuid: Option<String>) -> Value {
    let lcu = {
        let state = backend.state;
        let guard = state.current_lcu.lock_recover();
        guard.clone()
    };
    let Some(lcu) = lcu else {
        return json!([]);
    };
    // The history lookup needs the puuid for the player's own account too. The
    // current-ranked-stats response does not include it, so read the current summoner
    // once (best effort). If that fails, only the LCU ranks remain, with no older seasons.
    // The public archive needs the Riot ID (name#tag). The summoner endpoints return it
    // together with the puuid.
    let (path, history_puuid, riot_id) = match puuid.as_deref().filter(|p| !p.is_empty()) {
        Some(p) => {
            let summoner = lcu_get(
                &lcu,
                &format!("/lol-summoner/v2/summoners/puuid/{}", url_encode(p)),
            )
            .await;
            (
                format!("/lol-ranked/v1/ranked-stats/{}", url_encode(p)),
                p.to_string(),
                riot_id_of(summoner.as_ref()),
            )
        }
        None => {
            let own = lcu_get(&lcu, "/lol-summoner/v1/current-summoner").await;
            (
                "/lol-ranked/v1/current-ranked-stats".to_string(),
                own.as_ref()
                    .and_then(|s| s["puuid"].as_str().map(str::to_string))
                    .unwrap_or_default(),
                riot_id_of(own.as_ref()),
            )
        }
    };
    let mut out = match lcu_get(&lcu, &path).await {
        Some(ranked) => parse_season_ranks(&ranked),
        None => Vec::new(),
    };
    // Public archive: every finished solo/duo season, including splits. The region comes
    // from the client (region-locale), never from the data setting.
    let mut archived_seasons: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Some((game, tag)) = riot_id {
        let region = lcu_get(&lcu, "/riotclient/region-locale")
            .await
            .and_then(|v| v["region"].as_str().map(str::to_string))
            .unwrap_or_default();
        let entries = crate::season_archive::fetch(&region, &game, &tag).await;
        for row in crate::season_archive::to_rows(&entries) {
            let season = row["season"].as_str().unwrap_or("").to_string();
            if season.as_str() >= CURRENT_SEASON {
                continue;
            }
            // The LCU is authoritative for the previous season's end rank. The archive
            // only adds the splits there.
            if season == PREVIOUS_SEASON
                && row.get("split").is_none()
                && out
                    .iter()
                    .any(|e| e["season"] == PREVIOUS_SEASON && e["queue"] == "solo")
            {
                continue;
            }
            archived_seasons.insert(season);
            out.push(row);
        }
    }
    // Read the snapshots and append the older seasons. Only the player's own profile
    // writes to rank_history (record_rank_snapshots), so the query stays empty for other
    // players, as intended.
    if !history_puuid.is_empty() {
        let entries: Vec<Value> = backend
            .storage
            .with_connection(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT queue, tier, division, wins, losses, captured_at
                           FROM rank_history
                          WHERE puuid = ?1 AND queue IN ('solo', 'flex')
                          ORDER BY captured_at ASC, id ASC",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![history_puuid], |r| {
                        Ok(json!({
                            "queue": r.get::<_, String>("queue")?,
                            "tier": r.get::<_, Option<String>>("tier")?,
                            "division": r.get::<_, Option<String>>("division")?,
                            "wins": r.get::<_, Option<i64>>("wins")?,
                            "losses": r.get::<_, Option<i64>>("losses")?,
                            "capturedAt": r.get::<_, i64>("captured_at")?,
                        }))
                    })
                    .map_err(|e| e.to_string())?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())
            })
            .unwrap_or_default();
        // Local snapshots only for seasons the archive does not cover. Flex is always
        // local, because the archive lists only solo and duo.
        out.extend(
            older_season_ends_from_history(&entries)
                .into_iter()
                .filter(|e| {
                    e["queue"] != "solo"
                        || !archived_seasons.contains(e["season"].as_str().unwrap_or(""))
                }),
        );
    }
    Value::Array(out)
}

/// One CDragon metadata document, cached for the life of the app. Shared behind an
/// `Arc`: the documents run to megabytes, and the callers only read them.
type MetaCache = Mutex<Option<Arc<Value>>>;

/// CDragon skin metadata (skinId → name and rarity). This is a roughly 2 MB fetch,
/// cached in a module static for the life of the app. On failure it returns None, and
/// the collection still shows splashes, but without rarity or name.
async fn skin_meta() -> Option<Arc<Value>> {
    static CACHE: MetaCache = Mutex::new(None);
    cdragon_meta(
        &CACHE,
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/skins.json",
        Value::is_object,
    )
    .await
}

/// Caches one CDragon metadata fetch for the life of the app. `expected` decides which
/// JSON shape counts as a usable document (object for skins, array for the rest).
/// Locks are held only for cache access, never across an await.
async fn cdragon_meta(
    cache: &'static MetaCache,
    url: &str,
    expected: fn(&Value) -> bool,
) -> Option<Arc<Value>> {
    if let Some(v) = cache.lock_recover().clone() {
        return Some(v);
    }
    let fetched = crate::recommendations::http()
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Value>()
        .await
        .ok()?;
    if !expected(&fetched) {
        return None;
    }
    let fetched = Arc::new(fetched);
    *cache.lock_recover() = Some(Arc::clone(&fetched));
    Some(fetched)
}

/// Ward skin metadata (id → name, event, image path). Array form, about 100 KB.
async fn ward_meta() -> Option<Arc<Value>> {
    static CACHE: MetaCache = Mutex::new(None);
    cdragon_meta(
        &CACHE,
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/ward-skins.json",
        Value::is_array,
    )
    .await
}

/// Profile icon metadata (id → image path). Array form, about 500 KB. The source has NO
/// titles, only id and iconPath. Names would come from the LCU store catalog, and they
/// are deliberately not invented (§9). The iconPath keeps the image references valid, because
/// Data Dragon often gets new icons only some patches later.
async fn icon_meta() -> Option<Arc<Value>> {
    static CACHE: MetaCache = Mutex::new(None);
    cdragon_meta(
        &CACHE,
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons.json",
        Value::is_array,
    )
    .await
}

/// Emote metadata (id → name, image path). Array form, about 600 KB.
async fn emote_meta() -> Option<Arc<Value>> {
    static CACHE: MetaCache = Mutex::new(None);
    cdragon_meta(
        &CACHE,
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/summoner-emotes.json",
        Value::is_array,
    )
    .await
}

/// Maps a CDragon asset path ("/lol-game-data/assets/…") to the raw CDN URL. The raw host
/// is allowed in the app CSP (img-src), and the file tree is lowercase.
fn cdragon_asset_url(path: &str) -> Option<String> {
    const PREFIX: &str = "/lol-game-data/assets/";
    let rest = if path.len() >= PREFIX.len() && path[..PREFIX.len()].eq_ignore_ascii_case(PREFIX) {
        &path[PREFIX.len()..]
    } else {
        return None;
    };
    if rest.is_empty() {
        return None;
    }
    Some(format!(
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/{}",
        rest.to_ascii_lowercase()
    ))
}

/// Enriches an ID inventory with CDragon metadata. Each entry becomes `{ id, name?,
/// group?, img? }`. Without metadata (offline), each entry stays `{ id }`, and the
/// frontend shows monogram cards instead of invented names.
fn enrich_inventory_ids(
    ids: &[i64],
    meta: Option<&Value>,
    img_key: &str,
    group_key: Option<&str>,
) -> Vec<Value> {
    let by_id: std::collections::HashMap<i64, &Value> = meta
        .and_then(|m| m.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|e| e["id"].as_i64().map(|id| (id, e)))
                .collect()
        })
        .unwrap_or_default();
    ids.iter()
        .map(|id| {
            let mut e = serde_json::Map::new();
            e.insert("id".into(), json!(id));
            if let Some(m) = by_id.get(id) {
                if let Some(name) = m["name"].as_str().filter(|n| !n.is_empty()) {
                    e.insert("name".into(), json!(name));
                }
                if let Some(gk) = group_key {
                    if let Some(g) = m[gk].as_str().filter(|g| !g.is_empty()) {
                        e.insert("group".into(), json!(g));
                    }
                }
                if let Some(img) = m[img_key].as_str().and_then(cdragon_asset_url) {
                    e.insert("img".into(), json!(img));
                }
            }
            Value::Object(e)
        })
        .collect()
}

/// Full catalog from the CDragon skin cache: every non-base skin with its real rarity
/// and measured chroma count. This backs "show all skins". No values are guessed. Only
/// what the metadata provides is used.
fn catalog_from_meta(meta: &Value) -> Vec<Value> {
    let Some(map) = meta.as_object() else {
        return Vec::new();
    };
    let mut out: Vec<Value> = Vec::new();
    for (key, m) in map {
        let Ok(skin_id) = key.parse::<i64>() else {
            continue;
        };
        if m["isBase"].as_bool().unwrap_or(false) {
            continue;
        }
        let mut e = serde_json::Map::new();
        e.insert("skinId".into(), json!(skin_id));
        e.insert("championId".into(), json!(skin_id / 1000));
        e.insert("num".into(), json!(skin_id % 1000));
        if let Some(name) = m["name"].as_str().filter(|n| !n.is_empty()) {
            e.insert("name".into(), json!(name));
        }
        e.insert("rarity".into(), json!(rarity_class(m["rarity"].as_str())));
        if let Some(n) = m["chromas"].as_array().map(|a| a.len()).filter(|n| *n > 0) {
            e.insert("chromas".into(), json!(n));
        }
        out.push(Value::Object(e));
    }
    // Deterministic order: champion, then skin number. The map is sorted by string
    // keys, which would put "10001" before "1001".
    out.sort_by_key(|e| {
        (
            e["championId"].as_i64().unwrap_or(0),
            e["num"].as_i64().unwrap_or(0),
        )
    });
    out
}

/// Maps a CDragon rarity token ("kEpic") to the collection's CSS class.
fn rarity_class(token: Option<&str>) -> &'static str {
    match token.unwrap_or("") {
        "kLegendary" => "legendary",
        "kUltimate" => "ultimate",
        "kMythic" | "kExalted" | "kTranscendent" => "mythic",
        "kEpic" => "epic",
        _ => "rare",
    }
}

/// Splits a skin inventory response. It covers every response shape used by the
/// endpoints in the fallback chain: a flat array of bare skin IDs (`lol-collections`),
/// object arrays with `id` or `itemId` (v2 inventory, `lol-champions`), an
/// `{"items":[…]}` wrapper (v2 inventory), and per-champion nested `skins` arrays (for
/// example `owned-champions-minimal`). An entry with `ownership.owned == false` (or
/// `owned == false`) is dropped. With no ownership indicator, the entry counts as owned,
/// because the endpoint is an inventory, not a catalog. Duplicate skin IDs are removed.
/// Base skins (num 0, the default look) are never included.
fn parse_collection_skins(inv: &Value, meta: &Value) -> Vec<Value> {
    let items: &[Value] = match inv.as_array() {
        Some(a) => a,
        None => match inv.get("items").and_then(Value::as_array) {
            Some(a) => a,
            None => return Vec::new(),
        },
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in items {
        collect_skin_entries(item, meta, &mut seen, &mut out);
    }
    out
}

/// Collects one inventory entry: a bare ID, an object with `id` or `itemId`, or a
/// champion object with a nested `skins` array. Only one level of nesting is handled,
/// because no endpoint nests deeper.
fn collect_skin_entries(
    item: &Value,
    meta: &Value,
    seen: &mut std::collections::HashSet<i64>,
    out: &mut Vec<Value>,
) {
    if let Some(skins) = item.get("skins").and_then(Value::as_array) {
        for s in skins {
            collect_skin_entries(s, meta, seen, out);
        }
        return;
    }
    let (skin_id, owned) = match item.as_i64() {
        // Flat int list (lol-collections). Inventory means owned.
        Some(id) => (id, true),
        None => {
            let Some(skin_id) = item["itemId"].as_i64().or_else(|| item["id"].as_i64()) else {
                return;
            };
            let owned = match item["ownership"]["owned"].as_bool() {
                Some(b) => b,
                None => item["owned"].as_bool().unwrap_or(true),
            };
            (skin_id, owned)
        }
    };
    // num 0 is the champion's base look. It is not an owned skin.
    if !owned || skin_id % 1000 == 0 || !seen.insert(skin_id) {
        return;
    }
    let mut e = serde_json::Map::new();
    e.insert("skinId".into(), json!(skin_id));
    // Skin IDs are championId * 1000 plus a sequence number (Data Dragon convention).
    e.insert("championId".into(), json!(skin_id / 1000));
    e.insert("num".into(), json!(skin_id % 1000));
    if let Some(m) = meta.get(skin_id.to_string()) {
        if let Some(name) = m["name"].as_str().filter(|n| !n.is_empty()) {
            e.insert("name".into(), json!(name));
        }
        e.insert("rarity".into(), json!(rarity_class(m["rarity"].as_str())));
        // The chroma count is measured from the CDragon chromas list. Without the list,
        // the field is omitted, and the frontend shows no badge.
        if let Some(n) = m["chromas"].as_array().map(|a| a.len()).filter(|n| *n > 0) {
            e.insert("chromas".into(), json!(n));
        }
    }
    out.push(Value::Object(e));
}

/// Splits the three small inventories. The root is an array of objects or bare IDs
/// (`lol-collections` returns flat int lists), or it sits under a single object key
/// (for example `{ items: […] }` in the v2 inventories). For each entry, the first
/// integer field among `id`, `itemId` and `profileIconId` is used. An explicit
/// `owned: false`, directly or under `ownership`, drops the entry. With no indicator,
/// the entry counts as owned, because an inventory is not a catalog.
fn parse_id_inventory(inv: &Value) -> Vec<i64> {
    let empty: Vec<Value> = Vec::new();
    let items = inv
        .as_array()
        .cloned()
        .unwrap_or_else(|| match inv.as_object() {
            // Object with exactly one array key (for example { icons: [...] })
            Some(map) if map.len() == 1 => map
                .values()
                .find(|v| v.is_array())
                .and_then(|v| v.as_array().cloned())
                .unwrap_or(empty),
            _ => Vec::new(),
        });
    items
        .iter()
        .filter_map(|item| {
            let id = item
                .as_i64()
                .or_else(|| item["id"].as_i64())
                .or_else(|| item["itemId"].as_i64())
                .or_else(|| item["profileIconId"].as_i64())?;
            let owned = item["ownership"]["owned"].as_bool().unwrap_or(true)
                && item["owned"].as_bool().unwrap_or(true);
            owned.then_some(id)
        })
        .collect()
}

/// Tries the inventory endpoints of one category in order. The first one with a
/// non-empty result wins. A 404, an empty response or an invalid shape moves on to the
/// next. The v2 inventory endpoint is authoritative but returns empty or 404 on some
/// client revisions. The older collections and champions endpoints still know the
/// answer then, which is why an empty v2 result must not end the chain.
async fn first_skins_inventory(
    lcu: &Lcu,
    paths: &[String],
    meta: &Value,
) -> Option<(Vec<Value>, usize)> {
    for path in paths {
        if let Some(v) = lcu_get(lcu, path).await {
            let list = parse_collection_skins(&v, meta);
            if !list.is_empty() {
                let total = meta.as_object().map(|m| m.len()).unwrap_or(0);
                return Some((list, total));
            }
        }
    }
    None
}

/// Same pattern for the ID inventories (icons, wards, emotes).
async fn first_id_inventory(lcu: &Lcu, paths: &[String]) -> Option<Vec<i64>> {
    for path in paths {
        if let Some(v) = lcu_get(lcu, path).await {
            let ids = parse_id_inventory(&v);
            if !ids.is_empty() {
                return Some(ids);
            }
        }
    }
    None
}

/// The account's collection: skins, icons, ward skins and emotes from the LCU
/// inventories. Each section is best effort. If one is missing, its key is omitted, and
/// the frontend hides that category. Each category has a fallback chain: the v2
/// inventories first, then the collections, champions and minimal endpoints. The
/// primary endpoint returns empty or 404 on some client revisions. Skin names and
/// rarity come from the CDragon cache. The frontend resolves the images itself (Data
/// Dragon splash and icons). Ward emblems load through [`get_collection_asset`] as data
/// URIs, because the CSP does not allow the CDragon CDN host directly.
pub async fn get_collection(
    backend: &Backend<'_>,
    puuid: Option<String>,
    catalog: Option<bool>,
) -> Value {
    let lcu = {
        let state = backend.state;
        let guard = state.current_lcu.lock_recover();
        guard.clone()
    };
    let Some(lcu) = lcu else {
        return json!({});
    };

    // Identity first. The inventories depend on the summonerId, and emotes depend on the account.
    let summoner = match puuid.as_deref().filter(|p| !p.is_empty()) {
        Some(p) => {
            let path = format!("/lol-summoner/v2/summoners/puuid/{}", url_encode(p));
            lcu_get(&lcu, &path).await
        }
        None => lcu_get(&lcu, "/lol-summoner/v1/current-summoner").await,
    };
    let Some(summoner) = summoner else {
        return json!({});
    };
    let sid = summoner["summonerId"].as_i64().unwrap_or(0);
    if sid == 0 {
        return json!({});
    }

    // Fallback chains per category, from primary to older. owned-champions-minimal nests
    // the skins under each champion. parse_collection_skins handles both shapes.
    let skins_paths = [
        "/lol-inventory/v2/inventory/CHAMPION_SKIN".to_string(),
        format!("/lol-collections/v1/inventories/{sid}/skins"),
        format!("/lol-champions/v1/inventories/{sid}/skins"),
        "/lol-champions/v1/owned-champions-minimal".to_string(),
    ];
    let icons_paths = [
        "/lol-inventory/v2/inventory/SUMMONER_ICON".to_string(),
        format!("/lol-collections/v1/inventories/{sid}/profile-icons"),
        format!("/lol-regalia/v1/players/{sid}/profileicons"),
    ];
    let wards_paths = [
        "/lol-inventory/v2/inventory/WARD_SKIN".to_string(),
        format!("/lol-collections/v1/inventories/{sid}/ward-skins"),
    ];
    let emotes_paths = [
        "/lol-inventory/v2/inventory/EMOTE".to_string(),
        "/lol-emotes/v1/inventory/emotes".to_string(),
    ];

    // The skin metadata depends on the skin chain itself. It is packed into the same
    // future so that all four chains run in parallel.
    let skins_fut = async {
        let meta = skin_meta()
            .await
            .unwrap_or_else(|| Arc::new(Value::Object(serde_json::Map::new())));
        let inventory = first_skins_inventory(&lcu, &skins_paths, &meta).await;
        (inventory, meta)
    };
    let ((skins, skin_meta_value), icons, wards, emotes) = futures_util::future::join4(
        skins_fut,
        first_id_inventory(&lcu, &icons_paths),
        first_id_inventory(&lcu, &wards_paths),
        first_id_inventory(&lcu, &emotes_paths),
    )
    .await;
    // Fetch ward, emote and icon metadata (names, events, images) in parallel. Each is
    // best effort. Without them the entries stay as bare IDs, and nothing is invented.
    let (wmeta, emeta, imeta) =
        futures_util::future::join3(ward_meta(), emote_meta(), icon_meta()).await;

    let mut out = serde_json::Map::new();
    if let Some((list, total)) = skins {
        if !list.is_empty() {
            out.insert("totalSkins".into(), json!(total));
            out.insert("skins".into(), Value::Array(list));
        }
    }
    // "Show all skins": the full catalog comes from the CDragon cache that is already
    // loaded. It is built only on explicit request, because of the payload size.
    if catalog.unwrap_or(false) {
        let cat = catalog_from_meta(&skin_meta_value);
        if !cat.is_empty() {
            out.insert("catalog".into(), Value::Array(cat));
        }
    }
    if let Some(icons) = &icons {
        let list = enrich_inventory_ids(icons, imeta.as_deref(), "iconPath", None);
        if !list.is_empty() {
            out.insert("icons".into(), Value::Array(list));
        }
    }
    if let Some(wards) = &wards {
        let list = enrich_inventory_ids(
            wards,
            wmeta.as_deref(),
            "wardImagePath",
            Some("description"),
        );
        if !list.is_empty() {
            out.insert("wards".into(), Value::Array(list));
        }
    }
    if let Some(emotes) = &emotes {
        let list = enrich_inventory_ids(emotes, emeta.as_deref(), "inventoryIcon", None);
        if !list.is_empty() {
            out.insert("emotes".into(), Value::Array(list));
        }
    }
    Value::Object(out)
}

/// Upper bound for one collection asset body (5 MiB).
const MAX_ASSET_BYTES: u64 = 5 * 1024 * 1024;

/// Whether a request or redirect hop may go to this URL at all: HTTPS to the
/// CommunityDragon CDN on its standard port, without embedded credentials.
/// Every hop is checked before it is followed, so no request is ever sent to
/// another host.
fn collection_asset_url_allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("cdn.communitydragon.org")
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
}

/// The redirect policy's decision for one hop: follow it only while the
/// chain stays below the hop limit and on the allowed CDN. `previous_hops`
/// is the number of URLs already visited, exactly as the policy closure
/// reads it from `attempt.previous().len()`.
fn collection_asset_redirect_followed(previous_hops: usize, url: &reqwest::Url) -> bool {
    previous_hops < 10 && collection_asset_url_allowed(url)
}

/// Appends one chunk to the asset body, rejecting as soon as the accumulated
/// body passes the limit. This bounds the body even without a Content-Length
/// header; the chunk that crosses the limit is not appended.
fn extend_asset_body(body: &mut Vec<u8>, chunk: &[u8], max_bytes: u64) -> Result<(), String> {
    if (body.len() as u64).saturating_add(chunk.len() as u64) > max_bytes {
        return Err("Asset ist zu groß".into());
    }
    body.extend_from_slice(chunk);
    Ok(())
}

/// Client for collection assets. Redirects are followed only hop by hop after
/// [`collection_asset_url_allowed`] accepts the target; any other hop stops the
/// chain here instead of being requested (reqwest then returns the redirect
/// response, which the caller maps to the redirect error).
fn collection_asset_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| {
        crate::http::external_with_redirect(
            Duration::from_secs(12),
            reqwest::redirect::Policy::custom(|attempt| {
                if collection_asset_redirect_followed(attempt.previous().len(), attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }),
        )
        .expect("reqwest client")
    });
    &CLIENT
}

/// Loads a collection image as a data URI. It is strictly limited to the CDragon CDN
/// (SSRF protection). The host is not allowed in the app CSP for img, so ward emblems
/// go through the backend. Any other URL fails with an error and makes no request.
pub async fn get_collection_asset(backend: &Backend<'_>, url: String) -> Result<String, String> {
    let parsed = reqwest::Url::parse(&url).map_err(|_| "Asset-URL ungültig".to_string())?;
    if !collection_asset_url_allowed(&parsed) {
        return Err("Asset-URL nicht erlaubt".into());
    }
    // The backend argument is unused. It stays in the signature to match the
    // command lifecycle (and leaves room for caching through the state later).
    let _ = &backend;
    // Images are already compressed. Without transport compression, the Content-Length
    // limit can still be checked before the download. The body itself is read in
    // chunks below, so the limit also holds without a Content-Length header.
    let resp = collection_asset_client()
        .get(parsed)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    // A redirect response here means the policy stopped the chain: a hop to a
    // disallowed target (or too many hops). That target was never requested.
    if resp.status().is_redirection() {
        return Err("Asset-Weiterleitung nicht erlaubt".into());
    }
    let mut resp = resp.error_for_status().map_err(|e| e.to_string())?;
    if !collection_asset_url_allowed(resp.url()) {
        return Err("Asset-Weiterleitung nicht erlaubt".into());
    }
    if resp
        .content_length()
        .is_some_and(|size| size > MAX_ASSET_BYTES)
    {
        return Err("Asset ist zu groß".into());
    }
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        mime.as_str(),
        "image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/avif"
    ) {
        return Err("Asset-Antwort ist kein erlaubtes Bildformat".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        extend_asset_body(&mut bytes, &chunk, MAX_ASSET_BYTES)?;
    }
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

/// Starts the watcher: loads Data Dragon metadata, polls the live client and keeps the
/// LCU connection alive for its whole life. Runs until the process exits.
pub async fn run(app: Handle, champs: ChampMap) {
    let loader = app.clone();
    app.runtime()
        .spawn(async move { crate::data_dragon::load(&loader.backend()).await });
    app.runtime().spawn(poll_live_client(app.clone()));
    lcu_lifecycle(app, champs).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn season_ranks_current_and_previous() {
        let ranked = json!({
            "queues": [
                { "queueType": "RANKED_SOLO_5x5", "tier": "PLATINUM", "division": "IV",
                  "wins": 142, "losses": 110,
                  "previousSeasonEndTier": "GOLD", "previousSeasonEndDivision": "I" },
                { "queueType": "RANKED_FLEX_SR", "tier": "EMERALD", "division": "IV",
                  "wins": 45, "losses": 32, "previousSeasonEndTier": "NONE" },
                { "queueType": "RANKED_TFT_TURBO", "tier": "GOLD", "wins": 3 }
            ]
        });
        let out = parse_season_ranks(&ranked);
        // Solo: current and previous season. Flex: current only, since NONE is dropped.
        // The TFT queue is ignored.
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["queue"], json!("solo"));
        assert_eq!(out[0]["season"], json!(CURRENT_SEASON));
        assert!(out[0]["current"].as_bool().unwrap());
        assert_eq!(out[1]["tier"], json!("GOLD"));
        assert!(!out[1]["current"].as_bool().unwrap());
        assert_eq!(out[2]["queue"], json!("flex"));
    }

    #[test]
    fn season_ranks_empty_on_unranked_or_missing() {
        assert!(parse_season_ranks(&json!({ "queues": [] })).is_empty());
        assert!(parse_season_ranks(&json!({})).is_empty());
        let unranked = json!({ "queues": [
            { "queueType": "RANKED_SOLO_5x5", "tier": "UNRANKED" }
        ]});
        assert!(parse_season_ranks(&unranked).is_empty());
    }

    #[test]
    fn collection_skins_ownership_rules() {
        let meta = json!({
            "103014": { "name": "Star Guardian Ahri", "rarity": "kEpic" },
            "103027": { "name": "Spirit Blossom Ahri", "rarity": "kLegendary" },
            "103016": { "name": "Prestige K/DA Ahri", "rarity": "kLegendary" }
        });
        let inv = json!([
            { "itemId": 103014 },
            { "itemId": 103027, "ownership": { "owned": true } },
            { "itemId": 103016, "ownership": { "owned": false } }
        ]);
        let out = parse_collection_skins(&inv, &meta);
        assert_eq!(out.len(), 2);
        // Without an ownership field, the entry counts as owned (inventory, not catalog).
        assert_eq!(out[0]["skinId"], json!(103014));
        assert_eq!(out[0]["championId"], json!(103));
        assert_eq!(out[0]["num"], json!(14));
        assert_eq!(out[0]["rarity"], json!("epic"));
        assert_eq!(out[1]["rarity"], json!("legendary"));
    }

    #[test]
    fn id_inventory_shapes() {
        // Root array.
        assert_eq!(
            parse_id_inventory(&json!([{"id": 29}, {"itemId": 7}])),
            vec![29, 7]
        );
        // Also nested under a single object key.
        let wrapped = json!({ "icons": [ { "profileIconId": 5062 }, { "id": 10 } ] });
        assert_eq!(parse_id_inventory(&wrapped), vec![5062, 10]);
        assert!(parse_id_inventory(&json!({ "nope": 1 })).is_empty());
    }

    #[test]
    fn id_inventory_flat_ints_items_wrapper_and_ownership() {
        // lol-collections returns flat int lists.
        assert_eq!(parse_id_inventory(&json!([29, 7, 5062])), vec![29, 7, 5062]);
        // The v2 inventories use an { items: […] } wrapper with itemId.
        let v2 = json!({ "items": [ { "itemId": 29 }, { "itemId": 5062 } ] });
        assert_eq!(parse_id_inventory(&v2), vec![29, 5062]);
        // Entries explicitly marked as not owned are dropped.
        let owned = json!([ { "id": 1, "owned": false }, { "id": 2 },
                            { "id": 3, "ownership": { "owned": false } } ]);
        assert_eq!(parse_id_inventory(&owned), vec![2]);
    }

    #[test]
    fn collection_skins_flat_ids_and_nested_champ_skins() {
        let meta = json!({
            "103014": { "name": "Star Guardian Ahri", "rarity": "kEpic" },
            "222004": { "name": "Star Guardian Jinx", "rarity": "kEpic" }
        });
        // lol-collections: flat array of bare skin IDs.
        let flat = json!([103014, 222004, 103016]);
        let out = parse_collection_skins(&flat, &meta);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["name"], json!("Star Guardian Ahri"));
        assert_eq!(out[1]["championId"], json!(222));
        // Base skins (num 0) are not owned, including in flat lists.
        let with_base = json!([103000, 222004]);
        assert_eq!(parse_collection_skins(&with_base, &meta).len(), 1);
        // v2 inventory: { items: […] } wrapper.
        let wrapped = json!({ "items": [ { "itemId": 103014 }, { "itemId": 222004 } ] });
        assert_eq!(parse_collection_skins(&wrapped, &meta).len(), 2);
        // owned-champions-minimal: skins nested per champion object. Unowned and base
        // skins are dropped, and duplicates are removed.
        let nested = json!([
            { "championId": 103, "skins": [
                { "id": 103000, "isBase": true },
                { "id": 103014 },
                { "id": 103027, "ownership": { "owned": false } }
            ]},
            { "championId": 222, "skins": [ { "id": 222004 }, { "id": 222004 } ] }
        ]);
        let out = parse_collection_skins(&nested, &meta);
        assert_eq!(out.len(), 2, "nur 103014 + 222004 überleben");
        assert_eq!(out[0]["skinId"], json!(103014));
        assert_eq!(out[1]["skinId"], json!(222004));
    }

    #[test]
    fn unix_year_matches_calendar_years() {
        // 2026-08-23T00:00:00Z, 2025-12-31T23:59:59Z, 2024-02-29T12:00:00Z,
        // 2025-01-01T00:00:00Z, and the Unix epoch.
        assert_eq!(unix_year(1_785_955_200), 2026);
        assert_eq!(unix_year(1_767_225_599), 2025);
        assert_eq!(unix_year(1_709_208_000), 2024);
        assert_eq!(unix_year(1_735_689_600), 2025);
        assert_eq!(unix_year(0), 1970);
        assert_eq!(unix_year(-1), 1969);
    }

    #[test]
    fn older_season_ends_pick_latest_snapshot_per_year() {
        // Snapshots in ascending order: 2024 has two readings, and the later one wins.
        // 2023 is unranked and is dropped. 2025 and 2026 belong to the LCU response.
        let entries = json!([
            { "queue": "solo", "tier": "UNRANKED", "division": "II", "wins": 40, "losses": 38,
              "capturedAt": 1_677_253_200 },               // 2023-01-01, unplaced, so dropped
            { "queue": "solo", "tier": "GOLD", "division": "III",
              "capturedAt": 1_709_208_000 },               // 2024-02-29
            { "queue": "solo", "tier": "GOLD", "division": "I", "wins": 88, "losses": 70,
              "capturedAt": 1_733_020_000 },               // 2024-12-01, season end for 2024
            { "queue": "solo", "tier": "PLATINUM", "division": "IV",
              "capturedAt": 1_735_689_600 },               // 2025-01-01, comes from the LCU
            { "queue": "flex", "tier": "UNRANKED",
              "capturedAt": 1_709_208_000 }                // unplaced, so dropped
        ]);
        let out = older_season_ends_from_history(entries.as_array().unwrap());
        assert_eq!(out.len(), 1, "nur der 2024er Solo-Endstand überlebt");
        assert_eq!(out[0]["queue"], json!("solo"));
        assert_eq!(out[0]["season"], json!("2024"));
        assert_eq!(out[0]["tier"], json!("GOLD"));
        assert_eq!(
            out[0]["division"],
            json!("I"),
            "jüngster Snapshot des Jahres"
        );
        assert_eq!(out[0]["wins"], json!(88));
        assert!(!out[0]["current"].as_bool().unwrap());
        // No older history at all: empty list.
        assert!(older_season_ends_from_history(&[]).is_empty());
    }

    #[test]
    fn older_season_ends_sort_desc_and_dedupe_queues() {
        let entries = json!([
            { "queue": "solo", "tier": "GOLD", "capturedAt": 1_577_836_800 },   // 2020-01-01
            { "queue": "flex", "tier": "SILVER", "capturedAt": 1_609_459_200 }, // 2021-01-01
            { "queue": "solo", "tier": "PLATINUM", "capturedAt": 1_640_995_200 } // 2022-01-01
        ]);
        let out = older_season_ends_from_history(entries.as_array().unwrap());
        assert_eq!(out.len(), 3);
        // Seasons in descending order, matching the LCU "current first" order.
        assert_eq!(out[0]["season"], json!("2022"));
        assert_eq!(out[1]["season"], json!("2021"));
        assert_eq!(out[2]["season"], json!("2020"));
    }

    #[test]
    fn collection_skin_chroma_counts_are_measured() {
        // The chroma count comes ONLY from the CDragon chromas list. Without the list, there is no field.
        let meta = json!({
            "1013": { "name": "Lunar Beast Annie", "rarity": "kEpic",
                      "chromas": [ { "id": 1014 }, { "id": 1015 } ] },
            "1002": { "name": "Goth Annie", "rarity": "kNoRarity" }
        });
        let inv = json!([ { "itemId": 1013 }, { "itemId": 1002 } ]);
        let out = parse_collection_skins(&inv, &meta);
        assert_eq!(out[0]["chromas"], json!(2));
        assert!(out[1].get("chromas").is_none());
        assert_eq!(out[1]["rarity"], json!("rare"));
    }

    /// Compares a value with a fixture file of `companion-ipc`, which reads
    /// the same file to pin its typed form against what this crate writes.
    /// `UPDATE_IPC_FIXTURES=1` rewrites the file from the producer.
    fn assert_ipc_fixture(name: &str, produced: &Value) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../companion-ipc/tests/fixtures/profile")
            .join(name);
        if std::env::var_os("UPDATE_IPC_FIXTURES").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = serde_json::to_string_pretty(produced).unwrap() + "\n";
            std::fs::write(&path, text).unwrap();
        }
        let recorded: Value = serde_json::from_str(
            &std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        )
        .unwrap();
        assert_eq!(&recorded, produced, "{name} differs from the producer");
    }

    /// The answer of `get_collection` as its sections assemble it (the same
    /// inserts, in the same order, as the command).
    fn assembled_collection(
        skins: Option<(Vec<Value>, usize)>,
        catalog: Vec<Value>,
        icons: Option<Vec<Value>>,
        wards: Option<Vec<Value>>,
        emotes: Option<Vec<Value>>,
    ) -> Value {
        let mut out = serde_json::Map::new();
        if let Some((list, total)) = skins {
            if !list.is_empty() {
                out.insert("totalSkins".into(), json!(total));
                out.insert("skins".into(), Value::Array(list));
            }
        }
        if !catalog.is_empty() {
            out.insert("catalog".into(), Value::Array(catalog));
        }
        for (key, list) in [("icons", icons), ("wards", wards), ("emotes", emotes)] {
            if let Some(list) = list.filter(|list| !list.is_empty()) {
                out.insert(key.into(), Value::Array(list));
            }
        }
        Value::Object(out)
    }

    #[test]
    fn collection_answers_are_the_fixtures_of_the_ipc_crate() {
        let meta = json!({
            "103014": { "name": "Star Guardian Ahri", "rarity": "kEpic",
                        "chromas": [ { "id": 103015 }, { "id": 103016 } ] },
            "103027": { "name": "Spirit Blossom Ahri", "rarity": "kLegendary" },
            "103016": { "name": "Prestige K/DA Ahri", "rarity": "kMythic" },
            "222004": { "name": "Star Guardian Jinx", "rarity": "kEpic" },
            "86013": { "name": "God-King Garen", "rarity": "kUltimate" },
            "51011": { "name": "Pulsefire Caitlyn", "rarity": "kNoRarity" },
            "103000": { "name": "Ahri", "rarity": "kNoRarity", "isBase": true }
        });
        let inv = json!([103014, 103027, 222004, 86013, 103000]);
        let owned = parse_collection_skins(&inv, &meta);
        let total = meta.as_object().unwrap().len();
        let ward_meta = json!([
            { "id": 1, "name": "Bat-o-lantern Ward", "description": "Harrowing 2012",
              "wardImagePath": "/lol-game-data/assets/content/img/wardHero_1.png" },
            { "id": 6, "name": "Deathbloom Ward", "description": "Harrowing 2012" }
        ]);
        let emote_meta = json!([
            { "id": 2, "name": "Nice Try",
              "inventoryIcon": "/lol-game-data/assets/ASSETS/Loadouts/SummonerEmotes/NiceTry.png" }
        ]);
        let icon_meta = json!([
            { "id": 29, "iconPath": "/lol-game-data/assets/v1/profile-icons/29.jpg" }
        ]);
        let full = assembled_collection(
            Some((owned.clone(), total)),
            catalog_from_meta(&meta),
            Some(enrich_inventory_ids(
                &[29, 5062],
                Some(&icon_meta),
                "iconPath",
                None,
            )),
            Some(enrich_inventory_ids(
                &[1, 6, 99],
                Some(&ward_meta),
                "wardImagePath",
                Some("description"),
            )),
            Some(enrich_inventory_ids(
                &[2, 3],
                Some(&emote_meta),
                "inventoryIcon",
                None,
            )),
        );
        assert_ipc_fixture("collection.json", &full);
        // Without the CDragon metadata: nameless skins, bare ids, no catalog.
        let offline = assembled_collection(
            Some((parse_collection_skins(&inv, &json!({})), 0)),
            Vec::new(),
            Some(enrich_inventory_ids(&[29], None, "iconPath", None)),
            Some(enrich_inventory_ids(&[1], None, "wardImagePath", None)),
            Some(enrich_inventory_ids(&[2], None, "inventoryIcon", None)),
        );
        assert_ipc_fixture("collection_offline.json", &offline);
        // No client: the command answers an empty object.
        assert_ipc_fixture("collection_empty.json", &json!({}));
    }

    #[test]
    fn cdragon_asset_url_maps_and_lowercases() {
        assert_eq!(
            cdragon_asset_url("/lol-game-data/assets/ASSETS/Loadouts/SummonerEmotes/Emote.png").as_deref(),
            Some("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/assets/loadouts/summoneremotes/emote.png")
        );
        // Foreign paths are NOT mapped. Free-form hotlinking is not allowed.
        assert!(cdragon_asset_url("https://evil.example/x.png").is_none());
        assert!(cdragon_asset_url("").is_none());
    }

    fn asset_url(url: &str) -> reqwest::Url {
        reqwest::Url::parse(url).unwrap()
    }

    #[test]
    fn collection_asset_url_allows_only_the_cdn_https_443() {
        assert!(collection_asset_url_allowed(&asset_url(
            "https://cdn.communitydragon.org/latest/plugins/rcp-be-lol-game-data/img.png"
        )));
        assert!(collection_asset_url_allowed(&asset_url(
            "https://cdn.communitydragon.org:443/img.png"
        )));
    }

    #[test]
    fn collection_asset_url_rejects_wrong_host_scheme_port_and_credentials() {
        // Wrong host.
        assert!(!collection_asset_url_allowed(&asset_url(
            "https://evil.example/img.png"
        )));
        assert!(!collection_asset_url_allowed(&asset_url(
            "https://cdn.communitydragon.org.evil.example/img.png"
        )));
        // Wrong scheme.
        assert!(!collection_asset_url_allowed(&asset_url(
            "http://cdn.communitydragon.org/img.png"
        )));
        // Wrong port.
        assert!(!collection_asset_url_allowed(&asset_url(
            "https://cdn.communitydragon.org:8443/img.png"
        )));
        // Credentials in the URL, with and without a password.
        assert!(!collection_asset_url_allowed(&asset_url(
            "https://user@cdn.communitydragon.org/img.png"
        )));
        assert!(!collection_asset_url_allowed(&asset_url(
            "https://user:pass@cdn.communitydragon.org/img.png"
        )));
    }

    #[test]
    fn collection_asset_redirect_target_on_another_host_is_rejected() {
        // The redirect policy's own decision, not just the URL check it calls:
        // a hop to the allowed host is followed, every other host, scheme,
        // port or credentialed target is stopped before it is requested.
        let same_host = asset_url("https://cdn.communitydragon.org/other/img.png");
        assert!(collection_asset_redirect_followed(0, &same_host));
        assert!(!collection_asset_redirect_followed(
            0,
            &asset_url("https://evil.example/img.png")
        ));
        assert!(!collection_asset_redirect_followed(
            0,
            &asset_url("http://cdn.communitydragon.org/img.png")
        ));
        assert!(!collection_asset_redirect_followed(
            0,
            &asset_url("https://cdn.communitydragon.org:8443/img.png")
        ));
        assert!(!collection_asset_redirect_followed(
            0,
            &asset_url("https://user:pass@cdn.communitydragon.org/img.png")
        ));
        // The hop limit the closure uses: nine previous hops still follow to
        // the allowed host, the tenth stops the chain.
        assert!(collection_asset_redirect_followed(9, &same_host));
        assert!(!collection_asset_redirect_followed(10, &same_host));
    }

    #[test]
    fn asset_body_at_exactly_the_limit_is_accepted() {
        let mut body = Vec::new();
        extend_asset_body(&mut body, b"ab", 4).unwrap();
        extend_asset_body(&mut body, b"cd", 4).unwrap();
        assert_eq!(body, b"abcd".to_vec());
    }

    #[test]
    fn asset_body_one_byte_over_the_limit_without_length_header_is_rejected() {
        // No Content-Length is involved here: the accumulated chunks alone
        // cross the limit, and the crossing chunk is not appended.
        let mut body = Vec::new();
        extend_asset_body(&mut body, b"ab", 4).unwrap();
        extend_asset_body(&mut body, b"cd", 4).unwrap();
        let error = extend_asset_body(&mut body, b"e", 4).unwrap_err();
        assert_eq!(error, "Asset ist zu groß");
        assert_eq!(body, b"abcd".to_vec());
    }

    #[test]
    fn inventory_ids_enriched_with_meta_and_bare_without() {
        let meta = json!([
            { "id": 3, "name": "Widow Ward", "description": "Harrowing 2012",
              "wardImagePath": "/lol-game-data/assets/content/img/wardHero_3.png" }
        ]);
        let out = enrich_inventory_ids(&[3, 99], Some(&meta), "wardImagePath", Some("description"));
        assert_eq!(out[0]["name"], json!("Widow Ward"));
        assert_eq!(out[0]["group"], json!("Harrowing 2012"));
        assert!(out[0]["img"]
            .as_str()
            .unwrap()
            .starts_with("https://raw.communitydragon.org/"));
        // Unknown ID: bare { id }. Nothing is invented.
        assert_eq!(out[1], json!({ "id": 99 }));
        // Without any metadata (offline), every entry stays bare.
        let bare = enrich_inventory_ids(&[7], None, "inventoryIcon", None);
        assert_eq!(bare[0], json!({ "id": 7 }));
        // Profile icons: the source has only id and iconPath. The entry gets img, but
        // neither name nor group (nothing invented, §9).
        let imeta =
            json!([{ "id": 29, "iconPath": "/lol-game-data/assets/v1/profile-icons/29.jpg" }]);
        let icons = enrich_inventory_ids(&[29], Some(&imeta), "iconPath", None);
        assert!(icons[0]["img"]
            .as_str()
            .unwrap()
            .ends_with("/v1/profile-icons/29.jpg"));
        assert!(icons[0].get("name").is_none());
    }

    #[test]
    fn catalog_from_meta_skips_base_and_sorts() {
        let meta = json!({
            "103000": { "name": "Ahri", "rarity": "kNoRarity", "isBase": true },
            "103014": { "name": "Star Guardian Ahri", "rarity": "kEpic",
                        "chromas": [ { "id": 103015 } ] },
            "1013":   { "name": "Lunar Beast Annie", "rarity": "kEpic" }
        });
        let out = catalog_from_meta(&meta);
        // Base skin is dropped. Sort order: champion (1 before 103), then number.
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["championId"], json!(1));
        assert_eq!(out[1]["skinId"], json!(103014));
        assert_eq!(out[1]["num"], json!(14));
        assert_eq!(out[1]["chromas"], json!(1));
    }
    use std::collections::VecDeque;
    // The parser tests still live here although the parsers moved to profile_parser.
    use crate::profile_parser::parse_ranked_by_queuemap;

    #[derive(Default)]
    struct MockLcuApi {
        gets: std::sync::Mutex<VecDeque<Result<Option<Value>, String>>>,
        posts: std::sync::Mutex<VecDeque<Result<Option<Value>, String>>>,
        deletes: std::sync::Mutex<VecDeque<Result<Option<Value>, String>>>,
        patches: std::sync::Mutex<VecDeque<Result<Option<Value>, String>>>,
        delete_paths: std::sync::Mutex<Vec<String>>,
    }

    impl MockLcuApi {
        fn next(
            queue: &std::sync::Mutex<VecDeque<Result<Option<Value>, String>>>,
            method: &str,
        ) -> Result<Option<Value>, String> {
            queue
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| panic!("keine Mock-Antwort fuer {method}"))
        }
    }

    impl LcuWriteApi for MockLcuApi {
        fn get<'a>(&'a self, _path: &'a str) -> LcuFuture<'a> {
            let result = Self::next(&self.gets, "GET");
            Box::pin(async move { result })
        }

        fn post<'a>(&'a self, _path: &'a str, _body: &'a Value) -> LcuFuture<'a> {
            let result = Self::next(&self.posts, "POST");
            Box::pin(async move { result })
        }

        fn delete<'a>(&'a self, path: &'a str) -> LcuFuture<'a> {
            self.delete_paths.lock().unwrap().push(path.to_string());
            let result = Self::next(&self.deletes, "DELETE");
            Box::pin(async move { result })
        }

        fn patch<'a>(&'a self, _path: &'a str, _body: &'a Value) -> LcuFuture<'a> {
            let result = Self::next(&self.patches, "PATCH");
            Box::pin(async move { result })
        }
    }

    fn rune_page(id: i64, name: &str, perks: &[i64]) -> Value {
        json!({
            "id": id,
            "name": name,
            "primaryStyleId": 8000,
            "subStyleId": 8100,
            "selectedPerkIds": perks,
        })
    }

    #[tokio::test]
    async fn rune_import_accepts_no_content_and_deletes_only_after_verification() {
        let perks = vec![8005, 9111, 9104, 8014, 8139, 8135, 5008, 5008, 5002];
        let api = MockLcuApi::default();
        api.gets.lock().unwrap().extend([
            Ok(Some(json!([rune_page(7, "Companion: alt", &perks)]))),
            Ok(Some(json!([
                rune_page(7, "Companion: alt", &perks),
                rune_page(8, "Companion: Ahri MID", &perks)
            ]))),
        ]);
        api.posts.lock().unwrap().push_back(Ok(None)); // HTTP 204
        api.deletes.lock().unwrap().push_back(Ok(None)); // HTTP 204

        import_runes_with(&api, "Companion: Ahri MID", 8000, 8100, &perks)
            .await
            .unwrap();

        assert_eq!(
            *api.delete_paths.lock().unwrap(),
            vec!["/lol-perks/v1/pages/7"]
        );
    }

    #[tokio::test]
    async fn rune_import_preserves_old_pages_when_create_fails() {
        let perks = vec![8005, 9111, 9104, 8014, 8139, 8135, 5008, 5008, 5002];
        for error in ["LCU-HTTP-Fehler 400 Bad Request", "request timed out"] {
            let api = MockLcuApi::default();
            api.gets.lock().unwrap().push_back(Ok(Some(json!([rune_page(
                7,
                "Companion: alt",
                &perks
            )]))));
            api.posts.lock().unwrap().push_back(Err(error.into()));

            assert!(
                import_runes_with(&api, "Companion: Ahri MID", 8000, 8100, &perks)
                    .await
                    .is_err()
            );
            assert!(api.delete_paths.lock().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn spell_import_propagates_http_and_timeout_failures_but_accepts_204() {
        let ok = MockLcuApi::default();
        ok.patches.lock().unwrap().push_back(Ok(None)); // HTTP 204
        import_spells_with(&ok, 4, 14).await.unwrap();

        for error in ["LCU-HTTP-Fehler 404 Not Found", "request timed out"] {
            let api = MockLcuApi::default();
            api.patches.lock().unwrap().push_back(Err(error.into()));
            assert!(import_spells_with(&api, 4, 14).await.is_err());
        }
    }

    /// Minimal game in the LCU match-history format. It has only the fields that
    /// parse_profile_matches reads.
    fn game(creation: i64, pid: i64, puuid: &str, champ: i64, win: bool) -> Value {
        json!({
            "gameCreation": creation,
            "gameDuration": 1800,
            "queueId": 450,
            "gameMode": "ARAM",
            "participantIdentities": [
                { "participantId": pid, "player": { "puuid": puuid } }
            ],
            "participants": [
                { "participantId": pid, "championId": champ, "stats": {
                    "win": win, "kills": 5, "deaths": 3, "assists": 10,
                    "totalMinionsKilled": 120, "neutralMinionsKilled": 60,
                    "goldEarned": 12000
                }}
            ]
        })
    }

    #[test]
    fn profile_matches_sorted_newest_first_and_mapped() {
        // Deliberately unsorted input. The output must still be sorted by
        // gameCreation, descending.
        let mh = json!({ "games": { "games": [
            game(1000, 1, "ME", 111, true),
            game(3000, 1, "ME", 333, false),
            game(2000, 1, "ME", 222, true),
        ]}});
        let out = parse_profile_matches(&mh, "ME");
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["championId"], json!(333));
        assert_eq!(out[1]["championId"], json!(222));
        assert_eq!(out[2]["championId"], json!(111));
        // Check the full field mapping on the newest game.
        assert_eq!(out[0]["queueId"], json!(450));
        assert_eq!(out[0]["gameMode"], json!("ARAM"));
        assert_eq!(out[0]["win"], json!(false));
        assert_eq!(out[0]["kills"], json!(5));
        assert_eq!(out[0]["deaths"], json!(3));
        assert_eq!(out[0]["assists"], json!(10));
        assert_eq!(out[0]["cs"], json!(180)); // 120 + 60
        assert_eq!(out[0]["gold"], json!(12000));
        assert_eq!(out[0]["durationSec"], json!(1800));
        assert_eq!(out[0]["createdAt"], json!(3000));
    }

    #[test]
    fn profile_matches_omits_missing_fields_but_computes_cs() {
        // No goldEarned, no gameMode, and only one minion field present.
        let mut mh = json!({ "games": { "games": [
            {
                "gameCreation": 5000,
                "gameDuration": 900,
                "queueId": 400,
                "participantIdentities": [
                    { "participantId": 7, "player": { "puuid": "ME" } }
                ],
                "participants": [
                    { "participantId": 7, "championId": 99, "stats": {
                        "win": true, "kills": 1, "deaths": 2, "assists": 3,
                        "totalMinionsKilled": 50
                    }}
                ]
            }
        ]}});
        let out = parse_profile_matches(&mh, "ME");
        assert_eq!(out.len(), 1);
        let m = &out[0];
        assert!(
            m.get("gold").is_none(),
            "gold muss fehlen, wenn nicht geliefert"
        );
        assert!(
            m.get("gameMode").is_none(),
            "gameMode muss fehlen, wenn nicht geliefert"
        );
        assert!(
            m.get("cs").is_none(),
            "a missing neutral count is not a measured zero"
        );
        mh["games"]["games"][0]["participants"][0]["stats"]["neutralMinionsKilled"] = json!(0);
        assert_eq!(
            parse_profile_matches(&mh, "ME")[0]["cs"],
            json!(50),
            "50 + an observed zero"
        );
        mh["games"]["games"][0]["participants"][0]["stats"]["totalMinionsKilled"] = json!(0);
        assert_eq!(
            parse_profile_matches(&mh, "ME")[0]["cs"],
            json!(0),
            "two observed zero counts stay zero"
        );
        assert_eq!(m["championId"], json!(99));
    }

    #[test]
    fn profile_matches_skips_games_without_own_participant() {
        let mh = json!({ "games": { "games": [
            game(1000, 1, "SOMEONE_ELSE", 111, true),
        ]}});
        assert!(parse_profile_matches(&mh, "ME").is_empty());
    }

    #[test]
    fn profile_matches_capped_at_50() {
        let games: Vec<Value> = (0..60)
            .map(|i| game(1000 + i, 1, "ME", 100 + i, true))
            .collect();
        let mh = json!({ "games": { "games": games }});
        let out = parse_profile_matches(&mh, "ME");
        assert_eq!(out.len(), 50);
        // Newest first: gameCreation 1059 gives championId 159.
        assert_eq!(out[0]["championId"], json!(159));
    }

    #[test]
    fn profile_matches_empty_when_no_games_array() {
        assert!(parse_profile_matches(&json!({}), "ME").is_empty());
    }

    #[test]
    fn profile_matches_carries_game_id_when_present() {
        // gameId must be passed through for the expandable row. If it is missing, the field stays absent.
        let mut g = game(1000, 1, "ME", 111, true);
        g["gameId"] = json!(555000);
        let mh = json!({ "games": { "games": [g, game(2000, 1, "ME", 222, false)] }});
        let out = parse_profile_matches(&mh, "ME");
        // The newest game (2000) has no gameId, so the field is absent. The older game has one.
        assert!(out[0].get("gameId").is_none(), "kein gameId ⇒ Feld fehlt");
        assert_eq!(out[1]["gameId"], json!(555000));
    }

    #[test]
    fn match_detail_maps_full_contract() {
        // Two participants from different teams, fully populated. Checks the whole
        // contract: items drop empty slots, rune shape, both name variants, the cs
        // total, and spells on the participant.
        let game = json!({
            "gameId": 987654,
            "gameMode": "CLASSIC",
            "queueId": 420,
            "gameDuration": 1800,
            "participantIdentities": [
                { "participantId": 1, "player": { "gameName": "Alpha", "tagLine": "EUW", "puuid": "puuid-alpha" } },
                { "participantId": 2, "player": { "summonerName": "BravoLegacy" } }
            ],
            "participants": [
                {
                    "participantId": 1, "teamId": 100, "championId": 266,
                    "spell1Id": 4, "spell2Id": 12,
                    "stats": {
                        "win": true, "kills": 1, "deaths": 2, "assists": 3,
                        "totalMinionsKilled": 150, "neutralMinionsKilled": 50,
                        "goldEarned": 12000, "champLevel": 18,
                        "item0": 1055, "item1": 3078, "item2": 3111,
                        "item3": 0, "item4": 0, "item5": 0, "item6": 3340,
                        "perkPrimaryStyle": 8000, "perkSubStyle": 8100,
                        "perk0": 8005, "perk1": 9111, "perk2": 9104,
                        "perk3": 8014, "perk4": 8009, "perk5": 8017
                    }
                },
                {
                    "participantId": 2, "teamId": 200, "championId": 103,
                    "spell1Id": 4, "spell2Id": 0,
                    "stats": {
                        "win": false, "kills": 7, "deaths": 4, "assists": 8,
                        "totalMinionsKilled": 200, "neutralMinionsKilled": 0,
                        "goldEarned": 13500, "champLevel": 17,
                        "item0": 6653, "item1": 0, "item2": 0,
                        "item3": 0, "item4": 0, "item5": 0, "item6": 0,
                        "perkPrimaryStyle": 8200, "perkSubStyle": 8000,
                        "perk0": 8214
                    }
                }
            ]
        });
        let out = parse_match_detail(&game);
        assert_eq!(out["gameId"], json!(987654));
        assert_eq!(out["gameMode"], json!("CLASSIC"));
        assert_eq!(out["queueId"], json!(420));
        assert_eq!(out["durationSec"], json!(1800));
        let ps = out["participants"].as_array().expect("participants");
        assert_eq!(ps.len(), 2);

        let p1 = &ps[0];
        assert_eq!(p1["participantId"], json!(1));
        assert_eq!(p1["teamId"], json!(100));
        assert_eq!(p1["championId"], json!(266));
        assert_eq!(p1["name"], json!("Alpha #EUW")); // gameName #tagLine
        assert_eq!(p1["puuid"], json!("puuid-alpha"));
        assert_eq!(p1["win"], json!(true));
        assert_eq!(p1["cs"], json!(200)); // 150 + 50
        assert_eq!(p1["gold"], json!(12000));
        assert_eq!(p1["level"], json!(18));
        // Only filled item slots (> 0), in slot order. Empty slots 3 to 5 are dropped.
        // The filled trinket slot 6 (3340) stays at the end.
        assert_eq!(p1["items"], json!([1055, 3078, 3111, 3340]));
        assert_eq!(p1["spells"], json!([4, 12]));
        assert_eq!(p1["runes"]["primaryStyle"], json!(8000));
        assert_eq!(p1["runes"]["subStyle"], json!(8100));
        assert_eq!(
            p1["runes"]["perks"],
            json!([8005, 9111, 9104, 8014, 8009, 8017])
        );

        let p2 = &ps[1];
        assert_eq!(p2["teamId"], json!(200));
        assert_eq!(p2["name"], json!("BravoLegacy")); // falls back to summonerName
        assert!(
            p2.get("puuid").is_none(),
            "kein puuid in der Identität ⇒ Feld fehlt"
        );
        assert_eq!(p2["win"], json!(false));
        assert_eq!(p2["cs"], json!(200)); // 200 + 0 (neutralMinionsKilled 0)
        assert_eq!(p2["items"], json!([6653])); // only one filled slot
        assert_eq!(p2["spells"], json!([4])); // spell2Id 0 is dropped
        assert_eq!(p2["runes"]["perks"], json!([8214])); // perk1 to perk5 missing, so only perk0
    }

    #[test]
    fn match_detail_omits_missing_fields_without_panic() {
        // A participant with no stats object and no identity. Scalar stats keys are
        // dropped, runes and cs are absent, and items and spells are empty. No panic.
        let mut game = json!({
            "gameId": 1,
            "participants": [
                { "participantId": 1, "teamId": 100, "championId": 42 }
            ]
        });
        let out = parse_match_detail(&game);
        assert_eq!(out["gameId"], json!(1));
        assert!(out.get("gameMode").is_none(), "gameMode muss fehlen");
        assert!(out.get("queueId").is_none(), "queueId muss fehlen");
        let p = &out["participants"][0];
        assert_eq!(p["championId"], json!(42));
        assert!(p.get("win").is_none(), "win muss fehlen ohne stats");
        assert!(p.get("gold").is_none(), "gold muss fehlen ohne stats");
        assert!(p.get("level").is_none(), "level muss fehlen ohne stats");
        assert!(p.get("name").is_none(), "name muss fehlen ohne Identität");
        assert!(p.get("runes").is_none(), "runes muss ganz wegfallen");
        assert!(
            p.get("cs").is_none(),
            "missing minion counts are not a measured zero"
        );
        assert_eq!(p["items"], json!([])); // no items
        assert_eq!(p["spells"], json!([])); // no spells
        game["participants"][0]["stats"] =
            json!({ "totalMinionsKilled": 0, "neutralMinionsKilled": 0 });
        assert_eq!(parse_match_detail(&game)["participants"][0]["cs"], json!(0));
    }

    #[test]
    fn match_timeline_maps_items_skills_and_undo() {
        // Two participants, a purchase and a sale, one ITEM_UNDO (the undone purchase
        // disappears), one EVOLVE skill (dropped), and broken events with missing required fields.
        let tl = json!({ "frames": [
            { "events": [
                { "type": "ITEM_PURCHASED", "participantId": 1, "itemId": 1055, "timestamp": 1000 },
                { "type": "SKILL_LEVEL_UP", "participantId": 1, "skillSlot": 2, "levelUpType": "NORMAL", "timestamp": 1100 },
                { "type": "ITEM_PURCHASED", "participantId": 2, "itemId": 1054, "timestamp": 1200 },
            ]},
            { "events": [
                { "type": "ITEM_PURCHASED", "participantId": 1, "itemId": 3340, "timestamp": 2000 },
                { "type": "ITEM_UNDO", "participantId": 1, "beforeId": 3340, "afterId": 0, "timestamp": 2100 },
                { "type": "ITEM_SOLD", "participantId": 2, "itemId": 1054, "timestamp": 2200 },
                { "type": "SKILL_LEVEL_UP", "participantId": 2, "skillSlot": 1, "levelUpType": "EVOLVE", "timestamp": 2300 },
                { "type": "SKILL_LEVEL_UP", "participantId": 1, "skillSlot": 1, "levelUpType": "NORMAL", "timestamp": 2400 },
                { "type": "ITEM_PURCHASED", "participantId": 99, "timestamp": 2500 }, // itemId missing, skipped
                { "type": "ITEM_PURCHASED", "itemId": 2003, "timestamp": 2600 },      // participantId missing, skipped
            ]},
        ]});
        let out = parse_match_timeline(&tl);
        let parts = &out["participants"];

        // Participant 1: the purchase of 3340 is undone, so only 1055 remains. Two normal skill level-ups.
        let p1 = &parts["1"];
        assert_eq!(
            p1["items"],
            json!([{ "t": 1000, "itemId": 1055, "kind": "buy" }])
        );
        assert_eq!(
            p1["skills"],
            json!([{ "t": 1100, "slot": 2 }, { "t": 2400, "slot": 1 }])
        );

        // Participant 2: a purchase and a sale of the same item. The EVOLVE skill is dropped.
        let p2 = &parts["2"];
        assert_eq!(
            p2["items"],
            json!([
                { "t": 1200, "itemId": 1054, "kind": "buy" },
                { "t": 2200, "itemId": 1054, "kind": "sell" },
            ])
        );
        assert_eq!(p2["skills"], json!([]));

        // Broken events (missing required fields) create no participant.
        assert!(
            parts.get("99").is_none(),
            "Kauf ohne itemId ⇒ kein Teilnehmer"
        );
    }

    #[test]
    fn match_timeline_undo_sell_and_no_match() {
        // An ITEM_UNDO with afterId reverts a sale. An undo that matches nothing is
        // ignored, and the purchase stays.
        let tl = json!({ "frames": [ { "events": [
            { "type": "ITEM_SOLD", "participantId": 1, "itemId": 3009, "timestamp": 500 },
            { "type": "ITEM_UNDO", "participantId": 1, "beforeId": 0, "afterId": 3009, "timestamp": 600 },
            { "type": "ITEM_PURCHASED", "participantId": 1, "itemId": 1001, "timestamp": 700 },
            { "type": "ITEM_UNDO", "participantId": 1, "beforeId": 9999, "afterId": 0, "timestamp": 800 },
        ]} ]});
        let out = parse_match_timeline(&tl);
        assert_eq!(
            out["participants"]["1"]["items"],
            json!([{ "t": 700, "itemId": 1001, "kind": "buy" }])
        );
    }

    #[test]
    fn match_timeline_empty_participants_without_usable_events() {
        // Frames with no usable events give an empty participants object, not Null.
        // Null is only the "not available" response from the network part.
        let tl = json!({ "frames": [ { "events": [] } ] });
        assert_eq!(parse_match_timeline(&tl), json!({ "participants": {} }));
        // Without a frames array at all, it also returns an empty object instead of panicking.
        assert_eq!(
            parse_match_timeline(&json!({})),
            json!({ "participants": {} })
        );
    }

    #[test]
    fn live_poll_backoff_ramps_and_caps() {
        // While a game runs (streak 0), the usual 1 s interval applies.
        assert_eq!(live_poll_backoff(0), Duration::from_secs(1));
        // Grows with sustained idle time.
        assert_eq!(live_poll_backoff(3), Duration::from_secs(2));
        assert_eq!(live_poll_backoff(6), Duration::from_secs(3));
        // Capped at 5 s, even after a very long idle period.
        assert_eq!(live_poll_backoff(12), Duration::from_secs(5));
        assert_eq!(live_poll_backoff(1000), Duration::from_secs(5));
        // The cap also holds at the u32 limit. The streak cap keeps the pause at 5 s
        // instead of growing unexpectedly with a very large counter.
        assert_eq!(live_poll_backoff(u32::MAX), Duration::from_secs(5));
    }

    #[test]
    fn lcu_idle_backoff_ramps_and_caps() {
        // No client recently: the usual 5 s interval applies.
        assert_eq!(lcu_idle_backoff(0), Duration::from_secs(5));
        // Grows with sustained idle time.
        assert_eq!(lcu_idle_backoff(3), Duration::from_secs(10));
        assert_eq!(lcu_idle_backoff(6), Duration::from_secs(15));
        // Capped at 30 s, even after a very long idle period (app in the tray, League not
        // installed or not started).
        assert_eq!(lcu_idle_backoff(15), Duration::from_secs(30));
        assert_eq!(lcu_idle_backoff(10_000), Duration::from_secs(30));
        // Regression: with a very large streak and no cap, `5 * (1 + streak / 3)`
        // overflowed u32. In release it wrapped to a far too short pause, and in debug
        // it panicked. The streak is now capped before the multiplication.
        assert_eq!(lcu_idle_backoff(u32::MAX), Duration::from_secs(30));
    }

    #[test]
    fn ranked_queue_omits_unranked_and_na_division() {
        assert!(ranked_queue(&json!({ "tier": "" })).is_none());
        assert!(ranked_queue(&json!({ "tier": "NONE" })).is_none());
        assert!(ranked_queue(&json!({ "tier": "UNRANKED" })).is_none());

        let master = ranked_queue(&json!({
            "tier": "MASTER", "division": "NA", "leaguePoints": 320,
            "wins": 90, "losses": 70
        }))
        .expect("ranked");
        assert_eq!(master["tier"], json!("MASTER"));
        assert!(
            master.get("division").is_none(),
            "NA-Division muss wegfallen"
        );
        assert_eq!(master["lp"], json!(320));

        let gold = ranked_queue(&json!({
            "tier": "GOLD", "division": "II", "leaguePoints": 45,
            "wins": 120, "losses": 110
        }))
        .expect("ranked");
        assert_eq!(gold["division"], json!("II"));
        assert_eq!(gold["wins"], json!(120));
        assert_eq!(gold["losses"], json!(110));

        // Previous season: tier and division are taken over.
        let placed = ranked_queue(&json!({
            "tier": "DIAMOND", "division": "IV", "leaguePoints": 12,
            "previousSeasonEndTier": "PLATINUM", "previousSeasonEndDivision": "I"
        }))
        .expect("ranked");
        assert_eq!(placed["prevSeasonEndTier"], json!("PLATINUM"));
        assert_eq!(placed["prevSeasonEndDivision"], json!("I"));

        // Previous season "NONE": the tier is dropped. The division depends on the tier, so
        // it is dropped too, even though it is set.
        let no_prev = ranked_queue(&json!({
            "tier": "GOLD", "division": "II",
            "previousSeasonEndTier": "NONE", "previousSeasonEndDivision": "IV"
        }))
        .expect("ranked");
        assert!(
            no_prev.get("prevSeasonEndTier").is_none(),
            "NONE-Vorsaison-Tier weg"
        );
        assert!(
            no_prev.get("prevSeasonEndDivision").is_none(),
            "Division ohne Vorsaison-Tier weg"
        );

        // Previous-season tier is present and division is "NA" (Master and above). Only the tier remains.
        let na_div = ranked_queue(&json!({
            "tier": "GOLD", "division": "I",
            "previousSeasonEndTier": "MASTER", "previousSeasonEndDivision": "NA"
        }))
        .expect("ranked");
        assert_eq!(na_div["prevSeasonEndTier"], json!("MASTER"));
        assert!(
            na_div.get("prevSeasonEndDivision").is_none(),
            "NA-Vorsaison-Division weg"
        );
    }

    #[test]
    fn summoner_search_maps_full_contract() {
        // Flat summoner object with every field. All fields are copied over unchanged.
        let v = json!({
            "puuid": "abc-123", "gameName": "Faker", "tagLine": "KR1",
            "displayName": "Faker", "profileIconId": 6, "summonerLevel": 500
        });
        let out = parse_summoner_search(&v);
        assert_eq!(out["puuid"], json!("abc-123"));
        assert_eq!(out["gameName"], json!("Faker"));
        assert_eq!(out["tagLine"], json!("KR1"));
        assert_eq!(out["displayName"], json!("Faker"));
        assert_eq!(out["profileIconId"], json!(6));
        assert_eq!(out["summonerLevel"], json!(500));
    }

    #[test]
    fn summoner_search_takes_first_of_array_and_alias_form() {
        // Array response: the first element is used. gameName and tagLine come from the
        // alias form. displayName falls back to the resolved gameName.
        let v = json!([
            { "puuid": "p1", "alias": { "gameName": "Alpha", "tagLine": "EUW" }, "summonerLevel": 30 },
            { "puuid": "p2" }
        ]);
        let out = parse_summoner_search(&v);
        assert_eq!(out["puuid"], json!("p1"));
        assert_eq!(out["gameName"], json!("Alpha"));
        assert_eq!(out["tagLine"], json!("EUW"));
        assert_eq!(out["displayName"], json!("Alpha")); // Fallback to gameName
        assert_eq!(out["summonerLevel"], json!(30));
        assert!(out.get("profileIconId").is_none());
    }

    #[test]
    fn summoner_search_null_without_puuid() {
        // An RPC error object, an empty puuid and an empty array each give Null.
        assert!(parse_summoner_search(&json!({ "errorCode": "RPC_ERROR" })).is_null());
        assert!(parse_summoner_search(&json!({ "puuid": "" })).is_null());
        assert!(parse_summoner_search(&json!([])).is_null());
    }

    #[test]
    fn summoner_search_omits_missing_fields_without_panic() {
        // Only puuid is present: every optional field is absent, and nothing panics.
        let out = parse_summoner_search(&json!({ "puuid": "only" }));
        assert_eq!(out["puuid"], json!("only"));
        assert!(out.get("gameName").is_none());
        assert!(out.get("tagLine").is_none());
        assert!(out.get("displayName").is_none());
        assert!(out.get("profileIconId").is_none());
        assert!(out.get("summonerLevel").is_none());
    }

    #[test]
    fn ranked_by_queuemap_maps_solo_and_flex() {
        let ranked = json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "PLATINUM", "division": "IV", "leaguePoints": 20, "wins": 10, "losses": 5 }
        }});
        let r = parse_ranked_by_queuemap(&ranked).expect("ranked");
        assert_eq!(r["solo"]["tier"], json!("PLATINUM"));
        assert_eq!(r["solo"]["division"], json!("IV"));
        assert!(r.get("flex").is_none(), "keine Flex-Queue ⇒ Key fehlt");
        // No queueMap, or both queues unranked, gives None. The whole ranked block is dropped.
        assert!(parse_ranked_by_queuemap(&json!({})).is_none());
        assert!(parse_ranked_by_queuemap(&json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "NONE" }, "RANKED_FLEX_SR": {}
        }}))
        .is_none());
    }

    #[test]
    fn mastery_top5_sorts_by_points_and_caps() {
        // Deliberately unsorted, with more than 5 entries. The result is the top 5 by points, descending.
        let mastery = json!([
            { "championId": 1, "championLevel": 3, "championPoints": 100 },
            { "championId": 2, "championLevel": 7, "championPoints": 900 },
            { "championId": 3, "championLevel": 5, "championPoints": 500 },
            { "championId": 4, "championLevel": 4, "championPoints": 400 },
            { "championId": 5, "championLevel": 6, "championPoints": 600 },
            { "championId": 6, "championLevel": 2, "championPoints": 50 },
        ]);
        let out = parse_mastery_top5(&mastery);
        assert_eq!(out.len(), 5);
        assert_eq!(out[0]["championId"], json!(2)); // 900 points first
        assert_eq!(out[0]["points"], json!(900));
        assert_eq!(out[0]["level"], json!(7));
        // Top 5 by points: 900, 600, 500, 400, 100. The sixth entry (50 points) is dropped.
        // 100 points is the lowest of the top 5.
        assert_eq!(out[4]["championId"], json!(1));
        // An entry without championId is dropped (nothing invented), and nothing panics.
        let sparse = parse_mastery_top5(&json!([{ "championPoints": 10 }]));
        assert!(sparse.is_empty());
        assert!(parse_mastery_top5(&json!({})).is_empty()); // no array gives empty
    }

    #[test]
    fn foreign_profile_maps_full_contract() {
        // A foreign profile with every section has the same shape as the own profile:
        // identity, ranked { solo, flex }, mastery (sorted), and matches.
        let summoner = json!({
            "puuid": "ME", "gameName": "Alpha", "tagLine": "EUW",
            "summonerLevel": 250, "profileIconId": 4321, "summonerId": 777
        });
        let ranked = json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "GOLD", "division": "II", "leaguePoints": 45, "wins": 120, "losses": 110 },
            "RANKED_FLEX_SR": { "tier": "SILVER", "division": "I", "leaguePoints": 12, "wins": 30, "losses": 25 }
        }});
        let mastery = json!([
            { "championId": 10, "championLevel": 5, "championPoints": 100_000 },
            { "championId": 20, "championLevel": 7, "championPoints": 200_000 }
        ]);
        let matches = json!({ "games": { "games": [
            game(3000, 1, "ME", 333, false),
            game(1000, 1, "ME", 111, true)
        ]}});
        let out = build_foreign_profile(
            &summoner,
            Some(&ranked),
            Some(&mastery),
            Some(&matches),
            "ME",
        );
        // Identity uses the same field names as the own profile. The puuid stays the
        // stable local cache ID, even though the name and tag can change.
        assert_eq!(out["puuid"], json!("ME"));
        assert_eq!(out["gameName"], json!("Alpha"));
        assert_eq!(out["tagLine"], json!("EUW"));
        assert_eq!(out["level"], json!(250));
        assert_eq!(out["profileIconId"], json!(4321));
        // Ranked solo and flex go through the shared ranked_queue mapper.
        assert_eq!(out["ranked"]["solo"]["tier"], json!("GOLD"));
        assert_eq!(out["ranked"]["solo"]["lp"], json!(45));
        assert_eq!(out["ranked"]["flex"]["tier"], json!("SILVER"));
        // Mastery sorted by points, descending (200k before 100k).
        assert_eq!(out["mastery"][0]["championId"], json!(20));
        assert_eq!(out["mastery"][1]["championId"], json!(10));
        // Matches, newest first (gameCreation 3000 gives championId 333).
        assert_eq!(out["matches"].as_array().expect("matches").len(), 2);
        assert_eq!(out["matches"][0]["championId"], json!(333));
    }

    #[test]
    fn foreign_profile_omits_missing_sections_without_panic() {
        // Identity without name fields, and every extra section empty or None. The result
        // is an empty object with no section keys, and nothing panics.
        let summoner = json!({ "puuid": "ME", "summonerId": 0 });
        let out = build_foreign_profile(&summoner, None, None, None, "ME");
        assert_eq!(out["puuid"], json!("ME"));
        assert!(out.get("gameName").is_none());
        assert!(out.get("tagLine").is_none());
        assert!(out.get("level").is_none());
        assert!(out.get("profileIconId").is_none());
        assert!(out.get("ranked").is_none());
        assert!(out.get("mastery").is_none());
        assert!(out.get("matches").is_none());

        // Sections that are present but empty (unranked, empty mastery, no games array) are
        // also dropped. Nothing is invented, and nothing panics.
        let ranked = json!({ "queueMap": { "RANKED_SOLO_5x5": { "tier": "NONE" } } });
        let out = build_foreign_profile(
            &summoner,
            Some(&ranked),
            Some(&json!([])),
            Some(&json!({})),
            "ME",
        );
        assert!(out.get("ranked").is_none());
        assert!(out.get("mastery").is_none());
        assert!(out.get("matches").is_none());
    }

    #[tokio::test]
    async fn match_timeline_uses_cached_snapshot_without_connected_lcu() {
        let storage = Storage::default();
        storage.initialize_in_memory().unwrap();
        let participants = json!({
            "1": { "items": [], "skills": [{ "t": 1, "slot": 1 }] }
        });
        storage.cache_match_timeline(4242, &participants).unwrap();
        let state = AppState::default();
        assert_eq!(
            fetch_match_timeline(&storage, &state, 4242).await,
            json!({ "participants": participants })
        );
        assert_eq!(
            fetch_match_timeline(&storage, &state, 9999).await,
            Value::Null
        );
    }

    /// One page of the LCU list format: `count` games numbered from `first`.
    fn history_page(first: usize, count: usize) -> Value {
        let games: Vec<Value> = (first..first + count)
            .map(|id| json!({ "gameId": id }))
            .collect();
        json!({ "games": { "games": games } })
    }

    #[tokio::test]
    async fn a_failed_history_page_keeps_the_games_merged_before_it() {
        // Pages one and two answer, the third fails on its own (a timeout behind
        // Riot's backend): the profile still shows the forty games it got.
        let mut asked = Vec::new();
        let window = merge_match_pages(100, |start, end| {
            asked.push((start, end));
            let page = (start < 40).then(|| history_page(start, end - start + 1));
            async move { page }
        })
        .await
        .expect("the first pages answered");
        assert_eq!(asked, [(0, 19), (20, 39), (40, 59)]);
        let ids: Vec<_> = window["games"]["games"]
            .as_array()
            .expect("the merged games")
            .iter()
            .map(|game| game["gameId"].as_u64())
            .collect();
        assert_eq!(ids, (0..40).map(Some).collect::<Vec<_>>());

        // Only a failed first page leaves nothing to show.
        assert!(merge_match_pages(100, |_, _| async { None })
            .await
            .is_none());
    }
}
