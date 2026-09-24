//! Game-Watcher: portierter Phase-0-Spike als Tauri-Backend-Modul.
//!
//! Strikt read-only — keine Schreibzugriffe auf den League Client,
//! kein Memory-Read, keine Injection. Nur lokale HTTPS/WS-Verbindungen
//! zu Riots eigenen lokalen APIs (LCU + Live Client Data, Vanguard-safe).
//!
//! Events ans Frontend (vollständige Payloads siehe README + emit-Stellen):
//!   "status"       { source, state }            Verbindungszustand
//!   "summoner"     { puuid, gameName, tagLine, level, profileIconId }
//!                  eingeloggter Spieler; bei Connect + Reconnect
//!   "gameflow"     { phase }                    Lobby/ChampSelect/InProgress/...
//!   "champ-select" { active, seq, championId, name, enemies, position, role,
//!                    mode, gameMode, queueId, mapId, gameId, gamePatch,
//!                    contextGeneration, myTeam, theirTeam, ... }
//!                  mode: RIFT/ARAM/MAYHEM/ARENA/UNKNOWN aus belegtem Kontext,
//!                  niemals aus Bench-/Browse-Einstellungen. Replay identisch.
//!   "live"         { inGame, gameTime, gameMode, mode, queueId, mapId, gameId,
//!                    gamePatch, contextGeneration, sessionKey, championId,
//!                    gold, champion, items, inventory, team, role, position,
//!                    players, events, abilities }
//!                  IDs/Patch unbekannt: null. sessionKey ist lokal, keine Riot-ID.
//!                  role/position: TOP/JUNGLE/MID/ADC/SUPPORT nur in Rift,
//!                  sonst null; players[].position ebenso. API-übergreifender
//!                  Fallback nur bei identischer positiver gameId.
//!                  Spielende: nur { inGame: false }
use crate::data_dragon::ChampMap;
use crate::lcu_client::*;
use crate::live_client::*;
use crate::local_http::{local_client, url_encode};
use crate::lock_ext::LockExt;
use crate::profile_parser::{
    build_foreign_profile, insert_summoner_identity, parse_mastery_top5, parse_match_detail,
    parse_profile_matches, ranked_queue,
};
use crate::state::{AppState, Lcu};
use crate::storage::Storage;
use base64::Engine;
use rusqlite::params;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;
use tauri::Emitter;
use tauri::{AppHandle, Manager};

/// Statusmeldung ans Frontend, für die Quelle "lcu" dedupliziert: der
/// Watcher-Loop ruft sie im Leerlauf (kein Client, kein Spiel) alle paar
/// Sekunden mit demselben Zustand auf ("client_offline") — ohne Dedupe würde
/// das den WebView bei jedem Tick wecken, obwohl sich nichts geändert hat.
/// Nur "lcu" ist betroffen, die einzige Dauerpoll-Quelle unter den Events.
pub(crate) fn emit_status(app: &AppHandle, source: &str, status: &str) {
    if source == "lcu" {
        let app_state = app.state::<AppState>();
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
            let _ = app.emit("status", json!({ "source": source, "state": status }));
        }
        return;
    }
    let _ = app.emit("status", json!({ "source": source, "state": status }));
}

/// Läuft gerade eine Partie? (vom Live-Poll gepflegt; für den Drag-Modus,
/// damit das Overlay nach dem Verschieben nicht fälschlich versteckt wird)
pub fn in_game(state: &AppState) -> bool {
    state.in_game.load(std::sync::atomic::Ordering::Relaxed)
}

/// LCU-Basic-Auth-Header-Wert ("riot:<token>" base64) für lokale REST-Calls.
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
    // Der Erfolg richtet sich nach dem HTTP-Status. Manche LCU-Endpunkte
    // antworten korrekt mit 204 oder einem leeren/nicht-JSON Body.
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

/// Ad-hoc-GET gegen die LCU für andere Module (match_history), die die
/// Credentials nicht selbst halten: greift `AppState::current_lcu` ab und delegiert an
/// `lcu_get`. `None` ⇒ Client nicht verbunden oder Abfrage fehlgeschlagen. Der
/// Lock wird nur zum Klonen der Creds gehalten, nie über das await.
pub(crate) async fn lcu_fetch(state: &AppState, path: &str) -> Option<Value> {
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        guard.as_ref().cloned()?
    };
    lcu_get(&lcu, path).await
}

/// Match-Detail-Backfill mit Klassifikation (match_history): `Permanent`
/// nur bei einer 404-Antwort des Endpunkts; nicht verbunden, Transport-
/// fehler, 5xx/429 und kaputtes JSON sind `Transient`. Der Lock wird nur
/// zum Klonen der Creds gehalten, nie über das await.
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

