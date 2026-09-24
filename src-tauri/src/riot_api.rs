//! Riot-Web-API-Integration (Match-V5 + Timeline) mit nutzer-eigenem Key.
//!
//! Bewusste Abweichung von der früheren Design-Prämisse „kein Riot-Web-API-Key"
//! (dokumentiert im README): Der LCU-Match-History-Endpunkt liefert nur ~50
//! Partien und die LCU-Timeline keine Gold-Daten. Mit einem persönlichen
//! Riot-Dev-Key (developer.riotgames.com) füllt `riot_backfill` die komplette
//! Historie in die bestehende `matches`-Tabelle und `get_match_v5_timeline`
//! liefert echte Gold-Kurven/Kill-Events für das Match-Detail.
//!
//! Architektur:
//! - Reine Parser (`parse_match_v5_row`, `parse_v5_timeline`) ohne I/O —
//!   gegen eingebettete Fixtures getestet.
//! - Netz-Teil mit eigenem GET (X-Riot-Token pro Request, niemals am
//!   geteilten Builder — das Secret ist request-scoped).
//! - Key + Region leben im AppStorage (`riotApiKey_v1`/`recRegion_v1`); das
//!   Frontend schreibt sie über die normalen storage_set/remove-Commands, hier
//!   wird nur gelesen.
//!
//! Read-only gegenüber Riot — die App schreibt niemals in Richtung Riot-API.

use crate::lock_ext::LockExt;
use crate::state::AppState;
use crate::storage::Storage;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// AppStorage-Schlüssel für den Riot-API-Key (Frontend schreibt via storage_set).
const RIOT_KEY_STORAGE: &str = "riotApiKey_v1";

/// Obergrenze an Match-IDs pro Backfill-Lauf. Riot Dev-Keys erlauben
/// 20 req/s / 100 req/120s — 100 IDs + zugehörige Match-Fetches bleiben in
/// einem gemächlichen Rahmen, ein Abbruch (Partialsync) ist immer sichtbar.
const BACKFILL_BATCH: usize = 100;

/// Riot-Routing-Cluster je Region (Riot-Doku: Regional Endpoints). GLOBAL (nur
/// ein OP.GG-Konzept) ist hier ungültig und fällt auf europe zurück — das UI
/// blendet den Backfill-Button bei GLOBAL aus, dieser Fallback ist nur
/// defensive. Warum der volle Host: Die früheren Mapping-Funktionen lieferten
/// nur den Cluster-Namen („europe"), die URL-Bauer klebten ihn direkt hinter
/// „https://…" — Ergebnis war der kaputte Host „https://europe/…". Account-
/// (by-riot-id) und Match-V5-APIs laufen auf denselben Cluster-Hosts.
fn riot_cluster_host(region: &str) -> &'static str {
    match region.to_ascii_uppercase().as_str() {
        "NA" | "BR" | "LAN" | "LAS" | "OCE" => "americas.api.riotgames.com",
        "KR" | "JP" | "SG" => "asia.api.riotgames.com",
        _ => "europe.api.riotgames.com", // EUW, EUNE, TR, RU, GLOBAL-Fallback
    }
}

/// Plattform-Code für vollständige Match-V5-IDs: Die v5-API adressiert Matches
/// ausschließlich als <code>_<numerische-id> (z. B. EUW1_1234567890). Die
/// lokale matches-Tabelle speichert nur den numerischen Teil — der Code wird
/// für den Timeline-Live-Fetch aus der gewählten Region rekonstruiert.
fn riot_platform_code(region: &str) -> &'static str {
    match region.to_ascii_uppercase().as_str() {
        "NA" => "NA1",
        "BR" => "BR1",
        "LAN" => "LA1",
        "LAS" => "LA2",
        "OCE" => "OC1",
        "KR" => "KR", // historisch ohne Suffix
        "JP" => "JP1",
        "SG" => "SG2",
        "EUNE" => "EUN1",
        "TR" => "TR1",
        "RU" => "RU",
        _ => "EUW1", // EUW, GLOBAL-Fallback
    }
}

/// Vollständige Match-V5-ID („EUW1_123…"): Nur dieses Format kennt die v5-API
/// — der frühere Bau „europe/123" war immer 404. Rein, damit das ID-Format
/// als eigener Test pinnbar ist.
fn riot_v5_match_id(platform_code: &str, game_id: i64) -> String {
    format!("{platform_code}_{game_id}")
}

