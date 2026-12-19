//! Game watcher: the backend module that follows the League client and the game.
//!
//! Read-only towards the League client, with one exception: the user-triggered
//! rune and summoner-spell imports (`import_runes`, `import_spells`, D-01) write
//! through the private `lcu_post` / `lcu_delete` / `lcu_patch` helpers below,
//! which nothing outside this file can call (`tests/lcu_write_guard.rs` pins
//! that). No memory reads, no injection. It opens only local HTTPS and
//! WebSocket connections to Riot's own local APIs (LCU and Live Client Data).
//! Vanguard-safe.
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
use crate::local_http::local_client;
use crate::lock_ext::LockExt;
use crate::match_history::LcuReader;
use crate::profile_parser::{
    build_foreign_profile, insert_summoner_identity, parse_mastery_top5, parse_match_detail,
    parse_profile_matches, ranked_queue,
};
use crate::state::{AppState, Lcu};
use crate::storage::Storage;
use crate::url::url_encode;
use base64::Engine;
use companion_ipc::EventName;
use rusqlite::params;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

async fn lcu_post(lcu: &Lcu, path: &str, body: &Value) -> Result<Option<Value>, String> {
    lcu_response(
        local_client()
            .post(format!("https://127.0.0.1:{}{}", lcu.port, path))
            .header("Authorization", format!("Basic {}", lcu_auth(lcu)))
            .json(body),
    )
    .await
}

async fn lcu_delete(lcu: &Lcu, path: &str) -> Result<Option<Value>, String> {
    lcu_response(
        local_client()
            .delete(format!("https://127.0.0.1:{}{}", lcu.port, path))
            .header("Authorization", format!("Basic {}", lcu_auth(lcu))),
    )
    .await
}

async fn lcu_patch(lcu: &Lcu, path: &str, body: &Value) -> Result<Option<Value>, String> {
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
pub(crate) struct WatcherLcu<'a>(pub(crate) &'a AppState);

impl LcuReader for WatcherLcu<'_> {
    async fn fetch(&self, path: &str) -> Option<Value> {
        lcu_fetch(self.0, path).await
    }

    async fn fetch_detail(&self, path: &str) -> crate::lcu_client::DetailFetch {
        lcu_detail_fetch(self.0, path).await
    }
}

/// The current LCU credentials, cloned while the lock is held. The lock is
/// released as soon as the clone returns, never across an await. `None` means
/// the client is not connected.
fn cloned_lcu(state: &AppState) -> Option<Lcu> {
    state.current_lcu.lock_recover().clone()
}

/// Ad-hoc GET against the LCU for other modules (match_history) that do not hold the
/// credentials themselves. It reads `AppState::current_lcu` and delegates to `lcu_get`.
/// `None` means the client is not connected or the request failed. The lock is held
/// only while the credentials are cloned, never across an await.
async fn lcu_fetch(state: &AppState, path: &str) -> Option<Value> {
    let lcu = cloned_lcu(state)?;
    lcu_get(&lcu, path).await
}

