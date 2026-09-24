//! Persistente Match-Historie (SQLite) für den Profil-Tab.
//!
//! Die LCU liefert immer nur ein gleitendes Fenster der letzten Partien
//! (`begIndex`/`endIndex`) — wer 30 Spiele zurückschauen will, bekommt vom
//! Client nichts mehr. Dieses Modul spiegelt die Partien in die vorhandene
//! `state.sqlite3` und beantwortet Profil-Abfragen danach aus der DB statt aus
//! dem Client. Damit wächst die Historie mit jedem gespielten Spiel weiter,
//! statt hinten abzufallen.
//!
//! Datenbank und Verbindung gehören `storage.rs`: die beiden Tabellen liegen
//! als Migrationen v2/v3 im dortigen `MIGRATIONS`-Array, gelesen und geschrieben
//! wird über `Storage::with_connection`. Eine zweite Connection auf dieselbe
//! Datei würde an der Versionierung (`PRAGMA user_version`) vorbeilaufen und
//! sich mit deren WAL-/busy_timeout-Einstellungen beißen.
//!
//! Schreibrichtung ist strikt einseitig: gelesen wird read-only aus der LCU,
//! geschrieben ausschließlich in die eigene lokale DB. In den League-Client
//! schreibt hier nichts (Vanguard-Regel des Projekts).
//!
//! Aufteilung wie im Rest des Projekts: die `parse_*`-Funktionen sind rein und
//! testbar (kein I/O, kein DB-Handle), der Netz- und DB-Teil sitzt darüber.
//! Degradationsregel durchgängig: fehlt ein Feld, wird es WEGGELASSEN bzw. als
//! NULL gespeichert — nie erfunden.

use crate::lock_ext::LockExt;
use crate::state::AppState;
use crate::storage::Storage;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::State;

/// Seitengröße der LCU-Match-History-Abfrage. Der Endpunkt nimmt begIndex/
/// endIndex; 20 ist die Größe, die der Client selbst verwendet.
const PAGE: i64 = 20;

/// Obergrenze für einen Sync-Lauf (10 Seiten × 20 = 200 Partien). Der erste
/// Sync einer leeren DB läuft bis hierhin durch, damit die Statistiken sofort
/// belastbar sind; jeder Folge-Sync bricht viel früher ab (siehe `sync`), weil
/// er stoppt, sobald eine Seite nichts Neues mehr beiträgt.
const MAX_PAGES: i64 = 10;

/// LCU-Details alter Partien bleiben dauerhaft unavailable; ohne Beobachtung
/// fragt jeder Sync dieselben bis zu 25 game_ids erneut an (Audit P2-2).
/// Prozesslokal bewusst: nach einem Neustart ist ein erneuter Versuch gewollt.
static DETAIL_FAILURES: LazyLock<Mutex<HashMap<i64, Instant>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
const DETAIL_RETRY_COOLDOWN: Duration = Duration::from_secs(24 * 60 * 60);
const DETAIL_FAILURES_CAP: usize = 512;

fn detail_recently_failed(game_id: i64) -> bool {
    let failures = DETAIL_FAILURES.lock_recover();
    failures
        .get(&game_id)
        .is_some_and(|at| cooling_elapsed(*at, Instant::now()))
}

/// Elapsed-Vergleich des Cooldowns als pure fn — ohne konstruierbare Instants
/// wäre der 24-h-Zeitraum im Test nicht belegbar.
fn cooling_elapsed(at: Instant, now: Instant) -> bool {
    now.duration_since(at) < DETAIL_RETRY_COOLDOWN
}

fn note_detail_failure(game_id: i64) {
    let mut failures = DETAIL_FAILURES.lock_recover();
    if failures.len() >= DETAIL_FAILURES_CAP && !failures.contains_key(&game_id) {
        if let Some(oldest) = failures
            .iter()
            .min_by_key(|(_, at)| **at)
            .map(|(id, _)| *id)
        {
            failures.remove(&oldest);
        }
    }
    failures.insert(game_id, Instant::now());
}

// ---- Reine Parser (kein I/O, testbar) ------------------------------------

/// Den eigenen Teilnehmer eines LCU-Spielobjekts über
/// `participantIdentities` → `participantId` auflösen (gleiche Auflösung wie
/// `parse_profile_matches` im game_watcher). `None`, wenn die puuid nicht im
/// Spiel vorkommt — dann gehört die Partie nicht zu diesem Account.
fn own_participant<'a>(game: &'a Value, puuid: &str) -> Option<&'a Value> {
    let pid = game["participantIdentities"]
        .as_array()?
        .iter()
        .find(|pi| pi["player"]["puuid"].as_str() == Some(puuid))
        .and_then(|pi| pi["participantId"].as_i64())?;
    game["participants"]
        .as_array()?
        .iter()
        .find(|p| p["participantId"].as_i64() == Some(pid))
}

/// Item-Slots 0..6 eines `stats`-Objekts als feste Sieben. Anders als in der
/// Detailansicht werden leere Slots hier NICHT herausgefiltert, sondern als 0
/// gespeichert — die Spalte `item3` soll auch wirklich Slot 3 sein.
fn item_slots(stats: &Value) -> [Option<i64>; 7] {
    let mut out = [None; 7];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = stats[format!("item{i}")].as_i64();
    }
    out
}

/// Eine Zeile der Tabelle `matches` (eigener Teilnehmer einer Partie).
struct MatchRow {
    game_id: i64,
    game_creation: Option<i64>,
    game_duration: Option<i64>,
    game_mode: Option<String>,
    queue_id: Option<i64>,
    champion_id: Option<i64>,
    win: Option<bool>,
    kills: Option<i64>,
    deaths: Option<i64>,
    assists: Option<i64>,
    champ_level: Option<i64>,
    items: [Option<i64>; 7],
    spell1_id: Option<i64>,
    spell2_id: Option<i64>,
    total_damage_dealt: Option<i64>,
    total_damage_taken: Option<i64>,
    total_damage_to_champions: Option<i64>,
    gold_earned: Option<i64>,
    minions_killed: Option<i64>,
    neutral_minions_killed: Option<i64>,
    vision_score: Option<i64>,
    role: Option<String>,
    lane: Option<String>,
    participant_id: Option<i64>,
    subteam_id: Option<i64>,
    placement: Option<i64>,
    runes_json: Option<String>,
}

/// Eine Zeile der Tabelle `match_participants` (ein Spieler einer Partie).
struct ParticipantRow {
    game_id: i64,
    puuid: String,
    summoner_name: Option<String>,
    tag_line: Option<String>,
    profile_icon_id: Option<i64>,
    champion_id: Option<i64>,
    team_id: Option<i64>,
    subteam_id: Option<i64>,
    placement: Option<i64>,
    win: Option<bool>,
    kills: Option<i64>,
    deaths: Option<i64>,
    assists: Option<i64>,
    total_damage_dealt: Option<i64>,
    total_damage_to_champions: Option<i64>,
    gold_earned: Option<i64>,
    items: [Option<i64>; 7],
    spell1_id: Option<i64>,
    spell2_id: Option<i64>,
    participant_id: Option<i64>,
    minions_killed: Option<i64>,
    neutral_minions_killed: Option<i64>,
    runes_json: Option<String>,
}

/// Eine Zeile der Tabelle `matches` aus einem LCU-Spielobjekt. `None`, wenn das
/// Spiel keine `gameId` trägt oder der eigene Teilnehmer nicht auffindbar ist —
/// beides macht die Zeile wertlos (kein Schlüssel bzw. keine eigenen Stats).
fn parse_match_row(game: &Value, puuid: &str) -> Option<MatchRow> {
    let game_id = game["gameId"].as_i64()?;
    let part = own_participant(game, puuid)?;
    let stats = &part["stats"];
    let timeline = &part["timeline"];
    Some(MatchRow {
        game_id,
        participant_id: part["participantId"].as_i64(),
        subteam_id: part["playerSubteamId"]
            .as_i64()
            .or_else(|| stats["playerSubteamId"].as_i64())
            .filter(|id| *id > 0),
        placement: part["placement"]
            .as_i64()
            .or_else(|| stats["subteamPlacement"].as_i64())
            .or_else(|| stats["placement"].as_i64())
            .filter(|id| *id > 0),
        runes_json: crate::profile_parser::parse_participant_runes(part).map(|r| r.to_string()),
        game_creation: game["gameCreation"].as_i64(),
        game_duration: game["gameDuration"].as_i64(),
        game_mode: game["gameMode"].as_str().map(String::from),
        queue_id: game["queueId"].as_i64(),
        champion_id: part["championId"].as_i64(),
        win: stats["win"].as_bool(),
        kills: stats["kills"].as_i64(),
        deaths: stats["deaths"].as_i64(),
        assists: stats["assists"].as_i64(),
        champ_level: stats["champLevel"].as_i64(),
        items: item_slots(stats),
        // spell1Id/spell2Id sitzen am Teilnehmer, NICHT in stats.
        spell1_id: part["spell1Id"].as_i64(),
        spell2_id: part["spell2Id"].as_i64(),
        total_damage_dealt: stats["totalDamageDealt"].as_i64(),
        total_damage_taken: stats["totalDamageTaken"].as_i64(),
        total_damage_to_champions: stats["totalDamageDealtToChampions"].as_i64(),
        gold_earned: stats["goldEarned"].as_i64(),
        minions_killed: stats["totalMinionsKilled"].as_i64(),
        neutral_minions_killed: stats["neutralMinionsKilled"].as_i64(),
        vision_score: stats["visionScore"].as_i64(),
        // Rolle/Lane liegen in der timeline des Teilnehmers. "NONE"/leer wird
        // verworfen statt als Pseudo-Rolle gespeichert.
        role: timeline["role"]
            .as_str()
            .filter(|s| !s.is_empty() && *s != "NONE")
            .map(String::from),
        lane: timeline["lane"]
            .as_str()
            .filter(|s| !s.is_empty() && *s != "NONE")
            .map(String::from),
    })
}