/// Pfad-Suffix für by-riot-id: gameName und tagLine sind ZWEI getrennte
/// Pfadsegmente — jedes wird einzeln %XX-kodiert (RFC 3986), der Separator
/// „/" bleibt literal. Warum: Gemeinsames url_encode("name/tag") kodierte
/// auch den Separator zu %2F, die zwei Segmente kollabierten zu einem und
/// Riot antwortete 404 — der stille puuid-Fallback maskierte den toten Zweig.
fn riot_by_riot_id_path(game_name: &str, tag_line: &str) -> String {
    format!(
        "{}/{}",
        crate::local_http::url_encode(game_name),
        crate::local_http::url_encode(tag_line)
    )
}

/// Den gespeicherten Riot-Key aus dem AppStorage lesen. `None` ⇒ kein Key
/// gesetzt (UI zeigt den Key-Status entsprechend an).
fn riot_key(storage: &Storage) -> Option<String> {
    storage
        .with_connection(|conn| {
            let value: Option<String> = conn
                .query_row(
                    "SELECT value FROM app_state WHERE key = ?1",
                    rusqlite::params![RIOT_KEY_STORAGE],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            Ok(value)
        })
        .ok()
        .flatten()
        .filter(|key| !key.trim().is_empty())
}

/// GET gegen die Riot-Web-API mit X-Riot-Token. 404 wird als `Ok(None)`
/// weitergereicht (bewusst wie lcu_get: fehlende Ressource ist kein Fehler),
/// 403/429 und alle anderen Fehler als Klartext-Err für die UI.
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
            let value = response
                .json::<Value>()
                .await
                .map_err(|e| format!("Riot API: {e}"))?;
            Ok(Some(value))
        }
        404 => Ok(None),
        403 => Err("Riot API: 403 — Key ungültig oder abgelaufen".into()),
        429 => Err("Riot API: 429 — Rate-Limit erreicht, später erneut versuchen".into()),
        code => Err(format!("Riot API: HTTP {code}")),
    }
}

// ---- Reine Parser (kein I/O) ---------------------------------------------

/// Obergrenze einer plausiblen Spieldauer in Sekunden (3 h). Längere Werte
/// kann nur die Millisekunden-Variante liefern — die längste je gemessene
/// Profipartie liegt weit darunter.
const MAX_PLAUSIBLE_GAME_SECS: i64 = 3 * 60 * 60;

/// `info.gameDuration` auf SEKUNDEN normalisieren. Riot hat die Einheit mit
/// Patch 11.20 gewechselt: davor Millisekunden, seither Sekunden — und der
/// Backfill holt bewusst ALTE Partien, bei denen eine 1000-fach zu große Dauer
/// still jede Rate im Profil verfälscht (DPM/GPM/CS pro Minute).
///
/// Vor Patch 11.20 war gameDuration in Millisekunden. Nur belegte alte
/// Versionen werden umgerechnet; ein übergroßer moderner/undatierter Wert
/// darf nicht plötzlich als kurze Partie in die Statistik eingehen.
fn v5_game_duration_secs(info: &Value) -> Option<i64> {
    let raw = info["gameDuration"].as_i64()?;
    let old_units = info["gameVersion"]
        .as_str()
        .and_then(|version| {
            let mut parts = version.split('.');
            Some((
                parts.next()?.parse::<u32>().ok()?,
                parts.next()?.parse::<u32>().ok()?,
            ))
        })
        .is_some_and(|version| version < (11, 20));
    let seconds = if old_units { raw / 1000 } else { raw };
    (1..=MAX_PLAUSIBLE_GAME_SECS)
        .contains(&seconds)
        .then_some(seconds)
}

/// Ein Match-V5-Detail (`/lol/match/v5/matches/{id}`) in das LCU-Match-Format
/// überführen, das `match_history::upsert_game` bereits kennt. So profitiert
/// die komplette Bestands-Logik (matches/match_participants, Statistiken,
/// Profil, Pick-Advisor) ohne zweite Tabellen-Struktur.
///
/// Alle tatsächlich gelieferten Teilnehmer bleiben erhalten. Die Account-Zuordnung
/// erfolgt erst beim Upsert über ihre echte PUUID; keine synthetische Eigenzeile.
pub(crate) fn parse_match_v5_row(match_detail: &Value) -> Value {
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
        "gameMode": info["gameMode"],
        "queueId": info["queueId"],
        "participantIdentities": identities,
        "participants": participants,
    })
}

