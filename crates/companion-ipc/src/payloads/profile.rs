//! Payloads of the profile commands (`get_profile`, `get_profile_for`,
//! `get_season_ranks`, `get_profile_stats`, `get_rank_history`,
//! `search_summoner`) and their arguments. The shapes follow the mappers in
//! `crates/companion-backend/src/profile_parser.rs`, `game_watcher.rs` and
//! `match_history.rs`; `tests/profile_roundtrip.rs` pins them against the
//! recorded preview fixtures.
//!
//! Three of the six `Option<T>` commands (DECISIONS D-27) belong here and
//! answer `null` while the client is disconnected, which the UI reads as
//! "client disconnected", not as an error: `get_profile` and `get_profile_for`
//! type as `Option<ProfilePayload>`, `search_summoner` as `Option<SearchHit>`
//! (`null` is also its miss). `get_season_ranks` answers a plain array of
//! season rows; `get_profile_stats` ([`ProfileStatsPayload`]) and
//! `get_rank_history` answer `Result<Value, String>`
//! (`.scratch/rust-rewrite/contract.md`, "Profil und Historie").
//!
//! The producers omit what they do not have; the one explicit `null` among
//! these types is `wins` of a teammate whose shared games are not all
//! decided, and it stays distinct from a missing key.
//!
//! Unknown fields survive a round trip: the profile snapshot the tab caches
//! in `profile_cache_v1_<puuid>` is read by the old UI as well, so rows and
//! fields this crate has no type for yet (the match rows, owned by the match
//! history tab) must not be dropped.

use companion_core::profile::Teammate;
use companion_core::profile_overview::ranks::RankedEntry;
use companion_core::profile_overview::AccountIdentity;
pub use companion_core::profile_pool::ChampionPerformance;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use super::SummonerPayload;

/// `ranked`: the placed queues of a profile. An unranked queue is absent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RankedPair {
    #[serde(
        default,
        deserialize_with = "entry_or_unknown",
        skip_serializing_if = "Option::is_none"
    )]
    pub solo: Option<RankedEntry>,
    #[serde(
        default,
        deserialize_with = "entry_or_unknown",
        skip_serializing_if = "Option::is_none"
    )]
    pub flex: Option<RankedEntry>,
}

/// A queue entry the typed form cannot read is an unknown rank, not a failed
/// profile (the JS guards `typeof cur === "object"`).
fn entry_or_unknown<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<RankedEntry>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .is_object()
        .then(|| serde_json::from_value(value).ok())
        .flatten())
}

/// One champion of the top-five mastery list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MasteryEntry {
    pub champion_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<i64>,
}

/// `get_profile` / `get_profile_for`: one account's profile, and the
/// snapshot form the tab stores (`seasonRanks` and `cachedAt` are client-side
/// additions). Every field is optional: the backend omits what the client
/// does not report.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub puuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_icon_id: Option<i64>,
    /// `championId * 1000 + skinNum` of the background the player picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_skin_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranked: Option<RankedPair>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mastery: Option<Vec<MasteryEntry>>,
    /// The client's match window (up to 100 rows). The rows stay raw JSON
    /// here; the match history tab owns their typed form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matches: Option<Vec<Value>>,
    /// The last `get_season_ranks` answer, kept in the snapshot so the offline
    /// copy shows the season stripe too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season_ranks: Option<Vec<Value>>,
    /// When the snapshot was stored (Unix ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_at: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The one construction both payloads share: a profile carries its fields
/// as options already, a summoner event carries them plainly and wraps
/// each one in `Some`.
fn account_identity(
    puuid: Option<String>,
    game_name: Option<String>,
    tag_line: Option<String>,
    profile_icon_id: Option<i64>,
    level: Option<i64>,
) -> AccountIdentity {
    AccountIdentity {
        puuid,
        game_name,
        tag_line,
        profile_icon_id,
        level,
    }
}

impl ProfilePayload {
    /// The identity fields the account helpers read.
    pub fn identity(&self) -> AccountIdentity {
        account_identity(
            self.puuid.clone(),
            self.game_name.clone(),
            self.tag_line.clone(),
            self.profile_icon_id,
            self.level,
        )
    }

    /// The match window of the payload (empty while the client reports none).
    pub fn match_values(&self) -> &[Value] {
        self.matches.as_deref().unwrap_or_default()
    }
}

impl SummonerPayload {
    /// The identity fields the account helpers read.
    pub fn identity(&self) -> AccountIdentity {
        account_identity(
            Some(self.puuid.clone()),
            Some(self.game_name.clone()),
            Some(self.tag_line.clone()),
            Some(self.profile_icon_id),
            Some(self.level),
        )
    }
}

/// `get_profile_stats.teammateWindow`: the local window the teammate counts
/// come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeammateWindow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    /// The games the window really holds (a smaller sample is reported as
    /// such).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub games: Option<i64>,
}

/// `get_profile_stats`: aggregates over the local match history. The champion
/// pool and the teammates are typed; the queue records travel as raw rows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStatsPayload {
    /// One row per champion of the pool; `wins` is an explicit `null` where a
    /// result is unknown.
    #[serde(default)]
    pub champion_performance: Vec<ChampionPerformance>,
    #[serde(default)]
    pub recently_played_with: Vec<Teammate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teammate_window: Option<TeammateWindow>,
    #[serde(default)]
    pub queue_records: Vec<Value>,
    #[serde(default)]
    pub recent_by_queue: Map<String, Value>,
}

/// `search_summoner`: the compact hit of a Riot ID or name lookup.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// A hit needs a puuid; the answer without one is a miss.
    #[serde(default)]
    pub puuid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_icon_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summoner_level: Option<i64>,
}

/// Arguments of `get_profile_for`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetProfileForArgs {
    pub puuid: String,
}

/// Arguments of `search_summoner`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchSummonerArgs {
    pub query: String,
}

/// Arguments of `get_season_ranks`; no puuid means the own account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetSeasonRanksArgs {
    pub puuid: Option<String>,
}

/// Arguments of `get_profile_stats`; no puuid means the most recently
/// synced account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetProfileStatsArgs {
    pub puuid: Option<String>,
    pub limit: u32,
}

/// Arguments of `get_rank_history`; `queue` is the short key `solo` or
/// `flex`, the backend caps `limit` at 200.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetRankHistoryArgs {
    pub puuid: String,
    pub queue: String,
    pub limit: u32,
}