/// Alle Teilnehmerzeilen (beide Teams) eines LCU-Spielobjekts.
///
/// Der Schlüssel ist die puuid des Teilnehmers. Ältere Partien und manche
/// Warteschlangen liefern sie nicht mit — damit zwei namenlose Teilnehmer sich
/// nicht gegenseitig überschreiben, tritt dann `#<participantId>` an ihre
/// Stelle. Der Wert ist als Ersatzschlüssel erkennbar (führendes `#`) und wird
/// vom Frontend nie als echte puuid verwendet.
fn parse_participant_rows(game: &Value, game_id: i64) -> Vec<ParticipantRow> {
    let identities = game["participantIdentities"].as_array();
    let Some(parts) = game["participants"].as_array() else {
        return Vec::new();
    };
    parts
        .iter()
        .filter_map(|p| {
            let stats = &p["stats"];
            let pid = p["participantId"].as_i64();
            let player = pid.zip(identities).and_then(|(pid, ids)| {
                ids.iter()
                    .find(|pi| pi["participantId"].as_i64() == Some(pid))
                    .map(|pi| &pi["player"])
            });
            let puuid = player
                .and_then(|pl| pl["puuid"].as_str())
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or_else(|| pid.map(|id| format!("#{id}")))?;
            // Name: gameName bevorzugt, summonerName als Rückfall (ältere
            // Clients kennen nur den kombinierten Anzeigenamen).
            let summoner_name = player.and_then(|pl| {
                pl["gameName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| pl["summonerName"].as_str().filter(|s| !s.is_empty()))
                    .map(String::from)
            });
            let tag_line = player.and_then(|pl| {
                pl["tagLine"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(String::from)
            });
            Some(ParticipantRow {
                game_id,
                runes_json: crate::profile_parser::parse_participant_runes(p)
                    .map(|r| r.to_string()),
                puuid,
                summoner_name,
                tag_line,
                // Legacy-LCU-PlayerDTO nennt das Feld `profileIcon`; einige
                // Clientrevisionen spiegeln `profileIconId`; Match-V5 liefert
                // optional ebenfalls `profileIcon`. Fehlende IDs bleiben NULL.
                profile_icon_id: player
                    .and_then(|pl| {
                        pl["profileIcon"]
                            .as_i64()
                            .or_else(|| pl["profileIconId"].as_i64())
                    })
                    .filter(|id| *id > 0),
                champion_id: p["championId"].as_i64(),
                team_id: p["teamId"].as_i64(),
                subteam_id: p["playerSubteamId"]
                    .as_i64()
                    .or_else(|| stats["playerSubteamId"].as_i64())
                    .filter(|id| *id > 0),
                placement: p["placement"]
                    .as_i64()
                    .or_else(|| stats["subteamPlacement"].as_i64())
                    .or_else(|| stats["placement"].as_i64())
                    .filter(|rank| *rank > 0),
                win: stats["win"].as_bool(),
                kills: stats["kills"].as_i64(),
                deaths: stats["deaths"].as_i64(),
                assists: stats["assists"].as_i64(),
                total_damage_dealt: stats["totalDamageDealt"].as_i64(),
                total_damage_to_champions: stats["totalDamageDealtToChampions"].as_i64(),
                gold_earned: stats["goldEarned"].as_i64(),
                items: item_slots(stats),
                spell1_id: p["spell1Id"].as_i64(),
                spell2_id: p["spell2Id"].as_i64(),
                participant_id: pid,
                minions_killed: stats["totalMinionsKilled"].as_i64(),
                neutral_minions_killed: stats["neutralMinionsKilled"].as_i64(),
            })
        })
        .collect()
}

// ---- Schreiben ------------------------------------------------------------

/// Aktuelle Unix-Zeit in Sekunden; bei kaputter Systemuhr 0 statt Panic.
fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpsertOutcome {
    Inserted,
    Updated,
    Rejected,
}

/// Eine Partie (eigene Zeile + alle Teilnehmer) anreichern. Fehlende Felder
/// einer späteren knappen Antwort löschen niemals schon beobachtete Details.
/// Gibt `Inserted` zurück, wenn die Partie vorher NICHT in `matches` stand — der
/// Sync zählt darüber, ob eine Seite noch Neues beigetragen hat.
/// Pub für riot_api (Match-V5-Backfill schreibt über denselben Pfad, damit
/// Statistiken/Profil/Advisor sofort profitieren).
pub fn upsert_game(
    conn: &Connection,
    puuid: &str,
    game: &Value,
) -> rusqlite::Result<UpsertOutcome> {
    let Some(row) = parse_match_row(game, puuid) else {
        return Ok(UpsertOutcome::Rejected);
    };
    let known: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM matches WHERE game_id = ?1 AND puuid = ?2",
            params![row.game_id, puuid],
            |r| r.get(0),
        )
        .optional()?;

    conn.execute(
        "INSERT INTO matches (
            game_id, puuid, game_creation, game_duration, game_mode, queue_id, champion_id, win, kills, deaths, assists, champ_level, item0, item1, item2, item3, item4, item5, item6, spell1_id, spell2_id, total_damage_dealt, total_damage_taken, gold_earned, minions_killed, neutral_minions_killed, vision_score, role, lane, created_at, total_damage_to_champions, participant_id, subteam_id, placement, runes_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35)
         ON CONFLICT(game_id, puuid) DO UPDATE SET
            game_creation = COALESCE(excluded.game_creation, matches.game_creation),
            game_duration = COALESCE(excluded.game_duration, matches.game_duration),
            game_mode = COALESCE(excluded.game_mode, matches.game_mode),
            queue_id = COALESCE(excluded.queue_id, matches.queue_id),
            champion_id = COALESCE(excluded.champion_id, matches.champion_id),
            win = COALESCE(excluded.win, matches.win),
            kills = COALESCE(excluded.kills, matches.kills),
            deaths = COALESCE(excluded.deaths, matches.deaths),
            assists = COALESCE(excluded.assists, matches.assists),
            champ_level = COALESCE(excluded.champ_level, matches.champ_level),
            item0 = COALESCE(excluded.item0, matches.item0),
            item1 = COALESCE(excluded.item1, matches.item1),
            item2 = COALESCE(excluded.item2, matches.item2),
            item3 = COALESCE(excluded.item3, matches.item3),
            item4 = COALESCE(excluded.item4, matches.item4),
            item5 = COALESCE(excluded.item5, matches.item5),
            item6 = COALESCE(excluded.item6, matches.item6),
            spell1_id = COALESCE(excluded.spell1_id, matches.spell1_id),
            spell2_id = COALESCE(excluded.spell2_id, matches.spell2_id),
            total_damage_dealt = COALESCE(excluded.total_damage_dealt, matches.total_damage_dealt),
            total_damage_taken = COALESCE(excluded.total_damage_taken, matches.total_damage_taken),
            gold_earned = COALESCE(excluded.gold_earned, matches.gold_earned),
            minions_killed = COALESCE(excluded.minions_killed, matches.minions_killed),
            neutral_minions_killed = COALESCE(excluded.neutral_minions_killed, matches.neutral_minions_killed),
            vision_score = COALESCE(excluded.vision_score, matches.vision_score),
            role = COALESCE(excluded.role, matches.role),
            lane = COALESCE(excluded.lane, matches.lane),
            created_at = COALESCE(excluded.created_at, matches.created_at),
            total_damage_to_champions = COALESCE(excluded.total_damage_to_champions, matches.total_damage_to_champions),
            participant_id = COALESCE(excluded.participant_id, matches.participant_id),
            subteam_id = COALESCE(excluded.subteam_id, matches.subteam_id),
            placement = COALESCE(excluded.placement, matches.placement),
            runes_json = CASE WHEN excluded.runes_json IS NULL THEN matches.runes_json
                WHEN COALESCE(json_array_length(excluded.runes_json, '$.primary'), 0) + COALESCE(json_array_length(excluded.runes_json, '$.secondary'), 0) + COALESCE(json_array_length(excluded.runes_json, '$.shards'), 0) >= COALESCE(json_array_length(matches.runes_json, '$.primary'), 0) + COALESCE(json_array_length(matches.runes_json, '$.secondary'), 0) + COALESCE(json_array_length(matches.runes_json, '$.shards'), 0)
                THEN json_patch(COALESCE(matches.runes_json, '{}'), excluded.runes_json)
                ELSE json_patch(excluded.runes_json, matches.runes_json) END",
        params![
            row.game_id,
            puuid,
            row.game_creation,
            row.game_duration,
            row.game_mode,
            row.queue_id,
            row.champion_id,
            row.win.map(i64::from),
            row.kills,
            row.deaths,
            row.assists,
            row.champ_level,
            row.items[0],
            row.items[1],
            row.items[2],
            row.items[3],
            row.items[4],
            row.items[5],
            row.items[6],
            row.spell1_id,
            row.spell2_id,
            row.total_damage_dealt,
            row.total_damage_taken,
            row.gold_earned,
            row.minions_killed,
            row.neutral_minions_killed,
            row.vision_score,
            row.role,
            row.lane,
            now_secs(),
            row.total_damage_to_champions,
            row.participant_id,
            row.subteam_id,
            row.placement,
            row.runes_json,
        ],
    )?;

    for mut p in parse_participant_rows(game, row.game_id) {
        // Ein späteres Detail ergänzt die echte Identität derselben Person.
        // Umgekehrt darf eine knappe Antwort keine zweite #pid-Zeile erzeugen.
        if let Some(pid) = p.participant_id {
            if p.puuid.starts_with('#') {
                if let Some(real) = conn.query_row(
                    "SELECT puuid FROM match_participants WHERE game_id = ?1 AND participant_id = ?2 AND puuid NOT LIKE '#%' ORDER BY puuid LIMIT 1",
                    params![p.game_id, pid], |r| r.get::<_, String>(0),
                ).optional()? { p.puuid = real; }
            } else {
                conn.execute(
                    "INSERT INTO match_participants (game_id, puuid, summoner_name, tag_line, profile_icon_id, champion_id, team_id, win, kills, deaths, assists, total_damage_dealt, gold_earned, item0, item1, item2, item3, item4, item5, item6, spell1_id, spell2_id, participant_id, minions_killed, neutral_minions_killed, total_damage_to_champions, subteam_id, placement, runes_json)
                     SELECT game_id, ?1, summoner_name, tag_line, profile_icon_id, champion_id, team_id, win, kills, deaths, assists, total_damage_dealt, gold_earned, item0, item1, item2, item3, item4, item5, item6, spell1_id, spell2_id, participant_id, minions_killed, neutral_minions_killed, total_damage_to_champions, subteam_id, placement, runes_json FROM match_participants
                      WHERE game_id = ?2 AND participant_id = ?3 AND puuid LIKE '#%'
                     ON CONFLICT(game_id, puuid) DO UPDATE SET
                       summoner_name = COALESCE(match_participants.summoner_name, excluded.summoner_name),
                       tag_line = COALESCE(match_participants.tag_line, excluded.tag_line),
                       profile_icon_id = COALESCE(match_participants.profile_icon_id, excluded.profile_icon_id),
                       champion_id = COALESCE(match_participants.champion_id, excluded.champion_id),
                       team_id = COALESCE(match_participants.team_id, excluded.team_id),
                       win = COALESCE(match_participants.win, excluded.win),
                       kills = COALESCE(match_participants.kills, excluded.kills),
                       deaths = COALESCE(match_participants.deaths, excluded.deaths),
                       assists = COALESCE(match_participants.assists, excluded.assists),
                       total_damage_dealt = COALESCE(match_participants.total_damage_dealt, excluded.total_damage_dealt),
                       gold_earned = COALESCE(match_participants.gold_earned, excluded.gold_earned),
                       item0 = COALESCE(match_participants.item0, excluded.item0),
                       item1 = COALESCE(match_participants.item1, excluded.item1),
                       item2 = COALESCE(match_participants.item2, excluded.item2),
                       item3 = COALESCE(match_participants.item3, excluded.item3),
                       item4 = COALESCE(match_participants.item4, excluded.item4),
                       item5 = COALESCE(match_participants.item5, excluded.item5),
                       item6 = COALESCE(match_participants.item6, excluded.item6),
                       spell1_id = COALESCE(match_participants.spell1_id, excluded.spell1_id),
                       spell2_id = COALESCE(match_participants.spell2_id, excluded.spell2_id),
                       participant_id = COALESCE(match_participants.participant_id, excluded.participant_id),
                       minions_killed = COALESCE(match_participants.minions_killed, excluded.minions_killed),
                       neutral_minions_killed = COALESCE(match_participants.neutral_minions_killed, excluded.neutral_minions_killed),
                       total_damage_to_champions = COALESCE(match_participants.total_damage_to_champions, excluded.total_damage_to_champions),
                       subteam_id = COALESCE(match_participants.subteam_id, excluded.subteam_id),
                       placement = COALESCE(match_participants.placement, excluded.placement),
                       runes_json = CASE WHEN excluded.runes_json IS NULL THEN match_participants.runes_json
                WHEN COALESCE(json_array_length(excluded.runes_json, '$.primary'), 0) + COALESCE(json_array_length(excluded.runes_json, '$.secondary'), 0) + COALESCE(json_array_length(excluded.runes_json, '$.shards'), 0) >= COALESCE(json_array_length(match_participants.runes_json, '$.primary'), 0) + COALESCE(json_array_length(match_participants.runes_json, '$.secondary'), 0) + COALESCE(json_array_length(match_participants.runes_json, '$.shards'), 0)
                THEN json_patch(COALESCE(match_participants.runes_json, '{}'), excluded.runes_json)
                ELSE json_patch(excluded.runes_json, match_participants.runes_json) END",
                    params![p.puuid, p.game_id, pid],
                )?;
                conn.execute(
                    "DELETE FROM match_participants WHERE game_id = ?1 AND participant_id = ?2 AND puuid LIKE '#%'",
                    params![p.game_id, pid],
                )?;
            }
        }
        conn.execute(
            "INSERT INTO match_participants (
            game_id, puuid, summoner_name, tag_line, profile_icon_id, champion_id, team_id, win, kills, deaths, assists, total_damage_dealt, gold_earned, item0, item1, item2, item3, item4, item5, item6, spell1_id, spell2_id, participant_id, minions_killed, neutral_minions_killed, total_damage_to_champions, subteam_id, placement, runes_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29)
         ON CONFLICT(game_id, puuid) DO UPDATE SET
            summoner_name = COALESCE(excluded.summoner_name, match_participants.summoner_name),
            tag_line = COALESCE(excluded.tag_line, match_participants.tag_line),
            profile_icon_id = COALESCE(excluded.profile_icon_id, match_participants.profile_icon_id),
            champion_id = COALESCE(excluded.champion_id, match_participants.champion_id),
            team_id = COALESCE(excluded.team_id, match_participants.team_id),
            win = COALESCE(excluded.win, match_participants.win),
            kills = COALESCE(excluded.kills, match_participants.kills),
            deaths = COALESCE(excluded.deaths, match_participants.deaths),
            assists = COALESCE(excluded.assists, match_participants.assists),
            total_damage_dealt = COALESCE(excluded.total_damage_dealt, match_participants.total_damage_dealt),
            gold_earned = COALESCE(excluded.gold_earned, match_participants.gold_earned),
            item0 = COALESCE(excluded.item0, match_participants.item0),
            item1 = COALESCE(excluded.item1, match_participants.item1),
            item2 = COALESCE(excluded.item2, match_participants.item2),
            item3 = COALESCE(excluded.item3, match_participants.item3),
            item4 = COALESCE(excluded.item4, match_participants.item4),
            item5 = COALESCE(excluded.item5, match_participants.item5),
            item6 = COALESCE(excluded.item6, match_participants.item6),
            spell1_id = COALESCE(excluded.spell1_id, match_participants.spell1_id),
            spell2_id = COALESCE(excluded.spell2_id, match_participants.spell2_id),
            participant_id = COALESCE(excluded.participant_id, match_participants.participant_id),
            minions_killed = COALESCE(excluded.minions_killed, match_participants.minions_killed),
            neutral_minions_killed = COALESCE(excluded.neutral_minions_killed, match_participants.neutral_minions_killed),
            total_damage_to_champions = COALESCE(excluded.total_damage_to_champions, match_participants.total_damage_to_champions),
            subteam_id = COALESCE(excluded.subteam_id, match_participants.subteam_id),
            placement = COALESCE(excluded.placement, match_participants.placement),
            runes_json = CASE WHEN excluded.runes_json IS NULL THEN match_participants.runes_json
                WHEN COALESCE(json_array_length(excluded.runes_json, '$.primary'), 0) + COALESCE(json_array_length(excluded.runes_json, '$.secondary'), 0) + COALESCE(json_array_length(excluded.runes_json, '$.shards'), 0) >= COALESCE(json_array_length(match_participants.runes_json, '$.primary'), 0) + COALESCE(json_array_length(match_participants.runes_json, '$.secondary'), 0) + COALESCE(json_array_length(match_participants.runes_json, '$.shards'), 0)
                THEN json_patch(COALESCE(match_participants.runes_json, '{}'), excluded.runes_json)
                ELSE json_patch(excluded.runes_json, match_participants.runes_json) END",
            params![
                p.game_id,
                p.puuid,
                p.summoner_name,
                p.tag_line,
                p.profile_icon_id,
                p.champion_id,
                p.team_id,
                p.win.map(i64::from),
                p.kills,
                p.deaths,
                p.assists,
                p.total_damage_dealt,
                p.gold_earned,
                p.items[0],
                p.items[1],
                p.items[2],
                p.items[3],
                p.items[4],
                p.items[5],
                p.items[6],
                p.spell1_id,
                p.spell2_id,
                p.participant_id,
                p.minions_killed,
                p.neutral_minions_killed,
                p.total_damage_to_champions,
                p.subteam_id,
                p.placement,
                p.runes_json,
            ],
        )?;
    }
    Ok(if known.is_none() {
        UpsertOutcome::Inserted
    } else {
        UpsertOutcome::Updated
    })
}

// ---- Lesen ----------------------------------------------------------------

/// Optionale Zahl in den JSON-Vertrag übernehmen — `None` lässt den Schlüssel
/// weg (Degradationsregel), statt `null` zu schreiben.
fn put(map: &mut serde_json::Map<String, Value>, key: &str, v: Option<i64>) {
    if let Some(v) = v {
        map.insert(key.into(), json!(v));
    }
}

/// item0..item6 einer Zeile als Liste ohne leere Slots.
fn row_items(r: &rusqlite::Row) -> rusqlite::Result<Vec<i64>> {
    let mut out = Vec::new();
    for i in 0..=6 {
        if let Some(v) = r.get::<_, Option<i64>>(format!("item{i}").as_str())? {
            if v > 0 {
                out.push(v);
            }
        }
    }
    Ok(out)
}

/// spell1_id/spell2_id einer Zeile als Liste ohne leere Slots.
fn row_spells(r: &rusqlite::Row) -> rusqlite::Result<Vec<i64>> {
    let mut out = Vec::new();
    for col in ["spell1_id", "spell2_id"] {
        if let Some(v) = r.get::<_, Option<i64>>(col)? {
            if v > 0 {
                out.push(v);
            }
        }
    }
    Ok(out)
}

/// Leitet die Spielposition aus Riots `role`/`lane`-Paar ab (W3).
///
/// Riot liefert zwei getrennte, teils widerspruechliche Felder: `lane`
/// (TOP/JUNGLE/MIDDLE/BOTTOM/NONE) und `role` (SOLO/CARRY/SUPPORT/
/// DUO_CARRY/DUO_SUPPORT/NONE). Erst die Kombination ergibt die Lane im
/// heutigen Sinn — insbesondere trennt ausschliesslich `role` den
/// Botlane-Carry vom Support. Steht `lane` auf NONE (aeltere Spiele,
/// Remakes), traegt nur noch `role` Information.
fn roleid_position(lane: &str, role: &str) -> Option<&'static str> {
    let lane = lane.trim().to_ascii_uppercase();
    let role = role.trim().to_ascii_uppercase();
    match (lane.as_str(), role.as_str()) {
        ("TOP", _) => Some("TOP"),
        ("JUNGLE", _) => Some("JUNGLE"),
        ("MIDDLE" | "MID", _) => Some("MIDDLE"),
        ("BOTTOM" | "BOT", "DUO_SUPPORT" | "SUPPORT") => Some("UTILITY"),
        ("BOTTOM" | "BOT", _) => Some("BOTTOM"),
        (_, "DUO_SUPPORT" | "SUPPORT") => Some("UTILITY"),
        (_, "DUO_CARRY" | "CARRY") => Some("BOTTOM"),
        _ => None,
    }
}

/// Eine `matches`-Zeile auf den Frontend-Vertrag abbilden. Der ist absichtlich
/// feldgleich mit dem, was `parse_profile_matches` im game_watcher liefert
/// (gameId/championId/queueId/win/kills/…/cs/gold/durationSec/createdAt) —
/// damit rendert `matchRow` im Frontend beide Quellen ohne Sonderfall. Die
/// zusätzlichen Felder (level, items, spells, damageDealt/-Taken, visionScore,
/// role, lane) kommen obendrauf.
fn match_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut m = serde_json::Map::new();
    let game_id: i64 = r.get("game_id")?;
    m.insert("gameId".into(), json!(game_id));
    m.insert("puuid".into(), json!(r.get::<_, String>("puuid")?));
    put(&mut m, "participantId", r.get("participant_id")?);
    put(&mut m, "subteamId", r.get("subteam_id")?);
    put(&mut m, "placement", r.get("placement")?);
    put(&mut m, "championId", r.get("champion_id")?);
    put(&mut m, "queueId", r.get("queue_id")?);
    if let Some(mode) = r.get::<_, Option<String>>("game_mode")? {
        m.insert("gameMode".into(), json!(mode));
    }
    if let Some(w) = r.get::<_, Option<i64>>("win")? {
        m.insert("win".into(), json!(w != 0));
    }
    put(&mut m, "kills", r.get("kills")?);
    put(&mut m, "deaths", r.get("deaths")?);
    put(&mut m, "assists", r.get("assists")?);
    put(&mut m, "level", r.get("champ_level")?);
    put(&mut m, "gold", r.get("gold_earned")?);
    // damageDealt = Schaden an CHAMPIONS (was der Client im Post-Game zeigt),
    // nicht der Gesamtschaden inkl. Minions/Monster. Zeilen aus v2/v3 haben
    // hier NULL — dann fehlt das Feld und es wird kein Balken gezeigt.
    put(&mut m, "damageDealt", r.get("total_damage_to_champions")?);
    put(&mut m, "damageTaken", r.get("total_damage_taken")?);
    put(&mut m, "visionScore", r.get("vision_score")?);
    put(&mut m, "durationSec", r.get("game_duration")?);
    put(&mut m, "createdAt", r.get("game_creation")?);
    let role_raw = r.get::<_, Option<String>>("role")?;
    let lane_raw = r.get::<_, Option<String>>("lane")?;
    if let Some(role) = role_raw.as_deref() {
        m.insert("role".into(), json!(role));
    }
    if let Some(lane) = lane_raw.as_deref() {
        m.insert("lane".into(), json!(lane));
    }
    // W3: `position` additiv aus dem role/lane-Paar ableiten. Die Rohwerte
    // bleiben unveraendert erhalten, es gibt keine Schema-Migration.
    if let Some(pos) = roleid_position(
        lane_raw.as_deref().unwrap_or(""),
        role_raw.as_deref().unwrap_or(""),
    ) {
        m.insert("position".into(), json!(pos));
    }

    let minions: Option<i64> = r.get("minions_killed")?;
    let neutral: Option<i64> = r.get("neutral_minions_killed")?;
    if let Some(cs) = minions
        .zip(neutral)
        .filter(|(a, b)| *a >= 0 && *b >= 0)
        .map(|(a, b)| a + b)
    {
        m.insert("cs".into(), json!(cs));
    }
    if crate::game_context::mode(
        m.get("queueId").and_then(Value::as_i64),
        m.get("gameMode").and_then(Value::as_str).unwrap_or(""),
    ) != "RIFT"
    {
        m.remove("position");
        m.remove("role");
        m.remove("lane");
    }

    // Items/Spells in Slot-Reihenfolge, leere Slots fallen raus — gleicher
    // Vertrag wie parse_match_detail.
    if let Some(raw) = r.get::<_, Option<String>>("runes_json")? {
        if let Ok(runes) = serde_json::from_str::<Value>(&raw) {
            m.insert("runes".into(), runes);
        }
    }
    m.insert("items".into(), json!(row_items(r)?));
    m.insert("spells".into(), json!(row_spells(r)?));
    Ok(Value::Object(m))
}

