//! Persistent match history (SQLite) for the profile tab.
//!
//! The LCU only returns a sliding window of recent games (`begIndex`/`endIndex`).
//! Anything older is gone from the client. This module copies games into the
//! existing `state.sqlite3`, and profile queries read from the DB instead of the
//! client. History therefore keeps growing with every game played.
//!
//! The database and connection belong to `storage.rs`. The two tables are
//! migrations v2 and v3 in its `MIGRATIONS` array, and reads and writes go
//! through `Storage::with_connection`. A second connection to the same file would
//! bypass the versioning (`PRAGMA user_version`) and conflict with its WAL and
//! busy_timeout settings.
//!
//! Data flows one way. The LCU is read-only, and writes go only to the local DB.
//! Nothing is written to the League client (project Vanguard rule).
//!
//! As elsewhere in the project, the `parse_*` functions are pure and testable
//! (no I/O, no DB handle). The network and DB layers sit on top of them. The
//! degradation rule applies throughout: a missing field is omitted or stored as
//! NULL, never made up.

use crate::backend::Backend;
use crate::lcu_client::DetailFetch;
use crate::lock_ext::LockExt;
use crate::storage::Storage;
use companion_core::profile_history::source::filter_queues;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Read access to the League client for the sync. The sync takes it as a
/// parameter and never holds credentials.
pub(crate) trait LcuReader {
    /// GET against the LCU. `None` means the client is not connected or the
    /// request failed.
    fn fetch(&self, path: &str) -> impl Future<Output = Option<Value>> + Send;
    /// Match-detail GET with the classification the backfill cooldown needs.
    fn fetch_detail(&self, path: &str) -> impl Future<Output = DetailFetch> + Send;
}

/// Page size for the LCU match-history query. The endpoint takes begIndex and
/// endIndex. 20 is the size the client itself uses.
const PAGE: i64 = 20;

/// Upper bound for one sync run (10 pages × 20 = 200 games). The first sync of an
/// empty DB runs up to this limit, so statistics are usable right away. Later syncs
/// stop much earlier (see `sync`), once a page brings nothing new.
const MAX_PAGES: i64 = 10;

/// Details of old games can stay unavailable in the LCU. Without a cooldown, each
/// sync would query the same up to 25 game IDs again. The cooldown is
/// per process on purpose, so a restart allows a retry.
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

/// Pure elapsed check for the cooldown. Without it, the 24-hour window could not
/// be tested, because the tests cannot build arbitrary `Instant`s.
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

/// Item slots 0..6 of a `stats` object, always seven entries. Unlike the detail
/// view, empty slots are NOT filtered out. They are stored as 0, so column `item3`
/// really holds slot 3.
fn item_slots(stats: &Value) -> [Option<i64>; 7] {
    let mut out = [None; 7];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = stats[format!("item{i}")].as_i64();
    }
    out
}

/// Subteam and placement of one participant, from the participant object with a
/// stats fallback. Non-positive values count as missing.
fn subteam_placement(participant: &Value, stats: &Value) -> (Option<i64>, Option<i64>) {
    (
        participant["playerSubteamId"]
            .as_i64()
            .or_else(|| stats["playerSubteamId"].as_i64())
            .filter(|id| *id > 0),
        participant["placement"]
            .as_i64()
            .or_else(|| stats["subteamPlacement"].as_i64())
            .or_else(|| stats["placement"].as_i64())
            .filter(|id| *id > 0),
    )
}

/// One row of the `matches` table: the account's own participant in a game.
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
    game_version: Option<String>,
}

/// One row of the `match_participants` table: a single player in a game.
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

