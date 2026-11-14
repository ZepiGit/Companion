//! Payloads of the match history commands: `get_match_history`,
//! `sync_match_history`, `riot_backfill`, `get_match_detail`,
//! `get_match_details`, `get_match_timeline` and `get_match_v5_timeline`, and
//! their arguments. The shapes follow the producers in
//! `crates/companion-backend/src/{match_history,game_watcher,riot_api,
//! profile_parser}.rs`; `tests/history_roundtrip.rs` pins them against
//! fixtures written the way those producers write them.
//!
//! The typed rows, details and timelines live in `companion-core`
//! (`profile_history::data`): the view models read them too, and the core
//! crate cannot depend on this one. They are re-exported here so the wire
//! vocabulary stays in one place. The producers leave out what they do not
//! know and never write `null`, so a payload read and written again keeps its
//! keys.
//!
//! Which commands answer `null` (DECISIONS D-27 — only the six `Option<T>`
//! commands do): `get_match_detail`, `get_match_timeline` and
//! `get_match_v5_timeline` answer `null` when the match is not available (no
//! client, no cache, no Riot key); `get_match_details` answers `null` when
//! nothing is stored for the game. `get_match_history` answers a plain array
//! (empty before the first sync), `sync_match_history` and `riot_backfill`
//! answer a [`SyncAnswer`] or reject with an error text.

use serde::{Deserialize, Serialize};

pub use companion_core::profile_history::data::{
    GoldPoint, HistoryRow, MatchDetail, Participant, ParticipantTimeline, SkillPoint, Timeline,
    V5Event, V5Participant, V5Timeline,
};
pub use companion_core::profile_history::source::SyncAnswer;

/// The answer of `get_match_history`: the stored matches, newest first.
pub type MatchHistoryPayload = Vec<HistoryRow>;

/// Arguments of `get_match_history`. The old UI always names `queueId`, with
/// an explicit `null` for all queues, so the field is written even when it
/// is empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetMatchHistoryArgs {
    /// The backend caps the count at 200.
    pub limit: u32,
    pub offset: u32,
    pub queue_id: Option<u32>,
}

/// Arguments of the four commands that read one game: `get_match_detail`,
/// `get_match_details`, `get_match_timeline` and `get_match_v5_timeline`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameIdArgs {
    pub game_id: i64,
}

/// Arguments of `riot_backfill`: the Riot region (`GLOBAL` is not a Riot
/// region) and how many games to pull. The key itself never travels here:
/// the backend reads it from its own storage and sends it to the Riot API
/// only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiotBackfillArgs {
    pub region: String,
    pub count: u32,
}