/// Eine `match_participants`-Zeile auf den Vertrag der Detailansicht abbilden
/// (feldgleich mit `parse_match_detail` im game_watcher, plus `damageDealt`).
/// Ersatzschlüssel (`#<participantId>`) werden NICHT als puuid ausgeliefert —
/// das Frontend öffnet damit sonst ein Fremdprofil, das es nicht gibt.
fn participant_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let mut m = serde_json::Map::new();
    put(&mut m, "participantId", r.get("participant_id")?);
    put(&mut m, "teamId", r.get("team_id")?);
    put(&mut m, "subteamId", r.get("subteam_id")?);
    put(&mut m, "placement", r.get("placement")?);
    put(&mut m, "championId", r.get("champion_id")?);
    let puuid: String = r.get("puuid")?;
    if !puuid.starts_with('#') {
        m.insert("puuid".into(), json!(puuid));
    }
    // Name: "gameName #tagLine", wenn beides da ist, sonst der nackte Name.
    let name: Option<String> = r.get("summoner_name")?;
    let tag: Option<String> = r.get("tag_line")?;
    let profile_icon_id: Option<i64> = r.get("profile_icon_id")?;
    put(
        &mut m,
        "profileIconId",
        profile_icon_id.filter(|id| *id > 0),
    );
    if let Some(name) = name {
        let full = match tag {
            Some(t) => format!("{name} #{t}"),
            None => name,
        };
        m.insert("name".into(), json!(full));
    }
    if let Some(w) = r.get::<_, Option<i64>>("win")? {
        m.insert("win".into(), json!(w != 0));
    }
    put(&mut m, "kills", r.get("kills")?);
    put(&mut m, "deaths", r.get("deaths")?);
    put(&mut m, "assists", r.get("assists")?);
    put(&mut m, "gold", r.get("gold_earned")?);
    put(&mut m, "damageDealt", r.get("total_damage_to_champions")?);
    // CS nur, wenn beide Minion-Spalten belegt sind.
    // Zeilen aus Schema v2 kennen sie nicht — dort fehlt das Feld, und das
    // Frontend zeigt "–" statt einer erfundenen 0.
    let minions: Option<i64> = r.get("minions_killed")?;
    let neutral: Option<i64> = r.get("neutral_minions_killed")?;
    if let Some(cs) = minions
        .zip(neutral)
        .filter(|(a, b)| *a >= 0 && *b >= 0)
        .map(|(a, b)| a + b)
    {
        m.insert("cs".into(), json!(cs));
    }
    if let Some(raw) = r.get::<_, Option<String>>("runes_json")? {
        if let Ok(runes) = serde_json::from_str::<Value>(&raw) {
            m.insert("runes".into(), runes);
        }
    }
    m.insert("items".into(), json!(row_items(r)?));
    m.insert("spells".into(), json!(row_spells(r)?));
    Ok(Value::Object(m))
}

// ---- Commands -------------------------------------------------------------

/// Die eigene puuid aus der LCU lesen. `None` ⇒ Client nicht verbunden.
async fn current_puuid(app_state: &AppState) -> Option<String> {
    crate::game_watcher::lcu_fetch(app_state, "/lol-summoner/v1/current-summoner").await?["puuid"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Anzahl gespeicherter Partien eines Accounts. 0 bei fehlender DB/Fehler —
/// der Aufrufer behandelt beides gleich (dann eben tiefer Erstsync).
fn count_for(state: &Storage, puuid: &str) -> Result<i64, String> {
    state.with_connection(|conn| {
        conn.query_row(
            "SELECT COUNT(*) FROM matches WHERE puuid = ?1",
            params![puuid],
            |r| r.get::<_, i64>(0),
        )
        .map_err(|e| e.to_string())
    })
}

/// Der zuletzt SYNCHRONISIERTE Account — die App kennt zu jedem Zeitpunkt genau
/// einen eingeloggten Spieler, und sync schreibt nur Zeilen des eingeloggten
/// Accounts. Nach `created_at` (Schreibzeitpunkt) sortiert, NICHT nach
/// `game_creation`: gefragt ist der zuletzt synchronisierte Account, nicht der
/// mit der jüngsten Partie. `None`, wenn noch nie synchronisiert wurde.
fn latest_puuid(conn: &Connection) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT puuid FROM matches ORDER BY created_at DESC LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Gibt es Partien dieses Accounts ohne Champion-Schaden? Das sind Zeilen aus
/// Schema v2/v3, die vor Migration v4 geschrieben wurden. Sie zeigen sonst
/// dauerhaft keinen Schadensbalken, weil ein Nachtrag-Sync nur die erste Seite
/// anfasst. Trifft das zu, läuft der nächste Sync einmalig wieder tief und
/// schreibt die alten Partien mit dem neuen Feld neu (INSERT OR REPLACE).
fn needs_damage_backfill(state: &Storage, puuid: &str) -> Result<bool, String> {
    state.with_connection(|conn| {
        conn.query_row(
            "SELECT EXISTS(
                     SELECT 1 FROM matches
                      WHERE puuid = ?1 AND total_damage_to_champions IS NULL
                 )",
            params![puuid],
            |r| r.get::<_, bool>(0),
        )
        .map_err(|e| e.to_string())
    })
}

fn write_page_transaction_with<F>(
    conn: &Connection,
    puuid: &str,
    games: &[Value],
    before_commit: F,
) -> Result<i64, String>
where
    F: FnOnce(&rusqlite::Transaction<'_>) -> rusqlite::Result<()>,
{
    let transaction = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut fresh = 0i64;
    for game in games {
        match upsert_game(&transaction, puuid, game).map_err(|e| e.to_string())? {
            UpsertOutcome::Inserted => fresh += 1,
            UpsertOutcome::Updated | UpsertOutcome::Rejected => {}
        }
    }
    before_commit(&transaction).map_err(|e| e.to_string())?;
    transaction.commit().map_err(|e| e.to_string())?;
    Ok(fresh)
}

fn write_page_transaction(conn: &Connection, puuid: &str, games: &[Value]) -> Result<i64, String> {
    write_page_transaction_with(conn, puuid, games, |_| Ok(()))
}

/// Partien, deren Team-Detail oder Profilicons noch fehlen. `profile_icon_id=0`
/// bedeutet: Detail wurde bereits geprüft, der historische LCU-Payload trug
/// kein Icon. So laufen dieselben 25 vollständigen Partien nicht bei jedem
/// Sync erneut durch den lokalen Detail-Endpunkt.
fn detail_backfill_candidates(
    conn: &Connection,
    puuid: &str,
    cap: i64,
) -> Result<Vec<i64>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT m.game_id FROM matches m
              WHERE m.puuid = ?1
                AND (
                    (SELECT COUNT(*) FROM match_participants p
                      WHERE p.game_id = m.game_id) < 2
                    OR EXISTS (
                        SELECT 1 FROM match_participants p
                         WHERE p.game_id = m.game_id
                           AND p.puuid <> ?1
                           AND p.profile_icon_id IS NULL
                    )
                )
              ORDER BY m.game_id DESC
              LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![puuid, cap], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

/// Neue Partien aus der LCU in die lokale DB spiegeln.
///
/// Seitenweise über `begIndex`/`endIndex`. Abbruch, sobald eine Seite leer ist
/// oder — wenn für diesen Account schon etwas in der DB steht — nichts Neues
/// mehr beiträgt. Bei leerer DB läuft der Lauf bis `MAX_PAGES` durch (200
/// Partien), damit die Statistiken ab dem ersten Start belastbar sind.
///
/// Rückgabe: `{ "synced": n, "total": m }`, oder `{ "error": "..." }` wenn der
/// Client getrennt ist bzw. die DB nicht bereit ist. Nie ein Panic — ein
/// fehlgeschlagener Sync darf die App nicht mitreißen. Der DB-Lock wird nie
/// über ein await gehalten (gleiche Regel wie bei den LCU-Locks im
/// game_watcher).
pub async fn sync(state: &Storage, app_state: &AppState) -> Result<Value, String> {
    let Some(puuid) = current_puuid(app_state).await else {
        return Err("disconnected".into());
    };
    // Die Storage-Initialisierung läuft beim Start in einem Blocking-Task; ist
    // sie noch nicht durch, brechen wir sauber ab statt zu warten. Der nächste
    // Auslöser (Verbinden, EndOfGame, Sync-Button) holt es nach.
    state.with_connection(|_| Ok(()))?;

    // Ist für diesen Account schon etwas da? Entscheidet zwischen tiefem
    // Erstsync und kurzem Nachtragen.
    // Tief läuft der Sync bei leerer DB und einmalig nach Migration v4, damit
    // vorhandene Partien den Champion-Schaden nachtragen.
    let deep = count_for(state, &puuid)? == 0 || needs_damage_backfill(state, &puuid)?;

    let mut synced = 0i64;
    for page in 0..MAX_PAGES {
        let beg = page * PAGE;
        let end = beg + PAGE - 1;
        let path = format!(
            "/lol-match-history/v1/products/lol/{}/matches?begIndex={beg}&endIndex={end}",
            crate::local_http::url_encode(&puuid)
        );
        let mh = crate::game_watcher::lcu_fetch(app_state, &path)
            .await
            .ok_or_else(|| "LCU-Match-History-Abfrage fehlgeschlagen".to_string())?;
        let games: &[Value] = match mh["games"]["games"].as_array() {
            Some(g) if !g.is_empty() => g,
            Some(_) => break, // leere Seite ⇒ Ende der Historie
            None => return Err("LCU lieferte kein gueltiges Match-History-Format".into()),
        };

        let fresh = state.with_connection(|conn| write_page_transaction(conn, &puuid, games))?;
        synced += fresh;

        // Nachtrag-Sync: sobald eine Seite nichts Neues brachte, ist alles
        // Ältere schon da (die LCU liefert absteigend nach Spielzeit).
        if !deep && fresh == 0 {
            break;
        }
    }

    // Detail-Backfill: der Listen-Endpunkt liefert pro Partie nur die eigene
    // Identität. Mitspieler und ihre Profilicons stehen ausschließlich im
    // Einzelspiel-Endpunkt /lol-match-history/v1/games/{id}. Fehlende Details
    // ODER nach Migration v8 noch leere Icon-Spalten werden nachgezogen —
    // gedeckelt auf 25 Partien pro Lauf, damit ein frischer Account den Client
    // nicht flutet. Konvergenz über Connect, EndOfGame und Sync-Button.
    let mut detail_backfilled = 0i64;
    let candidates = state.with_connection(|conn| detail_backfill_candidates(conn, &puuid, 25))?;

    for game_id in candidates {
        if detail_recently_failed(game_id) {
            continue;
        }
        // Klassifikation statt blindem Cooling: nur ein antwortender
        // Endpunkt (404) belegt die 24-h-Sperre — Transport-/Server-/JSON-
        // Fehler sind transient und bleiben in der Kandidatenliste, sonst
        // würde ein Verbindungsabbruch mitten im Backfill alle restlichen
        // Partien sperren (Review Gesamtsicht).
        let detail = match crate::game_watcher::lcu_detail_fetch(
            app_state,
            &format!("/lol-match-history/v1/games/{game_id}"),
        )
        .await
        {
            crate::lcu_client::DetailFetch::Available(detail) => detail,
            crate::lcu_client::DetailFetch::Permanent => {
                note_detail_failure(game_id);
                continue;
            }
            crate::lcu_client::DetailFetch::Transient => continue,
        };
        let has_participants = detail["participants"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
        if !has_participants {
            note_detail_failure(game_id);
            continue;
        }
        // INSERT OR REPLACE ergänzt die fehlenden Mitspieler; die eigene Zeile
        // bleibt bestehen (Dedupe-Verhalten durch die Tests belegt). Ein
        // Fehlschlag darf den Gesamt-Sync nicht kippen — weiter im Lauf.
        if state
            .with_connection(|conn| {
                write_page_transaction(conn, &puuid, &[detail])?;
                // Null nach einem erfolgreichen Detailabruf heißt „Quelle
                // kannte das Icon nicht". Sentinel 0 verhindert Endlossync;
                // ein später beobachteter positiver Wert ersetzt ihn normal.
                conn.execute(
                    "UPDATE match_participants
                        SET profile_icon_id = 0
                      WHERE game_id = ?1 AND profile_icon_id IS NULL",
                    params![game_id],
                )
                .map_err(|e| e.to_string())?;
                Ok(())
            })
            .is_ok()
        {
            detail_backfilled += 1;
            // Erfolgreicher Detailabruf: Cooldown-Eintrag wieder lösen, damit
            // spätere Icon-Nullen (Sentinel-Pfad) erneut geprüft werden können.
            DETAIL_FAILURES.lock_recover().remove(&game_id);
        }
    }

    Ok(
        json!({ "synced": synced, "total": count_for(state, &puuid)?, "detailBackfilled": detail_backfilled }),
    )
}

/// Tauri-Command: Match-Historie aus der LCU nachziehen.
#[tauri::command]
pub async fn sync_match_history(
    state: State<'_, Storage>,
    app_state: State<'_, AppState>,
) -> Result<Value, String> {
    sync(&state, &app_state).await
}

/// Tauri-Command: gefilterte Historie aus der DB lesen (neueste zuerst).
/// `queue_id = None` ⇒ alle Warteschlangen. `limit` wird auf 200 gedeckelt,
/// damit ein versehentlich großes Limit das Frontend nicht flutet. Eine leere
/// Liste heißt „noch nichts synchronisiert" — das Frontend zeigt dann weiter
/// die Live-Liste aus dem Profil-Fetch.
/// Tauri camelCased die Argumente — das Frontend ruft
/// invoke("get_match_history", { limit, offset, queueId }).
#[tauri::command]
pub fn get_match_history(
    state: State<'_, Storage>,
    limit: u32,
    offset: u32,
    queue_id: Option<u32>,
) -> Result<Value, String> {
    state.with_connection(|conn| {
        let Some(puuid) = latest_puuid(conn)? else {
            return Ok(json!([])); // noch nie synchronisiert
        };
        let limit = limit.min(200) as i64;

        let sql = if queue_id.is_some() {
            "SELECT * FROM matches WHERE puuid = ?1 AND queue_id = ?2
         ORDER BY game_creation DESC LIMIT ?3 OFFSET ?4"
        } else {
            "SELECT * FROM matches WHERE puuid = ?1
         ORDER BY game_creation DESC LIMIT ?2 OFFSET ?3"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = if let Some(q) = queue_id {
            stmt.query_map(params![puuid, q, limit, offset], match_json)
        } else {
            stmt.query_map(params![puuid, limit, offset], match_json)
        }
        .map_err(|e| e.to_string())?;

        let out: Vec<Value> = rows
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        Ok(json!(out))
    })
}

/// Tauri-Command: Teilnehmer beider Teams einer Partie aus der DB.
/// Liefert `null`, wenn zu der gameId nichts gespeichert ist — das Frontend
/// fällt dann auf `get_match_detail` (LCU) zurück.
#[tauri::command]
pub fn get_match_details(state: State<'_, Storage>, game_id: i64) -> Result<Value, String> {
    state.with_connection(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT * FROM match_participants WHERE game_id = ?1
             ORDER BY team_id, participant_id",
            )
            .map_err(|e| e.to_string())?;
        let parts: Vec<Value> = stmt
            .query_map(params![game_id], participant_json)
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        if parts.is_empty() {
            return Ok(Value::Null);
        }
        let mut detail = json!({ "gameId": game_id, "participants": parts });
        if let Some((queue, mode, duration)) = conn.query_row(
            "SELECT queue_id, game_mode, game_duration FROM matches WHERE game_id = ?1 ORDER BY created_at DESC LIMIT 1",
            params![game_id], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<i64>>(2)?)),
        ).optional().map_err(|e| e.to_string())? {
            if let Some(queue) = queue { detail["queueId"] = json!(queue); }
            if let Some(mode) = mode { detail["gameMode"] = json!(mode); }
            if let Some(duration) = duration { detail["durationSec"] = json!(duration); }
        }
        Ok(detail)
    })
}