/// Builds one `matches` row from an LCU game object. Returns `None` if the game has
/// no `gameId` or the account's own participant cannot be found. Either case makes
/// the row useless, since there is no key and no own stats.
fn parse_match_row(game: &Value, puuid: &str) -> Option<MatchRow> {
    let game_id = game["gameId"].as_i64()?;
    let part = crate::profile_parser::own_participant(game, puuid).map(|(part, _)| part)?;
    let stats = &part["stats"];
    let timeline = &part["timeline"];
    let (subteam_id, placement) = subteam_placement(part, stats);
    Some(MatchRow {
        game_id,
        participant_id: part["participantId"].as_i64(),
        subteam_id,
        placement,
        runes_json: crate::profile_parser::parse_participant_runes(part).map(|r| r.to_string()),
        game_creation: game["gameCreation"].as_i64(),
        game_duration: game["gameDuration"].as_i64(),
        // Only a non-empty string is a version. Whether it parses as a patch family
        // is decided where it is read, so the raw build string stays on record.
        game_version: game["gameVersion"]
            .as_str()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from),
        game_mode: game["gameMode"].as_str().map(String::from),
        queue_id: game["queueId"].as_i64(),
        champion_id: part["championId"].as_i64(),
        win: stats["win"].as_bool(),
        kills: stats["kills"].as_i64(),
        deaths: stats["deaths"].as_i64(),
        assists: stats["assists"].as_i64(),
        champ_level: stats["champLevel"].as_i64(),
        items: item_slots(stats),
        // spell1Id and spell2Id are on the participant, NOT in stats.
        spell1_id: part["spell1Id"].as_i64(),
        spell2_id: part["spell2Id"].as_i64(),
        total_damage_dealt: stats["totalDamageDealt"].as_i64(),
        total_damage_taken: stats["totalDamageTaken"].as_i64(),
        total_damage_to_champions: stats["totalDamageDealtToChampions"].as_i64(),
        gold_earned: stats["goldEarned"].as_i64(),
        minions_killed: stats["totalMinionsKilled"].as_i64(),
        neutral_minions_killed: stats["neutralMinionsKilled"].as_i64(),
        vision_score: stats["visionScore"].as_i64(),
        // Role and lane come from the participant's timeline. "NONE" and empty
        // values are dropped rather than stored as a fake role.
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

/// All participant rows (both teams) of an LCU game object.
///
/// The key is the participant's puuid. Older games and some queues do not include
/// it. So that two unnamed participants do not overwrite each other, the key falls
/// back to `#<participantId>`. A leading `#` marks it as a substitute key. The
/// frontend never treats it as a real puuid.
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
            // Prefer gameName. Fall back to summonerName, since older clients only
            // know the combined display name.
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
            let (subteam_id, placement) = subteam_placement(p, stats);
            Some(ParticipantRow {
                game_id,
                runes_json: crate::profile_parser::parse_participant_runes(p)
                    .map(|r| r.to_string()),
                puuid,
                summoner_name,
                tag_line,
                // The legacy LCU PlayerDTO calls the field `profileIcon`. Some client
                // revisions mirror it as `profileIconId`. Match-V5 may also send
                // `profileIcon`. Missing IDs stay NULL.
                profile_icon_id: player
                    .and_then(|pl| {
                        pl["profileIcon"]
                            .as_i64()
                            .or_else(|| pl["profileIconId"].as_i64())
                    })
                    .filter(|id| *id > 0),
                champion_id: p["championId"].as_i64(),
                team_id: p["teamId"].as_i64(),
                subteam_id,
                placement,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UpsertOutcome {
    Inserted,
    Updated,
    Rejected,
}

/// Upserts one game (the account's row plus all participants). Fields missing from a
/// later, sparser response never erase details already seen. Returns `Inserted` if
/// the game was NOT already in `matches`, and sync uses that to tell whether a page
/// brought anything new. Also used by riot_api: the Match-V5 backfill writes through
/// this same path, so stats, profile, and advisor pick up its data immediately.
pub(crate) fn upsert_game(
    conn: &Connection,
    puuid: &str,
    game: &Value,
) -> rusqlite::Result<UpsertOutcome> {
    let Some(row) = parse_match_row(game, puuid) else {
        return Ok(UpsertOutcome::Rejected);
    };
    let known: Option<i64> = conn
        .prepare_cached("SELECT 1 FROM matches WHERE game_id = ?1 AND puuid = ?2")?
        .query_row(params![row.game_id, puuid], |r| r.get(0))
        .optional()?;

    conn.prepare_cached(
        "INSERT INTO matches (
            game_id, puuid, game_creation, game_duration, game_mode, queue_id, champion_id, win, kills, deaths, assists, champ_level, item0, item1, item2, item3, item4, item5, item6, spell1_id, spell2_id, total_damage_dealt, total_damage_taken, gold_earned, minions_killed, neutral_minions_killed, vision_score, role, lane, created_at, total_damage_to_champions, participant_id, subteam_id, placement, runes_json, game_version
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36)
         ON CONFLICT(game_id, puuid) DO UPDATE SET
            game_creation = COALESCE(excluded.game_creation, matches.game_creation),
            game_duration = COALESCE(excluded.game_duration, matches.game_duration),
            game_version = COALESCE(excluded.game_version, matches.game_version),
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
    )?
    .execute(params![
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
        crate::recommendations::now_secs() as i64,
        row.total_damage_to_champions,
        row.participant_id,
        row.subteam_id,
        row.placement,
        row.runes_json,
        row.game_version,
    ])?;

    for mut p in parse_participant_rows(game, row.game_id) {
        // A later detail record adds the real identity of the same person. The
        // reverse must not happen: a sparse response must not create a second #pid row.
        if let Some(pid) = p.participant_id {
            if p.puuid.starts_with('#') {
                if let Some(real) = conn
                    .prepare_cached(
                        "SELECT puuid FROM match_participants WHERE game_id = ?1 AND participant_id = ?2 AND puuid NOT LIKE '#%' ORDER BY puuid LIMIT 1",
                    )?
                    .query_row(params![p.game_id, pid], |r| r.get::<_, String>(0))
                    .optional()?
                {
                    p.puuid = real;
                }
            } else {
                conn.prepare_cached(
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
                )?
                .execute(params![p.puuid, p.game_id, pid])?;
                conn.prepare_cached(
                    "DELETE FROM match_participants WHERE game_id = ?1 AND participant_id = ?2 AND puuid LIKE '#%'",
                )?
                .execute(params![p.game_id, pid])?;
            }
        }
        conn.prepare_cached(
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
        )?
        .execute(params![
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
        ])?;
    }
    Ok(if known.is_none() {
        UpsertOutcome::Inserted
    } else {
        UpsertOutcome::Updated
    })
}

/// Writes an optional number into the JSON contract. `None` omits the key (degradation
/// rule) instead of writing `null`.
fn put(map: &mut serde_json::Map<String, Value>, key: &str, v: Option<i64>) {
    if let Some(v) = v {
        map.insert(key.into(), json!(v));
    }
}

/// Returns item0..item6 of a row as a list, with empty slots removed.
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

/// Returns spell1_id and spell2_id of a row as a list, with empty slots removed.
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

/// Derives the in-game position from Riot's `role` and `lane` pair (W3).
///
/// Riot sends two separate fields that sometimes contradict each other: `lane`
/// (TOP/JUNGLE/MIDDLE/BOTTOM/NONE) and `role` (SOLO/CARRY/SUPPORT/DUO_CARRY/
/// DUO_SUPPORT/NONE). Only the combination gives the lane in the current sense.
/// In particular, only `role` separates the bot-lane carry from the support. If
/// `lane` is NONE (older games, remakes), only `role` carries information.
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

/// Writes `cs` (minions + neutral) when both columns are present and non-negative.
fn put_cs(m: &mut serde_json::Map<String, Value>, r: &rusqlite::Row) -> rusqlite::Result<()> {
    let minions: Option<i64> = r.get("minions_killed")?;
    let neutral: Option<i64> = r.get("neutral_minions_killed")?;
    if let Some(cs) = minions
        .zip(neutral)
        .filter(|(a, b)| *a >= 0 && *b >= 0)
        .map(|(a, b)| a + b)
    {
        m.insert("cs".into(), json!(cs));
    }
    Ok(())
}

/// Writes the parsed `runes_json` column as `runes` when it parses.
fn put_runes(m: &mut serde_json::Map<String, Value>, r: &rusqlite::Row) -> rusqlite::Result<()> {
    if let Some(raw) = r.get::<_, Option<String>>("runes_json")? {
        if let Ok(runes) = serde_json::from_str::<Value>(&raw) {
            m.insert("runes".into(), runes);
        }
    }
    Ok(())
}

/// Maps one `matches` row to the frontend contract. It intentionally uses the same
/// fields as `parse_profile_matches` in game_watcher (gameId, championId, queueId,
/// win, kills, …, cs, gold, durationSec, createdAt). That way `matchRow` renders
/// both sources without a special case. The extra fields (level, items, spells,
/// damageDealt and damageTaken, visionScore, role, lane) are added on top.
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
    // damageDealt is damage to champions (what the post-game screen shows), not
    // total damage including minions and monsters. Rows from schema v2/v3 have NULL
    // here, so the field is omitted and no bar is shown.
    put(&mut m, "damageDealt", r.get("total_damage_to_champions")?);
    put(&mut m, "damageTaken", r.get("total_damage_taken")?);
    put(&mut m, "visionScore", r.get("vision_score")?);
    put(&mut m, "durationSec", r.get("game_duration")?);
    put(&mut m, "createdAt", r.get("game_creation")?);
    // Rows stored before schema v12 are NULL here: the key is omitted and the
    // game's patch stays unknown.
    if let Some(version) = r.get::<_, Option<String>>("game_version")? {
        m.insert("gameVersion".into(), json!(version));
    }
    let role_raw = r.get::<_, Option<String>>("role")?;
    let lane_raw = r.get::<_, Option<String>>("lane")?;
    if let Some(role) = role_raw.as_deref() {
        m.insert("role".into(), json!(role));
    }
    if let Some(lane) = lane_raw.as_deref() {
        m.insert("lane".into(), json!(lane));
    }
    // W3: derive `position` additively from the role and lane pair. The raw values
    // stay as they are, and no schema migration is needed.
    if let Some(pos) = roleid_position(
        lane_raw.as_deref().unwrap_or(""),
        role_raw.as_deref().unwrap_or(""),
    ) {
        m.insert("position".into(), json!(pos));
    }

    put_cs(&mut m, r)?;
    if crate::game_context::mode(
        m.get("queueId").and_then(Value::as_i64),
        m.get("gameMode").and_then(Value::as_str).unwrap_or(""),
    ) != "RIFT"
    {
        m.remove("position");
        m.remove("role");
        m.remove("lane");
    }

    // Items and spells in slot order, with empty slots dropped. Same contract as
    // parse_match_detail.
    put_runes(&mut m, r)?;
    m.insert("items".into(), json!(row_items(r)?));
    m.insert("spells".into(), json!(row_spells(r)?));
    Ok(Value::Object(m))
}

/// Maps one `match_participants` row to the detail-view contract. Fields match
/// `parse_match_detail` in game_watcher, plus `damageDealt`. Substitute keys
/// (`#<participantId>`) are NOT sent as a puuid. Otherwise the frontend would open
/// a profile for a player who does not exist.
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
    // Name is "gameName #tagLine" when both are present, otherwise the bare name.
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
    // CS only when both minion columns are set. Schema v2 rows do not have them, so
    // the field is omitted and the frontend shows "–" instead of an invented 0.
    put_cs(&mut m, r)?;
    put_runes(&mut m, r)?;
    m.insert("items".into(), json!(row_items(r)?));
    m.insert("spells".into(), json!(row_spells(r)?));
    Ok(Value::Object(m))
}

/// Reads the account's own puuid from the LCU. `None` means the client is not connected.
async fn current_puuid(lcu: &impl LcuReader) -> Option<String> {
    lcu.fetch("/lol-summoner/v1/current-summoner").await?["puuid"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Number of stored games for an account. A read failure is an `Err` the caller
/// propagates; zero is the deep-first-sync case.
pub(crate) fn count_for(conn: &Connection, puuid: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM matches WHERE puuid = ?1",
        params![puuid],
        |r| r.get::<_, i64>(0),
    )
    .map_err(|e| e.to_string())
}

/// The most recently synced account. The app has exactly one logged-in player at a
/// time, and sync writes only rows for that account. Ordered by `created_at` (write
/// time), NOT by `game_creation`. The question is which account was synced last, not
/// which one played most recently. Returns `None` if nothing has been synced yet.
fn latest_puuid(conn: &Connection) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT puuid FROM matches ORDER BY created_at DESC LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Does this account have games without champion damage that a deep sync can reach?
/// Those are rows from schema v2/v3, written before migration v4. Without a fix they
/// would never show a damage bar, because a catch-up sync only touches the first page.
/// If so, the next sync runs deep once more and rewrites the old games with the new
/// field (through the `upsert_game` ON CONFLICT path).
///
/// Only the newest `MAX_PAGES` pages of stored games count, the window a sync pages
/// through. An older row is out of the sync's reach for good (only the detail backfill
/// can still complete it), and counting it would make every sync walk all pages again.
fn needs_damage_backfill(conn: &Connection, puuid: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(
                 SELECT 1 FROM (
                     SELECT total_damage_to_champions FROM matches
                      WHERE puuid = ?1
                      ORDER BY game_creation DESC
                      LIMIT ?2
                 ) WHERE total_damage_to_champions IS NULL
             )",
        params![puuid, MAX_PAGES * PAGE],
        |r| r.get::<_, bool>(0),
    )
    .map_err(|e| e.to_string())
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

/// Games whose team detail or profile icons are still missing. `profile_icon_id=0`
/// means the detail was already checked and the historical LCU payload had no icon.
/// This keeps the same 25 complete games from going through the local detail
/// endpoint again on every sync.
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

/// Mirrors new games from the LCU into the local DB.
///
/// Pages through `begIndex`/`endIndex`. Stops when a page is empty, or, once the
/// account already has rows in the DB, when a page adds nothing new. An empty DB
/// runs up to `MAX_PAGES` (200 games), so statistics are usable from the first start.
///
/// Returns `{ "synced": n, "total": m, "detailBackfilled": k }`, or an `Err` if the
/// client is disconnected or the DB is not ready. Never panics, because a failed sync
/// must not take the app down. The DB lock is never held across an await. This is the
/// same rule as the LCU locks in game_watcher.
///
/// Every database step runs on the blocking pool (`with_connection_blocking`): the
/// caller is a runtime worker or, for the window's command, the UI thread, and a
/// transaction can wait up to SQLite's busy timeout on a foreign file lock.
pub(crate) async fn sync(state: &Storage, lcu: &impl LcuReader) -> Result<Value, String> {
    let Some(puuid) = current_puuid(lcu).await else {
        return Err("disconnected".into());
    };
    // Storage initialization runs in a blocking task at startup. If it has not
    // finished, the first database step below fails cleanly instead of waiting.
    // The next trigger (connect, EndOfGame, sync button) retries.
    //
    // Is anything stored for this account yet? This decides between a deep first
    // sync and a short catch-up. A deep sync runs for an empty DB, and once after
    // migration v4 so that existing games get their champion damage filled in.
    let deep = {
        let puuid = puuid.clone();
        state
            .with_connection_blocking(move |conn| {
                Ok(count_for(conn, &puuid)? == 0 || needs_damage_backfill(conn, &puuid)?)
            })
            .await?
    };

    let mut synced = 0i64;
    for page in 0..MAX_PAGES {
        let beg = page * PAGE;
        let end = beg + PAGE - 1;
        let path = format!(
            "/lol-match-history/v1/products/lol/{}/matches?begIndex={beg}&endIndex={end}",
            crate::url::url_encode(&puuid)
        );
        let mut mh = lcu
            .fetch(&path)
            .await
            .ok_or_else(|| "LCU-Match-History-Abfrage fehlgeschlagen".to_string())?;
        // Taken out of the response: the page moves to the blocking pool.
        let mut games = match mh.pointer_mut("/games/games").map(Value::take) {
            Some(Value::Array(g)) if !g.is_empty() => g,
            Some(Value::Array(_)) => break, // An empty page marks the end of history.
            _ => return Err("LCU lieferte kein gueltiges Match-History-Format".into()),
        };
        // The request asked for `PAGE` games; anything beyond that is not part of
        // this page, and it would only lengthen the transaction.
        games.truncate(PAGE as usize);

        let fresh = {
            let puuid = puuid.clone();
            state
                .with_connection_blocking(move |conn| write_page_transaction(conn, &puuid, &games))
                .await?
        };
        synced += fresh;

        // Catch-up sync: once a page brings nothing new, everything older is already
        // stored. The LCU returns games newest first.
        if !deep && fresh == 0 {
            break;
        }
    }

    // Detail backfill: the list endpoint returns only the account's own identity per
    // game. Teammates and their profile icons appear only in the single-game endpoint
    // /lol-match-history/v1/games/{id}. Missing details, or icon columns still empty
    // after migration v8, are fetched. The run is capped at 25 games so a fresh
    // account does not flood the client. The backfill converges across connect,
    // EndOfGame, and the sync button.
    let mut detail_backfilled = 0i64;
    let candidates = {
        let puuid = puuid.clone();
        state
            .with_connection_blocking(move |conn| detail_backfill_candidates(conn, &puuid, 25))
            .await?
    };

    for game_id in candidates {
        if detail_recently_failed(game_id) {
            continue;
        }
        // Classify the error instead of cooling down every failure. Only an endpoint
        // that answers (404) earns the 24-hour cooldown. Transport, server, and JSON
        // errors are transient and stay in the candidate list. Otherwise a dropped
        // connection in the middle of the backfill would lock out all remaining games.
        let detail = match lcu
            .fetch_detail(&format!("/lol-match-history/v1/games/{game_id}"))
            .await
        {
            DetailFetch::Available(detail) => detail,
            DetailFetch::Permanent => {
                note_detail_failure(game_id);
                continue;
            }
            DetailFetch::Transient => continue,
        };
        let has_participants = detail["participants"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
        if !has_participants {
            note_detail_failure(game_id);
            continue;
        }
        // The upsert adds the missing teammates. The account's own row stays
        // (the tests cover this dedupe behavior). A failure must not fail the whole
        // sync, so the loop continues.
        let puuid = puuid.clone();
        if state
            .with_connection_blocking(move |conn| {
                write_page_transaction(conn, &puuid, &[detail])?;
                // NULL after a successful detail fetch means the source did not know the
                // icon. Sentinel 0 prevents an endless sync loop. A positive value seen
                // later replaces it as usual.
                conn.execute(
                    "UPDATE match_participants
                        SET profile_icon_id = 0
                      WHERE game_id = ?1 AND profile_icon_id IS NULL",
                    params![game_id],
                )
                .map_err(|e| e.to_string())?;
                Ok(())
            })
            .await
            .is_ok()
        {
            detail_backfilled += 1;
            // A successful detail fetch clears the cooldown entry, so later icon NULLs
            // (the sentinel path) can be checked again.
            DETAIL_FAILURES.lock_recover().remove(&game_id);
        }
    }

    let total = state
        .with_connection_blocking(move |conn| count_for(conn, &puuid))
        .await?;
    Ok(json!({ "synced": synced, "total": total, "detailBackfilled": detail_backfilled }))
}

/// Command: reads filtered history from the DB, newest first. `queue_id = None`
/// means all queues. A queue id is a choice of the history filter and reads every
/// queue `filter_queues` gives for it, the same set the live fallback of the view
/// filters by: the Arena choice covers all Arena queues. `limit` is capped at 200,
/// so an accidentally large limit does not flood the frontend. An empty list means
/// nothing has been synced yet. The frontend then keeps showing the live list from
/// the profile fetch. The binding camelCases the arguments, so the frontend calls
/// invoke("get_match_history", { limit, offset, queueId }).
pub(crate) async fn get_match_history(
    backend: &Backend<'_>,
    limit: u32,
    offset: u32,
    queue_id: Option<u32>,
) -> Result<Value, String> {
    backend
        .storage
        .with_connection(|conn| stored_history(conn, limit, offset, queue_id))
}

fn stored_history(
    conn: &Connection,
    limit: u32,
    offset: u32,
    queue_id: Option<u32>,
) -> Result<Value, String> {
    let Some(puuid) = latest_puuid(conn)? else {
        return Ok(json!([])); // Never synced.
    };
    let limit = limit.min(200) as i64;
    // The queues of the choice as a JSON array, for `json_each`.
    let queues = queue_id.map(|id| json!(filter_queues(&i64::from(id))).to_string());

    let sql = if queues.is_some() {
        "SELECT * FROM matches
          WHERE puuid = ?1 AND queue_id IN (SELECT value FROM json_each(?2))
          ORDER BY game_creation DESC LIMIT ?3 OFFSET ?4"
    } else {
        "SELECT * FROM matches WHERE puuid = ?1
         ORDER BY game_creation DESC LIMIT ?2 OFFSET ?3"
    };
    // Restrict the participant lookup to this page and never expose player identities.
    let sql = format!(
        "SELECT page.*, (
            SELECT json_group_array(DISTINCT foe.champion_id)
            FROM match_participants me JOIN match_participants foe ON foe.game_id = me.game_id
            WHERE me.game_id = page.game_id AND me.puuid = page.puuid
              AND me.team_id IN (100, 200) AND foe.team_id IN (100, 200)
              AND foe.team_id <> me.team_id AND foe.champion_id > 0
        ) AS opponents FROM ({sql}) page ORDER BY page.game_creation DESC, page.game_id DESC"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let with_opponents = |r: &rusqlite::Row<'_>| {
        let mut row = match_json(r)?;
        let mode = crate::game_context::mode(
            row["queueId"].as_i64(),
            row["gameMode"].as_str().unwrap_or(""),
        );
        if matches!(mode, "RIFT" | "ARAM") {
            let raw: String = r.get("opponents")?;
            if raw != "[]" {
                row["opponentChampionIds"] = serde_json::from_str(&raw).map_err(|err| {
                    rusqlite::Error::FromSqlConversionFailure(
                        r.as_ref().column_count() - 1,
                        rusqlite::types::Type::Text,
                        Box::new(err),
                    )
                })?;
            }
        }
        Ok(row)
    };
    let rows = match &queues {
        Some(queues) => stmt.query_map(params![puuid, queues, limit, offset], with_opponents),
        None => stmt.query_map(params![puuid, limit, offset], with_opponents),
    }
    .map_err(|e| e.to_string())?;

    let out: Vec<Value> = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    Ok(json!(out))
}

/// Reads participants of one game from the DB. A list-history row contains only
/// the account's own participant; returning that row as a detail would make the
/// frontend cache an incomplete fallback before the LCU/detail backfill fills it.
fn stored_match_details(conn: &Connection, game_id: i64) -> Result<Value, String> {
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
    if parts.len() < 2 {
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
}

/// Command: participants of both teams for one game, from the DB. Returns
/// `null` if nothing is stored or only the one-player list fallback is stored.
/// The frontend then falls back to `get_match_detail` (LCU).
pub(crate) async fn get_match_details(
    backend: &Backend<'_>,
    game_id: i64,
) -> Result<Value, String> {
    backend
        .storage
        .with_connection(|conn| stored_match_details(conn, game_id))
}

// Profile aggregates. Each of the four sections is one SQL aggregation over
// `matches` or `match_participants`. This avoids N+1 queries, so the profile renders
// right away even with a full 200-game history. All commands read the existing DB
// read-only through `State<Storage>`.

/// Rounds averages and rates to two decimals. Whole ratios (for example exactly 3.0)
/// stay stable and identical despite f64, which keeps the frontend aggregation tables
/// searchable.
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Champion performance: per champion, across all queues except Arena and Mayhem.
/// Sorted by game count, descending. No single queue represents the aggregate.
///
/// `kills`, `deaths`, and `assists` are per-game averages (KDA). `csPerMin`,
/// `damagePerMin`, and `goldPerMin` are rates, all rounded to two decimals. Rows
/// without a game duration (`game_duration` NULL or 0) cannot give per-minute values.
/// They count toward games and KDA but are left out of the rate denominator, per the
/// degradation rule: missing values are omitted, never made up.
pub(crate) fn champion_performance(
    conn: &Connection,
    puuid: &str,
    cap: i64,
) -> Result<Vec<Value>, String> {
    champion_performance_rows(conn, puuid, cap, false)
}

/// The Rift advisor uses only its supported Rift queues, not the profile pool.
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
    // Each metric uses only its complete measurements. Missing data is neither a loss
    // nor a zero. The sample size goes along with the result.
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

/// Teammates in the last 100-game window, grouped by stable identity. The account's
/// own player is excluded by `p.puuid <> ?1` AND `own.participant_id IS NOT
/// p.participant_id`. The second check also catches the own row when it was stored
/// without a real PUUID, under the substitute key `#<participantId>`. That is also why
/// the `#` prefix must NOT be an exclusion criterion: it matches legitimate teammates
/// whom the LCU sent no PUUID for. `IS NOT` (instead of `<>`) is NULL-safe for older
/// syncs without participant_id.
/// At least two different games within the last 100 games, for this profile account.
/// Real PUUIDs survive name changes. Only old data without a PUUID falls back to
/// name and tag. Arena requires filled subteams, never team_id.
/// Sorted by shared games, last played time, then stable identity.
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
        // Expose the PUUID only when it is actually stored. The substitute key
        // '#<participantId>' is never a clickable identity.
        if let Some(p) = real_puuid.filter(|p| !p.is_empty() && !p.starts_with('#')) {
            m.insert("puuid".into(), json!(p));
        }
        out.push(Value::Object(m));
    }
    Ok(out)
}

/// Queue records: games and wins per queue, plus the game mode (constant within a
/// queue). `gameMode` is omitted when the queue's rows do not carry it, as in very
/// old syncs.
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

/// The last 8 games per queue (`{championId, win}`), newest first. Returns ONE entry
/// per queue that has games. The frontend picks the one it needs for each tab, for
/// example the most recent non-Classic queue for Blitz-style recent rows. A windowed
/// `ROW_NUMBER` over the whole history avoids one query per queue.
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

/// Pure DB calculation for `get_profile_stats`. It is a separate function so the
/// unit tests can run it directly against an in-memory DB.
fn profile_stats_impl(conn: &Connection, puuid: &str, limit: u32) -> Result<Value, String> {
    // Blitz shows about 20 champions. An accidentally large limit must not flood the
    // frontend. The other sections share the same cap.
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

/// Command: Blitz-style profile stats from the local DB.
///
/// `puuid = None` (or empty) resolves to the most recently synced account, the same
/// as `get_match_history`, so the frontend does not need to know the puuid. Returns
/// (camelCase):
/// ```text
/// {
///   "championPerformance": [{ championId, games, wins, kills, deaths, assists,
///                             csPerMin, damagePerMin, goldPerMin }…], // sorted by games, max 20
///   "recentlyPlayedWith":  [{ name, tagLine, games, wins }…], // same team, >= 2 games, excluding self
///   "queueRecords":        [{ queueId, gameMode, games, wins }…],
///   "recentByQueue":       { "<queueId>": [{ championId, win }…up to 8], … } // one per queue present
/// }
/// ```
/// `kills`, `deaths`, and `assists` are per-game averages (KDA). `csPerMin`,
/// `damagePerMin`, and `goldPerMin` are rates. `goldPerMin` appears only when the rows
/// carry gold, since old syncs have none. `win` is always a bool.
pub(crate) async fn get_profile_stats(
    backend: &Backend<'_>,
    puuid: Option<String>,
    limit: u32,
) -> Result<Value, String> {
    backend.storage.with_connection(|conn| {
        let puuid = match puuid.as_deref() {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => latest_puuid(conn)?.ok_or("noch nie synchronisiert")?,
        };
        profile_stats_impl(conn, &puuid, limit)
    })
}

/// DB logic for `record_rank_snapshot`. It writes only when (tier, division, lp)
/// differs from the last snapshot of the same queue. `None` values (placement games
/// without a rank) are compared in Rust, because NULL == NULL is not a match in SQL.
#[allow(clippy::too_many_arguments)] // Seven snapshot fields plus the connection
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

    // Same rank means no new snapshot (dedup). wins and losses are excluded on
    // purpose. Only the three rank fields trigger an entry.
    if last.as_ref() == Some(&(tier.clone(), division.clone(), lp)) {
        return Ok(json!({ "stored": false }));
    }

    conn.execute(
        "INSERT INTO rank_history
            (puuid, queue, tier, division, lp, wins, losses, captured_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            puuid,
            queue,
            tier,
            division,
            lp,
            wins,
            losses,
            crate::recommendations::now_secs() as i64
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "stored": true }))
}

