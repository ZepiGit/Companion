use crate::local_http::local_client;
use crate::state::AppState;
use serde_json::{json, Value};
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

    loop {
        let request_generation = {
            use crate::lock_ext::LockExt;
            state.loading.lock_recover().generation
        };
        match http.get(LIVE_CLIENT_URL).send().await {
            Ok(resp) if resp.status().is_success() => {
                let Ok(v) = resp.json::<Value>().await else {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                };
                {
                    use crate::lock_ext::LockExt;
                    if state.loading.lock_recover().generation != request_generation {
                        continue;
                    }
                }
                idle_streak = 0;
                let game_time = v["gameData"]["gameTime"].as_f64().unwrap_or(0.0);
                // Port 2999 antwortet schon während des Ladens. Erst eine
                // positive Spieluhr ist Spielstart, niemals die bloße Verbindung.
                if game_time <= 0.0 || !game_time.is_finite() {
                    crate::loadscreen_manager::sync_window(&app);
                    tokio::time::sleep(Duration::from_millis(250)).await;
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
                // Spielmodus (CLASSIC, ARAM, CHERRY=Arena …) — Read-only, fürs
                // Mayhem-Tier-Overlay-Gating (nur ARAM/Arena).
                let game_mode = v["gameData"]["gameMode"].as_str().unwrap_or("");
                let gold = v["activePlayer"]["currentGold"].as_f64().unwrap_or(0.0);
                // Champion + Items stehen nicht in activePlayer, sondern in
                // allPlayers. Aktiven Spieler robust finden: neuere Clients
                // liefern riotId/riotIdGameName statt (oft leerem) summonerName.
                // Zuerst die EINDEUTIGE riotId ("Name#TAG") matchen — der
                // tag-lose Name könnte sonst zwei gleichnamige Spieler verwechseln.
                let active = &v["activePlayer"];
                let players = v["allPlayers"].as_array();
                let by_field = |field: &str, val: Option<&str>| {
                    val.filter(|s| !s.is_empty()).and_then(|k| {
                        players.and_then(|ps| ps.iter().find(|p| p[field].as_str() == Some(k)))
                    })
                };
                let me_player = by_field("riotId", active["riotId"].as_str())
                    .or_else(|| by_field("riotIdGameName", active["riotIdGameName"].as_str()))
                    .or_else(|| by_field("summonerName", active["summonerName"].as_str()));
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
                // Team des aktiven Spielers (ORDER/CHAOS) — direkt vom bekannten
                // me_player, damit das Overlay Death-Timer eindeutig als
                // Team/Gegner einfärbt (kein fehleranfälliges Champion-Matching).
                // Augment-Badges: Sitzung pro Arena-/Mayhem-Partie und Champion.
                crate::augment_overlay::on_live(
                    &app,
                    game_mode,
                    champ,
                    me_player
                        .and_then(|p| p["rawChampionName"].as_str())
                        .unwrap_or(""),
                );
                let my_team = me_player.and_then(|p| p["team"].as_str()).unwrap_or("");
                // Eigene Lane (TOP/JUNGLE/MIDDLE/BOTTOM/UTILITY) direkt aus der
                // Live-Client-API — anders als der LCU-Champ-Select verrät sie auch
                // die GEGNERISCHE Zuordnung (pro Spieler unten in `players`), sobald
                // die Partie wirklich läuft. Grundlage für die automatische
                // Lane-Gegner-Erkennung im Compare-Tab. Leer in ARAM/Arena/Custom.
                let my_position = me_player.and_then(|p| p["position"].as_str()).unwrap_or("");
                // Alle Spieler (read-only Scoreboard-Äquivalent): Champion, Team,
                // Position, Level, Respawn-Restzeit und Item-Gold (Summe der
                // getragenen Items, direkt aus den price-Feldern). Speist
                // Death-Timer, Item-Wert-Differenz und die Compare-Tab-Erkennung.
                // respawn>0 ⇒ tot.
                let players: Vec<Value> = players
                    .map(|ps| ps.iter().map(player_summary).collect())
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
                // Kein Spiel (oder Endpunkt weg) — Fehlversuch zählen, damit
                // live_poll_backoff die Pause verlängert statt ewig im
                // Sekundentakt gegen den toten Port zu feuern.
                idle_streak = idle_streak.saturating_add(1);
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

/// Reine Umwandlung eines `allPlayers[]`-Eintrags in die kompakte Scoreboard-
/// Form fürs Frontend. Eigene Funktion (statt Inline-Closure), damit sie ohne
/// laufenden Live-Client-Server getestet werden kann.
pub(crate) fn player_summary(p: &Value) -> Value {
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
        "position": p["position"].as_str().unwrap_or(""),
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
        let out = player_summary(&p);
        assert_eq!(out["champion"], json!("Jinx"));
        assert_eq!(out["team"], json!("ORDER"));
        assert_eq!(out["position"], json!("BOTTOM"));
        assert_eq!(out["itemGold"], json!(1100));
    }

    #[test]
    fn player_summary_defaults_missing_position_to_empty_string() {
        // ARAM/Arena/Custom liefern kein position-Feld — leerer String (nicht
        // null/fehlend) signalisiert dem Frontend "keine Lane-Zuordnung möglich".
        let p = json!({ "championName": "Amumu", "team": "CHAOS" });
        let out = player_summary(&p);
        assert_eq!(out["position"], json!(""));
        assert_eq!(out["itemGold"], json!(0));
    }
}