// ---- Profil-Aggregate (Blitz-artige Kennzahlen) --------------------------
//
// Die vier Abschnitte werden in je EINER SQL-Aggregation über matches bzw.
// match_participants berechnet — bewusst kein N+1, damit das Profil auch bei
// voller 200-Partien-Historie sofort rendert. Alle Commands lesen die
// bestehende DB read-only über `State<Storage>`.

/// Rundung auf zwei Nachkommastellen für Durchschnitts- und Ratenwerte. Ganz-
/// zahlige Verhältnisse (z. B. exakt 3.0) bleiben damit trotz f64 sichtbar
/// stabil und identisch, was die Aggregationstabellen im Frontend suchbar hält.
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Champion-Performance: pro Champion über alle Queues außer Arena/Mayhem.
/// Absteigend nach Spielanzahl; keine einzelne Queue repräsentiert das Aggregat.
///
/// `kills`/`deaths`/`assists` sind Schnittwerte pro Spiel (KDA), `csPerMin`,
/// `damagePerMin` und `goldPerMin` Raten — alle auf 2 Nachkommastellen. Zeilen
/// ohne Spieldauer (`game_duration` NULL/0) können keine Minutenwerte liefern;
/// sie zählen zwar für Spiele/KDA, gehen aber nicht in den Raten-Nenner ein
/// (Degradationsregel: fehlende Werte werden weggelassen, nie erfunden).
pub(crate) fn champion_performance(
    conn: &Connection,
    puuid: &str,
    cap: i64,
) -> Result<Vec<Value>, String> {
    champion_performance_rows(conn, puuid, cap, false)
}

/// Der Rift-Advisor nutzt nur seine unterstützten Rift-Queues, nicht den Profil-Pool.
pub(crate) fn rift_champion_performance(
    conn: &Connection,
    puuid: &str,
    cap: i64,
) -> Result<Vec<Value>, String> {
    champion_performance_rows(conn, puuid, cap, true)
}

fn champion_performance_rows(
    conn: &Connection,
    puuid: &str,
    cap: i64,
    rift_only: bool,
) -> Result<Vec<Value>, String> {
    // Jede Kennzahl benutzt nur ihre vollständigen Messungen. Fehlende Daten
    // sind weder Niederlagen noch Nullwerte; die Stichprobe reist mit.
    const SQL: &str = "
        WITH measured AS (
            SELECT *,
                   CASE WHEN kills >= 0 AND deaths >= 0 AND assists >= 0 THEN 1 END AS kda_ok,
                   CASE WHEN game_duration BETWEEN 60 AND 10800 AND minions_killed >= 0 AND neutral_minions_killed >= 0 THEN 1 END AS cs_ok,
                   CASE WHEN game_duration BETWEEN 60 AND 10800 AND total_damage_to_champions >= 0 THEN 1 END AS dmg_ok,
                   CASE WHEN game_duration BETWEEN 60 AND 10800 AND gold_earned >= 0 THEN 1 END AS gold_ok
              FROM matches WHERE puuid = ?1 AND champion_id IS NOT NULL
               AND COALESCE(queue_id, 0) NOT IN (1700,1710,1740,2400,3270)
               AND COALESCE(UPPER(TRIM(game_mode)), '') NOT IN ('CHERRY','ARENA','KIWI','MAYHEM','ARAM_MAYHEM')
               AND (?3 = 0 OR (queue_id IN (400,420,430,440,490,700)
                    AND COALESCE(UPPER(TRIM(game_mode)), '') IN ('','CLASSIC','RIFT','SR')))
        )
        SELECT champion_id,
               COUNT(*) AS games, COUNT(win) AS result_games,
               CASE WHEN COUNT(win) = COUNT(*) THEN SUM(win) END AS wins,
               COUNT(kda_ok) AS kda_games,
               SUM(CASE WHEN kda_ok THEN kills END) AS kills,
               SUM(CASE WHEN kda_ok THEN deaths END) AS deaths,
               SUM(CASE WHEN kda_ok THEN assists END) AS assists,
               COUNT(cs_ok) AS cs_games, COUNT(dmg_ok) AS dmg_games, COUNT(gold_ok) AS gold_games,
               SUM(CASE WHEN cs_ok THEN (minions_killed + neutral_minions_killed) * 60.0 END) / SUM(CASE WHEN cs_ok THEN game_duration END) AS cs_rate,
               SUM(CASE WHEN dmg_ok THEN total_damage_to_champions * 60.0 END) / SUM(CASE WHEN dmg_ok THEN game_duration END) AS dmg_rate,
               SUM(CASE WHEN gold_ok THEN gold_earned * 60.0 END) / SUM(CASE WHEN gold_ok THEN game_duration END) AS gold_rate
          FROM measured GROUP BY champion_id
         ORDER BY games DESC, champion_id LIMIT ?2";
    let mut stmt = conn.prepare(SQL).map_err(|e| e.to_string())?;
    let result = stmt
        .query_map(params![puuid, cap, rift_only], |r| {
            let games: i64 = r.get("games")?;
            let kda_games: i64 = r.get("kda_games")?;
            let mut m = json!({
                "championId": r.get::<_, i64>("champion_id")?,
                "games": games, "wins": r.get::<_, Option<i64>>("wins")?,
                "resultGames": r.get::<_, i64>("result_games")?, "kdaGames": kda_games,
                "csGames": r.get::<_, i64>("cs_games")?,
                "damageGames": r.get::<_, i64>("dmg_games")?,
                "goldGames": r.get::<_, i64>("gold_games")?,
            });
            if kda_games > 0 {
                let kills: i64 = r.get("kills")?;
                let deaths: i64 = r.get("deaths")?;
                let assists: i64 = r.get("assists")?;
                m["kills"] = json!(round2(kills as f64 / kda_games as f64));
                m["deaths"] = json!(round2(deaths as f64 / kda_games as f64));
                m["assists"] = json!(round2(assists as f64 / kda_games as f64));
                m["kda"] = json!(round2((kills + assists) as f64 / deaths.max(1) as f64));
            }
            for (field, column) in [
                ("csPerMin", "cs_rate"),
                ("damagePerMin", "dmg_rate"),
                ("goldPerMin", "gold_rate"),
            ] {
                if let Some(value) = r.get::<_, Option<f64>>(column)? {
                    m[field] = json!(round2(value));
                }
            }
            Ok(m)
        })
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string());
    result
}

