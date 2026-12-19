//! Expected build window: when the player completed the same full item in
//! their own earlier games of the same context.
//!
//! Pure derivation, no I/O and no clock. The app reads at most
//! [`HISTORY_ROWS`] stored games once per confirmed game context, keeps the
//! ones that match the running game exactly ([`candidates`]) and asks for the
//! item timelines of the [`TIMELINE_SAMPLE`] most recent of them. Only these
//! earlier purchases feed the window (D-04): no gold-based ETA, no averages of
//! other players. Below [`MIN_GAMES`] valid games there is no window at all.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::context::{canonical_role, mode as context_mode};
use crate::items::{ItemContext, ItemDb};
use crate::overlay::situational_buy::confirmed_complete;
use crate::patch::PatchFamily;
use crate::patch_impact::family_of_game_version;
use crate::profile_history::data::{HistoryRow, Timeline};

/// Stored games read per context: the same bounded window the profile reads.
pub const HISTORY_ROWS: u32 = 100;
/// Timelines requested per context: one request per game, newest first.
pub const TIMELINE_SAMPLE: usize = 10;
/// Valid earlier games needed before a window is shown.
pub const MIN_GAMES: usize = 5;

/// The confirmed context a window belongs to. Every field must match a past
/// game exactly; a change of any of them is a new context with new requests.
/// The game itself is no part of the key: a new game drops the window in
/// [`super::performance::ProgressState`] before a new key is formed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowKey {
    /// The bound account (PUUID) every history row must belong to.
    pub account: String,
    pub champion_id: i64,
    pub queue_id: i64,
    /// Canonical Rift role (`TOP`, `JUNGLE`, `MID`, `ADC`, `SUPPORT`).
    pub role: &'static str,
    pub patch: PatchFamily,
}

/// One issued history read. `ticket` ties the answers to the request: a
/// changed or ended context invalidates it, so a late answer is dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowRequest {
    pub ticket: u64,
    pub key: WindowKey,
    /// The running game, never part of its own window.
    pub game_id: Option<i64>,
    /// Live observation timestamp minus the game clock, in milliseconds.
    pub started_at_ms: f64,
}

/// One earlier game whose timeline is worth asking for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub game_id: i64,
    pub participant_id: i64,
}

/// One purchase or sale by the player in an earlier game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemEvent {
    pub at_sec: f64,
    pub item_id: i64,
    pub sale: bool,
}

/// The interquartile range of the earlier purchase times of one item at one
/// full-item ordinal.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildWindow {
    pub item_id: i64,
    pub item_name: String,
    /// 1 for the first completed item, 2 for the second, ...
    pub ordinal: usize,
    pub q1_sec: f64,
    pub q3_sec: f64,
    /// Earlier games the window is built from.
    pub games: usize,
}

/// Where an observed acquisition lies relative to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowVerdict {
    Earlier,
    Within,
    Later,
}

/// What the line says about the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowStatus {
    /// Not bought yet: only the window next to the game clock.
    Pending { now_sec: f64 },
    /// Ownership was first seen between `from_sec` and `to_sec`; the verdict
    /// exists only when that whole interval lies on one side or inside.
    Observed {
        from_sec: f64,
        to_sec: f64,
        verdict: Option<WindowVerdict>,
    },
}

/// The earlier games that match the running context, newest first, at most
/// [`TIMELINE_SAMPLE`].
///
/// The history command picks the account it reads by itself (the latest
/// synced one), so every row's PUUID is checked against the bound account.
/// The running game and anything that started after it are excluded; a row
/// without a usable patch is unknown and never guessed into the family.
pub fn candidates(rows: &[HistoryRow], request: &WindowRequest) -> Vec<Candidate> {
    let key = &request.key;
    let mut seen = BTreeSet::new();
    let mut kept: Vec<(f64, Candidate)> = rows
        .iter()
        .take(HISTORY_ROWS as usize)
        .filter_map(|row| {
            if row.puuid.as_deref() != Some(key.account.as_str()) {
                return None;
            }
            let game_id = row.game_id.get().filter(|id| *id > 0)?;
            if Some(game_id) == request.game_id {
                return None;
            }
            let created = row
                .created_at
                .get()
                .filter(|t| *t > 0.0 && *t < request.started_at_ms)?;
            let participant_id = row.participant_id.get().filter(|id| *id > 0)?;
            let queue = row.queue_id.get();
            let same = row.champion_id.get() == Some(key.champion_id)
                && queue == Some(key.queue_id)
                && context_mode(queue, row.game_mode.as_deref().unwrap_or("")) == "RIFT"
                && row.position.as_deref().and_then(canonical_role) == Some(key.role)
                && row.game_version.as_deref().and_then(family_of_game_version) == Some(key.patch);
            same.then_some((
                created,
                Candidate {
                    game_id,
                    participant_id,
                },
            ))
        })
        .filter(|(_, candidate)| seen.insert(candidate.game_id))
        .collect();
    kept.sort_by(|a, b| b.0.total_cmp(&a.0));
    kept.into_iter()
        .take(TIMELINE_SAMPLE)
        .map(|(_, candidate)| candidate)
        .collect()
}