/// Writes a rank snapshot if the rank changed. `captured_at` is the current Unix
/// time in seconds. Returns `{ "stored": bool }`.
#[allow(clippy::too_many_arguments)] // Seven snapshot fields plus the storage handle
pub(crate) fn record_rank_snapshot(
    storage: &Storage,
    puuid: &str,
    queue: &str,
    tier: Option<String>,
    division: Option<String>,
    lp: Option<i64>,
    wins: Option<i64>,
    losses: Option<i64>,
) -> Result<Value, String> {
    storage.with_connection(|conn| {
        record_rank_snapshot_impl(conn, puuid, queue, tier, division, lp, wins, losses)
    })
}

/// Pure DB logic for `get_rank_history`: the snapshot series for ONE queue, oldest
/// first. The frontend draws the LP sparkline from left to right.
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
        // Degradation rule: omit missing values (for example placements without a
        // rank) instead of writing null.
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

/// Command: rank history for one queue, oldest first. `limit` is capped at 200.
pub(crate) async fn get_rank_history(
    backend: &Backend<'_>,
    puuid: String,
    queue: String,
    limit: u32,
) -> Result<Value, String> {
    backend
        .storage
        .with_connection(|conn| rank_history_impl(conn, &puuid, &queue, limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::memory_storage;
    use crate::test_support::assert_ipc_fixture;

    #[test]
    fn roleid_position_maps_lane_role_to_position() {
        // Solo lanes: the role does not matter, the lane decides.
        assert_eq!(roleid_position("TOP", "SOLO"), Some("TOP"));
        assert_eq!(roleid_position("JUNGLE", "NONE"), Some("JUNGLE"));
        assert_eq!(roleid_position("MIDDLE", "SOLO"), Some("MIDDLE"));

        // Bot lane: only `role` separates carry from support.
        assert_eq!(roleid_position("BOTTOM", "DUO_CARRY"), Some("BOTTOM"));
        assert_eq!(roleid_position("BOTTOM", "DUO_SUPPORT"), Some("UTILITY"));
        assert_eq!(roleid_position("BOTTOM", "SUPPORT"), Some("UTILITY"));

        // lane == NONE (older games and remakes): only the role carries information.
        assert_eq!(roleid_position("NONE", "DUO_SUPPORT"), Some("UTILITY"));
        assert_eq!(roleid_position("NONE", "DUO_CARRY"), Some("BOTTOM"));

        // Case and surrounding whitespace must not matter.
        assert_eq!(
            roleid_position(" bottom ", " duo_support "),
            Some("UTILITY")
        );

        // No derivable position gives None. Nothing is invented.
        assert_eq!(roleid_position("NONE", "NONE"), None);
        assert_eq!(roleid_position("", ""), None);
    }

    #[test]
    fn detail_cooling_blocks_only_within_cooldown() {
        // A fresh failure is blocked within the cooldown.
        assert!(cooling_elapsed(Instant::now(), Instant::now()));
        // An entry older than the cooldown no longer blocks, so sync may retry the
        // game ID.
        let expired = Instant::now() - DETAIL_RETRY_COOLDOWN - Duration::from_secs(60);
        assert!(!cooling_elapsed(expired, Instant::now()));
    }

    /// Minimal game in the LCU match-history format, with two participants.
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

    /// Freshly migrated in-memory DB. It uses the same schema as production
    /// (storage.rs MIGRATIONS), not a hand-maintained copy.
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
        // Slot fidelity: item2 to item5 are empty, item6 (trinket) is filled.
        assert_eq!(row.items[0], Some(3153));
        assert_eq!(row.items[2], Some(0));
        assert_eq!(row.items[6], Some(3340));
        // "NONE" is not a role. It is dropped, not stored.
        assert_eq!(row.role, None);
        assert_eq!(row.lane.as_deref(), Some("JUNGLE"));
    }

    #[test]
    fn parse_match_row_rejects_foreign_and_keyless_games() {
        // puuid not in the game, so it does not belong to this account.
        assert!(parse_match_row(&game(1, "me"), "someone-else").is_none());
        // Without a gameId the key is missing, so the row is useless.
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
        // Without gameName, summonerName is the fallback.
        assert_eq!(parts[1].summoner_name.as_deref(), Some("Gegner"));
        assert_eq!(parts[1].team_id, Some(200));
    }

    #[test]
    fn participants_without_puuid_get_distinct_surrogate_keys() {
        let mut g = game(3, "me");
        // Both identities have no puuid. Without the substitute key, the second row
        // would overwrite the first (PK game_id+puuid).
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
            // Simulates a transaction aborted externally just before commit.
            // commit() must propagate the error.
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
        // This is why the primary key is composite. A duo game with two of the
        // account's own players must not lose either row.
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
        // Empty item slots are dropped from the list (same contract as the detail view).
        assert_eq!(v["items"], json!([3153, 3111, 3340]));
        assert_eq!(v["spells"], json!([11, 4]));
    }

    #[test]
    fn history_account_is_the_last_synced_one_not_the_last_played() {
        // Regression: the query picked the account with the most recent GAME. If B logs
        // in while A's latest game was played later, B would see A's history. That is
        // exactly the case the primary key (game_id, puuid) exists for.
        let conn = open();
        // A: older game, but synced later (currently logged in).
        // B: newer game, synced earlier.
        conn.execute(
            "INSERT INTO matches (game_id, puuid, game_creation, created_at)
             VALUES (1, 'acc-a', 100, 500), (2, 'acc-b', 900, 400)",
            [],
        )
        .unwrap();
        let picked = latest_puuid(&conn).unwrap().unwrap();
        assert_eq!(picked, "acc-a");
    }

    #[test]
    fn participant_json_omits_cs_when_the_row_predates_the_column() {
        // Schema v2 rows do not have the minion columns. In that case the field must be
        // ABSENT, and the frontend shows "–". A 0 would be invented.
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
        // A substitute key must not reach the frontend as a real puuid.
        assert!(v.get("puuid").is_none());
        assert_eq!(v["name"], json!("Gegner"));
    }

    /// Seed player for the profile tests. `name` and `tag` form the display identity.
    /// `team` decides whether a player is a teammate or an opponent.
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

    /// Seeds one game directly into `matches` and `match_participants`. This is
    /// deliberately separate from `upsert_game`. The parse-to-store chain is covered
    /// above, and this helper tests the aggregation logic of the new commands. `own`
    /// is the profile player and is also written to `matches`. All participants,
    /// including the own player, go into `match_participants`, so the teammate query
    /// can read the own team from there.
    #[allow(clippy::too_many_arguments)] // Test fixture: carries the nine fields of a game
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
                crate::recommendations::now_secs() as i64,
            ],
        )
        .unwrap();
        let none: Option<i64> = None;
        // participant_id matches the LCU: own row is 1, teammates are 2 and up.
        // By contract, substitute puuids '#<participantId>' carry their real
        // participant_id. Only that makes self-exclusion and the '#' teammates
        // realistic to test.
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
    fn champion_performance_rows_are_the_fixture_of_the_ipc_crate() {
        let conn = open();
        // Jungle champion 64: three games, one without a recorded result (the
        // producer then writes an explicit null for the wins).
        for (index, win) in [Some(true), Some(false), None].into_iter().enumerate() {
            let mut g = game(8001 + index as i64, "me");
            match win {
                Some(win) => g["participants"][0]["stats"]["win"] = json!(win),
                None => {
                    g["participants"][0]["stats"]
                        .as_object_mut()
                        .unwrap()
                        .remove("win");
                }
            }
            upsert_game(&conn, "me", &g).unwrap();
        }
        // Champion 17: one game without kills, deaths and assists and too
        // short to carry a rate.
        let mut short = game(8010, "me");
        short["participants"][0]["championId"] = json!(17);
        short["gameDuration"] = json!(30);
        for key in ["kills", "deaths", "assists"] {
            short["participants"][0]["stats"]
                .as_object_mut()
                .unwrap()
                .remove(key);
        }
        upsert_game(&conn, "me", &short).unwrap();
        let rows = champion_performance(&conn, "me", 20).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0]["wins"],
            Value::Null,
            "an unknown result: wins is null"
        );
        assert!(
            rows[1].get("kda").is_none(),
            "no kda without a complete triple"
        );
        assert_ipc_fixture("champion_performance.json", &Value::Array(rows));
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
        // Champion 64: 2 games (1 win) with different durations. The KDA average and
        // the rates cover both, and the duration enters the denominator.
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
        // Champion 17 with NULL duration: games and KDA count, rates are missing.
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
        // Sorted by game count, descending: 64 (2 games) before 17 (1 game).
        assert_eq!(perf[0]["championId"], json!(64));
        assert_eq!(perf[0]["games"], json!(2));
        assert_eq!(perf[0]["wins"], json!(1));
        assert_eq!(perf[0]["kills"], json!(6.0), "(8+4)/2");
        assert_eq!(perf[0]["deaths"], json!(6.0), "(3+9)/2");
        assert_eq!(perf[0]["assists"], json!(8.0), "(11+5)/2");
        // Rates: cs_num = (130+60)*60, dmg_num = (31450+10000)*60, duration 2400.
        assert_eq!(perf[0]["csPerMin"], json!(4.75));
        assert_eq!(perf[0]["damagePerMin"], json!(1036.25));
        // Without gold_earned in the history, goldPerMin is omitted rather than set to 0.0.
        assert!(perf[0].get("goldPerMin").is_none());

        assert_eq!(perf[1]["championId"], json!(17));
        assert_eq!(perf[1]["wins"], json!(1));
        // No duration, so no invented rates.
        assert!(perf[1].get("csPerMin").is_none());
        assert!(perf[1].get("damagePerMin").is_none());

        // Gold: only the game with a measured gold value contributes to its denominator.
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

        // The limit caps the result: only the most-played champion remains.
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
        // Another teammate with the same name but a different PUUID is not merged.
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
            // Same queue, different gameMode population: its own game ID range.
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
        // Buddy (same team, 100) appears in two games, so is included (>= 2 games).
        // Enemy (team 200) also appears twice, but is excluded (other team).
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
        // OneOff appears only once, on team 100, so it is below the 2-game threshold.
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
        // Ghost plays twice on the own team but has NO real PUUID. The LCU sent only
        // the substitute key '#<participantId>'. That key must not exclude them
        // (regression: the '#%' prefix filter).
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
        // Own duplicate under a substitute key ('#1' = participant_id 1, the same as
        // the own row). The participant_id comparison must filter it out, even though
        // '#1' <> 'me' passes the puuid condition.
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
        // Tie: n:Ghost comes before p:b1 by the stable identity key.
        assert_eq!(with[1]["name"], json!("Buddy"));
        assert_eq!(with[1]["tagLine"], json!("EUW"));
        assert_eq!(with[1]["games"], json!(2));
        assert_eq!(with[1]["wins"], json!(1), "Buddy gewann 1 von 2 Spielen");
        assert_eq!(with[1]["lastPlayedAt"], json!(9000));
        // Ghost came through without a real PUUID, with a name and 2 games.
        assert_eq!(with[0]["name"], json!("Ghost"));
        assert_eq!(with[0]["games"], json!(2));
        assert_eq!(with[0]["wins"], json!(1), "Ghost gewann 1 von 2 Spielen");
        assert!(
            with[0].get("puuid").is_none(),
            "Ersatzschlüssel werden nie als puuid geliefert"
        );
        assert!(with.iter().all(|w| w["name"] != json!("OneOff")));
        // Neither the own player (including the '#1' shadow row) nor opponents appear.
        assert!(with.iter().all(|w| w["name"] != json!("Ich")));
        assert!(with.iter().all(|w| w["name"] != json!("Enemy")));
    }

    /// List format for a game with only the own identity. This is exactly what the
    /// list endpoint returns per game (one participant row).
    fn list_game_only_self(game_id: i64, puuid: &str) -> Value {
        let mut game = game(game_id, puuid);
        let identity = game["participantIdentities"][0].clone();
        let participant = game["participants"][0].clone();
        game["participantIdentities"] = json!([identity]);
        game["participants"] = json!([participant]);
        game
    }

    /// Detail JSON for the same game with 10 participants (both teams), in the format
    /// of `/lol-match-history/v1/games/{id}`. The backfill writes it again. The upsert
    /// adds the missing teammates without duplicating the own row.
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
                    // LCU PlayerDTO field (not Match-V5): the last known summoner
                    // icon for the teammate card.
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
    fn one_player_list_fallback_is_not_accepted_as_match_detail() {
        let conn = open();
        write_page_transaction(&conn, "me", &[list_game_only_self(4998, "me")]).unwrap();

        assert_eq!(stored_match_details(&conn, 4998).unwrap(), Value::Null);

        write_page_transaction(&conn, "me", &[detail_game(4998, "me", "buddy")]).unwrap();
        let detail = stored_match_details(&conn, 4998).unwrap();
        assert_eq!(detail["participants"].as_array().map(Vec::len), Some(10));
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

        // A later local detail payload with real IDs replaces sentinel 0.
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
        // List format: only the own identity, so one participant row.
        write_page_transaction(&conn, "me", &[list_game_only_self(5001, "me")]).unwrap();
        assert_eq!(
            count_participants(&conn, 5001),
            1,
            "Listen-Sync kennt nur den eigenen Spieler"
        );

        // Write the detail JSON for the same game with 10 participants again.
        // The upsert adds the 9 missing teammates, and the own row stays.
        write_page_transaction(&conn, "me", &[detail_game(5001, "me", "buddy")]).unwrap();
        assert_eq!(count_participants(&conn, 5001), 10);

        // A second game with the same teammate, so recently_played_with returns them.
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

        // A later Match-V5 or list upsert has no profileIcon. It must not overwrite
        // the value already observed locally with NULL through REPLACE.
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
        // 10 games in queue 420 (newest game_creation first). The recentByQueue output
        // must be capped at the last 8.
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
        // 2 games in Arena queue 1700 (not a numeric classic queue).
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
        // Newest game first: game_creation 5010 (game i=0) at the start.
        // All champions are 64 and all are wins. Check the field contract.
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
        // Same rank, so no second entry.
        assert_eq!(
            record(Some("DIAMOND"), Some("IV"), Some(26))["stored"],
            json!(false)
        );
        // LP change, so a new snapshot.
        assert_eq!(
            record(Some("DIAMOND"), Some("IV"), Some(30))["stored"],
            json!(true)
        );
        // A placement (no rank) after a rank is a new entry (NULL != rank).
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
        // Seed directly with explicit timestamps. That keeps the ordering deterministic,
        // independent of now_secs() in the same test run.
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
        // Ascending by captured_at: 100, 200, 300.
        assert_eq!(hist[0]["capturedAt"], json!(100));
        assert_eq!(hist[0]["lp"], json!(26));
        assert_eq!(hist[0]["tier"], json!("DIAMOND"));
        assert_eq!(hist[0]["division"], json!("IV"));
        assert_eq!(hist[0]["wins"], json!(100));
        assert_eq!(hist[0]["losses"], json!(80));
        assert_eq!(hist[1]["capturedAt"], json!(200), "200 vor 300");
        assert_eq!(hist[2]["capturedAt"], json!(300));

        // Arena queue kept separate and ascending.
        let arena: Vec<Value> = rank_history_impl(&conn, "me", "ARENA", 100)
            .unwrap()
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(arena.len(), 1);
        assert_eq!(arena[0]["tier"], json!("CHALLENGER"));
        // division NULL, so the field is absent (no null entry).
        assert!(arena[0].get("division").is_none());
    }

    /// What the fake client answers for one match-detail path.
    enum FakeDetail {
        Available(Value),
        Permanent,
        Transient,
    }

    /// Scripted League client. Records every path it is asked for, in order,
    /// so the tests pin the requests the sync really sends.
    struct FakeLcu {
        puuid: Option<&'static str>,
        /// Response per list page (index = begIndex / PAGE); `None` = request failed.
        pages: Vec<Option<Value>>,
        details: HashMap<i64, FakeDetail>,
        calls: Mutex<Vec<String>>,
    }

    impl FakeLcu {
        fn new(puuid: Option<&'static str>) -> Self {
            Self {
                puuid,
                pages: Vec::new(),
                details: HashMap::new(),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn page(games: Vec<Value>) -> Option<Value> {
            Some(json!({ "games": { "games": games } }))
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }

        fn clear_calls(&self) {
            self.calls.lock().unwrap().clear();
        }
    }

    impl LcuReader for FakeLcu {
        async fn fetch(&self, path: &str) -> Option<Value> {
            self.calls.lock().unwrap().push(path.to_string());
            if path == "/lol-summoner/v1/current-summoner" {
                return self.puuid.map(|puuid| json!({ "puuid": puuid }));
            }
            let beg: i64 = path
                .split("begIndex=")
                .nth(1)?
                .split('&')
                .next()?
                .parse()
                .ok()?;
            self.pages.get((beg / PAGE) as usize).cloned().flatten()
        }

        async fn fetch_detail(&self, path: &str) -> DetailFetch {
            self.calls.lock().unwrap().push(path.to_string());
            let game_id: i64 = path.rsplit('/').next().unwrap().parse().unwrap();
            match self.details.get(&game_id) {
                Some(FakeDetail::Available(detail)) => DetailFetch::Available(detail.clone()),
                Some(FakeDetail::Permanent) => DetailFetch::Permanent,
                _ => DetailFetch::Transient,
            }
        }
    }

    fn detail_paths(calls: &[String]) -> Vec<&str> {
        calls
            .iter()
            .map(String::as_str)
            .filter(|path| path.starts_with("/lol-match-history/v1/games/"))
            .collect()
    }

    #[tokio::test]
    async fn sync_requests_the_documented_paths_and_reports_what_it_stored() {
        let storage = memory_storage();
        // The puuid carries a space, so the path also pins the percent-encoding.
        let mut lcu = FakeLcu::new(Some("me id"));
        lcu.pages = vec![
            FakeLcu::page(vec![
                list_game_only_self(9101, "me id"),
                list_game_only_self(9102, "me id"),
            ]),
            FakeLcu::page(vec![]),
        ];
        lcu.details.insert(
            9101,
            FakeDetail::Available(detail_game(9101, "me id", "buddy")),
        );
        lcu.details.insert(
            9102,
            FakeDetail::Available(detail_game(9102, "me id", "buddy")),
        );

        let result = sync(&storage, &lcu).await.unwrap();

        assert_eq!(
            lcu.calls(),
            [
                "/lol-summoner/v1/current-summoner",
                "/lol-match-history/v1/products/lol/me%20id/matches?begIndex=0&endIndex=19",
                "/lol-match-history/v1/products/lol/me%20id/matches?begIndex=20&endIndex=39",
                // Newest game first, as `detail_backfill_candidates` orders them.
                "/lol-match-history/v1/games/9102",
                "/lol-match-history/v1/games/9101",
            ]
        );
        assert_eq!(
            result,
            json!({ "synced": 2, "total": 2, "detailBackfilled": 2 })
        );
        storage
            .with_connection(|conn| {
                assert_eq!(count_participants(conn, 9101), 10);
                assert_eq!(count_participants(conn, 9102), 10);
                Ok(())
            })
            .unwrap();
    }

    #[tokio::test]
    async fn sync_without_a_client_or_with_broken_pages_fails_cleanly() {
        let storage = memory_storage();

        let disconnected = FakeLcu::new(None);
        assert_eq!(
            sync(&storage, &disconnected).await.unwrap_err(),
            "disconnected"
        );
        assert_eq!(disconnected.calls(), ["/lol-summoner/v1/current-summoner"]);

        let mut failing = FakeLcu::new(Some("me"));
        failing.pages = vec![None];
        assert_eq!(
            sync(&storage, &failing).await.unwrap_err(),
            "LCU-Match-History-Abfrage fehlgeschlagen"
        );

        let mut malformed = FakeLcu::new(Some("me"));
        malformed.pages = vec![Some(json!({ "games": {} }))];
        assert_eq!(
            sync(&storage, &malformed).await.unwrap_err(),
            "LCU lieferte kein gueltiges Match-History-Format"
        );
    }

    #[tokio::test]
    async fn a_permanent_detail_miss_is_cooled_down_but_a_transient_one_is_retried() {
        let storage = memory_storage();
        let mut lcu = FakeLcu::new(Some("me"));
        lcu.pages = vec![
            FakeLcu::page(vec![
                list_game_only_self(9201, "me"),
                list_game_only_self(9202, "me"),
                list_game_only_self(9203, "me"),
            ]),
            // The first sync of an empty database pages on until an empty page.
            FakeLcu::page(vec![]),
        ];
        lcu.details.insert(9201, FakeDetail::Permanent);
        lcu.details.insert(9202, FakeDetail::Transient);
        lcu.details.insert(
            9203,
            FakeDetail::Available(detail_game(9203, "me", "buddy")),
        );

        let first = sync(&storage, &lcu).await.unwrap();
        assert_eq!(first["synced"], json!(3));
        assert_eq!(first["detailBackfilled"], json!(1), "only 9203 resolved");
        assert_eq!(
            detail_paths(&lcu.calls()),
            [
                "/lol-match-history/v1/games/9203",
                "/lol-match-history/v1/games/9202",
                "/lol-match-history/v1/games/9201",
            ]
        );

        // Second run: the list brings nothing new, 9203 is complete. 9201 answered
        // 404 and sits in the 24 h cooldown; 9202 only failed in transit and is asked
        // again.
        lcu.clear_calls();
        let second = sync(&storage, &lcu).await.unwrap();
        assert_eq!(second["synced"], json!(0));
        assert_eq!(second["detailBackfilled"], json!(0));
        assert_eq!(
            detail_paths(&lcu.calls()),
            ["/lol-match-history/v1/games/9202"]
        );
    }

    /// A game of the own list, `game_id` minutes after a fixed start, so a higher id
    /// is a newer game. Without `damage` it is a row from before migration v4.
    fn listed_game(game_id: i64, damage: bool) -> Value {
        let mut game = list_game_only_self(game_id, "me");
        game["gameCreation"] = json!(1_754_000_000_000i64 + game_id * 60_000);
        if !damage {
            game["participants"][0]["stats"]
                .as_object_mut()
                .expect("stats")
                .remove("totalDamageDealtToChampions");
        }
        game
    }

    /// The client's list pages over the games `1..=newest`, newest first.
    fn listed_pages(newest: i64) -> Vec<Option<Value>> {
        (0..newest / PAGE)
            .map(|page| {
                let top = newest - page * PAGE;
                FakeLcu::page(
                    (top - PAGE + 1..=top)
                        .rev()
                        .map(|id| listed_game(id, true))
                        .collect(),
                )
            })
            .collect()
    }

    fn list_requests(calls: &[String]) -> usize {
        calls
            .iter()
            .filter(|path| path.contains("/matches?"))
            .count()
    }

    #[tokio::test]
    async fn a_damage_gap_older_than_the_sync_window_does_not_send_every_sync_deep() {
        let storage = memory_storage();
        let newest = MAX_PAGES * PAGE;
        let window: Vec<Value> = (1..=newest).map(|id| listed_game(id, true)).collect();
        // Below a full window of complete games, one from before migration v4 that the
        // client no longer lists: no sync can fill it in.
        storage
            .with_connection(|conn| {
                write_page_transaction(conn, "me", &[listed_game(0, false)])?;
                write_page_transaction(conn, "me", &window)
            })
            .unwrap();
        let mut lcu = FakeLcu::new(Some("me"));
        lcu.pages = listed_pages(newest);

        let result = sync(&storage, &lcu).await.unwrap();
        assert_eq!(result["synced"], json!(0));
        assert_eq!(
            list_requests(&lcu.calls()),
            1,
            "a catch-up ends at the first page that brings nothing new"
        );
    }

    #[tokio::test]
    async fn a_damage_gap_inside_the_sync_window_still_sends_the_sync_deep() {
        let storage = memory_storage();
        // The oldest of forty games is from before migration v4: the sync pages on
        // past the first page, which brings nothing new, and fills it in.
        let stored: Vec<Value> = (1..=40).map(|id| listed_game(id, id != 1)).collect();
        storage
            .with_connection(|conn| write_page_transaction(conn, "me", &stored))
            .unwrap();
        let mut lcu = FakeLcu::new(Some("me"));
        lcu.pages = listed_pages(40);
        lcu.pages.push(FakeLcu::page(vec![]));

        sync(&storage, &lcu).await.unwrap();
        assert_eq!(list_requests(&lcu.calls()), 3);
        let damage = storage
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT total_damage_to_champions FROM matches WHERE game_id = 1",
                    [],
                    |r| r.get::<_, Option<i64>>(0),
                )
                .map_err(|e| e.to_string())
            })
            .unwrap();
        assert_eq!(damage, Some(31450));
    }

    #[test]
    fn the_arena_choice_reads_every_arena_queue_from_the_store() {
        let conn = open();
        for (game_id, queue) in [(1, 1700), (2, 1710), (3, 420), (4, 1740)] {
            let mut game = listed_game(game_id, true);
            game["queueId"] = json!(queue);
            write_page_transaction(&conn, "me", &[game]).unwrap();
        }
        let ids = |queue_id| -> Vec<i64> {
            stored_history(&conn, 100, 0, queue_id)
                .unwrap()
                .as_array()
                .expect("rows")
                .iter()
                .filter_map(|row| row["gameId"].as_i64())
                .collect()
        };
        assert_eq!(ids(Some(1700)), [4, 2, 1]);
        assert_eq!(ids(Some(420)), [3]);
        assert_eq!(ids(None), [4, 3, 2, 1]);
    }

    fn versioned(game_id: i64, version: Option<&str>) -> Value {
        let mut game = listed_game(game_id, true);
        if let Some(version) = version {
            game["gameVersion"] = json!(version);
        }
        game
    }

    fn stored_version(conn: &Connection, game_id: i64) -> Option<String> {
        conn.query_row(
            "SELECT game_version FROM matches WHERE game_id = ?1",
            params![game_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn the_game_version_is_stored_trimmed_and_an_empty_one_is_no_version() {
        let conn = open();
        write_page_transaction(
            &conn,
            "me",
            &[
                versioned(1, Some(" 16.24.735.1234 ")),
                versioned(2, Some("  ")),
                versioned(3, None),
            ],
        )
        .unwrap();
        assert_eq!(stored_version(&conn, 1).as_deref(), Some("16.24.735.1234"));
        assert_eq!(stored_version(&conn, 2), None);
        assert_eq!(stored_version(&conn, 3), None);
        let rows = stored_history(&conn, 100, 0, None).unwrap();
        let by_id = |id: i64| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|row| row["gameId"] == json!(id))
                .unwrap()
                .clone()
        };
        assert_eq!(by_id(1)["gameVersion"], json!("16.24.735.1234"));
        // NULL is omitted, never written as null or an empty string.
        assert!(by_id(2).get("gameVersion").is_none());
        assert!(by_id(3).get("gameVersion").is_none());
    }

    #[test]
    fn a_sparser_resync_keeps_the_version_and_a_later_sight_fills_an_old_row() {
        let conn = open();
        write_page_transaction(&conn, "me", &[versioned(1, Some("16.23.1.1"))]).unwrap();
        // A resync without the field does not erase it.
        write_page_transaction(&conn, "me", &[versioned(1, None)]).unwrap();
        assert_eq!(stored_version(&conn, 1).as_deref(), Some("16.23.1.1"));

        // A row stored before v12 is NULL until the game is seen with a version.
        write_page_transaction(&conn, "me", &[versioned(2, None)]).unwrap();
        assert_eq!(stored_version(&conn, 2), None);
        write_page_transaction(&conn, "me", &[versioned(2, Some("16.24.1.1"))]).unwrap();
        assert_eq!(stored_version(&conn, 2).as_deref(), Some("16.24.1.1"));
    }

    #[test]
    fn patch_opponents_require_opposing_known_teams_and_a_two_team_mode() {
        let conn = open();
        let mut games = (1..=4).map(|id| game(id, "me")).collect::<Vec<_>>();
        games[1]["participants"][1]["teamId"] = json!(100);
        games[2]["participants"][0]["teamId"] = Value::Null;
        games[3]["queueId"] = json!(1700);
        games[3]["gameMode"] = json!("CHERRY");
        write_page_transaction(&conn, "me", &games).unwrap();
        let window = stored_history(&conn, 100, 0, None).unwrap();
        let rows = window.as_array().unwrap();
        assert_eq!(rows.len(), 4);
        for row in rows {
            if row["gameId"] == 1 {
                assert_eq!(row["opponentChampionIds"], json!([17]));
            } else {
                assert!(row.get("opponentChampionIds").is_none());
            }
        }
    }

    #[test]
    fn the_stored_history_window_yields_a_patch_impact_with_unknown_old_rows() {
        use companion_core::patch::PatchFamily;
        use companion_core::patch_impact::derive;
        use companion_core::profile_history::data::HistoryRow;

        let conn = open();
        // Two games from before v12 (no version), one on the old and two on the new patch.
        let games = [
            versioned(1, None),
            versioned(2, None),
            versioned(3, Some("16.23.100.1")),
            versioned(4, Some("16.24.100.1")),
            versioned(5, Some("16.24.200.1")),
        ];
        write_page_transaction(&conn, "me", &games).unwrap();
        let window = stored_history(&conn, 100, 0, None).unwrap();
        let rows = HistoryRow::from_values(window.as_array().unwrap());
        let impact = derive(&rows, "me", PatchFamily::parse_family("16.24").unwrap());
        assert_eq!(impact.window_games, 5);
        assert_eq!(impact.overall.unknown.games, 2);
        assert_eq!(impact.overall.before.games, 1);
        assert_eq!(impact.overall.on_patch.games, 2);
        // The history answers for the last synced account; another puuid is rejected.
        let foreign = derive(
            &rows,
            "someone-else",
            PatchFamily::parse_family("16.24").unwrap(),
        );
        assert_eq!((foreign.window_games, foreign.foreign_rows), (0, 5));
    }
}