/// Mitspieler im letzten 100-Spiele-Fenster, gruppiert nach stabiler Identität.
/// Der eigene Spieler ist über `p.puuid <> ?1` UND
/// `own.participant_id IS NOT p.participant_id` ausgeschlossen — Letzteres
/// fängt die eigene Zeile auch dann, wenn sie ohne echte PUUID mit dem
/// Ersatzschlüssel `#<participantId>` gespeichert wurde. Genau deshalb darf
/// der Ersatzschlüssel-Präfix KEIN Ausschlusskriterium sein: Er trifft auch
/// legitime Mitspieler, denen die LCU keine PUUID geliefert hat. `IS NOT`
/// (statt `<>`) ist NULL-sicher für Altsynchronisate ohne participant_id.
/// Mindestens zwei verschiedene Partien innerhalb der letzten 100 Spiele
/// des Profilaccounts. Echte PUUIDs überleben Namenswechsel; nur Altdaten ohne
/// PUUID benutzen Name+Tag. Arena erfordert belegte Subteams, nie team_id.
/// Sortierung: gemeinsame Spiele, letzter Zeitpunkt, stabile Identität.
fn recently_played_with(conn: &Connection, puuid: &str, cap: i64) -> Result<Vec<Value>, String> {
    const SQL: &str = "
        WITH recent AS (
             SELECT game_id, game_creation, queue_id, game_mode, win
               FROM matches WHERE puuid = ?1
              ORDER BY game_creation DESC, game_id DESC LIMIT 100
        ), teammate_games AS (
             SELECT p.*, m.game_creation, m.win AS own_win,
                    CASE WHEN p.puuid NOT LIKE '#%' AND p.puuid <> '' THEN 'p:' || p.puuid
                         ELSE 'n:' || p.summoner_name || '#' || COALESCE(p.tag_line, '') END AS identity_key
               FROM recent m
               JOIN match_participants own ON own.game_id = m.game_id AND own.puuid = ?1
               JOIN match_participants p ON p.game_id = m.game_id
              WHERE p.puuid <> ?1 AND own.participant_id IS NOT p.participant_id
                AND ((p.puuid NOT LIKE '#%' AND TRIM(p.puuid) <> '')
                     OR (p.puuid LIKE '#%' AND TRIM(COALESCE(p.summoner_name, '')) <> ''
                         AND TRIM(COALESCE(p.tag_line, '')) <> ''))
                AND CASE
                    WHEN (m.queue_id IN (1700,1710,1740) AND COALESCE(UPPER(m.game_mode), '') IN ('','CHERRY','ARENA'))
                      OR (m.queue_id IS NULL AND UPPER(m.game_mode) IN ('CHERRY','ARENA'))
                    THEN own.subteam_id > 0 AND p.subteam_id = own.subteam_id
                    WHEN (m.queue_id IN (400,420,430,440,490,700,830,840,850,870,880,890) AND COALESCE(UPPER(m.game_mode), '') IN ('','CLASSIC','RIFT','SR'))
                      OR (m.queue_id = 480 AND COALESCE(UPPER(m.game_mode), '') IN ('','CLASSIC','RIFT','SR','SWIFTPLAY'))
                      OR (m.queue_id IN (450,720) AND COALESCE(UPPER(m.game_mode), '') IN ('','ARAM'))
                      OR (m.queue_id IN (2400,3270) AND COALESCE(UPPER(m.game_mode), '') IN ('','ARAM','KIWI','MAYHEM'))
                      OR (m.queue_id IS NULL AND UPPER(m.game_mode) IN ('ARAM','KIWI','MAYHEM'))
                    THEN own.team_id > 0 AND own.team_id = p.team_id
                    ELSE 0 END
        ), summary AS (
             SELECT identity_key, COUNT(DISTINCT game_id) AS games,
                    COUNT(DISTINCT CASE WHEN own_win = 1 THEN game_id END) AS wins,
                    COUNT(DISTINCT CASE WHEN own_win IS NOT NULL THEN game_id END) AS result_games,
                    MAX(game_creation) AS last_played_at,
                    MAX(CASE WHEN puuid NOT LIKE '#%' AND puuid <> '' THEN puuid END) AS real_puuid
               FROM teammate_games GROUP BY identity_key
             HAVING COUNT(DISTINCT game_id) >= 2
        )
        SELECT summary.*,
               (SELECT summoner_name FROM teammate_games t WHERE t.identity_key = summary.identity_key
                 ORDER BY game_creation DESC, game_id DESC LIMIT 1) AS name,
               (SELECT tag_line FROM teammate_games t WHERE t.identity_key = summary.identity_key
                 ORDER BY game_creation DESC, game_id DESC LIMIT 1) AS tag,
               (SELECT profile_icon_id FROM teammate_games t WHERE t.identity_key = summary.identity_key
                   AND profile_icon_id > 0 ORDER BY game_creation DESC, game_id DESC LIMIT 1) AS profile_icon_id
          FROM summary
         ORDER BY games DESC, last_played_at DESC, identity_key
         LIMIT ?2";
    let mut stmt = conn.prepare(SQL).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![puuid, cap], |r| {
            Ok((
                r.get::<_, Option<String>>("name")?,
                r.get::<_, Option<String>>("tag")?,
                r.get::<_, i64>("games")?,
                r.get::<_, i64>("wins")?,
                r.get::<_, i64>("result_games")?,
                r.get::<_, Option<i64>>("profile_icon_id")?,
                r.get::<_, Option<i64>>("last_played_at")?,
                r.get::<_, Option<String>>("real_puuid")?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for row in rows {
        let (name, tag, games, wins, result_games, profile_icon_id, last_played_at, real_puuid) =
            row.map_err(|e| e.to_string())?;
        let mut m = serde_json::Map::new();
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            m.insert("name".into(), json!(name));
        }
        if let Some(tag) = tag {
            m.insert("tagLine".into(), json!(tag));
        }
        if let Some(profile_icon_id) = profile_icon_id {
            m.insert("profileIconId".into(), json!(profile_icon_id));
        }
        m.insert("games".into(), json!(games));
        m.insert(
            "wins".into(),
            if result_games == games {
                json!(wins)
            } else {
                Value::Null
            },
        );
        m.insert("resultGames".into(), json!(result_games));
        if let Some(ts) = last_played_at {
            m.insert("lastPlayedAt".into(), json!(ts));
        }
        // Echte PUUID nur, wenn sie tatsächlich gespeichert ist — der
        // Ersatzschlüssel '#<participantId>' ist niemals klickbare Identität.
        if let Some(p) = real_puuid.filter(|p| !p.is_empty() && !p.starts_with('#')) {
            m.insert("puuid".into(), json!(p));
        }
        out.push(Value::Object(m));
    }
    Ok(out)
}

/// Queue-Bilanzen: pro Warteschlange Spiele/Siege plus die (innerhalb einer
/// Queue konstante) Spielart. `gameMode` wird weggelassen, wenn die Zeilen der
/// Queue sie nicht tragen (z. B. uralte Synchronisate).
fn queue_records(conn: &Connection, puuid: &str, cap: i64) -> Result<Vec<Value>, String> {
    const SQL: &str = "
        SELECT queue_id,
               MAX(game_mode)         AS mode,
               COUNT(*)               AS games,
               CASE WHEN COUNT(win) = COUNT(*) THEN SUM(win) END AS wins,
               COUNT(win) AS result_games
          FROM matches
         WHERE puuid = ?1 AND queue_id IS NOT NULL
         GROUP BY queue_id
         ORDER BY games DESC, queue_id
         LIMIT ?2";
    let mut stmt = conn.prepare(SQL).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![puuid, cap], |r| {
            Ok((
                r.get::<_, i64>("queue_id")?,
                r.get::<_, Option<String>>("mode")?,
                r.get::<_, i64>("games")?,
                r.get::<_, Option<i64>>("wins")?,
                r.get::<_, i64>("result_games")?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for row in rows {
        let (queue_id, mode, games, wins, result_games) = row.map_err(|e| e.to_string())?;
        let mut m = serde_json::Map::new();
        m.insert("queueId".into(), json!(queue_id));
        if let Some(mode) = mode {
            m.insert("gameMode".into(), json!(mode));
        }
        m.insert("games".into(), json!(games));
        m.insert("wins".into(), json!(wins));
        m.insert("resultGames".into(), json!(result_games));
        out.push(Value::Object(m));
    }
    Ok(out)
}

/// Die letzten 8 Spiele je Queue (`{championId, win}`), neueste zuerst.
/// Liefert EINEN Eintrag pro vorhandener Queue — das Frontend pickt sich daraus
/// je nach Tab den gewünschten (z. B. die zuletzt gespielte Nicht-Classic-Queue
/// für Blitz-artige Recent-Reihen). Ein Fenster-`ROW_NUMBER` über die ganze
/// Historie erspart die N-fache Einzelabfrage pro Queue.
fn recent_by_queue(
    conn: &Connection,
    puuid: &str,
) -> Result<serde_json::Map<String, Value>, String> {
    const SQL: &str = "
        SELECT queue_id, champion_id, win, rn
          FROM (
               SELECT queue_id, champion_id, win,
                      ROW_NUMBER() OVER (
                          PARTITION BY queue_id
                          ORDER BY game_creation DESC, game_id DESC
                      ) AS rn
                 FROM matches
                WHERE puuid = ?1 AND champion_id IS NOT NULL AND queue_id IS NOT NULL
          )
         WHERE rn <= 8
         ORDER BY queue_id, rn";
    let mut stmt = conn.prepare(SQL).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![puuid], |r| {
            Ok((
                r.get::<_, i64>("queue_id")?,
                r.get::<_, i64>("champion_id")?,
                r.get::<_, Option<i64>>("win")?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut map: serde_json::Map<String, Value> = serde_json::Map::new();
    for row in rows {
        let (queue_id, champion_id, win) = row.map_err(|e| e.to_string())?;
        let key = queue_id.to_string();
        let list = map
            .entry(key)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .expect("recent_by_queue legt nur Listen an");
        list.push(json!({ "championId": champion_id, "win": win.map(|w| w != 0) }));
    }
    Ok(map)
}

/// Reine DB-Rechnung für `get_profile_stats` — als eigene Funktion ausgelagert,
/// damit die Unit-Tests sie direkt gegen eine In-Memory-DB prüfen können.
fn profile_stats_impl(conn: &Connection, puuid: &str, limit: u32) -> Result<Value, String> {
    // Blitz zeigt ~20 Champions; ein versehentlich großes Limit soll das
    // Frontend nicht fluten. Die anderen Abschnitte teilen sich dasselbe Cap.
    let cap = limit.min(20) as i64;
    Ok(json!({
        "championPerformance": champion_performance(conn, puuid, cap)?,
        "recentlyPlayedWith": recently_played_with(conn, puuid, cap)?,
        "teammateWindow": { "limit": 100, "games": conn.query_row(
            "SELECT COUNT(*) FROM (SELECT game_id FROM matches WHERE puuid = ?1 ORDER BY game_creation DESC, game_id DESC LIMIT 100)",
            params![puuid], |row| row.get::<_, i64>(0)
        ).map_err(|error| error.to_string())? },
        "queueRecords": queue_records(conn, puuid, cap)?,
        "recentByQueue": recent_by_queue(conn, puuid)?,
    }))
}

/// Tauri-Command: Blitz-artige Profilkennzahlen aus der lokalen DB.
///
/// `puuid = None` (oder leer) auflösen zum zuletzt synchronisierten Account —
/// dasselbe Gerät wie `get_match_history`, damit das Frontend die puuid nicht
/// kennen muss. Rückgabe (camelCase):
/// ```
/// {
///   "championPerformance": [{ championId, games, wins, kills, deaths, assists,
///                             csPerMin, damagePerMin, goldPerMin }…], // absteigend nach games, max 20
///   "recentlyPlayedWith":  [{ name, tagLine, games, wins }…], // gleiche Team, >=2 Spiele, ohne selbst
///   "queueRecords":        [{ queueId, gameMode, games, wins }…],
///   "recentByQueue":       { "<queueId>": [{ championId, win }…bis 8], … } // je vorhandener Queue
/// }
/// ```
/// `kills/deaths/assists` sind Schnitte pro Spiel (KDA); `csPerMin`/
/// `damagePerMin`/`goldPerMin` Raten (letztere nur, wenn die Zeilen Gold
/// tragen — Altsynchronisate haben keins); `win` immer als bool.
#[tauri::command]
pub fn get_profile_stats(
    state: State<'_, Storage>,
    puuid: Option<String>,
    limit: u32,
) -> Result<Value, String> {
    state.with_connection(|conn| {
        let puuid = match puuid.as_deref() {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => latest_puuid(conn)?.ok_or("noch nie synchronisiert")?,
        };
        profile_stats_impl(conn, &puuid, limit)
    })
}

// ---- Rang-Snapshot-Historie ----------------------------------------------

/// Reine DB-Rechnung für `record_rank_snapshot`: schreibt nur, wenn sich
/// (tier, division, lp) gegenüber dem letzten Snapshot derselben Queue
/// unterscheidet. `None`-Werte (Platzierungsspiele ohne Rang) vergleichen
/// dabei sauber — NULL == NULL ist in SQL kein Vergleich, deshalb hier in Rust.
#[allow(clippy::too_many_arguments)] // fester Tauri-Command-Vertrag (7 Datenfelder)
fn record_rank_snapshot_impl(
    conn: &Connection,
    puuid: &str,
    queue: &str,
    tier: Option<String>,
    division: Option<String>,
    lp: Option<i64>,
    wins: Option<i64>,
    losses: Option<i64>,
) -> Result<Value, String> {
    let last: Option<(Option<String>, Option<String>, Option<i64>)> = conn
        .query_row(
            "SELECT tier, division, lp FROM rank_history
              WHERE puuid = ?1 AND queue = ?2
              ORDER BY captured_at DESC, id DESC LIMIT 1",
            params![puuid, queue],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    // Gleicher Rangstand ⇒ kein neuer Snapshot (Dedup). wins/losses sind
    // bewusst ausgenommen — nur die drei Rangfelder lösen einen Eintrag aus.
    if last.as_ref() == Some(&(tier.clone(), division.clone(), lp)) {
        return Ok(json!({ "stored": false }));
    }

    conn.execute(
        "INSERT INTO rank_history
            (puuid, queue, tier, division, lp, wins, losses, captured_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![puuid, queue, tier, division, lp, wins, losses, now_secs()],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "stored": true }))
}

/// Tauri-Command: Rang-Snapshot schreiben, wenn er sich geändert hat.
/// `captured_at` = Unix-Sekunden (JETZT). Liefert `{ "stored": bool }` — das
/// Frontend kann damit z. B. einen „Rang geändert"-Hinweis zeigen.
#[allow(clippy::too_many_arguments)] // feste Tauri-Command-Signatur (7 Datenfelder + State)
#[tauri::command]
pub fn record_rank_snapshot(
    state: State<'_, Storage>,
    puuid: String,
    queue: String,
    tier: Option<String>,
    division: Option<String>,
    lp: Option<i64>,
    wins: Option<i64>,
    losses: Option<i64>,
) -> Result<Value, String> {
    state.with_connection(|conn| {
        record_rank_snapshot_impl(conn, &puuid, &queue, tier, division, lp, wins, losses)
    })
}

/// Reine DB-Rechnung für `get_rank_history`: Snapshot-Reihe EINER Queue,
/// aufsteigend nach Zeit (ältester zuerst — das Frontend zeichnet die
/// LP-Sparkline von links nach rechts).
fn rank_history_impl(
    conn: &Connection,
    puuid: &str,
    queue: &str,
    limit: u32,
) -> Result<Value, String> {
    let limit = limit.min(200) as i64;
    let mut stmt = conn
        .prepare(
            "SELECT tier, division, lp, wins, losses, captured_at
               FROM rank_history
              WHERE puuid = ?1 AND queue = ?2
              ORDER BY captured_at ASC, id ASC
              LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![puuid, queue, limit], |r| {
            Ok((
                r.get::<_, Option<String>>("tier")?,
                r.get::<_, Option<String>>("division")?,
                r.get::<_, Option<i64>>("lp")?,
                r.get::<_, Option<i64>>("wins")?,
                r.get::<_, Option<i64>>("losses")?,
                r.get::<_, i64>("captured_at")?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for row in rows {
        let (tier, division, lp, wins, losses, captured_at) = row.map_err(|e| e.to_string())?;
        let mut m = serde_json::Map::new();
        // Degradationsregel: fehlende Werte (z. B. Platzierungen ohne Rang)
        // weglassen statt null zu schreiben.
        if let Some(tier) = tier {
            m.insert("tier".into(), json!(tier));
        }
        if let Some(division) = division {
            m.insert("division".into(), json!(division));
        }
        if let Some(lp) = lp {
            m.insert("lp".into(), json!(lp));
        }
        if let Some(wins) = wins {
            m.insert("wins".into(), json!(wins));
        }
        if let Some(losses) = losses {
            m.insert("losses".into(), json!(losses));
        }
        m.insert("capturedAt".into(), json!(captured_at));
        out.push(Value::Object(m));
    }
    Ok(json!(out))
}

/// Tauri-Command: Rang-Historie einer Queue, aufsteigend nach Zeit.
/// `limit` wird auf 200 gedeckelt.
#[tauri::command]
pub fn get_rank_history(
    state: State<'_, Storage>,
    puuid: String,
    queue: String,
    limit: u32,
) -> Result<Value, String> {
    state.with_connection(|conn| rank_history_impl(conn, &puuid, &queue, limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roleid_position_maps_lane_role_to_position() {
        // Solo-Lanes: die Rolle ist irrelevant, die Lane entscheidet.
        assert_eq!(roleid_position("TOP", "SOLO"), Some("TOP"));
        assert_eq!(roleid_position("JUNGLE", "NONE"), Some("JUNGLE"));
        assert_eq!(roleid_position("MIDDLE", "SOLO"), Some("MIDDLE"));

        // Botlane: ausschliesslich `role` trennt Carry und Support.
        assert_eq!(roleid_position("BOTTOM", "DUO_CARRY"), Some("BOTTOM"));
        assert_eq!(roleid_position("BOTTOM", "DUO_SUPPORT"), Some("UTILITY"));
        assert_eq!(roleid_position("BOTTOM", "SUPPORT"), Some("UTILITY"));

        // lane == NONE (aeltere Spiele/Remakes): nur die Rolle traegt Info.
        assert_eq!(roleid_position("NONE", "DUO_SUPPORT"), Some("UTILITY"));
        assert_eq!(roleid_position("NONE", "DUO_CARRY"), Some("BOTTOM"));

        // Gross-/Kleinschreibung und Rand-Whitespace duerfen nicht stoeren.
        assert_eq!(
            roleid_position(" bottom ", " duo_support "),
            Some("UTILITY")
        );

        // Keine ableitbare Position -> None, statt etwas zu erfinden.
        assert_eq!(roleid_position("NONE", "NONE"), None);
        assert_eq!(roleid_position("", ""), None);
    }

    #[test]
    fn detail_cooling_blocks_only_within_cooldown() {
        // Frischer Fehlschlag: innerhalb des Cooldowns blockiert.
        assert!(cooling_elapsed(Instant::now(), Instant::now()));
        // Eintrag älter als der Cooldown: blockiert nicht mehr — der Sync darf
        // die game_id erneut versuchen.
        let expired = Instant::now() - DETAIL_RETRY_COOLDOWN - Duration::from_secs(60);
        assert!(!cooling_elapsed(expired, Instant::now()));
    }

    /// Minimal-Spiel im LCU-Match-History-Format mit zwei Teilnehmern.
    fn game(game_id: i64, puuid: &str) -> Value {
        json!({
            "gameId": game_id,
            "gameCreation": 1_754_000_000_000i64,
            "gameDuration": 1732,
            "gameMode": "CLASSIC",
            "queueId": 420,
            "participantIdentities": [
                { "participantId": 1, "player": { "puuid": puuid, "gameName": "Ich", "tagLine": "EUW" } },
                { "participantId": 2, "player": { "puuid": "other", "summonerName": "Gegner" } }
            ],
            "participants": [
                {
                    "participantId": 1, "teamId": 100, "championId": 64,
                    "spell1Id": 11, "spell2Id": 4,
                    "timeline": { "role": "NONE", "lane": "JUNGLE" },
                    "stats": {
                        "win": true, "kills": 8, "deaths": 3, "assists": 11,
                        "champLevel": 16, "goldEarned": 13820,
                        "totalDamageDealt": 142310, "totalDamageTaken": 28940,
                        "totalDamageDealtToChampions": 31450,
                        "totalMinionsKilled": 42, "neutralMinionsKilled": 88,
                        "visionScore": 21,
                        "item0": 3153, "item1": 3111, "item2": 0, "item3": 0,
                        "item4": 0, "item5": 0, "item6": 3340
                    }
                },
                {
                    "participantId": 2, "teamId": 200, "championId": 17,
                    "spell1Id": 4, "spell2Id": 14,
                    "stats": {
                        "win": false, "kills": 2, "deaths": 9, "assists": 4,
                        "goldEarned": 8100, "totalDamageDealt": 60120,
                        "totalDamageDealtToChampions": 9840,
                        "item0": 3006, "item1": 0, "item2": 0, "item3": 0,
                        "item4": 0, "item5": 0, "item6": 3340
                    }
                }
            ]
        })
    }

    /// Frisch migrierte In-Memory-DB — dasselbe Schema wie im Produktivpfad
    /// (storage.rs MIGRATIONS), nicht eine handgepflegte Kopie davon.
    fn open() -> Connection {
        crate::storage::test_connection()
    }

    #[test]
    fn sparse_resync_and_identity_enrichment_preserve_historical_detail() {
        let conn = open();
        let mut full = game(7001, "me");
        full["participants"][0]["stats"]["perk0"] = json!(8005);
        full["participants"][0]["stats"]["perkPrimaryStyle"] = json!(8000);
        full["participants"][0]["stats"]["perk1"] = json!(8009);
        full["participants"][0]["stats"]["item0"] = json!(999999);
        full["participants"][0]["playerSubteamId"] = json!(4);
        full["participants"][0]["stats"]["subteamPlacement"] = json!(2);
        full["participantIdentities"][1]["player"]["puuid"] = Value::Null;
        upsert_game(&conn, "me", &full).unwrap();
        let original = conn
            .query_row("SELECT * FROM matches WHERE game_id = 7001", [], match_json)
            .unwrap();
        let original_other = conn
            .query_row(
                "SELECT * FROM match_participants WHERE game_id = 7001 AND participant_id = 2",
                [],
                participant_json,
            )
            .unwrap();
        let sparse = json!({
            "gameId": 7001,
            "participantIdentities": [
                { "participantId": 1, "player": { "puuid": "me" } },
                { "participantId": 2, "player": { "puuid": "real-other" } }
            ],
            "participants": [ { "participantId": 1, "stats": { "perk0": 8005 } }, { "participantId": 2 } ]
        });
        for _ in 0..3 {
            upsert_game(&conn, "me", &sparse).unwrap();
        }
        assert_eq!(
            conn.query_row("SELECT * FROM matches WHERE game_id = 7001", [], match_json)
                .unwrap(),
            original
        );
        let enriched = conn
            .query_row(
                "SELECT * FROM match_participants WHERE game_id = 7001 AND puuid = 'real-other'",
                [],
                participant_json,
            )
            .unwrap();
        assert_eq!(enriched["items"], original_other["items"]);
        assert_eq!(enriched["damageDealt"], original_other["damageDealt"]);
        assert_eq!(enriched["name"], original_other["name"]);
        // A later response without PUUID must reuse the already-observed identity.
        upsert_game(&conn, "me", &full).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM match_participants WHERE game_id = 7001",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
        let own = conn
            .query_row(
                "SELECT * FROM match_participants WHERE game_id = 7001 AND puuid = 'me'",
                [],
                participant_json,
            )
            .unwrap();
        assert_eq!(own["runes"]["keystone"], 8005);
        assert_eq!(
            own["runes"]["primary"],
            json!([8005, 8009]),
            "partial refresh cannot shorten known rune page"
        );
        assert_eq!(own["placement"], 2);
        assert_eq!(own["items"][0], 999999);
    }

    #[test]
    fn aggregate_metrics_use_complete_samples_across_queues() {
        let conn = open();
        let mut good = game(7101, "me");
        good["gameDuration"] = json!(600);
        good["participants"][0]["stats"] = json!({
            "win": true, "kills": 10, "deaths": 0, "assists": 10,
            "totalDamageDealtToChampions": 10000, "goldEarned": 1000,
            "totalMinionsKilled": 90, "neutralMinionsKilled": 10
        });
        upsert_game(&conn, "me", &good).unwrap();
        let mut unknown = good.clone();
        unknown["gameId"] = json!(7102);
        unknown["participants"][0]["stats"] = json!({});
        upsert_game(&conn, "me", &unknown).unwrap();
        let mut invalid_duration = good.clone();
        invalid_duration["gameId"] = json!(7103);
        invalid_duration["gameDuration"] = json!(0);
        invalid_duration["participants"][0]["stats"]["kills"] = json!(2);
        invalid_duration["participants"][0]["stats"]["deaths"] = json!(1);
        invalid_duration["participants"][0]["stats"]["assists"] = json!(3);
        upsert_game(&conn, "me", &invalid_duration).unwrap();
        let mut aram = good.clone();
        aram["gameId"] = json!(7104);
        aram["queueId"] = json!(450);
        aram["gameMode"] = json!("ARAM");
        upsert_game(&conn, "me", &aram).unwrap();
        let perf = champion_performance(&conn, "me", 20).unwrap();
        assert_eq!(perf.len(), 1);
        let champion = &perf[0];
        assert_eq!(champion["games"], 4);
        assert_eq!(champion["resultGames"], 3);
        assert!(champion["wins"].is_null());
        assert_eq!(champion["kdaGames"], 3);
        assert_eq!(
            champion["kda"], 45.0,
            "aggregate ratio uses sum deaths, not max(1, average deaths)"
        );
        assert_eq!(champion["csPerMin"], 10.0);
        assert_eq!(champion["damagePerMin"], 1000.0);
        assert_eq!(champion["goldPerMin"], 100.0);
        for sample in ["csGames", "damageGames", "goldGames"] {
            assert_eq!(champion[sample], 2);
        }
        let queues = queue_records(&conn, "me", 20).unwrap();
        assert!(queues.iter().find(|r| r["queueId"] == 420).unwrap()["wins"].is_null());
        let recent = recent_by_queue(&conn, "me").unwrap();
        assert!(recent["420"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["win"].is_null()));
        let missing = conn
            .query_row("SELECT * FROM matches WHERE game_id = 7102", [], match_json)
            .unwrap();
        for field in ["kills", "cs", "damageDealt", "win"] {
            assert!(missing.get(field).is_none(), "{field}");
        }
    }

    #[test]
    fn teammates_filter_before_limit_tie_by_identity_and_isolate_accounts() {
        let conn = open();
        for id in 1..=3 {
            let mut g = game(7200 + id, "me");
            g["gameCreation"] = json!(id * 1000);
            g["participants"][1]["teamId"] = json!(100);
            g["participantIdentities"][1]["player"] =
                json!({ "puuid": "b", "gameName": "Same", "tagLine": "EUW" });
            if id <= 2 {
                let mut p = g["participants"][1].clone();
                p["participantId"] = json!(3);
                g["participants"].as_array_mut().unwrap().push(p);
                g["participantIdentities"].as_array_mut().unwrap().push(json!({ "participantId": 3, "player": { "puuid": "a", "gameName": "Same", "tagLine": "EUW" } }));
            }
            upsert_game(&conn, "me", &g).unwrap();
            upsert_game(&conn, "me", &g).unwrap();
        }
        let first = recently_played_with(&conn, "me", 1).unwrap();
        assert_eq!(first[0]["puuid"], "b");
        assert_eq!(first[0]["games"], 3);
        assert_eq!(
            first[0]["wins"], 3,
            "use the profile player's actual result, not a stale teammate result"
        );
        conn.execute(
            "DELETE FROM matches WHERE game_id = 7203 AND puuid = 'me'",
            [],
        )
        .unwrap();
        let tied = recently_played_with(&conn, "me", 20).unwrap();
        assert_eq!(tied[0]["puuid"], "a");
        assert_eq!(tied[1]["puuid"], "b");
        let mut other = game(7300, "other-account");
        other["participants"][1]["teamId"] = json!(100);
        other["participantIdentities"][1]["player"]["puuid"] = json!("b");
        upsert_game(&conn, "other-account", &other).unwrap();
        assert!(recently_played_with(&conn, "other-account", 20)
            .unwrap()
            .is_empty());
        assert_eq!(
            recently_played_with(&conn, "me", 20).unwrap()[1]["games"],
            2
        );
        conn.execute("UPDATE matches SET queue_id = 99999", [])
            .unwrap();
        assert!(recently_played_with(&conn, "me", 20).unwrap().is_empty());
    }

    #[test]
    fn parse_match_row_maps_own_participant() {
        let row = parse_match_row(&game(1, "me"), "me").unwrap();
        assert_eq!(row.game_id, 1);
        assert_eq!(row.champion_id, Some(64));
        assert_eq!(row.win, Some(true));
        assert_eq!(row.champ_level, Some(16));
        assert_eq!(row.vision_score, Some(21));
        assert_eq!(row.minions_killed, Some(42));
        assert_eq!(row.neutral_minions_killed, Some(88));
        assert_eq!(row.spell1_id, Some(11));
        // Slot-Treue: item2..item5 sind leer, item6 (Trinket) ist belegt.
        assert_eq!(row.items[0], Some(3153));
        assert_eq!(row.items[2], Some(0));
        assert_eq!(row.items[6], Some(3340));
        // "NONE" ist keine Rolle — verworfen, nicht gespeichert.
        assert_eq!(row.role, None);
        assert_eq!(row.lane.as_deref(), Some("JUNGLE"));
    }

    #[test]
    fn parse_match_row_rejects_foreign_and_keyless_games() {
        // puuid nicht im Spiel ⇒ gehört nicht zu diesem Account.
        assert!(parse_match_row(&game(1, "me"), "someone-else").is_none());
        // ohne gameId fehlt der Schlüssel ⇒ Zeile wertlos.
        let mut g = game(1, "me");
        g.as_object_mut().unwrap().remove("gameId");
        assert!(parse_match_row(&g, "me").is_none());
    }

    #[test]
    fn parse_participant_rows_covers_both_teams() {
        let parts = parse_participant_rows(&game(7, "me"), 7);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].summoner_name.as_deref(), Some("Ich"));
        assert_eq!(parts[0].tag_line.as_deref(), Some("EUW"));
        assert_eq!(parts[0].team_id, Some(100));
        // Ohne gameName greift summonerName als Rückfall.
        assert_eq!(parts[1].summoner_name.as_deref(), Some("Gegner"));
        assert_eq!(parts[1].team_id, Some(200));
    }

    #[test]
    fn participants_without_puuid_get_distinct_surrogate_keys() {
        let mut g = game(3, "me");
        // Beide Identitäten ohne puuid — ohne Ersatzschlüssel würde die zweite
        // Zeile die erste überschreiben (PK game_id+puuid).
        g["participantIdentities"][0]["player"]["puuid"] = json!("");
        g["participantIdentities"][1]["player"]["puuid"] = json!("");
        let parts = parse_participant_rows(&g, 3);
        assert_eq!(parts[0].puuid, "#1");
        assert_eq!(parts[1].puuid, "#2");
    }

    #[test]
    fn upsert_is_idempotent_and_reports_novelty() {
        let conn = open();
        let g = game(42, "me");
        assert_eq!(
            upsert_game(&conn, "me", &g).unwrap(),
            UpsertOutcome::Inserted,
            "erster Lauf ist neu"
        );
        assert_eq!(
            upsert_game(&conn, "me", &g).unwrap(),
            UpsertOutcome::Updated,
            "zweiter Lauf ist bekannt"
        );
        let matches: i64 = conn
            .query_row("SELECT COUNT(*) FROM matches", [], |r| r.get(0))
            .unwrap();
        let parts: i64 = conn
            .query_row("SELECT COUNT(*) FROM match_participants", [], |r| r.get(0))
            .unwrap();
        assert_eq!(matches, 1, "kein Duplikat trotz zweitem Schreiben");
        assert_eq!(parts, 2);
    }

    #[test]
    fn page_transaction_rolls_back_on_statement_failure() {
        let conn = open();
        conn.execute_batch(
            "CREATE TRIGGER fail_participant BEFORE INSERT ON match_participants
             BEGIN SELECT RAISE(ABORT, 'injected participant failure'); END;",
        )
        .unwrap();

        let result = write_page_transaction(&conn, "me", &[game(43, "me")]);
        assert!(result.is_err());
        let matches: i64 = conn
            .query_row("SELECT COUNT(*) FROM matches", [], |row| row.get(0))
            .unwrap();
        let participants: i64 = conn
            .query_row("SELECT COUNT(*) FROM match_participants", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!((matches, participants), (0, 0));
    }

    #[test]
    fn page_transaction_reports_commit_failure_and_keeps_no_rows() {
        let conn = open();
        let result = write_page_transaction_with(&conn, "me", &[game(44, "me")], |tx| {
            // Simuliert eine extern abgebrochene Transaktion unmittelbar vor
            // dem Commit; commit() muss den Fehler propagieren.
            tx.execute_batch("ROLLBACK")
        });
        assert!(result.is_err());
        let matches: i64 = conn
            .query_row("SELECT COUNT(*) FROM matches", [], |row| row.get(0))
            .unwrap();
        assert_eq!(matches, 0);
    }

    #[test]
    fn same_game_two_accounts_keeps_both_rows() {
        // Der Grund für den zusammengesetzten Primärschlüssel: ein Duo-Spiel
        // zweier eigener Accounts darf nicht eine der beiden Zeilen verlieren.
        let conn = open();
        let mut g = game(99, "acc-a");
        g["participantIdentities"][1]["player"]["puuid"] = json!("acc-b");
        upsert_game(&conn, "acc-a", &g).unwrap();
        upsert_game(&conn, "acc-b", &g).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM matches WHERE game_id = 99", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn match_json_matches_frontend_contract() {
        let conn = open();
        upsert_game(&conn, "me", &game(5, "me")).unwrap();
        let v = conn
            .query_row("SELECT * FROM matches WHERE game_id = 5", [], match_json)
            .unwrap();
        assert_eq!(v["gameId"], json!(5));
        assert_eq!(v["win"], json!(true), "win kommt als bool, nicht als 0/1");
        assert_eq!(v["cs"], json!(130), "cs = 42 Minions + 88 neutrale");
        assert_eq!(v["level"], json!(16));
        assert_eq!(
            v["damageDealt"],
            json!(31450),
            "damageDealt ist der Schaden an CHAMPIONS, nicht der Gesamtschaden"
        );
        assert_eq!(v["durationSec"], json!(1732));
        // Leere Item-Slots fallen in der Liste raus (Vertrag wie im Detail).
        assert_eq!(v["items"], json!([3153, 3111, 3340]));
        assert_eq!(v["spells"], json!([11, 4]));
    }

    #[test]
    fn history_account_is_the_last_synced_one_not_the_last_played() {
        // Regression: die Abfrage wählte den Account mit der jüngsten PARTIE.
        // Loggt sich B ein, während A zuletzt später gespielt hat, bekäme B
        // damit die Historie von A zu sehen — genau der Fall, für den der
        // Primärschlüssel (game_id, puuid) existiert.
        let conn = open();
        // A: ältere Partie, aber später synchronisiert (= gerade eingeloggt).
        // B: jüngere Partie, früher synchronisiert.
        conn.execute(
            "INSERT INTO matches (game_id, puuid, game_creation, created_at)
             VALUES (1, 'acc-a', 100, 500), (2, 'acc-b', 900, 400)",
            [],
        )
        .unwrap();
        let picked: String = conn
            .query_row(
                "SELECT puuid FROM matches ORDER BY created_at DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(picked, "acc-a");
    }

    #[test]
    fn participant_json_omits_cs_when_the_row_predates_the_column() {
        // Zeilen aus Schema v2 kennen die Minion-Spalten nicht. Dann darf das
        // Feld FEHLEN — das Frontend zeigt "–". Eine 0 wäre erfunden.
        let conn = open();
        upsert_game(&conn, "me", &game(11, "me")).unwrap();
        let v = conn
            .query_row(
                "SELECT * FROM match_participants WHERE game_id = 11 AND puuid = 'me'",
                [],
                participant_json,
            )
            .unwrap();
        assert_eq!(v["cs"], json!(130), "frisch synchronisiert ⇒ echter Wert");

        conn.execute(
            "UPDATE match_participants
                SET minions_killed = NULL, neutral_minions_killed = NULL
              WHERE game_id = 11",
            [],
        )
        .unwrap();
        let old = conn
            .query_row(
                "SELECT * FROM match_participants WHERE game_id = 11 AND puuid = 'me'",
                [],
                participant_json,
            )
            .unwrap();
        assert!(old.get("cs").is_none(), "ohne Daten kein cs — auch keine 0");
    }

    #[test]
    fn participant_json_hides_surrogate_puuid() {
        let conn = open();
        let mut g = game(8, "me");
        g["participantIdentities"][1]["player"]["puuid"] = json!("");
        upsert_game(&conn, "me", &g).unwrap();
        let v = conn
            .query_row(
                "SELECT * FROM match_participants WHERE game_id = 8 AND puuid = '#2'",
                [],
                participant_json,
            )
            .unwrap();
        // Ersatzschlüssel darf nicht als echte puuid ans Frontend gehen.
        assert!(v.get("puuid").is_none());
        assert_eq!(v["name"], json!("Gegner"));
    }

    // ---- Profil-Aggregate + Rang-Historie --------------------------------

    /// Seed-Spieler für die Profiltests. `name`/`tag` tragen die Anzeige-
    /// Identität, `team` entscheidet über Mitspieler vs. Gegner.
    struct SeedPart {
        name: &'static str,
        tag: Option<&'static str>,
        puuid: &'static str,
        team: i64,
        champion: i64,
        win: bool,
        kills: i64,
        deaths: i64,
        assists: i64,
        cs: i64,
        damage: i64,
    }

    /// Eine Partie direkt in `matches` + `match_participants` säen. Bewusst
    /// neben `upsert_game`: die Parse→Speicher-Kette ist oben abgedeckt, hier
    /// zählt die Aggregations-Logik der neuen Commands. `own` ist der Profil-
    /// Spieler und landet zusätzlich in `matches`; alle Teilnehmer (auch der
    /// eigene) in `match_participants`, damit die Mitspieler-Abfrage das eigene
    /// Team daraus lesen kann.
    #[allow(clippy::too_many_arguments)] // Test-Fixture: trägt die 9 Felder eines Spiels
    fn seed(
        conn: &Connection,
        game_id: i64,
        game_creation: i64,
        queue: i64,
        mode: &'static str,
        duration: Option<i64>,
        own_puuid: &'static str,
        own: &SeedPart,
        others: &[&SeedPart],
    ) {
        let win = if own.win { 1 } else { 0 };
        conn.execute(
            "INSERT INTO matches
                (game_id, puuid, game_creation, game_duration, game_mode,
                 queue_id, champion_id, win, kills, deaths, assists,
                 minions_killed, neutral_minions_killed,
                 total_damage_to_champions, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            params![
                game_id,
                own_puuid,
                game_creation,
                duration,
                mode,
                queue,
                own.champion,
                win,
                own.kills,
                own.deaths,
                own.assists,
                own.cs,
                0,
                own.damage,
                now_secs(),
            ],
        )
        .unwrap();
        let none: Option<i64> = None;
        // participant_id wie die LCU: eigene Zeile = 1, Mitstreiter 2 ff.
        // Ersatzschlüssel-Puuids '#<participantId>' tragen per Vertrag ihre
        // echte participant_id — nur so testen Selbst-Ausschluss und die
        // '#'-Mitspieler realistisch.
        let insert_part = |p: &SeedPart, auto_pid: i64| {
            let pid = p
                .puuid
                .strip_prefix('#')
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(auto_pid);
            let p_win = if p.win { 1 } else { 0 };
            conn.execute(
                "INSERT INTO match_participants
                    (game_id, puuid, summoner_name, tag_line, champion_id,
                     team_id, win, kills, deaths, assists,
                     total_damage_dealt, gold_earned,
                     item0, item1, item2, item3, item4, item5, item6,
                     spell1_id, spell2_id, participant_id,
                     minions_killed, neutral_minions_killed,
                     total_damage_to_champions)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,
                         ?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25)",
                params![
                    game_id, p.puuid, p.name, p.tag, p.champion, p.team, p_win, p.kills, p.deaths,
                    p.assists, 0, 0, none, none, none, none, none, none, none, none, none, pid,
                    p.cs, 0, p.damage,
                ],
            )
            .unwrap();
        };
        insert_part(own, 1);
        for (i, p) in others.iter().enumerate() {
            insert_part(p, i as i64 + 2);
        }
    }

    #[test]
    fn champion_performance_merges_queues_and_excludes_augment_modes() {
        let conn = open();
        let eligible = [
            (Some(420), "CLASSIC"),
            (Some(440), "CLASSIC"),
            (Some(400), "CLASSIC"),
            (Some(430), "CLASSIC"),
            (Some(450), "ARAM"),
            (Some(480), "SWIFTPLAY"),
            (Some(900), "URF"),
            (None, "CLASSIC"),
        ];
        let excluded = [
            (Some(1700), "CLASSIC"),
            (Some(1710), ""),
            (Some(1740), "CHERRY"),
            (Some(2400), "ARAM"),
            (Some(3270), ""),
            (Some(420), "CHERRY"),
            (Some(440), "ARENA"),
            (Some(400), "KIWI"),
            (Some(450), "MAYHEM"),
            (Some(430), " aram_mayhem "),
            (None, " cherry "),
            (None, "mayhem"),
        ];
        for (i, (queue, mode)) in eligible.into_iter().chain(excluded).enumerate() {
            let mut g = game(7200 + i as i64, "me");
            g["queueId"] = json!(queue);
            g["gameMode"] = json!(mode);
            g["gameDuration"] = json!(600);
            g["participants"][0]["stats"] = json!({
                "win": i < 3, "kills": 6, "deaths": 2, "assists": 4,
                "totalDamageDealtToChampions": 6000, "goldEarned": 3000,
                "totalMinionsKilled": 90, "neutralMinionsKilled": 10
            });
            upsert_game(&conn, "me", &g).unwrap();
        }
        let perf = champion_performance(&conn, "me", 20).unwrap();
        assert_eq!(perf.len(), 1, "one row per champion across eligible queues");
        let champion = &perf[0];
        assert_eq!(champion["games"], 8);
        assert_eq!(champion["wins"], 3);
        assert_eq!(champion["resultGames"], 8);
        assert_eq!(champion["kills"], 6.0);
        assert_eq!(champion["deaths"], 2.0);
        assert_eq!(champion["assists"], 4.0);
        assert_eq!(champion["kda"], 5.0);
        assert_eq!(champion["csPerMin"], 10.0);
        assert_eq!(champion["damagePerMin"], 600.0);
        assert_eq!(champion["goldPerMin"], 300.0);
        for sample in ["kdaGames", "csGames", "damageGames", "goldGames"] {
            assert_eq!(champion[sample], 8);
        }
        assert!(champion.get("queueId").is_none());
        assert!(champion.get("gameMode").is_none());

        let rift = rift_champion_performance(&conn, "me", 20).unwrap();
        assert_eq!(rift.len(), 1);
        assert_eq!(
            rift[0]["games"], 4,
            "advisor keeps only its supported Rift queues"
        );
        assert_eq!(rift[0]["wins"], 3);
        assert_eq!(rift[0]["kda"], 5.0);
    }

    #[test]
    fn champion_performance_aggregates_and_orders_by_games() {
        let conn = open();
        // Champion 64: 2 Spiele (1 Sieg), verschiedene Dauern ⇒ KDA-Schnitt und
        // Raten über beide, Dauer geht in den Nenner ein.
        seed(
            &conn,
            1001,
            4000,
            420,
            "CLASSIC",
            Some(1800),
            "me",
            &SeedPart {
                name: "Ich",
                tag: Some("EUW"),
                puuid: "me",
                team: 100,
                champion: 64,
                win: true,
                kills: 8,
                deaths: 3,
                assists: 11,
                cs: 130,
                damage: 31450,
            },
            &[],
        );
        seed(
            &conn,
            1002,
            3000,
            440,
            "CLASSIC",
            Some(600),
            "me",
            &SeedPart {
                name: "Ich",
                tag: Some("EUW"),
                puuid: "me",
                team: 100,
                champion: 64,
                win: false,
                kills: 4,
                deaths: 9,
                assists: 5,
                cs: 60,
                damage: 10000,
            },
            &[],
        );
        // Champion 17 mit NULL-Dauer ⇒ Spiele/KDA zählen, Raten fehlen.
        seed(
            &conn,
            1003,
            2000,
            450,
            "ARAM",
            None,
            "me",
            &SeedPart {
                name: "Ich",
                tag: Some("EUW"),
                puuid: "me",
                team: 100,
                champion: 17,
                win: true,
                kills: 2,
                deaths: 1,
                assists: 3,
                cs: 20,
                damage: 5000,
            },
            &[],
        );

        let perf = champion_performance(&conn, "me", 20).unwrap();
        assert_eq!(perf.len(), 2, "zwei verschiedene Champions");
        // absteigend nach Spielanzahl: 64 (2) vor 17 (1).
        assert_eq!(perf[0]["championId"], json!(64));
        assert_eq!(perf[0]["games"], json!(2));
        assert_eq!(perf[0]["wins"], json!(1));
        assert_eq!(perf[0]["kills"], json!(6.0), "(8+4)/2");
        assert_eq!(perf[0]["deaths"], json!(6.0), "(3+9)/2");
        assert_eq!(perf[0]["assists"], json!(8.0), "(11+5)/2");
        // Raten: cs_num = (130+60)*60, dmg_num = (31450+10000)*60, Dauer 2400.
        assert_eq!(perf[0]["csPerMin"], json!(4.75));
        assert_eq!(perf[0]["damagePerMin"], json!(1036.25));
        // Ohne gold_earned in der Historie bleibt goldPerMin weg statt 0.0.
        assert!(perf[0].get("goldPerMin").is_none());

        assert_eq!(perf[1]["championId"], json!(17));
        assert_eq!(perf[1]["wins"], json!(1));
        // keine Dauer ⇒ keine erfundenen Raten.
        assert!(perf[1].get("csPerMin").is_none());
        assert!(perf[1].get("damagePerMin").is_none());

        // Gold: Nur die Partie mit gemessenem Goldwert trägt ihren Nenner.
        conn.execute(
            "UPDATE matches SET gold_earned = 12000 WHERE game_id = 1001",
            [],
        )
        .unwrap();
        let perf = champion_performance(&conn, "me", 20).unwrap();
        assert_eq!(
            perf[0]["goldPerMin"],
            json!(400.0),
            "12000*60/1800; missing gold does not dilute the rate"
        );
        assert_eq!(perf[0]["goldGames"], 1);

        // Limit kappt: nur der meistgespielte Champion bleibt.
        let capped = champion_performance(&conn, "me", 1).unwrap();
        assert_eq!(capped.len(), 1);
        assert_eq!(capped[0]["championId"], json!(64));
    }

    #[test]
    fn teammates_keep_nameless_puuids_and_require_complete_legacy_identity() {
        let conn = open();
        for id in 1..=2 {
            let mut g = game(7400 + id, "me");
            g["participants"][1]["teamId"] = json!(100);
            g["participantIdentities"][1]["player"] = json!({ "puuid": "nameless" });
            for (pid, player, team) in [
                (3, json!({ "gameName": "NameOnly" }), 100),
                (4, json!({ "gameName": "Legacy", "tagLine": "EUW" }), 100),
                (5, json!({ "gameName": "  ", "tagLine": "EUW" }), 100),
                (6, json!({ "puuid": "nameless-opponent" }), 200),
            ] {
                g["participantIdentities"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({ "participantId": pid, "player": player }));
                g["participants"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({ "participantId": pid, "teamId": team, "stats": {} }));
            }
            upsert_game(&conn, "me", &g).unwrap();
        }
        let rows = recently_played_with(&conn, "me", 20).unwrap();
        let nameless = rows
            .iter()
            .find(|row| row["puuid"] == "nameless")
            .expect("real PUUID is sufficient identity without any name fields");
        assert_eq!(nameless["games"], 2);
        assert_eq!(nameless["wins"], 2);
        assert!(nameless.get("name").is_none());
        assert_eq!(
            rows.len(),
            2,
            "only real PUUID and complete legacy name+tag qualify"
        );
        let legacy = rows.iter().find(|row| row["name"] == "Legacy").unwrap();
        assert_eq!(legacy["games"], 2);
        assert_eq!(legacy["tagLine"], "EUW");
        assert!(legacy.get("puuid").is_none());
        assert!(!rows
            .iter()
            .any(|row| row["puuid"] == "me" || row["puuid"] == "nameless-opponent"));
    }

    #[test]
    fn teammates_use_unique_matches_latest_identity_and_account_window() {
        let conn = open();
        assert!(recently_played_with(&conn, "me", 20).unwrap().is_empty());
        for id in 1..=2 {
            let mut g = game(id, "me");
            g["gameCreation"] = json!(id * 1000);
            g["participants"][1]["teamId"] = json!(100);
            g["participantIdentities"][1]["player"]["gameName"] =
                json!(if id == 1 { "Old" } else { "New" });
            upsert_game(&conn, "me", &g).unwrap();
            upsert_game(&conn, "me", &g).unwrap();
            let rows = recently_played_with(&conn, "me", 20).unwrap();
            if id == 1 {
                assert!(rows.is_empty());
            } else {
                assert_eq!(rows[0]["games"], 2);
                assert_eq!(rows[0]["name"], "New");
            }
        }
        assert!(recently_played_with(&conn, "different-account", 20)
            .unwrap()
            .is_empty());
        // Ein weiterer Mitspieler mit gleichem Namen, aber anderer PUUID wird nicht vereinigt.
        let mut g = game(3, "me");
        g["participants"][1]["teamId"] = json!(100);
        g["participantIdentities"][1]["player"]["puuid"] = json!("namesake");
        g["participantIdentities"][1]["player"]["gameName"] = json!("New");
        upsert_game(&conn, "me", &g).unwrap();
        assert_eq!(
            recently_played_with(&conn, "me", 20).unwrap()[0]["games"],
            2
        );
        let stats = profile_stats_impl(&conn, "me", 20).unwrap();
        assert_eq!(stats["teammateWindow"]["games"], 3);
        for id in 4..=100 {
            let mut g = game(id, "me");
            g["gameCreation"] = json!(id * 1_000_000_000_000i64);
            upsert_game(&conn, "me", &g).unwrap();
        }
        let stats = profile_stats_impl(&conn, "me", 20).unwrap();
        assert_eq!(stats["teammateWindow"]["games"], 100);
        assert_eq!(
            stats["recentlyPlayedWith"][0]["games"], 2,
            "the 100th most recent match still contributes to the teammate pair"
        );
        let mut g = game(101, "me");
        g["gameCreation"] = json!(101_000_000_000_000i64);
        upsert_game(&conn, "me", &g).unwrap();
        let stats = profile_stats_impl(&conn, "me", 20).unwrap();
        assert_eq!(stats["teammateWindow"]["games"], 100);
        assert!(
            stats["recentlyPlayedWith"].as_array().unwrap().is_empty(),
            "the 101st most recent match is excluded, leaving only one shared game"
        );
    }

    #[test]
    fn arena_teammates_require_real_duo_and_unknown_results_stay_unknown() {
        let conn = open();
        for id in 1..=2 {
            let mut g = game(id, "me");
            g["queueId"] = json!(1740);
            g["gameMode"] = json!("CHERRY");
            g["participants"][0]["playerSubteamId"] = json!(3);
            g["participants"][1]["playerSubteamId"] = json!(4);
            g["participants"][1]["teamId"] = json!(100);
            if id == 2 {
                g["participants"][0]["stats"]["win"] = Value::Null;
            }
            upsert_game(&conn, "me", &g).unwrap();
            assert!(recently_played_with(&conn, "me", 20).unwrap().is_empty());
            g["participants"][1]["playerSubteamId"] = json!(3);
            if id == 2 {
                g["participants"][0]["stats"]["win"] = Value::Null;
            }
            upsert_game(&conn, "me", &g).unwrap();
        }
        let rows = recently_played_with(&conn, "me", 20).unwrap();
        assert_eq!(rows[0]["games"], 2);
        assert!(rows[0]["wins"].is_null());
        assert_eq!(rows[0]["resultGames"], 1);
        conn.execute("UPDATE match_participants SET subteam_id = NULL", [])
            .unwrap();
        assert!(recently_played_with(&conn, "me", 20).unwrap().is_empty());
    }

    #[test]
    fn teammates_admit_aram_clash_swiftplay_and_current_coop_queues_only_in_matching_modes() {
        let conn = open();
        for (queue, mode, admitted) in [
            (720, "ARAM", true),
            (720, "CLASSIC", false),
            (480, "CLASSIC", true),
            (480, "SWIFTPLAY", true),
            (480, "ARAM", false),
            (870, "CLASSIC", true),
            (880, "CLASSIC", true),
            (890, "CLASSIC", true),
            (99999, "CLASSIC", false),
        ] {
            let mut game_one = game(queue * 10 + 1, "me");
            game_one["queueId"] = json!(queue);
            game_one["gameMode"] = json!(mode);
            game_one["participants"][1]["teamId"] = json!(100);
            game_one["participantIdentities"][1]["player"]["puuid"] =
                json!(format!("buddy-{queue}-{mode}"));
            let mut game_two = game(queue * 10 + 2, "me");
            game_two["queueId"] = json!(queue);
            game_two["gameMode"] = json!(mode);
            game_two["participants"][1]["teamId"] = json!(100);
            game_two["participantIdentities"][1]["player"]["puuid"] =
                json!(format!("buddy-{queue}-{mode}"));
            // Identische Queue, andere gameMode-Population: eigener Game-ID-Raum.
            let offset = if mode == "ARAM" { 100_000 } else { 0 };
            game_one["gameId"] = json!(queue * 10 + 1 + offset);
            game_two["gameId"] = json!(queue * 10 + 2 + offset);
            upsert_game(&conn, "me", &game_one).unwrap();
            upsert_game(&conn, "me", &game_two).unwrap();
            let rows = recently_played_with(&conn, "me", 20).unwrap();
            let key = format!("buddy-{queue}-{mode}");
            assert_eq!(
                rows.iter()
                    .find(|row| row["puuid"] == key)
                    .map(|row| row["games"].as_i64().unwrap()),
                if admitted { Some(2) } else { None },
                "queue {queue} / {mode}"
            );
        }
    }

    #[test]
    fn recently_played_with_filters_self_enemies_and_single_games() {
        let conn = open();
        // Buddy (gleiche Team 100) in zwei Partien ⇒ kommt durch (>=2 Spiele).
        // Enemy (Team 200) ebenfalls zweimal ⇒ fliegt raus (andere Team).
        let self_ = SeedPart {
            name: "Ich",
            tag: Some("EUW"),
            puuid: "me",
            team: 100,
            champion: 64,
            win: true,
            kills: 8,
            deaths: 3,
            assists: 11,
            cs: 50,
            damage: 100,
        };
        let buddy_win = SeedPart {
            name: "Buddy",
            tag: Some("EUW"),
            puuid: "b1",
            team: 100,
            champion: 1,
            win: true,
            kills: 2,
            deaths: 4,
            assists: 6,
            cs: 30,
            damage: 50,
        };
        let buddy_loss = SeedPart {
            name: "Buddy",
            tag: Some("EUW"),
            puuid: "b1",
            team: 100,
            champion: 1,
            win: false,
            kills: 1,
            deaths: 5,
            assists: 4,
            cs: 25,
            damage: 40,
        };
        let enemy = SeedPart {
            name: "Enemy",
            tag: None,
            puuid: "e1",
            team: 200,
            champion: 2,
            win: false,
            kills: 1,
            deaths: 2,
            assists: 3,
            cs: 20,
            damage: 40,
        };
        // OneOff nur einmal im Team 100 ⇒ unter dem 2-Spiele-Schwellwert.
        let one_off = SeedPart {
            name: "OneOff",
            tag: None,
            puuid: "o1",
            team: 100,
            champion: 3,
            win: false,
            kills: 0,
            deaths: 1,
            assists: 1,
            cs: 0,
            damage: 0,
        };
        // Ghost spielt zweimal im eigenen Team, hat aber KEINE echte PUUID —
        // die LCU lieferte nur den Ersatzschlüssel '#<participantId>'. Der
        // darf ihn nicht ausschließen (Regression: '#%'-Präfixfilter).
        let ghost_a = SeedPart {
            name: "Ghost",
            tag: Some("EUW"),
            puuid: "#9",
            team: 100,
            champion: 4,
            win: true,
            kills: 3,
            deaths: 2,
            assists: 9,
            cs: 15,
            damage: 90,
        };
        let ghost_b = SeedPart {
            name: "Ghost",
            tag: Some("EUW"),
            puuid: "#8",
            team: 100,
            champion: 4,
            win: false,
            kills: 1,
            deaths: 3,
            assists: 5,
            cs: 10,
            damage: 60,
        };
        // Eigenes Duplikat unter Ersatzschlüssel ('#1' = participant_id 1 wie
        // die own-Zeile): der participant_id-Vergleich muss es rausfiltern,
        // obwohl '#1' <> 'me' die puuid-Bedingung passiert.
        let self_shadow = SeedPart {
            name: "Ich",
            tag: Some("EUW"),
            puuid: "#1",
            team: 100,
            champion: 64,
            win: true,
            kills: 8,
            deaths: 3,
            assists: 11,
            cs: 50,
            damage: 100,
        };
        seed(
            &conn,
            2001,
            9000,
            420,
            "CLASSIC",
            Some(1200),
            "me",
            &self_,
            &[&buddy_win, &enemy, &ghost_a, &self_shadow],
        );
        seed(
            &conn,
            2002,
            8000,
            420,
            "CLASSIC",
            Some(1200),
            "me",
            &self_,
            &[&buddy_loss, &enemy, &ghost_b, &self_shadow],
        );
        conn.execute("UPDATE matches SET win = 0 WHERE game_id = 2002", [])
            .unwrap();
        conn.execute(
            "UPDATE match_participants SET win = 0 WHERE game_id = 2002 AND puuid IN ('me', '#1')",
            [],
        )
        .unwrap();
        seed(
            &conn,
            2003,
            7000,
            420,
            "CLASSIC",
            Some(1200),
            "me",
            &self_,
            &[&one_off],
        );

        let with = recently_played_with(&conn, "me", 20).unwrap();
        assert_eq!(
            with.len(),
            2,
            "Nur Buddy und Ghost haben mindestens zwei gemeinsame Spiele"
        );
        // Gleichstand: n:Ghost vor p:b1 nach stabilem Identitätsschlüssel.
        assert_eq!(with[1]["name"], json!("Buddy"));
        assert_eq!(with[1]["tagLine"], json!("EUW"));
        assert_eq!(with[1]["games"], json!(2));
        assert_eq!(with[1]["wins"], json!(1), "Buddy gewann 1 von 2 Spielen");
        assert_eq!(with[1]["lastPlayedAt"], json!(9000));
        // Ghost kam ohne echte PUUID durch — mit Namen und 2 Spielen.
        assert_eq!(with[0]["name"], json!("Ghost"));
        assert_eq!(with[0]["games"], json!(2));
        assert_eq!(with[0]["wins"], json!(1), "Ghost gewann 1 von 2 Spielen");
        assert!(
            with[0].get("puuid").is_none(),
            "Ersatzschlüssel werden nie als puuid geliefert"
        );
        assert!(with.iter().all(|w| w["name"] != json!("OneOff")));
        // Selbst (auch die '#1'-Schattenzeile) und Gegner erscheinen nicht.
        assert!(with.iter().all(|w| w["name"] != json!("Ich")));
        assert!(with.iter().all(|w| w["name"] != json!("Enemy")));
    }

    /// Listen-Format einer Partie mit nur der eigenen Identität — genau das,
    /// was der Listen-Endpunkt pro Spiel liefert (1 Teilnehmerzeile).
    fn list_game_only_self(game_id: i64, puuid: &str) -> Value {
        json!({
            "gameId": game_id,
            "gameCreation": 1_754_000_000_000i64,
            "gameDuration": 1732,
            "gameMode": "CLASSIC",
            "queueId": 420,
            "participantIdentities": [
                { "participantId": 1, "player": { "puuid": puuid, "gameName": "Ich", "tagLine": "EUW" } }
            ],
            "participants": [
                {
                    "participantId": 1, "teamId": 100, "championId": 64,
                    "spell1Id": 11, "spell2Id": 4,
                    "timeline": { "role": "NONE", "lane": "JUNGLE" },
                    "stats": {
                        "win": true, "kills": 8, "deaths": 3, "assists": 11,
                        "champLevel": 16, "goldEarned": 13820,
                        "totalDamageDealt": 142310, "totalDamageTaken": 28940,
                        "totalDamageDealtToChampions": 31450,
                        "totalMinionsKilled": 42, "neutralMinionsKilled": 88,
                        "visionScore": 21,
                        "item0": 3153, "item1": 3111, "item2": 0, "item3": 0,
                        "item4": 0, "item5": 0, "item6": 3340
                    }
                }
            ]
        })
    }

    /// Detail-JSON derselben Partie mit 10 Teilnehmern (beide Teams) — das
    /// Format von `/lol-match-history/v1/games/{id}`. Der Backfill schreibt es
    /// erneut; `INSERT OR REPLACE` ergänzt die fehlenden Mitspieler, ohne die
    /// eigene Zeile zu duplizieren.
    fn detail_game(game_id: i64, puuid: &str, teammate: &str) -> Value {
        let mut identities = Vec::new();
        let mut participants = Vec::new();
        for i in 1..=10i64 {
            let team = if i <= 5 { 100 } else { 200 };
            let (player_puuid, name) = if i == 1 {
                (puuid.to_string(), "Ich")
            } else if i == 2 {
                (teammate.to_string(), "Buddy")
            } else {
                (format!("filler-{i}"), "Filler")
            };
            identities.push(json!({
                "participantId": i,
                "player": {
                    "puuid": player_puuid,
                    "gameName": name,
                    "tagLine": "EUW",
                    // LCU-PlayerDTO-Feld (nicht Match-V5): zuletzt bekanntes
                    // Beschwörer-Icon für die Mitspielerkarte.
                    "profileIcon": 5000 + i
                }
            }));
            participants.push(json!({
                "participantId": i,
                "teamId": team,
                "championId": 100 + i,
                "spell1Id": 4, "spell2Id": 14,
                "stats": {
                    "win": i <= 5, "kills": 0, "deaths": 0, "assists": 0,
                    "totalDamageDealt": 1000, "totalDamageDealtToChampions": 100,
                    "item0": 3006, "item1": 0, "item2": 0, "item3": 0,
                    "item4": 0, "item5": 0, "item6": 3340
                }
            }));
        }
        json!({
            "gameId": game_id,
            "gameCreation": 1_754_000_000_000i64,
            "gameDuration": 1732,
            "gameMode": "CLASSIC",
            "queueId": 420,
            "participantIdentities": identities,
            "participants": participants
        })
    }

    fn count_participants(conn: &Connection, game_id: i64) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM match_participants WHERE game_id = ?1",
            params![game_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn detail_backfill_revisits_v8_null_icons_but_not_checked_sentinels() {
        let conn = open();
        let mut without_icons = detail_game(4999, "me", "buddy");
        for identity in without_icons["participantIdentities"]
            .as_array_mut()
            .expect("identities")
        {
            identity["player"]
                .as_object_mut()
                .expect("player")
                .remove("profileIcon");
        }
        write_page_transaction(&conn, "me", &[without_icons]).unwrap();
        assert_eq!(detail_backfill_candidates(&conn, "me", 25).unwrap(), [4999]);

        conn.execute(
            "UPDATE match_participants SET profile_icon_id = 0 WHERE game_id = 4999",
            [],
        )
        .unwrap();
        assert!(detail_backfill_candidates(&conn, "me", 25)
            .unwrap()
            .is_empty());

        // Ein späterer lokaler Detail-Payload mit echten IDs ersetzt Sentinel 0.
        write_page_transaction(&conn, "me", &[detail_game(4999, "me", "buddy")]).unwrap();
        let icon: Option<i64> = conn
            .query_row(
                "SELECT profile_icon_id FROM match_participants
                  WHERE game_id = 4999 AND puuid = 'buddy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(icon, Some(5002));
    }

    #[test]
    fn detail_backfill_adds_teammates_without_duplicating_self() {
        let conn = open();
        // Listen-Format: nur die eigene Identität → 1 Teilnehmerzeile.
        write_page_transaction(&conn, "me", &[list_game_only_self(5001, "me")]).unwrap();
        assert_eq!(
            count_participants(&conn, 5001),
            1,
            "Listen-Sync kennt nur den eigenen Spieler"
        );

        // Detail-JSON derselben Partie mit 10 Teilnehmern erneut schreiben:
        // INSERT OR REPLACE ergänzt die 9 fehlenden Mitspieler, die eigene
        // Zeile bleibt bestehen.
        write_page_transaction(&conn, "me", &[detail_game(5001, "me", "buddy")]).unwrap();
        assert_eq!(count_participants(&conn, 5001), 10);

        // Zweite Partie mit demselben Mitspieler → recently_played_with liefert ihn.
        write_page_transaction(&conn, "me", &[detail_game(5002, "me", "buddy")]).unwrap();

        let with = recently_played_with(&conn, "me", 20).unwrap();
        let buddy = with
            .iter()
            .find(|w| w["name"] == json!("Buddy"))
            .unwrap_or_else(|| panic!("Mitspieler mit >= 2 gemeinsamen Spielen fehlt: {with:?}"));
        assert_eq!(
            buddy["profileIconId"],
            json!(5002),
            "LCU-Profilicon muss bis in den Profil-Aggregatvertrag durchlaufen"
        );

        // Ein späteres Match-V5-/Listen-Upsert kennt kein profileIcon. Es darf
        // den bereits lokal beobachteten Wert nicht per REPLACE auf NULL setzen.
        let mut without_icons = detail_game(5002, "me", "buddy");
        for identity in without_icons["participantIdentities"]
            .as_array_mut()
            .expect("identities")
        {
            identity["player"]
                .as_object_mut()
                .expect("player")
                .remove("profileIcon");
        }
        write_page_transaction(&conn, "me", &[without_icons]).unwrap();
        let with = recently_played_with(&conn, "me", 20).unwrap();
        let buddy = with.iter().find(|w| w["name"] == json!("Buddy")).unwrap();
        assert_eq!(buddy["profileIconId"], json!(5002));
    }

    #[test]
    fn profile_stats_groups_queues_and_builds_recent() {
        let conn = open();
        let self_ = SeedPart {
            name: "Ich",
            tag: Some("EUW"),
            puuid: "me",
            team: 100,
            champion: 64,
            win: true,
            kills: 8,
            deaths: 3,
            assists: 11,
            cs: 50,
            damage: 100,
        };
        // 10 Spiele in Queue 420 (neueste game_creation zuerst sichtbar) — die
        // recentByQueue-Ausgabe muss auf die letzten 8 gedeckelt sein.
        for i in 0..10 {
            let gm: i64 = 10_000 - i;
            seed(
                &conn,
                gm,
                5000 + (10 - i),
                420,
                "CLASSIC",
                Some(1200),
                "me",
                &self_,
                &[],
            );
        }
        // 2 Spiele in der Arena-Queue 1700 (nicht numeric-klassisch).
        seed(
            &conn,
            5001,
            4900,
            1700,
            "ARENA",
            Some(900),
            "me",
            &self_,
            &[],
        );
        seed(
            &conn,
            5002,
            4800,
            1700,
            "ARENA",
            Some(900),
            "me",
            &self_,
            &[],
        );

        let out = profile_stats_impl(&conn, "me", 20).unwrap();
        let queues = out["queueRecords"].as_array().unwrap();
        assert_eq!(queues.len(), 2, "zwei vorhandene Queues");
        assert_eq!(queues[0]["queueId"], json!(420), "meistgespielt zuerst");
        assert_eq!(queues[0]["games"], json!(10));
        assert_eq!(queues[0]["wins"], json!(10));
        assert_eq!(queues[0]["gameMode"], json!("CLASSIC"));
        assert_eq!(queues[1]["queueId"], json!(1700));
        assert_eq!(queues[1]["games"], json!(2));
        assert_eq!(queues[1]["wins"], json!(2));

        let recent = out["recentByQueue"].as_object().unwrap();
        assert!(recent.contains_key("420") && recent.contains_key("1700"));
        let q420 = recent["420"].as_array().unwrap();
        assert_eq!(q420.len(), 8, "auf die letzten 8 gedeckelt");
        // neueste Partie zuerst: game_creation 5010 (Spiel i=0) am Anfang.
        // Alle Champions 64, alle Siege — Feldkontrakt prüfen.
        for entry in q420 {
            assert_eq!(entry["championId"], json!(64));
            assert_eq!(entry["win"], json!(true), "win ist ein bool");
        }
        let q1700 = recent["1700"].as_array().unwrap();
        assert_eq!(q1700.len(), 2, "weniger als 8 ⇒ alle");
    }

    #[test]
    fn rank_snapshot_dedups_unchanged_rank() {
        let conn = open();
        let record = |tier: Option<&str>, div: Option<&str>, lp: Option<i64>| {
            record_rank_snapshot_impl(
                &conn,
                "me",
                "RANKED_SOLO_5x5",
                tier.map(String::from),
                div.map(String::from),
                lp,
                Some(99),
                Some(50),
            )
            .unwrap()
        };
        assert_eq!(
            record(Some("DIAMOND"), Some("IV"), Some(26))["stored"],
            json!(true)
        );
        // Gleicher Rangstand ⇒ kein zweiter Eintrag.
        assert_eq!(
            record(Some("DIAMOND"), Some("IV"), Some(26))["stored"],
            json!(false)
        );
        // LP-Änderung ⇒ neuer Snapshot.
        assert_eq!(
            record(Some("DIAMOND"), Some("IV"), Some(30))["stored"],
            json!(true)
        );
        // Platzierung (kein Rang) nach einem Rang ⇒ neuer Eintrag (NULL != Rang).
        assert_eq!(record(None, None, Some(0))["stored"], json!(true));

        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM rank_history WHERE puuid = 'me'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 3);
    }

    #[test]
    fn rank_history_returns_ascending_snapshots_per_queue() {
        let conn = open();
        // Direkt mit gesetzten Zeitstempeln säen — so ist die Sortierung
        // deterministisch, unabhängig von now_secs() im selben Testlauf.
        conn.execute_batch(
            "INSERT INTO rank_history
                (id, puuid, queue, tier, division, lp, wins, losses, captured_at)
             VALUES
                (1, 'me', 'RANKED_SOLO_5x5', 'DIAMOND', 'IV', 26, 100, 80, 100),
                (2, 'me', 'RANKED_SOLO_5x5', 'DIAMOND', 'IV', 30, 100, 81, 300),
                (3, 'me', 'RANKED_SOLO_5x5', 'DIAMOND', 'III', 12, 101, 81, 200),
                (4, 'me', 'ARENA',           'CHALLENGER', NULL, 1, 20, 2, 999),
                (5, 'other', 'RANKED_SOLO_5x5', 'BRONZE', 'II', 40, 1, 5, 999)",
        )
        .unwrap();

        let hist: Vec<Value> = rank_history_impl(&conn, "me", "RANKED_SOLO_5x5", 100)
            .unwrap()
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(hist.len(), 3, "nur die Queue des Accounts, nicht 'other'");
        // aufsteigend nach captured_at: 100 → 200 → 300.
        assert_eq!(hist[0]["capturedAt"], json!(100));
        assert_eq!(hist[0]["lp"], json!(26));
        assert_eq!(hist[0]["tier"], json!("DIAMOND"));
        assert_eq!(hist[0]["division"], json!("IV"));
        assert_eq!(hist[0]["wins"], json!(100));
        assert_eq!(hist[0]["losses"], json!(80));
        assert_eq!(hist[1]["capturedAt"], json!(200), "200 vor 300");
        assert_eq!(hist[2]["capturedAt"], json!(300));

        // Arena-Queue getrennt und aufsteigend.
        let arena: Vec<Value> = rank_history_impl(&conn, "me", "ARENA", 100)
            .unwrap()
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(arena.len(), 1);
        assert_eq!(arena[0]["tier"], json!("CHALLENGER"));
        // division NULL ⇒ Feld fehlt (kein null-Eintrag).
        assert!(arena[0].get("division").is_none());
    }
}