/// The backend already removes undone buys and sales. Preserve both kinds
/// in time order so an earlier sale affects the next purchase's ordinal.
pub fn item_events(timeline: &Timeline, participant_id: i64) -> Vec<ItemEvent> {
    let Some(items) = timeline
        .participants
        .value()
        .and_then(|participants| participants.get(&participant_id.to_string()))
        .and_then(|participant| participant.items.value())
    else {
        return Vec::new();
    };
    let mut out: Vec<ItemEvent> = items
        .iter()
        .filter_map(|event| {
            let sale = match event["kind"].as_str()? {
                "buy" => false,
                "sell" => true,
                _ => return None,
            };
            let t = event["t"].as_f64().filter(|t| t.is_finite() && *t > 0.0)?;
            let item_id = event["itemId"].as_i64().filter(|id| *id > 0)?;
            Some(ItemEvent {
                at_sec: t / 1000.0,
                item_id,
                sale,
            })
        })
        .collect();
    out.sort_by(|a, b| a.at_sec.total_cmp(&b.at_sec));
    out
}

/// Match the live inventory at purchase time, not the final inventory.
/// A sale can reopen an ordinal; only the earliest matching buy counts per game.
pub fn purchase_time(
    events: &[ItemEvent],
    db: &ItemDb,
    rules: &ItemContext,
    ordinal: usize,
    item_id: i64,
) -> Option<f64> {
    let mut held = 0usize;
    for event in events {
        if !confirmed_complete(db, rules, event.item_id) {
            continue;
        }
        if event.sale {
            held = held.saturating_sub(1);
        } else {
            held += 1;
            if held == ordinal && event.item_id == item_id {
                return Some(event.at_sec);
            }
        }
    }
    None
}

/// Q1 and Q3 with linear interpolation between order statistics (position
/// `p · (n − 1)`), so the bounds are always between two real purchase times.
pub fn quartiles(samples: &[f64]) -> Option<(f64, f64)> {
    let mut sorted: Vec<f64> = samples.iter().copied().filter(|t| t.is_finite()).collect();
    sample_bounds(&mut sorted)
}

fn sample_bounds(sorted: &mut [f64]) -> Option<(f64, f64)> {
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    let at = |p: f64| {
        let pos = p * (sorted.len() - 1) as f64;
        let low = pos.floor() as usize;
        let high = pos.ceil() as usize;
        sorted[low] + (sorted[high] - sorted[low]) * (pos - low as f64)
    };
    Some((at(0.25), at(0.75)))
}

/// The window of one target over the earlier games' purchases; `None` below
/// [`MIN_GAMES`] valid games.
pub fn window<'a>(
    games: impl IntoIterator<Item = &'a [ItemEvent]>,
    db: &ItemDb,
    rules: &ItemContext,
    ordinal: usize,
    item_id: i64,
) -> Option<BuildWindow> {
    let mut samples: Vec<f64> = games
        .into_iter()
        .filter_map(|events| purchase_time(events, db, rules, ordinal, item_id))
        .filter(|t| t.is_finite())
        .collect();
    if samples.len() < MIN_GAMES {
        return None;
    }
    let (q1_sec, q3_sec) = sample_bounds(&mut samples)?;
    Some(BuildWindow {
        item_id,
        item_name: db.item(item_id)?.name.clone(),
        ordinal,
        q1_sec,
        q3_sec,
        games: samples.len(),
    })
}

/// Classifies an observed acquisition interval. Only an interval that lies
/// entirely before, inside or after the window gets a verdict.
pub fn classify(window: &BuildWindow, from_sec: f64, to_sec: f64) -> Option<WindowVerdict> {
    if to_sec < window.q1_sec {
        Some(WindowVerdict::Earlier)
    } else if from_sec > window.q3_sec {
        Some(WindowVerdict::Later)
    } else if from_sec >= window.q1_sec && to_sec <= window.q3_sec {
        Some(WindowVerdict::Within)
    } else {
        None
    }
}

/// The completed items of a live inventory (`[{id, count}]`); `None` when the
/// inventory is unknown.
pub(crate) fn completed_count(
    items: Option<&Value>,
    db: &ItemDb,
    rules: &ItemContext,
) -> Option<usize> {
    let rows = items?.as_array()?;
    let mut count = 0usize;
    for row in rows {
        let id = row["id"].as_i64()?;
        let n = usize::try_from(row["count"].as_i64().unwrap_or(1)).ok()?;
        if confirmed_complete(db, rules, id) {
            count = count.saturating_add(n);
        }
    }
    Some(count)
}

/// Whether a target is a completed item under the same rule the ordinal uses.
pub(crate) fn is_completed(db: &ItemDb, rules: &ItemContext, id: i64) -> bool {
    confirmed_complete(db, rules, id)
}
