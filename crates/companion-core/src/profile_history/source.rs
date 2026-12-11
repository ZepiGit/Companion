//! Where the history list comes from and what the bar around it says
//! (`fillHistory`, `runSync`, `runRiotBackfill`, `historyBar`,
//! ui/main.js:1211-1385).
//!
//! The profile tab reads history from the local store first: it survives the
//! client's sliding 20-game window and can filter by queue. If that store is
//! empty (a fresh install, an unavailable store), the view falls back to the
//! live window from `get_profile`; the same selection feeds the recap, the
//! performance chart and the list, so they always describe one population.

use serde::{Deserialize, Serialize};

use super::data::HistoryRow;
use super::field::Field;

/// The most matches read at once: what the stats line can carry without the
/// list growing endlessly (the backend caps the count at 200).
pub const HISTORY_LIMIT: u32 = 100;

/// The queue choices of the filter, in the order of the dropdown: the queue
/// id (`None` is all queues) and the translation key of the label. A choice
/// reads every queue [`filter_queues`] gives for its id.
pub const HISTORY_FILTERS: [(Option<i64>, &str); 5] = [
    (None, "history.all"),
    (Some(420), "queue.solo"),
    (Some(440), "queue.flex"),
    (Some(450), "queue.aram"),
    (Some(1700), "queue.arena"),
];

/// Riot runs Arena under several queue ids: `queues.json` lists 1700 and 1710
/// (the 16-player lobby), the client reports 1740 for Arena games as well, and
/// the mode of a game (`context::mode`) reads all three as Arena.
const ARENA_QUEUES: [i64; 3] = [1700, 1710, 1740];

/// The queues the filter choice `queue_id` reads: an Arena id stands for every
/// Arena queue, any other id for itself. The store answers the request with the
/// same set (`get_match_history`), so the stored list and the live fallback
/// cover the same games.
pub fn filter_queues(queue_id: &i64) -> &[i64] {
    if ARENA_QUEUES.contains(queue_id) {
        &ARENA_QUEUES
    } else {
        std::slice::from_ref(queue_id)
    }
}

/// Which source a shown list comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistorySource {
    /// The local store (`state.sqlite3`).
    Stored,
    /// The client's live window.
    Live,
}

/// The matches the history shows: a non-empty store answer wins (it is
/// already filtered by the queue the request named), else the live window,
/// filtered by the same choice and capped at the limit.
pub fn select_history(
    stored: Option<Vec<HistoryRow>>,
    live: &[HistoryRow],
    queue_id: Option<i64>,
) -> (Vec<HistoryRow>, HistorySource) {
    match stored {
        Some(rows) if !rows.is_empty() => (rows, HistorySource::Stored),
        _ => {
            let queues = queue_id.as_ref().map(filter_queues);
            let chosen = |row: &&HistoryRow| {
                queues.is_none_or(|queues| {
                    row.queue_id
                        .get()
                        .is_some_and(|queue| queues.contains(&queue))
                })
            };
            (
                live.iter()
                    .filter(chosen)
                    .take(HISTORY_LIMIT as usize)
                    .cloned()
                    .collect(),
                HistorySource::Live,
            )
        }
    }
}

/// The text under the filter bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum HistoryNote {
    /// Nothing to say; also what an empty list leaves.
    #[default]
    Cleared,
    /// The numbers come from the local store: how many games.
    Stored(usize),
    /// The numbers come from the client's live window only.
    Live,
    Disconnected,
    Unavailable,
    SyncedNew(i64),
    UpToDate,
    SyncFailed(String),
    BackfillPartial(String),
    BackfillDone(i64),
    BackfillFailed(String),
}

impl HistoryNote {
    /// The note after a list was filled: the source of the numbers matters,
    /// "12 games, 41% win rate" reads differently when only the client's
    /// window stands behind it.
    pub fn after_fill(shown: usize, source: HistorySource) -> Self {
        match (shown, source) {
            (0, _) => Self::Cleared,
            (shown, HistorySource::Stored) => Self::Stored(shown),
            (_, HistorySource::Live) => Self::Live,
        }
    }

    pub fn text(&self, t: &dyn Fn(&str) -> String) -> String {
        let count =
            |key: &str, n: String| crate::profile_overview::replace_tokens(&t(key), &[("n", n)]);
        match self {
            Self::Cleared => String::new(),
            Self::Stored(n) => count("history.stored", n.to_string()),
            Self::Live => t("history.live"),
            Self::Disconnected => t("history.disconnected"),
            Self::Unavailable => t("history.unavailable"),
            Self::SyncedNew(n) => count("history.syncedN", n.to_string()),
            Self::UpToDate => t("history.upToDate"),
            Self::SyncFailed(error) => format!("{}: {error}", t("history.failed")),
            Self::BackfillPartial(error) => {
                format!("{}: {error}", t("history.riotBackfillPartial"))
            }
            Self::BackfillDone(n) => count("history.riotBackfillDone", n.to_string()),
            Self::BackfillFailed(error) => {
                format!("{}: {error}", t("history.riotBackfillFailed"))
            }
        }
    }
}