/// Vollständiges Beschwörer-Profil (Identität, Rang Solo/Flex, Top-5-Mastery,
/// letzte 100 Matches) für die Profilansicht. Liest die aktuellen LCU-Creds; ist
/// der Client nicht verbunden, kommt Value::Null zurück (Frontend behandelt das
/// als „getrennt"). Degradationsregel durchgängig: fehlt ein Feld, wird es
/// WEGGELASSEN, nie erfunden — unranked Queues fallen ganz raus. Die drei
/// unabhängigen Abfragen laufen nebenläufig (futures join3); der Lock wird nie
/// über einen await gehalten.
/// Match-History-Fenster seitenweise ziehen und zu EINER LCU-Response mergen.
/// Der Endpunkt liefert pro Call nur ~20 Spiele (die Größe, die der Client
/// selbst paginiert); das Profilfenster von 100 Spielen braucht deshalb fünf
/// Seiten (0–19, 20–39, 40–59, 60–79, 80–99). Die erste Seite liefert die Struktur, die
/// weiteren hängen nur an deren `games.games` an — parse_profile_matches
/// merkt vom Mergen nichts. Leere/untervolle Seite = Historie zu Ende.
async fn fetch_matches_window(lcu: &Lcu, puuid: &str, total: usize) -> Option<Value> {
    const PAGE: usize = 20;
    let mut merged: Option<Value> = None;
    let mut start = 0usize;
    while start < total {
        let end = (start + PAGE - 1).min(total - 1);
        let path = format!(
            "/lol-match-history/v1/products/lol/{puuid}/matches?begIndex={start}&endIndex={end}"
        );
        let page = lcu_get(lcu, &path).await?;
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

pub async fn fetch_profile(state: &AppState) -> Value {
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        match guard.as_ref() {
            Some(l) => l.clone(),
            None => return Value::Null,
        }
    };

    // Identität zuerst — liefert summonerId (Mastery) und puuid (Matches).
    let Some(summoner) = lcu_get(&lcu, "/lol-summoner/v1/current-summoner").await else {
        return Value::Null;
    };
    let summoner_id = summoner["summonerId"].as_i64().unwrap_or(0);
    let puuid = summoner["puuid"].as_str().unwrap_or("").to_string();

    // Pfade vorab binden — die Futures werden erst in join3 awaited, ein
    // inline-format! als &str-Argument würde vorher gedroppt.
    let mastery_new = format!("/lol-champion-mastery/v1/{summoner_id}/champion-mastery");
    let mastery_old = format!("/lol-collections/v1/inventories/{summoner_id}/champion-mastery");

    // Mastery: neuer Endpunkt zuerst, alter als Fallback (gleiche Reihenfolge
    // wie im Ladebildschirm-Pfad).
    let mastery_fut = async {
        match lcu_get(&lcu, &mastery_new).await {
            Some(v) if v.is_array() => Some(v),
            _ => lcu_get(&lcu, &mastery_old).await,
        }
    };
    let ranked_fut = lcu_get(&lcu, "/lol-ranked/v1/current-ranked-stats");
    // Profilfenster 100 Spiele (Nutzerwunsch) — seitenweise via Helper gemerged.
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

    // Top-5-Mastery nach Punkten (LCU-Reihenfolge nicht garantiert).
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

/// Rang-Snapshots fürs eigene Profil festhalten (LP-Historie, Migration v6).
/// Queue-Schlüssel = die kurzen Profil-Keys "solo"/"flex" — dieselben Strings
/// nutzt das Frontend bei get_rank_history. Nur das EIGENE Profil schreibt
/// Snapshots; Fremdprofile (Beschwörer-Suche) wären übergriffig. Fehler sind
/// bewusst egal (Best-Effort-Protokoll, Profilanzeige darf nie daran scheitern).
fn record_rank_snapshots(app: &AppHandle, profile: &Value) {
    let Some(puuid) = profile["puuid"].as_str().filter(|p| !p.is_empty()) else {
        return;
    };
    for key in ["solo", "flex"] {
        let entry = &profile["ranked"][key];
        if !entry.is_object() {
            continue;
        }
        let _ = crate::match_history::record_rank_snapshot(
            app.state::<Storage>(),
            puuid.to_string(),
            key.to_string(),
            entry["tier"].as_str().map(str::to_string),
            entry["division"].as_str().map(str::to_string),
            entry["lp"].as_i64(),
            entry["wins"].as_i64(),
            entry["losses"].as_i64(),
        );
    }
}

/// Tauri-Command: Beschwörer-Profil für die Profilansicht abrufen. Dünner
/// Wrapper um `fetch_profile`; Null ⇒ Client nicht verbunden. Nebenbei wird
/// der aktuelle Rang als Snapshot protokolliert (Dedup macht das Backend).
#[tauri::command]
pub async fn get_profile(app: AppHandle) -> Option<Value> {
    match fetch_profile(&app.state::<AppState>()).await {
        Value::Null => None,
        val => {
            record_rank_snapshots(&app, &val);
            Some(val)
        }
    }
}

/// Detaildaten einer einzelnen Partie (alle Teilnehmer beider Teams mit Stats,
/// Items, Spells, Runen) für die aufklappbare Match-Zeile im Profil. Liest die
/// aktuellen LCU-Creds; ist der Client nicht verbunden — oder liefert die LCU
/// kein Spiel zu dieser gameId — kommt Value::Null zurück (Frontend behandelt
/// das als „nicht verfügbar"). Reiner Netz-Teil; das Parsen macht die pure
/// parse_match_detail. Der Lock wird nie über einen await gehalten (siehe
/// fetch_profile).
pub async fn fetch_match_detail(state: &AppState, game_id: i64) -> Value {
    let lcu = {
        let guard = state.current_lcu.lock_recover();
        match guard.as_ref() {
            Some(l) => l.clone(),
            None => return Value::Null,
        }
    };
    let path = format!("/lol-match-history/v1/games/{game_id}");
    // lcu_get prüft den HTTP-Status nicht: bei unbekannter gameId antwortet die
    // LCU mit einem JSON-Fehlerobjekt (RPC_ERROR), nicht mit None. Erst das
    // Vorhandensein von "participants" macht die Antwort zu einem echten Spiel.
    match lcu_get(&lcu, &path).await {
        Some(game) if game.get("participants").is_some() => parse_match_detail(&game),
        _ => Value::Null,
    }
}

/// Tauri-Command: Detaildaten einer Partie abrufen. Dünner Wrapper um
/// `fetch_match_detail`; Null ⇒ Client nicht verbunden / Spiel nicht gefunden.
/// Tauri camelCased die Command-Argumente — das Frontend ruft
/// invoke("get_match_detail", { gameId }).
#[tauri::command]
pub async fn get_match_detail(app: AppHandle, game_id: i64) -> Option<Value> {
    match fetch_match_detail(&app.state::<AppState>(), game_id).await {
        Value::Null => None,
        val => Some(val),
    }
}

/// Item- und Skill-Timeline einer Partie (aus /lol-match-history/v1/game-
/// timelines/{gameId}) auf einen festen Frontend-Vertrag abbilden. Rein und
/// testbar (kein I/O — der Netz-Teil steckt in fetch_match_timeline). Quelle sind
/// frames[].events[]; nur Item-Käufe/-Verkäufe und Normal-Skillungen zählen,
/// ITEM_UNDO macht den jeweils letzten passenden Item-Eintrag desselben
/// Teilnehmers rückgängig. Degradationsregel: itemId/participantId/timestamp
/// fehlend oder <=0 ⇒ Event überspringen; Teilnehmer ohne verbleibende Events
/// fallen weg. Contract:
///   { "participants": { "<participantId>": {
///       "items":  [ { "t": <ms>, "itemId": <i64>, "kind": "buy"|"sell" } ],
///       "skills": [ { "t": <ms>, "slot": <1..4> } ] } } }
/// Gar keine verwertbaren Events ⇒ leeres participants-Objekt (nicht Null; Null
/// heißt „nicht abrufbar" und wird nur im Netz-Teil vergeben).
pub(crate) fn parse_match_timeline(timeline: &Value) -> Value {
    // Je Teilnehmer die laufenden (Items, Skills)-Listen. BTreeMap<i64,…> hält die
    // Teilnehmer stabil sortiert; der String-Key des Contracts entsteht erst bei
    // der Ausgabe. Nur ITEM_PURCHASED/ITEM_SOLD/SKILL_LEVEL_UP legen einen
    // Teilnehmer an — ein ITEM_UNDO allein erzeugt nie einen Eintrag.
    let mut by_pid: std::collections::BTreeMap<i64, (Vec<Value>, Vec<Value>)> =
        std::collections::BTreeMap::new();

    if let Some(frames) = timeline["frames"].as_array() {
        // frames sind chronologisch, Events innerhalb ebenso — die Reihenfolge
        // wird durch bloßes Anhängen übernommen (t aufsteigend, kein Nachsortieren).
        for frame in frames {
            let Some(events) = frame["events"].as_array() else {
                continue;
            };
            for ev in events {
                let Some(typ) = ev["type"].as_str() else {
                    continue;
                };
                // participantId und timestamp sind für jedes verwertbare Event
                // Pflicht (>0) — fehlt/<=0, wird das Event übersprungen.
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
                        // Kein eigener Eintrag; macht den letzten passenden Item-
                        // Eintrag desselben Teilnehmers rückgängig: beforeId>0 ⇒
                        // letzten "buy" mit itemId==beforeId, sonst afterId>0 ⇒
                        // letzten "sell" mit itemId==afterId. Nichts Passendes ⇒
                        // Event ignorieren.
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
                        // Nur reguläre Skillungen zählen; EVOLVE (Kai'Sa/Kha'Zix)
                        // und andere Sonderformen fallen raus.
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
        // Teilnehmer, deren Einträge (z. B. durch Undo) alle wegfielen, weglassen.
        if items.is_empty() && skills.is_empty() {
            continue;
        }
        participants.insert(pid.to_string(), json!({ "items": items, "skills": skills }));
    }
    json!({ "participants": Value::Object(participants) })
}

/// Item-/Skill-Timeline einer Partie für die aufklappbaren Match-Details.
/// Live-Fetch geht an die LCU; ein bereits gecachter Snapshot bleibt nutzbar,
/// wenn der Client nicht verbunden ist oder keine `frames` liefert.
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
    // lcu_get prüft den HTTP-Status nicht: bei unbekannter gameId antwortet die
    // LCU mit einem Fehlerobjekt ohne "frames". Erst das Vorhandensein des
    // frames-Arrays macht die Antwort zu einer echten Timeline.
    match lcu_get(&lcu, &path).await {
        Some(tl) if tl["frames"].is_array() => {
            let parsed = parse_match_timeline(&tl);
            let _ = storage.cache_match_timeline(game_id, &parsed["participants"]);
            parsed
        }
        _ => cached(),
    }
}

/// Tauri-Command: Item-/Skill-Timeline einer Partie abrufen. Dünner Wrapper um
/// `fetch_match_timeline`; Null ⇒ Client nicht verbunden / Timeline nicht
/// verfügbar. Tauri camelCased die Command-Argumente — das Frontend ruft
/// invoke("get_match_timeline", { gameId }).
#[tauri::command]
pub async fn get_match_timeline(app: AppHandle, game_id: i64) -> Option<Value> {
    let storage = app.state::<Storage>();
    match fetch_match_timeline(&storage, &app.state::<AppState>(), game_id).await {
        Value::Null => None,
        val => Some(val),
    }
}

/// Ein LCU-Summoner-/Alias-Lookup-Ergebnis auf das schlanke Suchergebnis-Schema
/// abbilden: { puuid, gameName, tagLine, displayName, profileIconId,
/// summonerLevel }. Rein und testbar. Akzeptiert ein einzelnes Objekt ebenso wie
/// ein Array (nimmt das erste Element — Alias-Lookup kann eine Liste liefern) und
/// die verschachtelte alias-Form ({ alias: { gameName, tagLine } }). Ohne
/// belegbaren puuid ⇒ Value::Null: die LCU liefert bei Nichttreffern ein
/// RPC_ERROR-Objekt (lcu_get prüft den HTTP-Status nicht), erst ein echter puuid
/// macht das Ergebnis zu einem Treffer. Degradationsregel: fehlt ein Feld, bleibt
/// es weg (nichts erfinden).
pub(crate) fn parse_summoner_search(v: &Value) -> Value {
    // Array-Antworten (Alias-Lookup kann eine Liste liefern) → erstes Element.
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
    // gameName direkt oder aus der verschachtelten alias-Form.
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
    // displayName: explizit geliefert, sonst der aufgelöste gameName (üblicher
    // Anzeigename) — kein Erfinden, nur Rückgriff auf bereits vorhandene Daten.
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

/// Netz-Teil zu search_summoner: einen (fremden) Beschwörer anhand der
/// Nutzereingabe suchen. Mit '#' als Riot-ID (gameName#tagLine) per Alias-Lookup;
/// ohne '#' zuerst über die Legacy-Namenssuche und — falls die nichts Brauchbares
/// bringt — ein zweiter Versuch als Alias-Lookup mit der Tagline des eingeloggten
/// Spielers (billig herleitbarer Plattform-Default). Query-Parameter werden
/// percent-kodiert. Der Lock wird nie über einen await gehalten (Creds vorab
/// klonen, siehe fetch_profile). Null ⇒ Client getrennt oder nichts gefunden.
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

    // Riot-ID (gameName#tagLine) → direkter Alias-Lookup.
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

    // Schlichter Name: zuerst die Legacy-Namenssuche.
    let legacy_path = format!("/lol-summoner/v1/summoners?name={}", url_encode(query));
    if let Some(v) = lcu_get(&lcu, &legacy_path).await {
        let hit = parse_summoner_search(&v);
        if !hit.is_null() {
            return hit;
        }
    }

    // Nichts Brauchbares: Alias-Lookup mit der Tagline des eingeloggten Spielers
    // als Plattform-Default (ein billiger current-summoner-Call). Fehlt sie,
    // geben wir auf (nichts erfinden).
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

/// Tauri-Command: einen anderen Beschwörer suchen (Riot-ID oder Name). Dünner
/// Wrapper um `fetch_summoner_search`; Null ⇒ Client getrennt / nichts gefunden.
/// Tauri camelCased die Command-Argumente — das Frontend ruft
/// invoke("search_summoner", { query }).
#[tauri::command]
pub async fn search_summoner(app: AppHandle, query: String) -> Option<Value> {
    match fetch_summoner_search(&app.state::<AppState>(), query).await {
        Value::Null => None,
        val => Some(val),
    }
}

/// Netz-Teil zu get_profile_for: das Profil eines beliebigen puuid abrufen —
/// Identität, Rang, Mastery, letzte 20 Matches — und über build_foreign_profile in
/// die Profilform bringen. Wie fetch_profile holt die Identität zuerst: sie liefert
/// die summonerId (Mastery ist bei fremden Beschwörern per summonerId abfragbar,
/// wie im Ladebildschirm) und bestätigt, dass es den Beschwörer gibt. Fehlt der
/// puuid-Marker in der Identitätsantwort (RPC_ERROR/unbekannt — lcu_get prüft den
/// HTTP-Status nicht, siehe fetch_match_detail), kommt Value::Null zurück. Die drei
/// übrigen Abfragen laufen nebenläufig (join3); der Lock wird nie über einen await
/// gehalten.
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

    // puuid kommt als roher Tauri-Command-Arg vom Frontend — enkodieren, damit
    // ein präpariertes "/", "?" oder "#" den LCU-Pfad nicht umlenken kann.
    let puuid = url_encode(&puuid);

    // Identität zuerst — liefert summonerId (Mastery) und gated das Ganze: ohne
    // puuid-Marker ist die Antwort ein Fehlerobjekt, kein Beschwörer.
    let summoner_path = format!("/lol-summoner/v2/summoners/puuid/{puuid}");
    let summoner = match lcu_get(&lcu, &summoner_path).await {
        Some(s) if s["puuid"].as_str().is_some_and(|p| !p.is_empty()) => s,
        _ => return Value::Null,
    };
    let summoner_id = summoner["summonerId"].as_i64().unwrap_or(0);

    // Pfade vorab binden (die Futures werden erst in join3 awaited — ein inline
    // format! als &str-Argument würde vorher gedroppt), analog zu fetch_profile.
    let mastery_new = format!("/lol-champion-mastery/v1/{summoner_id}/champion-mastery");
    let mastery_old = format!("/lol-collections/v1/inventories/{summoner_id}/champion-mastery");
    let ranked_path = format!("/lol-ranked/v1/ranked-stats/{puuid}");

    // Mastery: neuer Endpunkt zuerst, alter als Fallback (wie fetch_profile).
    let mastery_fut = async {
        match lcu_get(&lcu, &mastery_new).await {
            Some(v) if v.is_array() => Some(v),
            _ => lcu_get(&lcu, &mastery_old).await,
        }
    };
    let ranked_fut = lcu_get(&lcu, &ranked_path);
    // Dasselbe 100-Spiele-Profilfenster wie beim eigenen Profil (Helper merged
    // die 20er-Seiten; fehlende Seiten degradieren einfach auf weniger).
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

/// Tauri-Command: Profil eines anderen Beschwörers (per puuid) abrufen. Dünner
/// Wrapper um `fetch_foreign_profile`; Null ⇒ Client getrennt / nicht gefunden.
/// Tauri camelCased die Command-Argumente — das Frontend ruft
/// invoke("get_profile_for", { puuid }).
#[tauri::command]
pub async fn get_profile_for(app: AppHandle, puuid: String) -> Option<Value> {
    match fetch_foreign_profile(&app.state::<AppState>(), puuid).await {
        Value::Null => None,
        val => Some(val),
    }
}

/// Wartezeit bis zum nächsten Lockfile-Check, wenn kein LoL-Client läuft.
/// Steigt mit der Leerlaufdauer (5s → 30s Deckel): Läuft die App im Tray,
/// ohne dass League offen ist, klopft sie nicht stundenlang im 5-Sekunden-Takt
/// 36 Pfade ab (LOCKFILE_DRIVES × LOCKFILE_SUBDIRS). Der Aufrufer setzt den
/// Streak zurück, sobald ein Lockfile gefunden wird — beim nächsten Wegfall
/// geht's wieder bei 5s los, ein Client-Neustart bleibt also zügig erkannt.
pub(crate) fn lcu_idle_backoff(idle_streak: u32) -> Duration {
    // Deckel zuerst auf den STREAK anwenden, dann multiplizieren — ein
    // `5 * (1 + streak / 3)` mit grossem Streak wuerde sonst vor dem
    // aeuesseren `.min(30)` den u32 uebervollaufen lassen (Release: stiller
    // Wrap → viel zu kurze Pause; Debug: Panic "attempt to multiply with
    // overflow"). Der Streak-Cap 60 entspricht genau dem 30-s-Zieldeckel.
    let streak = idle_streak.min(60);
    let secs = (5 * (1 + streak / 3)).min(30);
    Duration::from_secs(secs as u64)
}

/// Match-Historie im Hintergrund nachziehen und das Ergebnis ans Frontend
/// melden (Event "match-history", Nutzlast wie `match_history::sync`).
///
/// Die Wartezeit ist kein Schönheitsfehler, sondern nötig: beim Wechsel auf
/// `EndOfGame` steht die Partie noch nicht zwangsläufig in der Match-History
/// der LCU — ein sofortiger Abruf liefert dann die Liste von VOR dem Spiel. Wir
/// versuchen es deshalb gestaffelt und hören auf, sobald ein Lauf etwas Neues
/// gebracht hat. Kommt in keinem Versuch etwas dazu (Custom-Game, ARAM-Remake,
/// abgebrochene Partie), bleibt es dabei — es wird nichts erfunden.
pub(crate) fn spawn_history_sync(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for delay in [5u64, 15, 30] {
            tokio::time::sleep(Duration::from_secs(delay)).await;
            let storage = app.state::<crate::storage::Storage>();
            let app_state = app.state::<AppState>();
            match crate::match_history::sync(&storage, &app_state).await {
                Ok(res) => {
                    let synced = res["synced"].as_i64().unwrap_or(0);
                    if synced > 0 {
                        let _ = app.emit("match-history", res);
                        return;
                    }
                }
                Err(error) => {
                    let _ = app.emit("match-history", json!({ "error": error }));
                    return;
                }
            }
        }
    });
}

/// Wartezeit bis zum nächsten Live-Client-Poll, wenn (noch) kein Spiel läuft.
/// Steigt mit der Anzahl aufeinanderfolgender Fehlversuche (1s → 5s Deckel) —
/// sonst feuert der Poll für immer im Sekundentakt gegen den toten Endpunkt
/// (Port 2999 existiert nur während einer laufenden Partie). Läuft ein Spiel,
/// bleibt es beim gewohnten 1-Sekunden-Takt (kein Einfluss auf die Live-Daten).
pub(crate) fn live_poll_backoff(idle_streak: u32) -> Duration {
    // Streak zuerst deckeln (s. lcu_idle_backoff): `1 + streak / 3` allein
    // overflowt nicht, bleibt aber ohne Cap beliebig gross — die erwuedete
    // erste Pause nach einem Streak-Reset waere dann falsch berechenbar.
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

    // Ersatz zuerst anlegen. Solange er nicht über einen zweiten GET bestätigt
    // ist, bleibt jede vorhandene Companion-Seite unangetastet.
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

#[tauri::command]
pub async fn import_runes(
    app: tauri::AppHandle,
    name: String,
    primary_style: i64,
    sub_style: i64,
    perks: Vec<i64>,
) -> Result<(), String> {
    let lcu = {
        let state = app.state::<crate::state::AppState>();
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

#[tauri::command]
pub async fn import_spells(app: tauri::AppHandle, spell1: i64, spell2: i64) -> Result<(), String> {
    let lcu = {
        let state = app.state::<crate::state::AppState>();
        let guard = state.current_lcu.lock_recover();
        guard.clone()
    };
    let lcu = lcu.ok_or("LCU nicht verbunden")?;

    import_spells_with(&HttpLcuWriteApi { lcu: &lcu }, spell1, spell2).await
}

// ---- Saison-Ränge & Sammlung (Profil v2, OpenDesign/OP.GG-Referenz) ------

/// Saison-Konstanten: Patch 16.x = Season 2026; `prevSeasonEnd*` der LCU meint
/// das Ende der Vor-Saison (2025). Bei Saisonwechsel hier mitpflegen — die LCU
/// liefert keine mehrsaisonige Historie, das ist das ehrliche Maximum ohne
/// Riot-Web-API-Key (OP.GG nutzt eigene Datenbanken dafür).
const CURRENT_SEASON: &str = "2026";
const PREVIOUS_SEASON: &str = "2025";

/// Reine Zerlegung einer ranked-stats-Antwort in Saison-Ränge je Queue:
/// aktueller Stand plus Previous-Season-Ende. Unranked-Queues und Einträge
/// ohne Tier fallen weg (nichts erfinden — Degradationsregel wie überall).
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

/// Riot-ID (gameName, tagLine) aus einer Summoner-Antwort — beide Teile
/// müssen vorhanden sein, sonst gibt es kein Archiv (nichts raten).
fn riot_id_of(summoner: Option<&Value>) -> Option<(String, String)> {
    let s = summoner?;
    let game = s["gameName"].as_str().filter(|g| !g.is_empty())?;
    let tag = s["tagLine"].as_str().filter(|t| !t.is_empty())?;
    Some((game.to_string(), tag.to_string()))
}

/// Kalenderjahr (UTC) eines Unix-Sekunden-Zeitstempels ohne chrono-Dependency:
/// Saisons folgen Kalenderjahren (Start jeweils im Januar). Zellersche
/// Zerlegung der Tage seit Epoch nach Howard Hinnants `civil_from_days`.
fn unix_year(ts: i64) -> i64 {
    let days = ts.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11], März-basiert
                                  // mp >= 10 entspricht Januar/Februar ⇒ gehört schon zum Folgejahr.
    y + i64::from(mp >= 10)
}

/// Ältere Saison-Endstände aus der lokalen Rang-Snapshot-Historie
/// (`rank_history`, Migration v6): Die LCU liefert nur den aktuellen Stand und
/// das Vorjahresende — frühere Jahre kennt nur die hiesige Historie (ohne
/// Riot-Web-API-Key das ehrliche Maximum, OP.GG nutzt dafür eigene Datenbanken).
/// Pro Queue und Kalenderjahr zählt der JÜNGSTE platzierte Snapshot als
/// damaliger Endstand; alles ab der Vor-Saison gehört schon der LCU-Antwort.
/// Erwartet aufsteigend nach `capturedAt` sortierte Einträge.
fn older_season_ends_from_history(entries: &[Value]) -> Vec<Value> {
    let prev_year: i64 = PREVIOUS_SEASON.parse().unwrap_or(i64::MAX);
    // (queue, jahr) → jüngster Eintrag; aufsteigende Reihenfolge ⇒ insert
    // überschreibt automatisch mit dem neueren Snapshot.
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
    // Saison absteigend (2024 vor 2023 …) — passend zur LCU-Reihenfolge
    // „aktuell zuerst"; das Frontend dreht für die Chronologie um.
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

/// Saison-Ränge fürs Profil: Solo/Flex, aktueller Stand, Vorjahres-Ende und
/// jede frühere Saison-Platzierung — aus dem öffentlichen Archiv (op.gg,
/// keyless) und, wo dieses schweigt, aus der lokalen Snapshot-Historie.
/// `puuid = None` ⇒ eigener Account (current-ranked-stats), sonst der fremde
/// über ranked-stats/{puuid}. Liefert immer ein Array — leer heißt „nichts
/// Rankbares bekannt", das Frontend lässt die Zeile dann weg.
#[tauri::command]
pub async fn get_season_ranks(app: AppHandle, puuid: Option<String>) -> Value {
    let lcu = {
        let state = app.state::<AppState>();
        let guard = state.current_lcu.lock_recover();
        guard.clone()
    };
    let Some(lcu) = lcu else {
        return json!([]);
    };
    // Für die Historien-Abfrage braucht es die puuid auch im Eigen-Fall —
    // current-ranked-stats verrät sie nicht, also einmal den aktuellen
    // Beschwörer lesen (best-effort; scheitert das, bleibt es bei den LCU-
    // Rängen ohne ältere Saisons).
    // Riot-ID (Name#Tag) wird für das öffentliche Archiv gebraucht; die
    // Summoner-Endpunkte liefern sie zusammen mit der puuid.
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
    // Öffentliches Archiv: jede abgeschlossene Solo/Duo-Saison samt Splits.
    // Region aus dem Client (region-locale), nie aus der Daten-Einstellung.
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
            // Das Vorjahr kennt die LCU als Endstand (autoritativ); das Archiv
            // ergänzt dort nur die Splits.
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
    // Snapshots lesen und ältere Saisons anhängen. rank_history schreibt nur
    // das EIGENE Profil (record_rank_snapshots) — für Fremde bleibt die
    // Abfrage leer, genau wie beabsichtigt.
    if !history_puuid.is_empty() {
        let entries: Vec<Value> = app
            .state::<Storage>()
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
        // Lokale Snapshots nur für Saisons, die das Archiv nicht kennt (Flex
        // immer — das Archiv führt nur Solo/Duo).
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

/// CDragon-Skin-Metadaten (skinId → Name/Rarity) — ein ~2-MB-Fetch pro
/// App-Lebensdauer, module-gecacht. Locks nur für den Cache-Zugriff, nie über
/// ein await (Regel). Fehler ⇒ None, die Sammlung zeigt dann weiter Splashes,
/// halt ohne Rarity/Name.
async fn skin_meta() -> Option<Value> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Value>>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Some(v) = cache.lock_recover().clone() {
        return Some(v);
    }
    let fetched = crate::recommendations::http()
        .get("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/skins.json")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Value>()
        .await
        .ok()?;
    if !fetched.is_object() {
        return None;
    }
    *cache.lock_recover() = Some(fetched.clone());
    Some(fetched)
}

/// Einen CDragon-Metadaten-Fetch einmal pro App-Lebensdauer cachen (gleiches
/// Muster wie [`skin_meta`]): Locks nur für den Cache-Zugriff, nie über await.
async fn cdragon_meta(
    cache: &'static std::sync::OnceLock<std::sync::Mutex<Option<Value>>>,
    url: &str,
) -> Option<Value> {
    let cache = cache.get_or_init(|| std::sync::Mutex::new(None));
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
    if !fetched.is_array() {
        return None;
    }
    *cache.lock_recover() = Some(fetched.clone());
    Some(fetched)
}

/// Ward-Skin-Metadaten (id → Name/Event/Bildpfad) — Array-Form, ~100 KB.
async fn ward_meta() -> Option<Value> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Value>>> = std::sync::OnceLock::new();
    cdragon_meta(
        &CACHE,
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/ward-skins.json",
    )
    .await
}

/// Profil-Icon-Metadaten (id → Bildpfad) — Array-Form, ~500 KB. Die Quelle
/// führt KEINE Titel (nur id + iconPath); Namen gäbe es erst über den
/// LCU-Store-Katalog — bewusst nicht erfunden (§9), aber der iconPath macht
/// die Bilder robust: Data Dragon kennt neue Icons oft erst Patches später.
async fn icon_meta() -> Option<Value> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Value>>> = std::sync::OnceLock::new();
    cdragon_meta(
        &CACHE,
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons.json",
    )
    .await
}

/// Emote-Metadaten (id → Name/Bildpfad) — Array-Form, ~600 KB.
async fn emote_meta() -> Option<Value> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Value>>> = std::sync::OnceLock::new();
    cdragon_meta(
        &CACHE,
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/summoner-emotes.json",
    )
    .await
}

/// CDragon-Assetpfad ("/lol-game-data/assets/…") auf die raw-CDN-URL mappen —
/// der raw-Host liegt in der App-CSP (img-src), der Dateibaum ist lowercase.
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

/// ID-Inventar mit CDragon-Metadaten anreichern: je Eintrag `{ id, name?,
/// group?, img? }`. Ohne Metadaten (offline) bleibt es bei `{ id }` — das
/// Frontend zeigt dann Monogramm-Karten statt erfundener Namen.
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

/// Gesamtkatalog aus dem CDragon-Skin-Cache: alle Nicht-Basis-Skins mit echter
/// Rarity und gemessener Chroma-Zahl. Grundlage für „Alle Skins anzeigen" —
/// keine geratenen Werte, nur was die Metadaten hergeben.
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
    // Deterministische Reihenfolge (Champion, dann Skin-Nummer) — die Map ist
    // BTree-sortiert nach String-Keys, das wäre "10001" < "1001".
    out.sort_by_key(|e| {
        (
            e["championId"].as_i64().unwrap_or(0),
            e["num"].as_i64().unwrap_or(0),
        )
    });
    out
}

/// CDragon-Rarity-Token ("kEpic") auf die CSS-Klassen der Sammlung mappen.
fn rarity_class(token: Option<&str>) -> &'static str {
    match token.unwrap_or("") {
        "kLegendary" => "legendary",
        "kUltimate" => "ultimate",
        "kMythic" | "kExalted" | "kTranscendent" => "mythic",
        "kEpic" => "epic",
        _ => "rare",
    }
}

/// Reine Zerlegung der Skin-Inventar-Antwort — deckt alle Rückgabeformate der
/// Endpunkte in der Fallback-Kette ab: flaches Array nackter Skin-IDs
/// (`lol-collections`), Objekt-Arrays mit `id`/`itemId` (v2-Inventar,
/// `lol-champions`), `{"items":[…]}`-Wrapper (v2-Inventar) und championweise
/// verschachtelte `skins`-Arrays (z. B. `owned-champions-minimal`). Ein
/// einzelnes `ownership.owned == false` (oder `owned == false`) wirft den
/// Eintrag raus; fehlt jeder Besitz-Indikator, gilt der Eintrag als besessen —
/// der Endpoint heißt Inventar, nicht Katalog. Doppelte Skin-IDs fallen
/// dedupliziert weg, Basis-Skins (num 0 = Standard-Optik) nie.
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

/// EIN Inventar-Eintrag einsammeln: nackte ID, Objekt mit `id`/`itemId` oder
/// Champion-Objekt mit verschachteltem `skins`-Array (eine Rekursions-Ebene —
/// tiefer verschachtelt liefert kein Endpoint).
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
        // Flache Int-Liste (lol-collections): Inventar ⇒ besessen.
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
    // num 0 = Basis-Optik des Champions — kein echter Skin-Besitz.
    if !owned || skin_id % 1000 == 0 || !seen.insert(skin_id) {
        return;
    }
    let mut e = serde_json::Map::new();
    e.insert("skinId".into(), json!(skin_id));
    // Skin-IDs sind championId*1000 + laufende Nummer (DDragon-Konvention).
    e.insert("championId".into(), json!(skin_id / 1000));
    e.insert("num".into(), json!(skin_id % 1000));
    if let Some(m) = meta.get(skin_id.to_string()) {
        if let Some(name) = m["name"].as_str().filter(|n| !n.is_empty()) {
            e.insert("name".into(), json!(name));
        }
        e.insert("rarity".into(), json!(rarity_class(m["rarity"].as_str())));
        // Chroma-Zahl ist in den CDragon-Metadaten gemessen (chromas-Liste);
        // ohne Liste KEIN Feld — das Frontend zeigt dann kein Badge.
        if let Some(n) = m["chromas"].as_array().map(|a| a.len()).filter(|n| *n > 0) {
            e.insert("chromas".into(), json!(n));
        }
    }
    out.push(Value::Object(e));
}