/// Eine V5-Timeline (`/lol/match/v5/matches/{id}/timeline`) auf den
/// Frontend-Vertrag reduzieren: pro participantId eine Gold-Kurve
/// (`gold: [{t, g}]`, Sekunden → Gold-Bestand) plus Kill-Events mit Killer/
/// Victim/Assists. Bewusst schlank — nur was die Gold-Kurven-Ansicht malt.
pub(crate) fn parse_v5_timeline(timeline: &Value) -> Value {
    use std::collections::BTreeMap;

    let frames = timeline["info"]["frames"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut gold: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
    let mut events: BTreeMap<String, Vec<Value>> = BTreeMap::new();

    for frame in &frames {
        let timestamp = frame["timestamp"].as_i64().unwrap_or(0);
        // Millisekunden → Sekunden runden (nicht truncieren: Frame-Grenzen
        // sonst sichtbar verrutscht gegenüber der Riot-Anzeige).
        let secs = (timestamp + 500) / 1000;
        if let Some(participants) = frame["participantFrames"].as_object() {
            for (pid, data) in participants {
                let total_gold = data["totalGold"].as_i64().unwrap_or(0);
                gold.entry(pid.clone())
                    .or_default()
                    .push((secs, total_gold));
            }
        }
        for event in frame["events"].as_array().cloned().unwrap_or_default() {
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

    // Kill-Events dem KILLER zuordnen (die Kurve markiert eigene Kills auf der
    // eigenen Linie) — oben wurden sie dem Victim zugeordnet, hier umschlüsseln.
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

// ---- Commands -------------------------------------------------------------

/// Match-V5-Backfill: Historie über die Riot-Web-API in die lokale DB ziehen.
/// Nutzt die eigene Riot-ID (gameName#tagLine aus dem Summoner-Event) und die
/// aktuell gewählte Region. Schreibt über das bestehende `upsert_game` in die
/// `matches`-Tabelle — Statistiken/Profil/Pick-Advisor profitieren sofort.
#[tauri::command]
pub async fn riot_backfill(
    app: AppHandle,
    region: String,
    count: Option<u32>,
) -> Result<Value, String> {
    let storage = app.state::<Storage>();
    let app_state = app.state::<AppState>();
    let Some(key) = riot_key(&storage) else {
        return Err("Kein Riot-API-Key gesetzt (Settings → App)".into());
    };

    // Identität: puuid + Riot-ID aus dem letzten summoner-Event.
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

    // Account- (by-riot-id) und Match-V5-APIs laufen auf denselben Cluster-Hosts
    // — ein Host für alle Backfill-Rufe.
    let cluster = riot_cluster_host(&region);

    // Account-PUUID via Riot-ID auflösen (die Match-Liste ist puuid-keyed).
    // Schlägt das fehl, fällt die bekannte LCU-puuid als Fallback ein — die
    // ist auf demselben Account-Vorschub systemgleich. gameName und tagLine
    // sind zwei getrennte Pfadsegmente: jedes wird einzeln %XX-kodiert
    // (RFC 3986, über das lokale url_encode), der Separator „/" bleibt
    // literal (riot_by_riot_id_path).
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

    // Match-ID-Liste abrufen (100er-Page; Dev-Key-Ratenlimits locker).
    let want = count.unwrap_or(BACKFILL_BATCH as u32).min(500);
    let mut match_ids: Vec<String> = Vec::new();
    let mut start = 0usize;
    while match_ids.len() < want as usize {
        let url = format!(
            "https://{cluster}/lol/match/v5/matches/by-puuid/{}/ids?start={start}&count=100",
            account_puuid,
        );
        match riot_get(&url, &key).await {
            Ok(Some(Value::Array(ids))) => {
                let ids: Vec<String> = ids
                    .iter()
                    .filter_map(|id| id.as_str().map(String::from))
                    .collect();
                if ids.is_empty() {
                    break;
                }
                match_ids.extend(ids);
                start += 100;
                // Ratenlimit-Rücksicht (Dev-Key: 100 req/2 min) — zwischen den
                // Listen-Seiten kurz atmen.
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            _ => break,
        }
    }
    match_ids.truncate(want as usize);
    if match_ids.is_empty() {
        return Ok(json!({ "synced": 0, "total": 0, "stoppedAt": 0 }));
    }

    // Details ziehen und über upsert_game in die DB schreiben — Transaktion
    // pro Match (Partialsync bleibt bei Abbruch konsistent).
    let mut synced = 0i64;
    for (index, match_id) in match_ids.iter().enumerate() {
        let url = format!("https://{cluster}/lol/match/v5/matches/{match_id}");
        match riot_get(&url, &key).await {
            Ok(Some(detail)) => {
                let lcu_shaped = parse_match_v5_row(&detail);
                let outcome = storage.with_connection(|conn| {
                    crate::match_history::upsert_game(conn, &account_puuid, &lcu_shaped)
                        .map_err(|e| e.to_string())
                });
                if matches!(outcome, Ok(crate::match_history::UpsertOutcome::Inserted)) {
                    synced += 1;
                }
            }
            Err(error) => {
                // Abbruch mit Partial-Erfolg: schon Geschriebenes bleibt, der
                // Nutzer kann fortsetzen (Idempotenz über upsert_game).
                return Ok(json!({
                    "synced": synced,
                    "total": match_ids.len(),
                    "stoppedAt": index,
                    "error": error,
                }));
            }
            Ok(None) => continue,
        }
        // Dev-Key-Rücksicht: 20 req/s Deckel — 60 ms Pause hält locker darunter.
        tokio::time::sleep(Duration::from_millis(60)).await;
    }

    let total = storage
        .with_connection(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM matches WHERE puuid = ?1",
                rusqlite::params![account_puuid],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|e| e.to_string())
        })
        .unwrap_or(0);

    Ok(json!({ "synced": synced, "total": total, "stoppedAt": match_ids.len() }))
}

/// V5-Timeline eines Matches für die Gold-Kurven-Ansicht. Läuft über den
/// v5-Cache in der eigenen Tabelle (Migration v7) — ein Live-Fetch nur bei
/// Cache-Miss und vorhandenem Key.
#[tauri::command]
pub async fn get_match_v5_timeline(app: AppHandle, game_id: i64) -> Result<Option<Value>, String> {
    let storage = app.state::<Storage>();

    // Cache-Hit: reduzierter Frontend-Vertrag liegt bereits vor.
    if let Ok(Some(cached)) = storage.cached_v5_timeline(game_id) {
        return Ok(Some(cached));
    }

    // Kein Key ⇒ bewusst None (UI blendet das Gold-Panel aus, nichts bricht).
    let Some(key) = riot_key(&storage) else {
        return Ok(None);
    };

    // Region aus dem AppStorage (recRegion_v1 — das Frontend schreibt es beim
    // Region-Select). GLOBAL ist kein Riot-Konzept → europe-Fallback, das UI
    // zeigt den Hint „Region wählen".
    let region = storage
        .with_connection(|conn| {
            let value: Option<String> = conn
                .query_row(
                    "SELECT value FROM app_state WHERE key = 'recRegion_v1'",
                    [],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            Ok(value)
        })
        .ok()
        .flatten()
        .unwrap_or_default();
    let cluster = riot_cluster_host(&region);
    let platform_code = riot_platform_code(&region);

    // Match-ID mit Region-Präfix rekonstruieren: die v5-API braucht die volle
    // ID im Format <code>_<nummer> (z. B. EUW1_1234567890). Die lokale Tabelle
    // speichert nur den numerischen Teil; Region-Host und Zeitstempel reichen
    // zur Auflösung über die Match-Listen-Abfrage nicht aus — deshalb wird die
    // full match id über die Riot-Region aus game_id gebaut (Annahme: platform
    // des lokalen Spielers == region des Spiels). Der frühere Bau
    // „matches/{cluster}/{game_id}" („europe/123") war kein gültiges ID-Format
    // und lieferte immer 404.
    let url = format!(
        "https://{cluster}/lol/match/v5/matches/{}/timeline",
        riot_v5_match_id(platform_code, game_id)
    );
    match riot_get(&url, &key).await {
        Ok(Some(timeline)) => {
            let parsed = parse_v5_timeline(&timeline);
            let _ = storage.cache_v5_timeline(game_id, &parsed);
            Ok(Some(parsed))
        }
        Ok(None) => Ok(None),
        Err(error) => Err(error),
    }
}

// ---- Tests (reine Parser gegen Fixtures) ----------------------------------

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
    fn v5_game_duration_is_normalized_to_seconds() {
        // Post-11.20 bzw. ohne Versionsbeleg: plausible Sekunden unverändert.
        assert_eq!(
            v5_game_duration_secs(&json!({ "gameDuration": 1845 })),
            Some(1845)
        );
        // Pre-11.20-Antwort: Millisekunden werden zu Sekunden. Ohne das würde
        // eine 30-Minuten-Partie als 1_845_000 s in die Raten des Profils
        // eingehen (DPM/GPM/CS pro Minute praktisch null).
        assert_eq!(
            v5_game_duration_secs(&json!({ "gameDuration": 1_845_000, "gameVersion": "11.19.1" })),
            Some(1845)
        );
        // Grenzwert selbst gilt noch als Sekunden (3 h Marathon-Partie).
        assert_eq!(
            v5_game_duration_secs(&json!({ "gameDuration": MAX_PLAUSIBLE_GAME_SECS })),
            Some(MAX_PLAUSIBLE_GAME_SECS)
        );
        // Fehlt das Feld, wird nichts erfunden.
        assert_eq!(v5_game_duration_secs(&json!({})), None);
    }

    #[test]
    fn parse_match_v5_row_maps_own_participant_into_lcu_shape() {
        let detail: Value = serde_json::from_str(V5_MATCH_FIXTURE).unwrap();
        let shaped = parse_match_v5_row(&detail);
        // gameId aus dem numerischen Suffix der Match-ID.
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
        // Sekunden gerundet (60s/120s Frames), Gold wächst monoton.
        assert_eq!(gold[0]["t"].as_i64(), Some(60));
        assert_eq!(gold[0]["g"].as_i64(), Some(1500));
        assert_eq!(gold[1]["t"].as_i64(), Some(120));
        assert_eq!(gold[1]["g"].as_i64(), Some(3200));
        // Kill-Event landet beim KILLER (participant 1), nicht beim Victim.
        let kills = p1["events"].as_array().unwrap();
        assert_eq!(kills.len(), 1);
        assert_eq!(kills[0]["type"].as_str(), Some("kill"));
        assert_eq!(kills[0]["killerId"].as_i64(), Some(1));
        assert_eq!(kills[0]["victimId"].as_i64(), Some(2));
        assert_eq!(kills[0]["assists"].as_array().unwrap().len(), 1);
        // Participant 2 hat Gold, aber KEINE Kill-Events (war Victim).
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
        // Cluster-Hosts je Regionsgruppe — der frühere Bug lieferte nur den
        // nackten Cluster-Namen („europe"), die URLs wurden zu „https://europe/…".
        assert_eq!(riot_cluster_host("EUW"), "europe.api.riotgames.com");
        assert_eq!(riot_cluster_host("na"), "americas.api.riotgames.com");
        assert_eq!(riot_cluster_host("KR"), "asia.api.riotgames.com");
        // GLOBAL ist kein Riot-Konzept → defensiver europe-Fallback.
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
        // GLOBAL-Fallback: EUW-Plattform ist die EU-Annahme wie beim Host.
        assert_eq!(riot_platform_code("GLOBAL"), "EUW1");
        // Groß-/Kleinschreibung ist irrelevant (to_ascii_uppercase).
        assert_eq!(riot_platform_code("euw"), "EUW1");
    }

    #[test]
    fn riot_v5_match_id_is_code_underscore_numeric() {
        // v5-IDs sind ausschließlich <code>_<nummer> — „europe/123" war 404.
        assert_eq!(riot_v5_match_id("EUW1", 1234567890), "EUW1_1234567890");
        assert_eq!(riot_v5_match_id("NA1", 42), "NA1_42");
    }

    #[test]
    fn riot_by_riot_id_path_keeps_literal_separator_and_encodes_segments() {
        // Zwei getrennte Segmente: Sonderzeichen werden je Segment %XX-kodiert
        // („R GAPI" → „R%20GAPI"), der Separator bleibt ein LITERALER Slash —
        // gemeinsames url_encode kodierte ihn zu %2F und kollabierte die
        // Segmente zu einem (Riot: 404), was der puuid-Fallback still maskierte.
        assert_eq!(riot_by_riot_id_path("R GAPI", "EUW"), "R%20GAPI/EUW");
        // Punkte/Leerzeichen auch im gameName; tagLine bleibt auch bei
        // Sonderzeichen kodiert, Separator wiederum literal.
        assert_eq!(riot_by_riot_id_path("Mr. Smith", "1x9"), "Mr.%20Smith/1x9");
        // Unreservierte Zeichen bleiben unberührt.
        assert_eq!(riot_by_riot_id_path("Faker", "KR1"), "Faker/KR1");
    }
}