/// What a finished run tells: the note, and whether the list reloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutcome {
    pub note: HistoryNote,
    pub reload: bool,
}

/// The stopped-run error of an answer: the written error text, while an
/// absent, `null` or empty one reads as a finished run.
fn answer_error(answer: &SyncAnswer) -> Option<String> {
    answer
        .error
        .value()
        .filter(|error| !error.is_empty())
        .cloned()
}

/// `runSync`: the answer of `sync_match_history`. A failure of the sync keeps
/// the list as it is; a success reloads it.
pub fn sync_outcome(answer: Result<SyncAnswer, String>) -> RunOutcome {
    match answer {
        Err(error) => RunOutcome {
            note: HistoryNote::SyncFailed(error),
            reload: false,
        },
        Ok(answer) => match answer_error(&answer) {
            Some(error) => RunOutcome {
                note: if error == "disconnected" {
                    HistoryNote::Disconnected
                } else {
                    HistoryNote::Unavailable
                },
                reload: false,
            },
            None => RunOutcome {
                note: match answer.synced.get().unwrap_or(0) {
                    n if n > 0 => HistoryNote::SyncedNew(n),
                    _ => HistoryNote::UpToDate,
                },
                reload: true,
            },
        },
    }
}

/// `runRiotBackfill`: the answer of `riot_backfill`. The progress stays even
/// when the run stopped on an error (the upsert is idempotent), so the list
/// reloads whenever the command answered.
pub fn backfill_outcome(answer: Result<SyncAnswer, String>) -> RunOutcome {
    match answer {
        Err(error) => RunOutcome {
            note: HistoryNote::BackfillFailed(error),
            reload: false,
        },
        Ok(answer) => RunOutcome {
            note: match answer_error(&answer) {
                Some(error) => HistoryNote::BackfillPartial(error),
                None => match answer.synced.get().unwrap_or(0) {
                    n if n > 0 => HistoryNote::BackfillDone(n),
                    _ => HistoryNote::UpToDate,
                },
            },
            reload: true,
        },
    }
}

/// The answers of `sync_match_history` (`synced`, `total`, `detailBackfilled`)
/// and `riot_backfill` (`synced`, `total`, `stoppedAt`, and `error` when a run
/// stopped early): the bar reads how many games were added and why a run
/// stopped. A command that cannot run at all answers with an error instead.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncAnswer {
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub synced: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub total: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub detail_backfilled: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub stopped_at: Field<i64>,
    #[serde(default, skip_serializing_if = "Field::is_missing")]
    pub error: Field<String>,
}

/// The stored region (`recRegion_v1`), `GLOBAL` while none is chosen.
pub fn stored_region(region: Option<&str>) -> &str {
    region
        .filter(|region| !region.is_empty())
        .unwrap_or("GLOBAL")
}

/// The region the backfill asks for, when the backfill is offered: a Riot
/// key is set and the region is a Riot one (`GLOBAL` is not a Riot concept).
/// Only the presence of the key matters here; it never leaves the device
/// except towards the Riot API, from the backend.
pub fn backfill_region(key: Option<&str>, region: Option<&str>) -> Option<String> {
    let region = stored_region(region);
    let has_key = key.is_some_and(|key| !crate::profile_overview::js_trim(key).is_empty());
    (has_key && region != "GLOBAL").then(|| region.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(game_id: i64, queue_id: Option<i64>) -> HistoryRow {
        HistoryRow {
            game_id: Some(game_id).into(),
            queue_id: queue_id.into(),
            ..HistoryRow::default()
        }
    }

    #[test]
    fn the_arena_choice_keeps_every_arena_queue_of_the_live_window() {
        let live = [
            row(1, Some(1700)),
            row(2, Some(1710)),
            row(3, Some(420)),
            row(4, Some(1740)),
            row(5, None),
        ];
        let shown = |queue_id| {
            select_history(None, &live, queue_id)
                .0
                .iter()
                .map(|row| row.game_id.get())
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(Some(1700)), [Some(1), Some(2), Some(4)]);
        // Every other choice still reads its own queue alone.
        assert_eq!(shown(Some(420)), [Some(3)]);
    }
}