/// Reine Zerlegung der drei kleinen Inventare: root-Array (Objekte ODER nackte
/// IDs — `lol-collections` liefert flache Int-Listen), unter einem einzelnen
/// Objekt-Key versteckt (z. B. `{ items: […] }` der v2-Inventare) ; je Eintrag
/// zählt das erste Ganzzahl-Feld aus `id`/`itemId`/`profileIconId`. Ein
/// expliziter `owned: false` (direkt oder unter `ownership`) wirft den Eintrag
/// raus — fehlt der Indikator, gilt er als besessen (Inventar ≠ Katalog).
fn parse_id_inventory(inv: &Value) -> Vec<i64> {
    let empty: Vec<Value> = Vec::new();
    let items = inv
        .as_array()
        .cloned()
        .unwrap_or_else(|| match inv.as_object() {
            // Objekt mit genau einem Array-Key (z. B. { icons: [...] })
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

/// Inventar-Endpunkte einer Kategorie der Reihe nach probieren: Der ERSTE mit
/// einer nicht-leeren Zerlegung gewinnt (404/leer/ungültige Form ⇒ nächster).
/// Der v2-Inventar-Endpoint ist autoritativ, liefert aber je Client-Revision
/// leer oder 404 — dann wissen es die älteren Collections-/Champions-
/// Endpunkte noch (Release 195: genau deshalb blieb die Skin-Sammlung leer).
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

/// Dasselbe Muster für die ID-Inventare (Icons/Wards/Emotes).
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

/// Sammlung des Accounts: Skins/Icons/Ward-Skins/Emotes aus den LCU-Inventaren,
/// best-effort je Abschnitt (fehlt einer, bleibt der Key weg — Frontend zeigt
/// die Kategorie dann nicht). Je Kategorie läuft eine Fallback-Kette (primär
/// die v2-Inventare, dann Collections-/Champions-/Minimal-Endpunkte), weil der
/// jeweils primäre Endpoint je Client-Revision leer/404 liefert. Skin-Namen/
/// Rarity kommen aus dem CDragon-Cache; die Bilder resolved das Frontend selbst
/// (DDragon-Splash/Icons) bzw. lädt Ward-Embleme über [`get_collection_asset`]
/// als data-URI (CSP erlaubt den CDragon-CDN-Host nicht direkt).
#[tauri::command]
pub async fn get_collection(app: AppHandle, puuid: Option<String>, catalog: Option<bool>) -> Value {
    let lcu = {
        let state = app.state::<AppState>();
        let guard = state.current_lcu.lock_recover();
        guard.clone()
    };
    let Some(lcu) = lcu else {
        return json!({});
    };

    // Identität zuerst: Inventare hängen an der summonerId, Emotes am Account.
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

    // Fallback-Ketten je Kategorie (primär → älter). owned-champions-minimal
    // trägt die Skins verschachtelt je Champion — parse_collection_skins
    // versteht beide Formen.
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

    // Skin-Metadaten brauchen die Skin-Kette selbst — in denselben Future
    // gepackt, damit alle vier Ketten parallel laufen.
    let skins_fut = async {
        let meta = skin_meta()
            .await
            .unwrap_or(Value::Object(serde_json::Map::new()));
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
    // Ward-/Emote-/Icon-Metadaten (Namen/Events/Bilder) parallel nachziehen —
    // alle best-effort: ohne sie bleiben es ID-Einträge, nichts wird erfunden.
    let (wmeta, emeta, imeta) =
        futures_util::future::join3(ward_meta(), emote_meta(), icon_meta()).await;

    let mut out = serde_json::Map::new();
    if let Some((list, total)) = skins {
        if !list.is_empty() {
            out.insert("totalSkins".into(), json!(total));
            out.insert("skins".into(), Value::Array(list));
        }
    }
    // „Alle Skins anzeigen": Gesamtkatalog aus dem ohnehin gecachten
    // CDragon-Bestand — nur auf explizite Anforderung (Payload-Größe).
    if catalog.unwrap_or(false) {
        let cat = catalog_from_meta(&skin_meta_value);
        if !cat.is_empty() {
            out.insert("catalog".into(), Value::Array(cat));
        }
    }
    if let Some(icons) = &icons {
        let list = enrich_inventory_ids(icons, imeta.as_ref(), "iconPath", None);
        if !list.is_empty() {
            out.insert("icons".into(), Value::Array(list));
        }
    }
    if let Some(wards) = &wards {
        let list =
            enrich_inventory_ids(wards, wmeta.as_ref(), "wardImagePath", Some("description"));
        if !list.is_empty() {
            out.insert("wards".into(), Value::Array(list));
        }
    }
    if let Some(emotes) = &emotes {
        let list = enrich_inventory_ids(emotes, emeta.as_ref(), "inventoryIcon", None);
        if !list.is_empty() {
            out.insert("emotes".into(), Value::Array(list));
        }
    }
    Value::Object(out)
}

/// Ein Sammlungs-Bild als data-URI laden — streng auf den CDragon-CDN
/// begrenzt (SSRF-Schutz): Der Host ist in der App-CSP für <img> nicht
/// erlaubt, Ward-Embleme laufen deshalb durchs Backend. Missbrauch mit
/// anderen URLs endet in einem Fehler, nicht in einem Request.
#[tauri::command]
pub async fn get_collection_asset(app: AppHandle, url: String) -> Result<String, String> {
    const MAX_ASSET_BYTES: u64 = 5 * 1024 * 1024;
    let parsed = reqwest::Url::parse(&url).map_err(|_| "Asset-URL ungültig".to_string())?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("cdn.communitydragon.org")
        || parsed.port_or_known_default() != Some(443)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Asset-URL nicht erlaubt".into());
    }
    // AppHandle nur für die Verbindung zum Lebenszyklus — kein State nötig,
    // aber die Signatur hält die Tür für Caching über AppState offen.
    let _ = &app;
    // Bilder sind bereits komprimiert; ohne Transportkompression bleibt die
    // Content-Length-Grenze vor dem Download prüfbar.
    let resp = crate::recommendations::http()
        .get(parsed)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    if resp.url().scheme() != "https"
        || resp.url().host_str() != Some("cdn.communitydragon.org")
        || resp.url().port_or_known_default() != Some(443)
    {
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
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err("Asset ist zu groß".into());
    }
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

/// Watcher starten: Data-Dragon-Metadaten laden, den Live-Client pollen und die
/// LCU-Verbindung über ihre gesamte Lebensdauer betreuen. Läuft bis Prozessende.
pub(crate) async fn run(app: AppHandle, champs: ChampMap) {
    tauri::async_runtime::spawn(crate::data_dragon::load(champs.clone(), app.clone()));
    tauri::async_runtime::spawn(poll_live_client(app.clone()));
    lcu_lifecycle(app, champs).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- Saison-Ränge & Sammlung (Profil v2) ------------------------------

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
        // Solo: aktuell + vorherige; Flex: nur aktuell (NONE fällt weg);
        // TFT-Queue wird ignoriert.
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
        // Ohne ownership-Feld zählt der Eintrag als besessen (Inventar ≠ Katalog).
        assert_eq!(out[0]["skinId"], json!(103014));
        assert_eq!(out[0]["championId"], json!(103));
        assert_eq!(out[0]["num"], json!(14));
        assert_eq!(out[0]["rarity"], json!("epic"));
        assert_eq!(out[1]["rarity"], json!("legendary"));
    }

    #[test]
    fn id_inventory_shapes() {
        // Root-Array …
        assert_eq!(
            parse_id_inventory(&json!([{"id": 29}, {"itemId": 7}])),
            vec![29, 7]
        );
        // … und unter einem einzelnen Objekt-Key versteckt.
        let wrapped = json!({ "icons": [ { "profileIconId": 5062 }, { "id": 10 } ] });
        assert_eq!(parse_id_inventory(&wrapped), vec![5062, 10]);
        assert!(parse_id_inventory(&json!({ "nope": 1 })).is_empty());
    }

    #[test]
    fn id_inventory_flat_ints_items_wrapper_and_ownership() {
        // lol-collections liefert flache Int-Listen …
        assert_eq!(parse_id_inventory(&json!([29, 7, 5062])), vec![29, 7, 5062]);
        // … die v2-Inventare einen { items: […] }-Wrapper mit itemId.
        let v2 = json!({ "items": [ { "itemId": 29 }, { "itemId": 5062 } ] });
        assert_eq!(parse_id_inventory(&v2), vec![29, 5062]);
        // Explizit nicht besessene Einträge fliegen raus.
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
        // lol-collections: flaches Array nackter Skin-IDs.
        let flat = json!([103014, 222004, 103016]);
        let out = parse_collection_skins(&flat, &meta);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["name"], json!("Star Guardian Ahri"));
        assert_eq!(out[1]["championId"], json!(222));
        // Basis-Skins (num 0) sind kein Besitz — auch nicht in flachen Listen.
        let with_base = json!([103000, 222004]);
        assert_eq!(parse_collection_skins(&with_base, &meta).len(), 1);
        // v2-Inventar: { items: […] }-Wrapper.
        let wrapped = json!({ "items": [ { "itemId": 103014 }, { "itemId": 222004 } ] });
        assert_eq!(parse_collection_skins(&wrapped, &meta).len(), 2);
        // owned-champions-minimal: Skins verschachtelt je Champion-Objekt;
        // unbesessene und Basis-Skins darin fallen weg, Doppelte dedupliziert.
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
        // 2025-01-01T00:00:00Z und der Epoch-Ursprung.
        assert_eq!(unix_year(1_785_955_200), 2026);
        assert_eq!(unix_year(1_767_225_599), 2025);
        assert_eq!(unix_year(1_709_208_000), 2024);
        assert_eq!(unix_year(1_735_689_600), 2025);
        assert_eq!(unix_year(0), 1970);
        assert_eq!(unix_year(-1), 1969);
    }

    #[test]
    fn older_season_ends_pick_latest_snapshot_per_year() {
        // Snapshots aufsteigend: 2024 mit zwei Ständen (der spätere gewinnt),
        // 2023 unranked (fällt weg), 2025/2026 gehören der LCU-Antwort.
        let entries = json!([
            { "queue": "solo", "tier": "UNRANKED", "division": "II", "wins": 40, "losses": 38,
              "capturedAt": 1_677_253_200 },               // 2023-01-01 unplatziert ⇒ weg
            { "queue": "solo", "tier": "GOLD", "division": "III",
              "capturedAt": 1_709_208_000 },               // 2024-02-29
            { "queue": "solo", "tier": "GOLD", "division": "I", "wins": 88, "losses": 70,
              "capturedAt": 1_733_020_000 },               // 2024-12-01 ⇒ Endstand 2024
            { "queue": "solo", "tier": "PLATINUM", "division": "IV",
              "capturedAt": 1_735_689_600 },               // 2025-01-01 ⇒ LCU-Sache
            { "queue": "flex", "tier": "UNRANKED",
              "capturedAt": 1_709_208_000 }                // unplatziert ⇒ weg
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
        // Ganz ohne alte Historie: leere Liste.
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
        // Saison absteigend (wie die LCU-Reihenfolge „aktuell zuerst").
        assert_eq!(out[0]["season"], json!("2022"));
        assert_eq!(out[1]["season"], json!("2021"));
        assert_eq!(out[2]["season"], json!("2020"));
    }

    #[test]
    fn collection_skin_chroma_counts_are_measured() {
        // Chroma-Zahl kommt NUR aus der CDragon-chromas-Liste; ohne Liste kein Feld.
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
    fn cdragon_asset_url_maps_and_lowercases() {
        assert_eq!(
            cdragon_asset_url("/lol-game-data/assets/ASSETS/Loadouts/SummonerEmotes/Emote.png").as_deref(),
            Some("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/assets/loadouts/summoneremotes/emote.png")
        );
        // Fremde Pfade werden NICHT gemappt (kein Freiform-Hotlinking).
        assert!(cdragon_asset_url("https://evil.example/x.png").is_none());
        assert!(cdragon_asset_url("").is_none());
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
        // Unbekannte ID: nacktes { id } — nichts erfinden.
        assert_eq!(out[1], json!({ "id": 99 }));
        // Ganz ohne Metadaten (offline): alle Einträge nackt.
        let bare = enrich_inventory_ids(&[7], None, "inventoryIcon", None);
        assert_eq!(bare[0], json!({ "id": 7 }));
        // Profil-Icons: Quelle führt nur id + iconPath — Eintrag bekommt img,
        // aber weder name noch group (nichts erfinden, §9).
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
        // Basis-Skin fällt weg; Sortierung Champion (1 vor 103), dann Nummer.
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["championId"], json!(1));
        assert_eq!(out[1]["skinId"], json!(103014));
        assert_eq!(out[1]["num"], json!(14));
        assert_eq!(out[1]["chromas"], json!(1));
    }
    use std::collections::VecDeque;
    // Die Parser-Tests sitzen noch hier, obwohl ihre Funktionen nach
    // profile_parser umgezogen sind — sie ziehen im Folge-Commit mit um.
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

    /// Minimal-Spiel im LCU-Match-History-Format (nur die von
    /// parse_profile_matches gelesenen Felder).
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
        // Absichtlich unsortiert geliefert — die Ausgabe muss trotzdem nach
        // gameCreation absteigend stehen.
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
        // Vollständige Feldabbildung am neuesten Spiel prüfen.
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
        // Kein goldEarden, kein gameMode, nur ein Minion-Feld vorhanden.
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
        // Neuestes zuerst: gameCreation 1059 → championId 159.
        assert_eq!(out[0]["championId"], json!(159));
    }

    #[test]
    fn profile_matches_empty_when_no_games_array() {
        assert!(parse_profile_matches(&json!({}), "ME").is_empty());
    }

    #[test]
    fn profile_matches_carries_game_id_when_present() {
        // gameId muss durchgereicht werden (fürs Aufklappen), fehlt er, bleibt er weg.
        let mut g = game(1000, 1, "ME", 111, true);
        g["gameId"] = json!(555000);
        let mh = json!({ "games": { "games": [g, game(2000, 1, "ME", 222, false)] }});
        let out = parse_profile_matches(&mh, "ME");
        // Neuestes zuerst (2000) hat keinen gameId → Feld fehlt; das ältere schon.
        assert!(out[0].get("gameId").is_none(), "kein gameId ⇒ Feld fehlt");
        assert_eq!(out[1]["gameId"], json!(555000));
    }

    #[test]
    fn match_detail_maps_full_contract() {
        // Zwei Teilnehmer verschiedener Teams, voll bestückt — prüft die komplette
        // Vertragsform: Items filtern 0-Slots, Runen-Shape, beide Namensvarianten,
        // cs-Summe, Spells am Teilnehmer.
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
        // Nur belegte Item-Slots (>0), in Slot-Reihenfolge — die 0-Slots 3..5 raus,
        // der belegte Trinket-Slot 6 (3340) bleibt hinten dran.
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
        assert_eq!(p2["name"], json!("BravoLegacy")); // Fallback summonerName
        assert!(
            p2.get("puuid").is_none(),
            "kein puuid in der Identität ⇒ Feld fehlt"
        );
        assert_eq!(p2["win"], json!(false));
        assert_eq!(p2["cs"], json!(200)); // 200 + 0 (neutralMinionsKilled 0)
        assert_eq!(p2["items"], json!([6653])); // nur ein belegter Slot
        assert_eq!(p2["spells"], json!([4])); // spell2Id 0 fällt weg
        assert_eq!(p2["runes"]["perks"], json!([8214])); // perk1..5 fehlen → nur perk0
    }

    #[test]
    fn match_detail_omits_missing_fields_without_panic() {
        // Teilnehmer ohne stats-Objekt und ohne Identität: skalare Stats-Keys
        // fallen weg, runes und cs fehlen, Items/Spells leer — kein Panic.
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
        assert_eq!(p["items"], json!([])); // keine Items
        assert_eq!(p["spells"], json!([])); // keine Spells
        game["participants"][0]["stats"] =
            json!({ "totalMinionsKilled": 0, "neutralMinionsKilled": 0 });
        assert_eq!(parse_match_detail(&game)["participants"][0]["cs"], json!(0));
    }

    #[test]
    fn match_timeline_maps_items_skills_and_undo() {
        // Zwei Teilnehmer, Kauf/Verkauf, ein ITEM_UNDO (undoner Kauf verschwindet),
        // ein EVOLVE-Skill (fällt raus) und kaputte Events (fehlende Pflichtfelder).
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
                { "type": "ITEM_PURCHASED", "participantId": 99, "timestamp": 2500 }, // itemId fehlt → skip
                { "type": "ITEM_PURCHASED", "itemId": 2003, "timestamp": 2600 },      // participantId fehlt → skip
            ]},
        ]});
        let out = parse_match_timeline(&tl);
        let parts = &out["participants"];

        // Teilnehmer 1: Kauf 3340 wieder rückgängig, nur 1055 bleibt; zwei Normal-Skills.
        let p1 = &parts["1"];
        assert_eq!(
            p1["items"],
            json!([{ "t": 1000, "itemId": 1055, "kind": "buy" }])
        );
        assert_eq!(
            p1["skills"],
            json!([{ "t": 1100, "slot": 2 }, { "t": 2400, "slot": 1 }])
        );

        // Teilnehmer 2: Kauf + Verkauf desselben Items; EVOLVE-Skill fällt weg.
        let p2 = &parts["2"];
        assert_eq!(
            p2["items"],
            json!([
                { "t": 1200, "itemId": 1054, "kind": "buy" },
                { "t": 2200, "itemId": 1054, "kind": "sell" },
            ])
        );
        assert_eq!(p2["skills"], json!([]));

        // Kaputte Events (fehlende Pflichtfelder) erzeugen keinen Teilnehmer.
        assert!(
            parts.get("99").is_none(),
            "Kauf ohne itemId ⇒ kein Teilnehmer"
        );
    }

    #[test]
    fn match_timeline_undo_sell_and_no_match() {
        // ITEM_UNDO per afterId macht einen Verkauf rückgängig; ein Undo, das
        // nichts trifft, wird ignoriert (der Kauf bleibt stehen).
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
        // Frames ohne verwertbare Events ⇒ leeres participants-Objekt (NICHT Null;
        // Null ist allein die „nicht abrufbar"-Antwort des Netz-Teils).
        let tl = json!({ "frames": [ { "events": [] } ] });
        assert_eq!(parse_match_timeline(&tl), json!({ "participants": {} }));
        // Ganz ohne frames-Array: ebenfalls leeres Objekt statt Panic.
        assert_eq!(
            parse_match_timeline(&json!({})),
            json!({ "participants": {} })
        );
    }

    #[test]
    fn live_poll_backoff_ramps_and_caps() {
        // Läuft ein Spiel (streak 0): unverändert der gewohnte 1s-Takt.
        assert_eq!(live_poll_backoff(0), Duration::from_secs(1));
        // Steigt mit anhaltendem Leerlauf …
        assert_eq!(live_poll_backoff(3), Duration::from_secs(2));
        assert_eq!(live_poll_backoff(6), Duration::from_secs(3));
        // … und deckelt bei 5s, auch nach sehr langem Leerlauf.
        assert_eq!(live_poll_backoff(12), Duration::from_secs(5));
        assert_eq!(live_poll_backoff(1000), Duration::from_secs(5));
        // Deckel auch am u32-Rand: Streak-Cap verhindert, dass die Pause bei
        // sehr grossem Zaehler unerwartet gross wird statt auf 5s zu bleiben.
        assert_eq!(live_poll_backoff(u32::MAX), Duration::from_secs(5));
    }

    #[test]
    fn lcu_idle_backoff_ramps_and_caps() {
        // Kein Client seit Kurzem: unverändert der gewohnte 5s-Takt.
        assert_eq!(lcu_idle_backoff(0), Duration::from_secs(5));
        // Steigt mit anhaltendem Leerlauf …
        assert_eq!(lcu_idle_backoff(3), Duration::from_secs(10));
        assert_eq!(lcu_idle_backoff(6), Duration::from_secs(15));
        // … und deckelt bei 30s, auch nach sehr langem Leerlauf (App im Tray,
        // League gar nicht installiert/gestartet).
        assert_eq!(lcu_idle_backoff(15), Duration::from_secs(30));
        assert_eq!(lcu_idle_backoff(10_000), Duration::from_secs(30));
        // Regression: bei sehr grossem Streak lief `5 * (1 + streak / 3)` ohne
        // Streak-Cap in den u32-Overflow (Release: stille Wrap auf eine zu
        // kurze Pause; Debug: Panic). Jetzt wird der Streak erst gedeckelt,
        // dann multipliziert — siehe lcu_client::tests::lcu_idle_streak_reset...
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

        // Vorsaison: Tier + Division werden übernommen.
        let placed = ranked_queue(&json!({
            "tier": "DIAMOND", "division": "IV", "leaguePoints": 12,
            "previousSeasonEndTier": "PLATINUM", "previousSeasonEndDivision": "I"
        }))
        .expect("ranked");
        assert_eq!(placed["prevSeasonEndTier"], json!("PLATINUM"));
        assert_eq!(placed["prevSeasonEndDivision"], json!("I"));

        // Vorsaison "NONE" ⇒ Tier fällt weg; die Division hängt am Tier und fällt
        // deshalb ebenfalls weg, obwohl sie belegt ist.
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

        // Vorsaison-Tier da, Division "NA" (Master+) ⇒ nur das Tier bleibt.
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
        // Flaches Summoner-Objekt mit allen Feldern → alle 1:1 übernommen.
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
        // Array-Antwort → erstes Element; gameName/tagLine aus der alias-Form;
        // displayName fällt auf den aufgelösten gameName zurück.
        let v = json!([
            { "puuid": "p1", "alias": { "gameName": "Alpha", "tagLine": "EUW" }, "summonerLevel": 30 },
            { "puuid": "p2" }
        ]);
        let out = parse_summoner_search(&v);
        assert_eq!(out["puuid"], json!("p1"));
        assert_eq!(out["gameName"], json!("Alpha"));
        assert_eq!(out["tagLine"], json!("EUW"));
        assert_eq!(out["displayName"], json!("Alpha")); // Fallback auf gameName
        assert_eq!(out["summonerLevel"], json!(30));
        assert!(out.get("profileIconId").is_none());
    }

    #[test]
    fn summoner_search_null_without_puuid() {
        // RPC-Fehlerobjekt, leerer puuid und leeres Array ⇒ jeweils Null.
        assert!(parse_summoner_search(&json!({ "errorCode": "RPC_ERROR" })).is_null());
        assert!(parse_summoner_search(&json!({ "puuid": "" })).is_null());
        assert!(parse_summoner_search(&json!([])).is_null());
    }

    #[test]
    fn summoner_search_omits_missing_fields_without_panic() {
        // Nur puuid vorhanden: alle optionalen Felder fehlen, kein Panic.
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
        // Kein queueMap / beide unranked ⇒ None (ganzer ranked-Block fällt weg).
        assert!(parse_ranked_by_queuemap(&json!({})).is_none());
        assert!(parse_ranked_by_queuemap(&json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "NONE" }, "RANKED_FLEX_SR": {}
        }}))
        .is_none());
    }

    #[test]
    fn mastery_top5_sorts_by_points_and_caps() {
        // Absichtlich unsortiert + mehr als 5 → Top 5 nach Punkten absteigend.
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
        assert_eq!(out[0]["championId"], json!(2)); // 900 Punkte zuerst
        assert_eq!(out[0]["points"], json!(900));
        assert_eq!(out[0]["level"], json!(7));
        // Top 5 nach Punkten: 900,600,500,400,100 → das 6. (50 Punkte) fällt raus.
        assert_eq!(out[4]["championId"], json!(1)); // 100 = niedrigste der Top 5
                                                    // Eintrag ohne championId fällt weg (nichts erfinden), kein Panic.
        let sparse = parse_mastery_top5(&json!([{ "championPoints": 10 }]));
        assert!(sparse.is_empty());
        assert!(parse_mastery_top5(&json!({})).is_empty()); // kein Array ⇒ leer
    }

    #[test]
    fn foreign_profile_maps_full_contract() {
        // Fremdes Profil mit allen Abschnitten → gleiche Form wie das eigene
        // Profil: Identität, ranked { solo, flex }, mastery (sortiert), matches.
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
        // Identität (Feldnamen wie im eigenen Profil). Die PUUID bleibt die
        // stabile lokale Cache-ID, während Name/Tag geändert werden können.
        assert_eq!(out["puuid"], json!("ME"));
        assert_eq!(out["gameName"], json!("Alpha"));
        assert_eq!(out["tagLine"], json!("EUW"));
        assert_eq!(out["level"], json!(250));
        assert_eq!(out["profileIconId"], json!(4321));
        // Ranked solo/flex über den gemeinsamen ranked_queue-Mapper.
        assert_eq!(out["ranked"]["solo"]["tier"], json!("GOLD"));
        assert_eq!(out["ranked"]["solo"]["lp"], json!(45));
        assert_eq!(out["ranked"]["flex"]["tier"], json!("SILVER"));
        // Mastery nach Punkten absteigend (200k vor 100k).
        assert_eq!(out["mastery"][0]["championId"], json!(20));
        assert_eq!(out["mastery"][1]["championId"], json!(10));
        // Matches: neuestes zuerst (gameCreation 3000 → championId 333).
        assert_eq!(out["matches"].as_array().expect("matches").len(), 2);
        assert_eq!(out["matches"][0]["championId"], json!(333));
    }

    #[test]
    fn foreign_profile_omits_missing_sections_without_panic() {
        // Identität ohne Namensfelder + alle Zusatzabschnitte leer/None: nur ein
        // (leeres) Objekt, keine Sektions-Keys, kein Panic.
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

        // Vorhandene, aber inhaltsleere Abschnitte (unranked, leere Mastery, kein
        // games-Array) fallen ebenfalls weg — nichts erfinden, kein Panic.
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
}