/// Match-detail backfill with classification (match_history). `Permanent` only for a
/// 404 from the endpoint. Not connected, transport errors, 5xx/429 and broken JSON are
/// `Transient`. The lock is held only while the credentials are cloned, never across
/// an await.
async fn lcu_detail_fetch(state: &AppState, path: &str) -> crate::lcu_client::DetailFetch {
    let Some(lcu) = cloned_lcu(state) else {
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

/// Mastery list of one summoner: the new endpoint first, the old one as
/// fallback, in the same order as the loading screen path. A new-endpoint
/// answer counts only when it is an array; anything else tries the old one.
async fn mastery_list(lcu: &Lcu, summoner_id: i64) -> Option<Value> {
    let mastery_new = format!("/lol-champion-mastery/v1/{summoner_id}/champion-mastery");
    match lcu_get(lcu, &mastery_new).await {
        Some(v) if v.is_array() => Some(v),
        _ => {
            let mastery_old =
                format!("/lol-collections/v1/inventories/{summoner_id}/champion-mastery");
            lcu_get(lcu, &mastery_old).await
        }
    }
}

/// Full summoner profile (identity, solo/flex rank, top-5 mastery, last 100 matches)
/// for the profile view. Reads the current LCU credentials. If the client is not
/// connected, it returns Value::Null, which the frontend treats as "disconnected".
/// The degradation rule applies throughout: a missing field is omitted, never
/// invented, and unranked queues are dropped. The three independent requests run
/// concurrently (futures join3). The lock is never held across an await.
async fn fetch_profile(state: &AppState) -> Value {
    let Some(lcu) = cloned_lcu(state) else {
        return Value::Null;
    };

    // Identity first. It provides summonerId (mastery) and puuid (matches).
    let Some(summoner) = lcu_get(&lcu, "/lol-summoner/v1/current-summoner").await else {
        return Value::Null;
    };
    let summoner_id = summoner["summonerId"].as_i64().unwrap_or(0);
    let puuid = summoner["puuid"].as_str().unwrap_or("").to_string();

    let mastery_fut = mastery_list(&lcu, summoner_id);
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
                let Some(key) = queue_key(queue["queueType"].as_str()) else {
                    continue;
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
pub(crate) async fn get_profile(backend: &Backend<'_>) -> Value {
    let profile = fetch_profile(backend.state).await;
    if !profile.is_null() {
        record_rank_snapshots(backend, &profile);
    }
    profile
}

/// Detail data for one match: all participants of both teams with stats, items, spells
/// and runes, for the expandable match row in the profile. Reads the current LCU
/// credentials. If the client is not connected, or the LCU has no game for this gameId,
/// it returns Value::Null, which the frontend treats as "unavailable".
/// It only does the network part; parse_match_detail does the parsing. The lock is never
/// held across an await (see fetch_profile).
async fn fetch_match_detail(state: &AppState, game_id: i64) -> Value {
    let Some(lcu) = cloned_lcu(state) else {
        return Value::Null;
    };
    let path = format!("/lol-match-history/v1/games/{game_id}");
    // lcu_get returns None on non-2xx; a miss may still arrive as a 2xx
    // RPC_ERROR object, hence the participants guard: only "participants"
    // makes the response count as a real game.
    match lcu_get(&lcu, &path).await {
        Some(game) if game.get("participants").is_some() => parse_match_detail(&game),
        _ => Value::Null,
    }
}

/// Command: fetch the detail data for one match. A thin wrapper around
/// `fetch_match_detail`. Null means the client is not connected or the game was not
/// found. The frontend calls it as the `get_match_detail` command with a
/// `gameId` argument.
pub(crate) async fn get_match_detail(backend: &Backend<'_>, game_id: i64) -> Value {
    fetch_match_detail(backend.state, game_id).await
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
fn parse_match_timeline(timeline: &Value) -> Value {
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
/// returns no `frames`. Cache read and write errors are ignored on purpose: the
/// timeline cache is best effort and must never fail an otherwise good answer.
async fn fetch_match_timeline(storage: &Storage, state: &AppState, game_id: i64) -> Value {
    let cached = || {
        storage
            .cached_match_timeline(game_id)
            .ok()
            .flatten()
            .map(|participants| json!({ "participants": participants }))
            .unwrap_or(Value::Null)
    };
    let Some(lcu) = cloned_lcu(state) else {
        return cached();
    };
    let path = format!("/lol-match-history/v1/game-timelines/{game_id}");
    // lcu_get returns None on non-2xx; a miss may still arrive as a 2xx
    // RPC_ERROR object, hence the frames guard: only a present frames
    // array makes the response a real timeline.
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
/// available. The frontend calls it as the `get_match_timeline` command with a
/// `gameId` argument.
pub(crate) async fn get_match_timeline(backend: &Backend<'_>, game_id: i64) -> Value {
    fetch_match_timeline(backend.storage, backend.state, game_id).await
}

/// Maps an LCU summoner or alias lookup result to the compact search result shape:
/// { puuid, gameName, tagLine, displayName, profileIconId, summonerLevel }. Pure and
/// testable. Accepts a single object or an array, and uses the first element of an
/// array because an alias lookup can return a list. It also accepts the nested alias
/// form ({ alias: { gameName, tagLine } }). Without a usable puuid it returns
/// Value::Null. A miss yields no usable puuid (lcu_get returns None on
/// non-2xx; a miss may still arrive as a 2xx RPC_ERROR object), so only a
/// real puuid makes a hit. A missing field
/// stays omitted.
fn parse_summoner_search(v: &Value) -> Value {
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
async fn fetch_summoner_search(state: &AppState, query: String) -> Value {
    let query = query.trim();
    if query.is_empty() {
        return Value::Null;
    }
    let Some(lcu) = cloned_lcu(state) else {
        return Value::Null;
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
/// The frontend calls it as the `search_summoner` command with a `query`
/// argument.
pub(crate) async fn search_summoner(backend: &Backend<'_>, query: String) -> Value {
    fetch_summoner_search(backend.state, query).await
}

/// Network part of get_profile_for: fetches the profile for any puuid (identity, rank,
/// mastery, last 100 matches) and shapes it with build_foreign_profile. Like
/// fetch_profile, it fetches identity first. That gives the summonerId, which mastery
/// lookups need for other players (as on the loading screen), and it confirms the
/// summoner exists. If the identity response has no puuid marker (a miss or an
/// unexpected body, see fetch_match_detail), it returns
/// Value::Null. The other three requests run concurrently (join3). The lock is never
/// held across an await.
async fn fetch_foreign_profile(state: &AppState, puuid: String) -> Value {
    if puuid.is_empty() {
        return Value::Null;
    }
    let Some(lcu) = cloned_lcu(state) else {
        return Value::Null;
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

    let ranked_path = format!("/lol-ranked/v1/ranked-stats/{puuid}");

    let mastery_fut = mastery_list(&lcu, summoner_id);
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
/// found. The frontend calls it as the `get_profile_for` command with a
/// `puuid` argument.
pub(crate) async fn get_profile_for(backend: &Backend<'_>, puuid: String) -> Value {
    fetch_foreign_profile(backend.state, puuid).await
}

/// Wait before the next lockfile check when no League client is running. It grows with
/// idle time, from 5 s up to a 30 s cap. With the app in the tray and League closed, this
/// stops it from probing 36 paths (LOCKFILE_DRIVES × LOCKFILE_SUBDIRS) every 5 seconds
/// for hours. The caller resets the streak once a lockfile is found, so the next
/// disappearance starts again at 5 s and a client restart is still noticed quickly.
pub(crate) fn lcu_idle_backoff(idle_streak: u32) -> Duration {
    backoff_ramp(idle_streak, 60, 5, 30)
}

/// One idle backoff ramp: `base_secs` seconds, growing by one step per three
/// idle ticks, up to `cap_secs`. The streak is capped before the multiply, so
/// a huge streak cannot overflow the u32 arithmetic (in release that would
/// wrap to a far too short pause, in debug it would panic). The ramp reaches
/// `cap_secs` well before the streak cap; the cap only bounds the arithmetic.
fn backoff_ramp(idle_streak: u32, streak_cap: u32, base_secs: u32, cap_secs: u32) -> Duration {
    let streak = idle_streak.min(streak_cap);
    let secs = (base_secs * (1 + streak / 3)).min(cap_secs);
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
            // A sync that is already running covers this attempt; the next delay
            // looks again, so a game that lands late is still picked up.
            let Some(result) = sync_history(&app, SyncTrigger::EndOfGame).await else {
                continue;
            };
            match result {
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

/// What asks for a match-history sync. Both stay: the connect sync is the
/// account discovery (the first start fills the DB, later runs catch up on
/// games played outside the app), the end-of-game sync picks up the game just
/// played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncTrigger {
    Connect,
    EndOfGame,
}

/// A reconnect of the same account needs no second catch-up. Do not retain
/// credentials or let a concurrent sync suppress a new account's first load.
#[derive(Default)]
pub(crate) struct HistoryGate(tokio::sync::Mutex<Option<((u16, String), Instant)>>);

impl HistoryGate {
    async fn run(
        &self,
        trigger: SyncTrigger,
        client: Option<(u16, String)>,
        work: impl Future<Output = Result<Value, String>>,
    ) -> Option<Result<Value, String>> {
        let mut last = match trigger {
            SyncTrigger::Connect => self.0.lock().await,
            SyncTrigger::EndOfGame => self.0.try_lock().ok()?,
        };
        if trigger == SyncTrigger::Connect
            && last.as_ref().is_some_and(|(previous, at)| {
                Some(previous) == client.as_ref() && at.elapsed() < Duration::from_secs(60)
            })
        {
            return None;
        }
        let result = work.await;
        if result.is_ok() {
            *last = client.map(|key| (key, Instant::now()));
        }
        Some(result)
    }
}

pub(crate) async fn sync_history(
    app: &Handle,
    trigger: SyncTrigger,
) -> Option<Result<Value, String>> {
    let backend = app.backend();
    let state = backend.state;
    let port = state.current_lcu.lock_recover().as_ref()?.port;
    let account = state.own_puuid.lock_recover().clone().map(|id| (port, id));
    state
        .history_gate
        .run(
            trigger,
            account,
            crate::match_history::sync(backend.storage, &WatcherLcu(state)),
        )
        .await
}

/// Wait before the next live client poll while no game is running. It grows with the
/// number of consecutive failures, from 1 s up to a 5 s cap. Without that, the poll would
/// hit the dead endpoint every second forever (port 2999 exists only during a running
/// match). While a game runs, the usual 1-second interval stays in place and the live
/// data is unaffected.
pub(crate) fn live_poll_backoff(idle_streak: u32) -> Duration {
    backoff_ramp(idle_streak, 15, 1, 5)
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
    let lcu = cloned_lcu(backend.state).ok_or("LCU nicht verbunden")?;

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
    let lcu = cloned_lcu(backend.state).ok_or("LCU nicht verbunden")?;

    import_spells_with(&HttpLcuWriteApi { lcu: &lcu }, spell1, spell2).await
}

/// The season year of the client's game version: the patch major counts the years
/// since 2010 (patch 15.x is season 2025, 16.x is season 2026), and a new season
/// starts with the first patch of the next major. The LCU's `previousSeasonEnd*`
/// fields belong to the season before it. `None` for anything that is not a game
/// version, such as a missing or malformed answer.
fn season_of_game_version(version: &Value) -> Option<i64> {
    let version = version.as_str()?;
    let version = version.split_once('+').map_or(version, |(v, _)| v);
    let series = crate::augment_selection::patch_series(version)?;
    let major: i64 = series.split('.').next()?.parse().ok()?;
    (major > 0).then_some(2010 + major)
}

/// The current season year: from the client's game version, and from the calendar
/// year only when the client gives no version. The two differ only in the days
/// around a season start.
async fn current_season(lcu: &Lcu) -> i64 {
    match lcu_get(lcu, "/lol-patch/v1/game-version").await {
        Some(version) => season_of_game_version(&version),
        None => None,
    }
    .unwrap_or_else(|| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        unix_year(now)
    })
}

/// The short profile key of an LCU `queueType`: "solo" / "flex", `None` for
/// every other queue.
fn queue_key(queue_type: Option<&str>) -> Option<&'static str> {
    match queue_type {
        Some("RANKED_SOLO_5x5") => Some("solo"),
        Some("RANKED_FLEX_SR") => Some("flex"),
        _ => None,
    }
}

/// Whether a tier string marks a placed rank (not empty, NONE or UNRANKED).
fn placed_tier(tier: &str) -> bool {
    !tier.is_empty() && tier != "NONE" && tier != "UNRANKED"
}

/// Whether a division string is shown (not empty and not the NA placeholder
/// that Master and above carry instead of a division).
fn placed_division(division: &str) -> bool {
    !division.is_empty() && division != "NA"
}

/// Splits a ranked-stats response into season ranks per queue: the current rank and
/// the previous-season end. Unranked queues and entries without a tier are dropped.
/// Nothing is invented. `current` is the season year of the current rank.
fn parse_season_ranks(ranked: &Value, current: i64) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(queues) = ranked["queues"].as_array() else {
        return out;
    };
    for queue in queues {
        let Some(key) = queue_key(queue["queueType"].as_str()) else {
            continue;
        };
        let tier = queue["tier"].as_str().unwrap_or("");
        if placed_tier(tier) {
            let mut e = serde_json::Map::new();
            e.insert("queue".into(), json!(key));
            e.insert("season".into(), json!(current.to_string()));
            e.insert("tier".into(), json!(tier));
            if let Some(d) = queue["division"].as_str().filter(|x| placed_division(x)) {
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
            .filter(|x| placed_tier(x))
        {
            let mut e = serde_json::Map::new();
            e.insert("queue".into(), json!(key));
            e.insert("season".into(), json!((current - 1).to_string()));
            e.insert("tier".into(), json!(pt));
            if let Some(pd) = queue["previousSeasonEndDivision"]
                .as_str()
                .filter(|x| placed_division(x))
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
/// ascending by `capturedAt`. `current` is the current season year.
fn older_season_ends_from_history(entries: &[Value], current: i64) -> Vec<Value> {
    let prev_year = current - 1;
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
        if !placed_tier(tier) {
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
            if let Some(d) = e["division"].as_str().filter(|x| placed_division(x)) {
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
pub(crate) async fn get_season_ranks(backend: &Backend<'_>, puuid: Option<String>) -> Value {
    let Some(lcu) = cloned_lcu(backend.state) else {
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
    let current = current_season(&lcu).await;
    let previous = (current - 1).to_string();
    let mut out = match lcu_get(&lcu, &path).await {
        Some(ranked) => parse_season_ranks(&ranked, current),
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
            if season.parse::<i64>().map_or(true, |year| year >= current) {
                continue;
            }
            // The LCU is authoritative for the previous season's end rank. The archive
            // only adds the splits there.
            if season == previous
                && row.get("split").is_none()
                && out
                    .iter()
                    .any(|e| e["season"] == previous.as_str() && e["queue"] == "solo")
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
            older_season_ends_from_history(&entries, current)
                .into_iter()
                .filter(|e| {
                    e["queue"] != "solo"
                        || !archived_seasons.contains(e["season"].as_str().unwrap_or(""))
                }),
        );
    }
    Value::Array(out)
}

/// One CDragon metadata document and the moment it was fetched. Shared behind an
/// `Arc`: the documents run to megabytes, and the callers only read them.
type MetaCache = Mutex<Option<(Instant, Arc<Value>)>>;

/// How long a CDragon metadata document is used before it is fetched again. The
/// app stays open across patch days; without an expiry new skins would have no
/// name or rarity until a restart.
const CDRAGON_META_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// The most one CDragon metadata document may hold once decoded; the parsed
/// value stays in a static for [`CDRAGON_META_TTL`]. Sized generously against
/// `skins.json`, the one large document here (see [`skin_meta`]).
const CDRAGON_META_MAX_BYTES: usize = 32 * 1024 * 1024;

/// Base of the CommunityDragon "latest" tree used by every metadata document
/// and asset path in this module.
const CDRAGON_DEFAULT_BASE: &str =
    "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default";

fn cdragon_url(file: &str) -> String {
    format!("{CDRAGON_DEFAULT_BASE}/{file}")
}

/// CDragon skin metadata (skinId → name and rarity). This is a roughly 2 MB fetch,
/// cached in a module static for `CDRAGON_META_TTL`. On failure it returns None, and
/// the collection still shows splashes, but without rarity or name.
async fn skin_meta() -> Option<Arc<Value>> {
    static CACHE: MetaCache = Mutex::new(None);
    cdragon_meta(&CACHE, cdragon_url("v1/skins.json"), Value::is_object).await
}

/// Caches one CDragon metadata fetch for `CDRAGON_META_TTL`. `expected` decides which
/// JSON shape counts as a usable document (object for skins, array for the rest).
/// Locks are held only for cache access, never across an await.
async fn cdragon_meta(
    cache: &'static MetaCache,
    url: String,
    expected: fn(&Value) -> bool,
) -> Option<Arc<Value>> {
    let fetch = async move {
        let response = crate::recommendations::http()
            .get(url.as_str())
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let bytes = crate::http::read_bounded(response, CDRAGON_META_MAX_BYTES)
            .await
            .ok()?;
        serde_json::from_slice::<Value>(&bytes).ok()
    };
    cached_meta(cache, Instant::now(), expected, fetch).await
}

/// The cache rule of [`cdragon_meta`] with the clock and the download passed in:
/// a fresh entry is used as it is; an expired or missing one is fetched again; a
/// failed or unusable fetch keeps the expired entry, so a lost connection never
/// takes names away that were already shown.
async fn cached_meta(
    cache: &MetaCache,
    now: Instant,
    expected: fn(&Value) -> bool,
    fetch: impl Future<Output = Option<Value>>,
) -> Option<Arc<Value>> {
    let previous = cache.lock_recover().clone();
    if let Some((fetched_at, value)) = &previous {
        if now.saturating_duration_since(*fetched_at) < CDRAGON_META_TTL {
            return Some(Arc::clone(value));
        }
    }
    let stale = previous.map(|(_, value)| value);
    let Some(fetched) = fetch.await.filter(expected) else {
        return stale;
    };
    let fetched = Arc::new(fetched);
    *cache.lock_recover() = Some((now, Arc::clone(&fetched)));
    Some(fetched)
}

/// Ward skin metadata (id → name, event, image path). Array form, about 100 KB.
async fn ward_meta() -> Option<Arc<Value>> {
    static CACHE: MetaCache = Mutex::new(None);
    cdragon_meta(&CACHE, cdragon_url("v1/ward-skins.json"), Value::is_array).await
}

/// Profile icon metadata (id → image path). Array form, about 500 KB. The source has NO
/// titles, only id and iconPath. Names would come from the LCU store catalog, and they
/// are deliberately not invented (§9). The iconPath keeps the image references valid, because
/// Data Dragon often gets new icons only some patches later.
async fn icon_meta() -> Option<Arc<Value>> {
    static CACHE: MetaCache = Mutex::new(None);
    cdragon_meta(
        &CACHE,
        cdragon_url("v1/profile-icons.json"),
        Value::is_array,
    )
    .await
}

/// Emote metadata (id → name, image path). Array form, about 600 KB.
async fn emote_meta() -> Option<Arc<Value>> {
    static CACHE: MetaCache = Mutex::new(None);
    cdragon_meta(
        &CACHE,
        cdragon_url("v1/summoner-emotes.json"),
        Value::is_array,
    )
    .await
}

/// Maps a CDragon asset path ("/lol-game-data/assets/…") to the raw CDN URL. The raw host
/// is allowed in the app CSP (img-src), and the file tree is lowercase.
fn cdragon_asset_url(path: &str) -> Option<String> {
    const PREFIX: &str = "/lol-game-data/assets/";
    // `get`, not an index: the path is CDragon's string, and a multi-byte
    // character across the prefix length would make the slice panic.
    let rest = match path.get(..PREFIX.len()) {
        Some(head) if head.eq_ignore_ascii_case(PREFIX) => &path[PREFIX.len()..],
        _ => return None,
    };
    if rest.is_empty() {
        return None;
    }
    Some(format!(
        "{CDRAGON_DEFAULT_BASE}/{}",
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

/// One collection skin entry: skinId, championId and num always; name, rarity
/// and the measured chroma count only when the CDragon metadata has the skin.
/// Skin IDs are championId * 1000 plus a sequence number (Data Dragon
/// convention). Without the chromas list the count field is omitted, and the
/// frontend shows no badge.
fn skin_entry(skin_id: i64, meta: Option<&Value>) -> Value {
    let mut e = serde_json::Map::new();
    e.insert("skinId".into(), json!(skin_id));
    e.insert("championId".into(), json!(skin_id / 1000));
    e.insert("num".into(), json!(skin_id % 1000));
    if let Some(m) = meta {
        if let Some(name) = m["name"].as_str().filter(|n| !n.is_empty()) {
            e.insert("name".into(), json!(name));
        }
        e.insert("rarity".into(), json!(rarity_class(m["rarity"].as_str())));
        if let Some(n) = m["chromas"].as_array().map(|a| a.len()).filter(|n| *n > 0) {
            e.insert("chromas".into(), json!(n));
        }
    }
    Value::Object(e)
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
        out.push(skin_entry(skin_id, Some(m)));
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
    out.push(skin_entry(skin_id, meta.get(skin_id.to_string())));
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

/// Tries the inventory endpoints of one category in order. `parse` turns a
/// response into the category's result; the first endpoint whose parse yields
/// `Some` wins. A 404, an empty response or an invalid shape moves on to the
/// next. The v2 inventory endpoint is authoritative but returns empty or 404 on some
/// client revisions. The older collections and champions endpoints still know the
/// answer then, which is why an empty v2 result must not end the chain.
async fn first_non_empty<T>(
    lcu: &Lcu,
    paths: &[String],
    parse: impl Fn(&Value) -> Option<T>,
) -> Option<T> {
    for path in paths {
        if let Some(v) = lcu_get(lcu, path).await {
            if let Some(result) = parse(&v) {
                return Some(result);
            }
        }
    }
    None
}

/// The ID-inventory parse for the fallback loop: only a non-empty result wins.
fn non_empty_ids(v: &Value) -> Option<Vec<i64>> {
    let ids = parse_id_inventory(v);
    (!ids.is_empty()).then_some(ids)
}

/// Assembles the `get_collection` answer from its sections: a section that is
/// missing or empty has its key omitted, and the frontend hides that category.
fn assemble_collection(
    skins: Option<(Vec<Value>, usize)>,
    catalog: Option<Vec<Value>>,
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
    if let Some(list) = catalog.filter(|list| !list.is_empty()) {
        out.insert("catalog".into(), Value::Array(list));
    }
    for (key, list) in [("icons", icons), ("wards", wards), ("emotes", emotes)] {
        if let Some(list) = list.filter(|list| !list.is_empty()) {
            out.insert(key.into(), Value::Array(list));
        }
    }
    Value::Object(out)
}

/// The account's collection: skins, icons, ward skins and emotes from the LCU
/// inventories. Each section is best effort. If one is missing, its key is omitted, and
/// the frontend hides that category. Each category has a fallback chain: the v2
/// inventories first, then the collections, champions and minimal endpoints. The
/// primary endpoint returns empty or 404 on some client revisions. Skin names and
/// rarity come from the CDragon cache. The frontend resolves the images itself (Data
/// Dragon splash and icons). Ward emblems load through [`get_collection_asset`] as data
/// URIs, because the CSP does not allow the CDragon CDN host directly.
pub(crate) async fn get_collection(
    backend: &Backend<'_>,
    puuid: Option<String>,
    catalog: Option<bool>,
) -> Value {
    let Some(lcu) = cloned_lcu(backend.state) else {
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
        let inventory = first_non_empty(&lcu, &skins_paths, |v| {
            let list = parse_collection_skins(v, &meta);
            (!list.is_empty()).then(|| {
                let total = meta.as_object().map(|m| m.len()).unwrap_or(0);
                (list, total)
            })
        })
        .await;
        (inventory, meta)
    };
    let ((skins, skin_meta_value), icons, wards, emotes) = futures_util::future::join4(
        skins_fut,
        first_non_empty(&lcu, &icons_paths, non_empty_ids),
        first_non_empty(&lcu, &wards_paths, non_empty_ids),
        first_non_empty(&lcu, &emotes_paths, non_empty_ids),
    )
    .await;
    // Fetch ward, emote and icon metadata (names, events, images) in parallel. Each is
    // best effort. Without them the entries stay as bare IDs, and nothing is invented.
    let (wmeta, emeta, imeta) =
        futures_util::future::join3(ward_meta(), emote_meta(), icon_meta()).await;

    // "Show all skins": the full catalog comes from the CDragon cache that is already
    // loaded. It is built only on explicit request, because of the payload size.
    let catalog = catalog
        .unwrap_or(false)
        .then(|| catalog_from_meta(&skin_meta_value));
    let icons = icons.map(|ids| enrich_inventory_ids(&ids, imeta.as_deref(), "iconPath", None));
    let wards = wards.map(|ids| {
        enrich_inventory_ids(&ids, wmeta.as_deref(), "wardImagePath", Some("description"))
    });
    let emotes =
        emotes.map(|ids| enrich_inventory_ids(&ids, emeta.as_deref(), "inventoryIcon", None));
    assemble_collection(skins, catalog, icons, wards, emotes)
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
pub(crate) async fn get_collection_asset(url: String) -> Result<String, String> {
    let parsed = reqwest::Url::parse(&url).map_err(|_| "Asset-URL ungültig".to_string())?;
    if !collection_asset_url_allowed(&parsed) {
        return Err("Asset-URL nicht erlaubt".into());
    }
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
    let b64 = crate::image_cache::encode_base64(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

/// Starts the watcher: polls the live client and keeps the LCU connection alive
/// for its whole life. Runs until the process exits. The Data Dragon champion
/// list is not loaded here: `data_dir`, the folder of the static catalogs it is
/// kept in, is only registered, and the first draft or game phase loads it
/// (`data_dragon::refresh`), so an offline boot makes no external request.
pub(crate) async fn run(app: Handle, champs: ChampMap, data_dir: std::path::PathBuf) {
    crate::data_dragon::register(&app, data_dir);
    app.runtime().spawn(poll_live_client(app.clone()));
    lcu_lifecycle(app, champs).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::assert_ipc_fixture;

    /// CDragon metadata expires: a fresh entry is used without a download, an
    /// expired one is fetched again, and a failed refetch keeps the old one.
    #[tokio::test]
    async fn cdragon_metadata_is_refetched_after_its_ttl_and_kept_on_failure() {
        let cache: MetaCache = Mutex::new(None);
        let start = Instant::now();
        let first = cached_meta(&cache, start, Value::is_array, async { Some(json!([1])) })
            .await
            .unwrap();
        assert_eq!(*first, json!([1]));
        // Fresh: the download is not used.
        let fresh = cached_meta(
            &cache,
            start + CDRAGON_META_TTL / 2,
            Value::is_array,
            async { Some(json!([2])) },
        )
        .await
        .unwrap();
        assert_eq!(*fresh, json!([1]));
        // Expired and the refetch fails (or brings an unusable shape): the old
        // document stays.
        let later = start + CDRAGON_META_TTL + Duration::from_secs(1);
        let kept = cached_meta(&cache, later, Value::is_array, async { None })
            .await
            .unwrap();
        assert_eq!(*kept, json!([1]));
        let kept = cached_meta(&cache, later, Value::is_array, async { Some(json!({})) })
            .await
            .unwrap();
        assert_eq!(*kept, json!([1]));
        // Expired and the refetch works: the new document replaces it.
        let renewed = cached_meta(&cache, later, Value::is_array, async { Some(json!([3])) })
            .await
            .unwrap();
        assert_eq!(*renewed, json!([3]));
        // A failed first fetch caches nothing.
        let empty: MetaCache = Mutex::new(None);
        assert!(cached_meta(&empty, start, Value::is_array, async { None })
            .await
            .is_none());
    }

    async fn gated(
        gate: &HistoryGate,
        trigger: SyncTrigger,
        client: Option<(u16, String)>,
        runs: &std::sync::atomic::AtomicUsize,
        result: Result<Value, String>,
    ) -> Option<Result<Value, String>> {
        gate.run(trigger, client, async {
            runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            result
        })
        .await
    }

    /// Connect syncs of the same client inside the gap are covered by the first;
    /// another client (restart, other account) and the end of a game always run.
    #[tokio::test]
    async fn a_reconnect_does_not_repeat_the_history_sync_but_a_new_client_and_a_game_end_do() {
        let gate = HistoryGate::default();
        let runs = std::sync::atomic::AtomicUsize::new(0);
        let count = || runs.load(std::sync::atomic::Ordering::SeqCst);
        let ok = || Ok(json!({ "synced": 0 }));

        let first = gated(
            &gate,
            SyncTrigger::Connect,
            Some((1, "a".into())),
            &runs,
            ok(),
        )
        .await;
        assert!(first.is_some_and(|r| r.is_ok()));
        assert_eq!(count(), 1);
        // Disabled: same client reconnects within the gap, no request.
        assert!(gated(
            &gate,
            SyncTrigger::Connect,
            Some((1, "a".into())),
            &runs,
            ok()
        )
        .await
        .is_none());
        assert_eq!(count(), 1);
        // Positive controls: another account, and the end of a game.
        assert!(gated(
            &gate,
            SyncTrigger::Connect,
            Some((1, "b".into())),
            &runs,
            ok()
        )
        .await
        .is_some());
        assert!(gated(
            &gate,
            SyncTrigger::EndOfGame,
            Some((1, "b".into())),
            &runs,
            ok()
        )
        .await
        .is_some());
        assert_eq!(count(), 3);
    }

    /// A failed sync arms no gap, so the next connect retries; a sync in flight
    /// makes every other trigger skip instead of paging the LCU twice.
    #[tokio::test]
    async fn a_failed_history_sync_is_retried_and_a_running_one_is_not_doubled() {
        let gate = HistoryGate::default();
        let runs = std::sync::atomic::AtomicUsize::new(0);
        let failed = gated(
            &gate,
            SyncTrigger::Connect,
            Some((1, "a".into())),
            &runs,
            Err("disconnected".into()),
        )
        .await;
        assert!(failed.is_some_and(|r| r.is_err()));
        let retried = gated(
            &gate,
            SyncTrigger::Connect,
            Some((1, "a".into())),
            &runs,
            Ok(json!({ "synced": 1 })),
        )
        .await;
        assert!(retried.is_some_and(|r| r.is_ok()));
        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 2);

        let (release, wait) = tokio::sync::oneshot::channel::<()>();
        let inner = gate.run(SyncTrigger::EndOfGame, None, async {
            let _ = wait.await;
            Ok(json!({ "synced": 0 }))
        });
        let overlapping = async {
            // The first future runs until it awaits the channel, then this one
            // finds the flag set and skips without polling its work.
            let skipped = gate
                .run(SyncTrigger::EndOfGame, None, async {
                    Err("a skipped sync must not run".to_string())
                })
                .await;
            let _ = release.send(());
            skipped
        };
        let (done, skipped) = futures_util::future::join(inner, overlapping).await;
        assert!(done.is_some_and(|r| r.is_ok()));
        assert!(skipped.is_none());
        // The permit is released: the next sync runs.
        assert!(
            gated(&gate, SyncTrigger::EndOfGame, None, &runs, Ok(json!({})))
                .await
                .is_some()
        );
    }

    #[tokio::test]
    async fn the_idle_lcu_status_is_published_once_and_other_sources_every_time() {
        use tokio::sync::broadcast::error::TryRecvError;
        let (app, _log) = crate::host::fake::handle(crate::host::fake::FakeWindow::default());
        let mut events = app.backend().events.subscribe();
        for _ in 0..3 {
            emit_status(&app, "lcu", "client_offline");
        }
        emit_status(&app, "lcu", "connecting");
        emit_status(&app, "ddragon", "ok");
        emit_status(&app, "ddragon", "ok");
        let mut seen = Vec::new();
        while let Ok(event) = events.try_recv() {
            assert_eq!(event.name, EventName::Status);
            seen.push(event.payload.get().to_string());
        }
        assert_eq!(
            seen,
            [
                r#"{"source":"lcu","state":"client_offline"}"#,
                r#"{"source":"lcu","state":"connecting"}"#,
                r#"{"source":"ddragon","state":"ok"}"#,
                r#"{"source":"ddragon","state":"ok"}"#,
            ]
        );
        assert!(matches!(events.try_recv(), Err(TryRecvError::Empty)));
    }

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
        let out = parse_season_ranks(&ranked, 2026);
        // Solo: current and previous season. Flex: current only, since NONE is dropped.
        // The TFT queue is ignored.
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["queue"], json!("solo"));
        assert_eq!(out[0]["season"], json!("2026"));
        assert!(out[0]["current"].as_bool().unwrap());
        assert_eq!(out[1]["tier"], json!("GOLD"));
        assert_eq!(out[1]["season"], json!("2025"));
        assert!(!out[1]["current"].as_bool().unwrap());
        assert_eq!(out[2]["queue"], json!("flex"));
    }

    #[test]
    fn season_ranks_empty_on_unranked_or_missing() {
        assert!(parse_season_ranks(&json!({ "queues": [] }), 2026).is_empty());
        assert!(parse_season_ranks(&json!({}), 2026).is_empty());
        let unranked = json!({ "queues": [
            { "queueType": "RANKED_SOLO_5x5", "tier": "UNRANKED" }
        ]});
        assert!(parse_season_ranks(&unranked, 2026).is_empty());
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
        let out = older_season_ends_from_history(entries.as_array().unwrap(), 2026);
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
        assert!(older_season_ends_from_history(&[], 2026).is_empty());
    }

    #[test]
    fn the_season_follows_the_game_version_of_the_client() {
        assert_eq!(season_of_game_version(&json!("16.24.735.1234")), Some(2026));
        assert_eq!(season_of_game_version(&json!("15.1.650.1")), Some(2025));
        assert_eq!(
            season_of_game_version(&json!("17.1.1+branch.releases-17-1")),
            Some(2027)
        );
        assert_eq!(season_of_game_version(&json!("")), None);
        assert_eq!(season_of_game_version(&json!("abc")), None);
        assert_eq!(season_of_game_version(&json!(16)), None);
        assert_eq!(season_of_game_version(&Value::Null), None);
    }

    #[test]
    fn the_season_rollover_moves_every_label_by_one_year() {
        let ranked = json!({ "queues": [
            { "queueType": "RANKED_SOLO_5x5", "tier": "GOLD", "division": "II",
              "previousSeasonEndTier": "SILVER", "previousSeasonEndDivision": "I" }
        ]});
        let out = parse_season_ranks(&ranked, 2027);
        assert_eq!(out[0]["season"], json!("2027"));
        assert_eq!(out[1]["season"], json!("2026"));
        // A 2025 snapshot is an older season end once 2027 is current.
        let entries = json!([
            { "queue": "solo", "tier": "GOLD", "capturedAt": 1_750_000_000 } // 2025-06-15
        ]);
        let older = older_season_ends_from_history(entries.as_array().unwrap(), 2027);
        assert_eq!(older.len(), 1);
        assert_eq!(older[0]["season"], json!("2025"));
        assert!(older_season_ends_from_history(entries.as_array().unwrap(), 2026).is_empty());
    }

    #[test]
    fn older_season_ends_sort_desc_and_dedupe_queues() {
        let entries = json!([
            { "queue": "solo", "tier": "GOLD", "capturedAt": 1_577_836_800 },   // 2020-01-01
            { "queue": "flex", "tier": "SILVER", "capturedAt": 1_609_459_200 }, // 2021-01-01
            { "queue": "solo", "tier": "PLATINUM", "capturedAt": 1_640_995_200 } // 2022-01-01
        ]);
        let out = older_season_ends_from_history(entries.as_array().unwrap(), 2026);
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
        let full = assemble_collection(
            Some((owned.clone(), total)),
            Some(catalog_from_meta(&meta)),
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
        let offline = assemble_collection(
            Some((parse_collection_skins(&inv, &json!({})), 0)),
            None,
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
        // A multi-byte character across the prefix length is no match, not a panic.
        assert!(cdragon_asset_url("/lol-game-data/assetsé/x.png").is_none());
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
}
