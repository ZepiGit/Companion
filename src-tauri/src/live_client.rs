use crate::data_dragon::{ChampInfo, ChampMap};
use crate::local_http::local_client;
use crate::lock_ext::{LockExt, RwLockExt};
use crate::state::{AppState, LoadingState, QueueModeState};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

use crate::game_watcher::live_poll_backoff;
use crate::overlay_window::{assert_overlay_on_top, hide_overlay, show_overlay};
use std::time::Duration;

/// Pollt die Live Client Data API (existiert nur während laufender Partie).
/// Unabhängig vom LCU — deckt auch "Client gecrasht, Spiel läuft" ab.
pub(crate) async fn poll_live_client(app: AppHandle) {
    let state = app.state::<AppState>();
    let http = local_client();
    let mut in_game = false;
    let mut idle_streak: u32 = 0;
    let mut session = LiveSession::default();

    loop {
        let request_generation = state.loading.lock_recover().generation;
        let request_queue_generation = state.queue_generation.load(Ordering::SeqCst);
        match http.get(LIVE_CLIENT_URL).send().await {
            Ok(resp) if resp.status().is_success() => {
                let Ok(v) = resp.json::<Value>().await else {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                };
                if !live_reply_is_current(&state, request_generation, request_queue_generation) {
                    continue;
                }
                idle_streak = 0;
                let game_time = v["gameData"]["gameTime"].as_f64().unwrap_or(0.0);
                // Port 2999 antwortet schon während des Ladens. Erst eine
                // positive Spieluhr ist Spielstart, niemals die bloße Verbindung.
                if game_time <= 0.0 || !game_time.is_finite() {
                    if game_time.is_finite() {
                        session.observe_boundary(true);
                    }
                    crate::loadscreen_manager::sync_window(&app);
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    continue;
                }
                // Identität vor mark_game_started bestimmen: der Ladebildschirm
                // räumt danach absichtlich seinen Roster ab.
                let active = &v["activePlayer"];
                let players = v["allPlayers"].as_array();
                let me_player = active_player(&v);
                let champion_id = {
                    let champs = app.state::<ChampMap>();
                    let map = champs.read_recover();
                    me_player.and_then(|player| champion_id(player, &map))
                };
                let queue = state.queue_mode.lock_recover().clone();
                session.observe(
                    game_time,
                    v["gameData"]["gameId"].as_i64().filter(|id| *id > 0),
                    request_queue_generation,
                );
                let connected = state.current_lcu.lock_recover().is_some();
                let binding = session.bind_lcu(&v, &queue, champion_id, connected);
                let mut context = {
                    let loading = state.loading.lock_recover();
                    live_context_bound(&v, &queue, &loading, binding)
                };
                context["sessionKey"] = json!(session.key());
                context["championId"] = json!(champion_id);
                if !live_reply_is_current(&state, request_generation, request_queue_generation) {
                    continue;
                }
                crate::loadscreen_manager::mark_game_started(&app);
                if !in_game {
                    in_game = true;
                    state
                        .in_game
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    if crate::win_overlay::league_game_is_foreground() {
                        show_overlay(&app);
                    }
                }
                // Reassert + Vollbild-Check (Overlay/Ladebildschirm ans Topmost-
                // Band). Nur wenn kein LoL-Spielfenster gefunden wird, der
                // bisherige einfache Overlay-Toggle als Fallback.
                if !crate::win_overlay::reassert_and_check(&app) {
                    assert_overlay_on_top(&app);
                }
                let game_mode = context["gameMode"].as_str().unwrap_or("").to_string();
                let mode = context["mode"].as_str().unwrap_or("UNKNOWN").to_string();
                let gold = v["activePlayer"]["currentGold"].as_f64().unwrap_or(0.0);
                // Champion + Items stehen nicht in activePlayer, sondern in
                // allPlayers. Aktiven Spieler robust finden: neuere Clients
                // liefern riotId/riotIdGameName statt (oft leerem) summonerName.
                // Zuerst die EINDEUTIGE riotId ("Name#TAG") matchen — der
                // tag-lose Name könnte sonst zwei gleichnamige Spieler verwechseln.
                let champ = me_player
                    .and_then(|p| p["championName"].as_str())
                    .unwrap_or("?");
                let items: Vec<i64> = me_player
                    .and_then(|p| p["items"].as_array())
                    .map(|arr| arr.iter().filter_map(|i| i["itemID"].as_i64()).collect())
                    .unwrap_or_default();
                // Inventar mit Stückzahl (count) — nötig, um Käufe von
                // stapelbaren Verbrauchsgütern (Tränke) zu erkennen. Die flache
                // items-Liste oben bleibt für bestehende Nutzer unverändert.
                let inventory: Vec<Value> = me_player
                    .and_then(|p| p["items"].as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|i| {
                                Some(json!({
                                    "id": i["itemID"].as_i64()?,
                                    "count": i["count"].as_i64().unwrap_or(1),
                                }))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !live_reply_is_current(&state, request_generation, request_queue_generation) {
                    continue;
                }
                // Team des aktiven Spielers (ORDER/CHAOS) — direkt vom bekannten
                // me_player, damit das Overlay Death-Timer eindeutig als
                // Team/Gegner einfärbt (kein fehleranfälliges Champion-Matching).
                let my_team = me_player.and_then(|p| p["team"].as_str()).unwrap_or("");
                // Eigene Lane (TOP/JUNGLE/MIDDLE/BOTTOM/UTILITY) direkt aus der
                // Live-Client-API — anders als der LCU-Champ-Select verrät sie auch
                // die GEGNERISCHE Zuordnung (pro Spieler unten in `players`), sobald
                // die Partie wirklich läuft. Grundlage für die automatische
                // Lane-Gegner-Erkennung im Compare-Tab. Leer in ARAM/Arena/Custom.
                let my_position = if mode == "RIFT" {
                    me_player
                        .and_then(|p| p["position"].as_str())
                        .and_then(crate::game_context::role)
                } else {
                    None
                };
                context["role"] = json!(my_position);
                // Der bestehende Detektor prüft weiterhin die strikte Augment-Queue.
                crate::augment_overlay::on_live(
                    &app,
                    &game_mode,
                    champ,
                    me_player
                        .and_then(|p| p["rawChampionName"].as_str())
                        .unwrap_or(""),
                    &context,
                );
                // Alle Spieler (read-only Scoreboard-Äquivalent): Champion, Team,
                // Position, Level, Respawn-Restzeit und Item-Gold (Summe der
                // getragenen Items, direkt aus den price-Feldern). Speist
                // Death-Timer, Item-Wert-Differenz und die Compare-Tab-Erkennung.
                // respawn>0 ⇒ tot.
                let players: Vec<Value> = players
                    .map(|ps| ps.iter().map(|p| player_summary(p, &mode)).collect())
                    .unwrap_or_default();
                // Objektiv-/Inhibitor-Events (für die Respawn-Timer). Nur Namen mit
                // fixer Respawn-Dauer; das Overlay rechnet die Restzeit live gegen
                // gameTime. Herald respawnt nicht → nicht weitergereicht.
                let events: Vec<Value> = v["events"]["Events"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|e| {
                                let name = e["EventName"].as_str()?;
                                if !matches!(name, "DragonKill" | "BaronKill" | "InhibKilled") {
                                    return None;
                                }
                                Some(json!({
                                    "name": name,
                                    "time": e["EventTime"].as_f64().unwrap_or(0.0),
                                    "dragon": e["DragonType"].as_str().unwrap_or(""),
                                    "inhib": e["InhibKilled"].as_str().unwrap_or(""),
                                }))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                // Eigene Skill-Level (Q/W/E/R) + Champion-Level für die
                // Skill-Order-Empfehlung (welcher Skill als Nächstes hochzuleveln).
                let ab = &active["abilities"];
                let abilities = json!({
                    "Q": ab["Q"]["abilityLevel"].as_i64().unwrap_or(0),
                    "W": ab["W"]["abilityLevel"].as_i64().unwrap_or(0),
                    "E": ab["E"]["abilityLevel"].as_i64().unwrap_or(0),
                    "R": ab["R"]["abilityLevel"].as_i64().unwrap_or(0),
                    "level": active["level"].as_i64().unwrap_or(0),
                });
                let _ = app.emit(
                    "live",
                    json!({
                        "inGame": true,
                        "gameTime": game_time,
                        "gameMode": game_mode,
                        "mode": mode,
                        "queueId": context["queueId"],
                        "mapId": context["mapId"],
                        "gameId": context["gameId"],
                        "gamePatch": context["gamePatch"],
                        "modeVariant": context["modeVariant"],
                        "contextGeneration": context["contextGeneration"],
                        "sessionKey": context["sessionKey"],
                        "championId": champion_id,
                        "role": my_position,
                        "gold": gold,
                        "champion": champ,
                        "items": items,
                        "inventory": inventory,
                        "team": my_team,
                        "position": my_position,
                        "players": players,
                        "events": events,
                        "abilities": abilities
                    }),
                );
            }
            _ => {
                if !live_reply_is_current(&state, request_generation, request_queue_generation) {
                    continue;
                }
                // Kein Spiel (oder Endpunkt weg) — Fehlversuch zählen, damit
                // live_poll_backoff die Pause verlängert statt ewig im
                // Sekundentakt gegen den toten Port zu feuern.
                idle_streak = idle_streak.saturating_add(1);
                session.observe_boundary(false);
                if in_game {
                    in_game = false;
                    state
                        .in_game
                        .store(false, std::sync::atomic::Ordering::Relaxed);
                    // Einzelne API-Ausfälle reaktivieren niemals den Ladebildschirm.
                    // Nur die nächste echte ChampSelect-/gameId-Sitzung setzt zurück.
                    hide_overlay(&app);
                    crate::augment_overlay::on_game_end(&app);
                    let _ = app.emit("live", json!({ "inGame": false }));
                }
            }
        }
        tokio::time::sleep(live_poll_backoff(idle_streak)).await;
    }
}

const LIVE_CLIENT_URL: &str = "https://127.0.0.1:2999/liveclientdata/allgamedata";

fn live_reply_is_current(state: &AppState, loading_generation: u64, queue_generation: u64) -> bool {
    state.loading.lock_recover().generation == loading_generation
        && state.queue_generation.load(Ordering::SeqCst) == queue_generation
}

#[cfg(test)]
fn live_context(data: &Value, queue: &QueueModeState, loading: &LoadingState) -> Value {
    live_context_bound(data, queue, loading, None)
}

/// Native Live-Daten enthalten meist keine ID. Nur die zuvor geprüfte LCU-
/// Bindung darf deren echte ID ergänzen; direkte API-Felder behalten Vorrang.
fn live_context_bound(
    data: &Value,
    queue: &QueueModeState,
    loading: &LoadingState,
    binding: Option<i64>,
) -> Value {
    let game = &data["gameData"];
    let game_id = game["gameId"].as_i64().filter(|id| *id > 0).or(binding);
    let same_queue = game_id.is_some() && game_id == queue.game_id;
    let same_loading = game_id.is_some_and(|id| id == loading.game_id);
    let queue_id = game["queueId"]
        .as_i64()
        .or_else(|| same_queue.then_some(queue.queue_id).flatten());
    let map_id = game["mapNumber"]
        .as_i64()
        .or_else(|| game["mapId"].as_i64())
        .filter(|id| *id > 0)
        .or_else(|| same_queue.then_some(queue.map_id).flatten())
        .or_else(|| same_loading.then_some(loading.map_id).flatten());
    let raw_mode = game["gameMode"]
        .as_str()
        .filter(|raw| !raw.is_empty())
        .or_else(|| {
            same_queue
                .then_some(queue.mode.as_str())
                .filter(|raw| !raw.is_empty())
        })
        .or_else(|| same_loading.then_some(loading.mode.as_deref()).flatten())
        .unwrap_or("");
    let game_patch = game["gameVersion"]
        .as_str()
        .or_else(|| game["gamePatch"].as_str())
        .filter(|patch| !patch.is_empty())
        .or_else(|| same_queue.then_some(queue.game_patch.as_deref()).flatten());
    let mode_variant = game["modeVariant"]
        .as_str()
        .filter(|variant| !variant.is_empty())
        .or_else(|| {
            same_queue
                .then_some(queue.mode_variant.as_deref())
                .flatten()
        });
    json!({"gameId":game_id,"queueId":queue_id,"mapId":map_id,"gameMode":raw_mode,
        "gamePatch":game_patch,"contextGeneration":queue.generation,
        "modeVariant":mode_variant,
        "mode":crate::game_context::mode_with_map(queue_id, raw_mode, map_id)})
}

fn active_player(data: &Value) -> Option<&Value> {
    let active = &data["activePlayer"];
    let players = data["allPlayers"].as_array()?;
    for field in ["riotId", "riotIdGameName", "summonerName"] {
        let Some(value) = active[field].as_str().filter(|value| !value.is_empty()) else {
            continue;
        };
        let mut matches = players.iter().filter(|player| {
            player[field].as_str() == Some(value)
                && !matches!((active["riotId"].as_str(), player["riotId"].as_str()),
                    (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() && a != b)
        });
        if let Some(player) = matches.next() {
            return if matches.next().is_none() {
                Some(player)
            } else {
                None
            };
        }
    }
    None
}

fn champion_id(player: &Value, champs: &HashMap<i64, ChampInfo>) -> Option<i64> {
    if let Some(id) = player["championId"]
        .as_i64()
        .or_else(|| player["championID"].as_i64())
        .filter(|id| *id > 0)
    {
        return Some(id);
    }
    let slug = player["rawChampionName"]
        .as_str()
        .and_then(|raw| raw.strip_prefix("game_character_displayname_"));
    let name = player["championName"]
        .as_str()
        .filter(|name| !name.is_empty());
    let mut matches = champs.iter().filter(|(_, info)| {
        slug.is_some_and(|slug| info.slug.eq_ignore_ascii_case(slug))
            || (slug.is_none() && name.is_some_and(|name| info.name == name))
    });
    let (&id, _) = matches.next()?;
    (matches.next().is_none() && id > 0).then_some(id)
}

/// Lokaler Sitzungszähler ist keine Riot-gameId. Er trennt auch zwei Partien
/// ohne LCU/ID bei zurückgesetzter Spieluhr, ohne kurze HTTP-Ausfälle als neue
/// Partie zu erfinden. LCU-Generationen entwerten den alten Kontext zusätzlich.
#[derive(Default)]
struct LiveSession {
    epoch: u64,
    game_time: Option<f64>,
    game_id: Option<i64>,
    queue_generation: u64,
    last_bound_game_id: Option<i64>,
    last_bound_generation: Option<u64>,
    retired_game_id: Option<i64>,
    boundary_observed: bool,
}

impl LiveSession {
    fn observe(&mut self, game_time: f64, game_id: Option<i64>, queue_generation: u64) {
        let clock_reset = self.game_time.is_some_and(|previous| game_time < previous);
        if clock_reset {
            self.observe_boundary(true);
        }
        if self.game_time.is_none()
            || clock_reset
            || matches!((self.game_id, game_id), (Some(old), Some(new)) if old != new)
            || self.queue_generation != queue_generation
        {
            self.epoch += 1;
        }
        self.game_time = Some(game_time);
        self.game_id = game_id;
        self.queue_generation = queue_generation;
    }

    fn observe_boundary(&mut self, clock_reset: bool) {
        self.boundary_observed = true;
        if clock_reset {
            self.retired_game_id = self.last_bound_game_id;
        }
    }

    fn bind_lcu(
        &mut self,
        data: &Value,
        queue: &QueueModeState,
        champion_id: Option<i64>,
        connected: bool,
    ) -> Option<i64> {
        let game_id = queue.game_id.filter(|id| *id > 0)?;
        if !connected
            || queue.generation != self.queue_generation
            || !matches!(
                queue.phase.as_str(),
                "GameStart" | "InProgress" | "Reconnect"
            )
            || !(queue.draft_transition || queue.own_roster_proven)
            || champion_id.filter(|id| *id > 0).is_none()
            || champion_id != queue.local_champion_id
            || self.retired_game_id == Some(game_id)
        {
            return None;
        }
        let game = &data["gameData"];
        let raw = game["gameMode"].as_str().filter(|mode| !mode.is_empty())?;
        let map = game["mapNumber"]
            .as_i64()
            .or_else(|| game["mapId"].as_i64())
            .filter(|id| *id > 0)?;
        if queue.map_id != Some(map)
            || game
                .get("mapId")
                .filter(|value| !value.is_null())
                .is_some_and(|value| value.as_i64() != Some(map))
            || game
                .get("queueId")
                .filter(|value| !value.is_null())
                .is_some_and(|value| value.as_i64() != queue.queue_id)
            || game
                .get("gameId")
                .filter(|value| !value.is_null())
                .is_some_and(|value| value.as_i64() != Some(game_id))
            || matches!((queue.mode_variant.as_deref(), game["modeVariant"].as_str()), (Some(a), Some(b)) if a != b)
        {
            return None;
        }
        let mode = crate::game_context::mode_with_map(queue.queue_id, &queue.mode, queue.map_id);
        if mode == "UNKNOWN"
            || crate::game_context::mode_with_map(queue.queue_id, raw, Some(map)) != mode
        {
            return None;
        }
        // Gleicher Champion + Modus sind keine Partiekennung. Eine neue LCU-ID
        // darf alte, noch laufende Live-Bytes ohne beobachtete Grenze nicht binden.
        if self
            .last_bound_generation
            .is_some_and(|generation| generation != queue.generation)
            && queue.draft_transition
            && (self.last_bound_game_id == Some(game_id) || !self.boundary_observed)
        {
            return None;
        }
        if self
            .last_bound_game_id
            .is_some_and(|previous| previous != game_id)
            && !self.boundary_observed
        {
            return None;
        }
        self.last_bound_game_id = Some(game_id);
        self.last_bound_generation = Some(queue.generation);
        self.boundary_observed = false;
        Some(game_id)
    }

    fn key(&self) -> String {
        format!("live:{}", self.epoch)
    }
}

/// Reine Umwandlung eines `allPlayers[]`-Eintrags in die kompakte Scoreboard-
/// Form fürs Frontend. Eigene Funktion (statt Inline-Closure), damit sie ohne
/// laufenden Live-Client-Server getestet werden kann.
fn player_summary(p: &Value, mode: &str) -> Value {
    let item_gold: i64 = p["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|i| i["price"].as_i64().unwrap_or(0) * i["count"].as_i64().unwrap_or(1))
                .sum()
        })
        .unwrap_or(0);
    json!({
        "champion": p["championName"].as_str().unwrap_or(""),
        "team": p["team"].as_str().unwrap_or(""),
        "position": if mode == "RIFT" { p["position"].as_str().and_then(crate::game_context::role) } else { None },
        "level": p["level"].as_i64().unwrap_or(0),
        "respawn": p["respawnTimer"].as_f64().unwrap_or(0.0),
        "itemGold": item_gold,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_summary_carries_position_and_sums_item_gold() {
        let p = json!({
            "championName": "Jinx",
            "team": "ORDER",
            "position": "BOTTOM",
            "level": 9,
            "respawnTimer": 0.0,
            "items": [{ "price": 300, "count": 1 }, { "price": 400, "count": 2 }]
        });
        let out = player_summary(&p, "RIFT");
        assert_eq!(out["champion"], json!("Jinx"));
        assert_eq!(out["team"], json!("ORDER"));
        assert_eq!(out["position"], json!("ADC"));
        assert_eq!(out["itemGold"], json!(1100));
    }

    #[test]
    fn non_rift_scoreboard_never_exposes_lane_assignments() {
        let player = json!({"championName":"Amumu","team":"CHAOS","position":"JUNGLE"});
        for mode in ["ARAM", "MAYHEM", "ARENA", "UNKNOWN"] {
            assert!(player_summary(&player, mode)["position"].is_null());
        }
        assert!(player_summary(&json!({"championName":"Amumu"}), "RIFT")["position"].is_null());
    }

    // Schema des am 23.09.2026 gelesenen allgamedata.gameData; nur synthetische
    // Testwerte, bewusst KEINE queueId/gameId/Version in der Live-Antwort.
    fn native_live_shape(time: f64) -> Value {
        json!({"gameData":{"gameMode":"KIWI","gameTime":time,"mapName":"Map12",
            "mapNumber":12,"mapTerrain":"Default"},
            "activePlayer":{"riotId":"fixture#TEST"},
            "allPlayers":[{"riotId":"fixture#TEST","championName":"Diana",
                "rawChampionName":"game_character_displayname_Diana","position":""}]})
    }

    fn bound_queue(id: i64, generation: u64) -> QueueModeState {
        QueueModeState {
            generation,
            mode: "KIWI".into(),
            queue_id: Some(3270),
            map_id: Some(12),
            game_id: Some(id),
            local_champion_id: Some(131),
            draft_transition: true,
            phase: "InProgress".into(),
            ..Default::default()
        }
    }

    #[test]
    fn native_shape_binds_actual_lcu_id_without_loading_or_variant_guess() {
        let data = native_live_shape(100.0);
        let queue = bound_queue(99, 7);
        let mut champs = HashMap::new();
        champs.insert(
            131,
            ChampInfo {
                slug: "Diana".into(),
                name: "Diana".into(),
                ..Default::default()
            },
        );
        let champion = champion_id(active_player(&data).unwrap(), &champs);
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        let binding = session.bind_lcu(&data, &queue, champion, true);
        let out = live_context_bound(&data, &queue, &LoadingState::default(), binding);
        assert_eq!(out["gameId"], 99);
        assert_eq!(out["queueId"], 3270);
        assert_eq!(out["mode"], "MAYHEM");
        assert!(out["modeVariant"].is_null());
        assert!(out["gamePatch"].is_null());
    }

    #[test]
    fn fresh_own_roster_can_bind_without_witnessing_draft() {
        let mut data = native_live_shape(100.0);
        data["gameData"]["gameMode"] = json!("CHERRY");
        data["gameData"]["mapNumber"] = json!(30);
        let queue = QueueModeState {
            mode: "CHERRY".into(),
            queue_id: Some(1740),
            map_id: Some(30),
            own_roster_proven: true,
            draft_transition: false,
            ..bound_queue(123, 7)
        };
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        let binding = session.bind_lcu(&data, &queue, Some(131), true);
        let out = live_context_bound(&data, &queue, &LoadingState::default(), binding);
        assert_eq!(out["gameId"], 123);
        assert_eq!(out["queueId"], 1740);
        assert_eq!(out["mode"], "ARENA");
        assert!(out["modeVariant"].is_null());
    }

    #[test]
    fn native_binding_rejects_missing_proof_and_explicit_conflicts() {
        let data = native_live_shape(100.0);
        for (label, queue, champion, connected) in [
            ("stale generation", bound_queue(99, 6), Some(131), true),
            ("no local identity", bound_queue(99, 7), None, true),
            (
                "different local champion",
                bound_queue(99, 7),
                Some(222),
                true,
            ),
            ("LCU disconnected", bound_queue(99, 7), Some(131), false),
            (
                "no actual game ID",
                QueueModeState {
                    game_id: None,
                    ..bound_queue(99, 7)
                },
                Some(131),
                true,
            ),
            (
                "no draft or roster proof",
                QueueModeState {
                    draft_transition: false,
                    ..bound_queue(99, 7)
                },
                Some(131),
                true,
            ),
            (
                "inactive phase",
                QueueModeState {
                    phase: "ChampSelect".into(),
                    ..bound_queue(99, 7)
                },
                Some(131),
                true,
            ),
            (
                "wrong map",
                QueueModeState {
                    map_id: Some(11),
                    ..bound_queue(99, 7)
                },
                Some(131),
                true,
            ),
        ] {
            let mut session = LiveSession::default();
            session.observe(100.0, None, 7);
            assert_eq!(
                session.bind_lcu(&data, &queue, champion, connected),
                None,
                "{label}"
            );
        }
        for (field, value) in [
            ("queueId", json!(450)),
            ("gameId", json!(100)),
            ("gameMode", json!("CHERRY")),
            ("mapId", json!(30)),
            ("mapNumber", json!(30)),
        ] {
            let mut conflicting = data.clone();
            conflicting["gameData"][field] = value;
            let mut session = LiveSession::default();
            session.observe(100.0, None, 7);
            assert_eq!(
                session.bind_lcu(&conflicting, &bound_queue(99, 7), Some(131), true),
                None,
                "{field}"
            );
        }
    }

    #[test]
    fn same_champion_new_generation_needs_live_boundary_and_retires_old_id() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(100.0),
                &bound_queue(99, 7),
                Some(131),
                true
            ),
            Some(99)
        );
        session.observe(101.0, None, 8);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(101.0),
                &bound_queue(99, 8),
                Some(131),
                true
            ),
            None
        );
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(101.0),
                &bound_queue(100, 8),
                Some(131),
                true
            ),
            None
        );
        session.observe(1.0, None, 8);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(1.0),
                &bound_queue(99, 8),
                Some(131),
                true
            ),
            None
        );
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(1.0),
                &bound_queue(100, 8),
                Some(131),
                true
            ),
            Some(100)
        );
    }

    #[test]
    fn clock_reset_and_disconnect_never_reuse_unproved_cached_identity() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(100.0),
                &bound_queue(99, 7),
                Some(131),
                true
            ),
            Some(99)
        );
        session.observe(1.0, None, 7);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(1.0),
                &bound_queue(99, 7),
                Some(131),
                true
            ),
            None
        );
        session.observe_boundary(false);
        session.observe(2.0, None, 8);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(2.0),
                &bound_queue(99, 7),
                Some(131),
                false
            ),
            None
        );
        let reset = QueueModeState {
            generation: 8,
            ..Default::default()
        };
        let binding = session.bind_lcu(&native_live_shape(2.0), &reset, Some(131), true);
        assert!(live_context_bound(
            &native_live_shape(2.0),
            &reset,
            &LoadingState::default(),
            binding
        )["gameId"]
            .is_null());
    }

    #[test]
    fn reconnect_requires_fresh_roster_and_can_restore_the_same_actual_match() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        assert_eq!(
            session.bind_lcu(
                &native_live_shape(100.0),
                &bound_queue(99, 7),
                Some(131),
                true
            ),
            Some(99)
        );
        session.observe(101.0, None, 8);
        let mut reconnect = QueueModeState {
            draft_transition: false,
            phase: "Reconnect".into(),
            ..bound_queue(99, 8)
        };
        assert!(session
            .bind_lcu(&native_live_shape(101.0), &reconnect, Some(131), true)
            .is_none());
        reconnect.own_roster_proven = true;
        assert_eq!(
            session.bind_lcu(&native_live_shape(101.0), &reconnect, Some(131), true),
            Some(99)
        );
    }

    #[test]
    fn only_direct_variant_fields_survive_native_context_binding() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 7);
        let mut queue = bound_queue(99, 7);
        queue.mode_variant = Some("verified-fixture-variant".into());
        let data = native_live_shape(100.0);
        let binding = session.bind_lcu(&data, &queue, Some(131), true);
        assert_eq!(
            live_context_bound(&data, &queue, &LoadingState::default(), binding)["modeVariant"],
            "verified-fixture-variant"
        );
        assert!(live_context(&data, &queue, &LoadingState::default())["modeVariant"].is_null());
        let mut conflicting = data.clone();
        conflicting["gameData"]["modeVariant"] = json!("different-fixture-variant");
        assert!(session
            .bind_lcu(&conflicting, &queue, Some(131), true)
            .is_none());
    }

    #[test]
    fn live_evidence_resolves_modes_without_lcu_and_never_invents_ids() {
        for (raw, map, expected) in [
            ("KIWI", 12, "MAYHEM"),
            ("CHERRY", 30, "ARENA"),
            ("ARAM", 12, "ARAM"),
            ("CLASSIC", 11, "RIFT"),
            ("CLASSIC", 12, "UNKNOWN"),
            ("", 11, "UNKNOWN"),
        ] {
            let out = live_context(
                &json!({"gameData":{"gameMode":raw,"mapNumber":map}}),
                &QueueModeState::default(),
                &LoadingState::default(),
            );
            assert_eq!(out["mode"], expected);
            assert!(out["queueId"].is_null());
            assert!(out["gameId"].is_null());
            assert!(out["gamePatch"].is_null());
        }
        let unknown = live_context(
            &json!({"gameData":{"gameMode":"CLASSIC","mapNumber":11,"queueId":99999}}),
            &QueueModeState::default(),
            &LoadingState::default(),
        );
        assert_eq!(unknown["mode"], "UNKNOWN");
    }

    #[test]
    fn cached_queue_and_loading_require_the_same_actual_game_id() {
        let queue = QueueModeState {
            generation: 7,
            mode: "KIWI".into(),
            queue_id: Some(2400),
            map_id: Some(12),
            game_id: Some(99),
            game_patch: Some("16.18.1".into()),
            ..Default::default()
        };
        let loading = LoadingState {
            game_id: 99,
            map_id: Some(12),
            mode: Some("KIWI".into()),
            ..Default::default()
        };
        let same = live_context(
            &json!({"gameData":{"gameId":99,"gameMode":"ARAM"}}),
            &queue,
            &loading,
        );
        assert_eq!(same["mode"], "MAYHEM");
        assert_eq!(same["queueId"], 2400);
        assert_eq!(same["mapId"], 12);
        assert_eq!(same["gamePatch"], "16.18.1");
        for game_id in [Value::Null, json!(100)] {
            let other = live_context(
                &json!({"gameData":{"gameId":game_id,"gameMode":"ARAM"}}),
                &queue,
                &loading,
            );
            assert_eq!(other["mode"], "ARAM");
            assert!(other["queueId"].is_null());
            assert!(other["mapId"].is_null());
            assert!(other["gamePatch"].is_null());
        }
        let authoritative = live_context(
            &json!({"gameData":{"gameId":99,"gameMode":"ARAM",
            "queueId":450,"mapNumber":12,"gameVersion":"16.19.2"}}),
            &queue,
            &loading,
        );
        assert_eq!(authoritative["mode"], "ARAM");
        assert_eq!(authoritative["gamePatch"], "16.19.2");
        let conflicting = live_context(
            &json!({"gameData":{"gameId":99,"gameMode":"CLASSIC","mapNumber":11}}),
            &queue,
            &loading,
        );
        assert_eq!(conflicting["mode"], "UNKNOWN");
    }

    #[test]
    fn loading_fallback_is_session_bound_even_without_queue_context() {
        let loading = LoadingState {
            game_id: 123,
            map_id: Some(11),
            mode: Some("CLASSIC".into()),
            ..Default::default()
        };
        let matched = live_context(
            &json!({"gameData":{"gameId":123}}),
            &QueueModeState::default(),
            &loading,
        );
        assert_eq!(matched["mode"], "RIFT");
        assert!(matched["queueId"].is_null());
        let stale = live_context(
            &json!({"gameData":{"gameId":124}}),
            &QueueModeState::default(),
            &loading,
        );
        assert_eq!(stale["mode"], "UNKNOWN");
        assert!(stale["mapId"].is_null());
    }

    #[test]
    fn reply_generation_rejects_reset_during_live_request() {
        let state = AppState::default();
        assert!(live_reply_is_current(&state, 0, 0));
        state.queue_generation.store(1, Ordering::SeqCst);
        assert!(!live_reply_is_current(&state, 0, 0));
        assert!(live_reply_is_current(&state, 0, 1));
        state.loading.lock_recover().generation = 1;
        assert!(!live_reply_is_current(&state, 0, 1));
    }

    #[test]
    fn live_session_preserves_ticks_but_resets_on_new_game_or_queue() {
        let mut session = LiveSession::default();
        session.observe(100.0, None, 1);
        let first = session.key();
        session.observe(101.0, None, 1);
        assert_eq!(session.key(), first);
        session.observe(1.0, None, 1);
        assert_ne!(session.key(), first);
        session.observe(2.0, Some(99), 1);
        let identified = session.key();
        session.observe(3.0, Some(100), 1);
        assert_ne!(session.key(), identified);
        let before_queue_change = session.key();
        session.observe(4.0, Some(100), 2);
        assert_ne!(session.key(), before_queue_change);
    }

    #[test]
    fn champion_resolution_uses_exact_identity_and_rejects_ambiguous_names() {
        let data = json!({"activePlayer":{"riotId":"Same#A","riotIdGameName":"Same"},
            "allPlayers":[{"riotId":"Same#B","riotIdGameName":"Same","championId":222},
                {"riotId":"Same#A","riotIdGameName":"Same","rawChampionName":"game_character_displayname_Diana"}]});
        let mut champs = HashMap::new();
        champs.insert(
            131,
            ChampInfo {
                slug: "Diana".into(),
                name: "Diana".into(),
                ..Default::default()
            },
        );
        assert_eq!(
            champion_id(active_player(&data).unwrap(), &champs),
            Some(131)
        );
        assert!(active_player(
            &json!({"activePlayer":{"riotIdGameName":"Same"},"allPlayers":data["allPlayers"]})
        )
        .is_none());
        assert!(champion_id(&json!({"championName":"Unknown"}), &champs).is_none());
        champs.insert(
            9999,
            ChampInfo {
                name: "Diana".into(),
                ..Default::default()
            },
        );
        assert!(champion_id(&json!({"championName":"Diana"}), &champs).is_none());
        assert_eq!(champion_id(&json!({"championId":222}), &champs), Some(222));
    }
}
