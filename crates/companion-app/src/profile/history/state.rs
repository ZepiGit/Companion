//! The state and the load chains of the match history: which list the
//! history shows and where it came from, the note under the filter bar, the
//! detail panels of the open rows and the session caches of the details and
//! timelines. The port of the history block of ui/main.js (`historyState`,
//! `historySeq`, `fillHistory`, `matchDetailCache`, `timelineCache`) and of
//! `loadMatchDetail` of ui/profile-view.js.
//!
//! Dioxus-free: the chains run over a [`ProfileHost`] and the [`Backend`]
//! seam, so a scripted backend drives them in the tests. Every chain carries
//! a sequence number; an answer whose chain was overtaken — `Ok` and `Err`
//! alike — is dropped without touching the state.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use companion_core::profile_history::cache::InsertionCache;
use companion_core::profile_history::data::{HistoryRow, MatchDetail, Timeline, V5Timeline};
use companion_core::profile_history::source::{
    select_history, HistoryNote, HistorySource, HISTORY_LIMIT,
};
use companion_core::sequence::LoadSequence;
use companion_ipc::backend::Backend;
use companion_ipc::{CommandName, GameIdArgs, GetMatchHistoryArgs};
use serde_json::Value;

use crate::profile::state::{ProfileHost, ProfileView};

/// What `.history-body` holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum HistoryBody {
    /// The host was just built: the body stays empty until the store
    /// answered, like `renderHistory` before `fillHistory` resolves.
    #[default]
    Pending,
    /// No match anywhere: the empty-state card.
    Empty,
    /// The shown selection and where it came from.
    Matches {
        rows: Vec<HistoryRow>,
        source: HistorySource,
    },
}

/// One detail panel of the current list.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelLoad {
    Loading,
    Ready(Rc<MatchDetail>),
    /// Neither the client nor the local store has the match.
    Unavailable,
    /// The request failed; the raw text goes into the diagnostic disclosure.
    Failed(String),
}

/// A cached timeline: still on its way, or the answer (`None` for "not
/// available", which stays cached).
#[derive(Clone, Debug, PartialEq)]
pub enum Slot<T> {
    Loading,
    Ready(Option<T>),
}

/// What a timeline panel that just mounted must do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineBegin {
    /// The game is cached or another panel already fetches it.
    Wait,
    Fetch,
}

/// What a timeline panel shows.
#[derive(Clone, Debug, PartialEq)]
pub enum TimelineView<T> {
    Loading,
    /// The answer; `None` when the game has no timeline.
    Ready(Option<T>),
    /// The request failed: the panel is removed.
    Failed,
}

/// Which button runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncKind {
    /// `sync_match_history`.
    Lcu,
    /// `riot_backfill`.
    Riot,
}

/// The run that holds the button (`historyState.syncing`): its kind and the
/// host whose button shows it busy — a rebuilt bar has fresh buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncRun {
    pub kind: SyncKind,
    pub mount: u64,
}

/// The whole state of the history. Its queue choice and its busy flag live as
/// long as the window, like the module state of the old UI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryState {
    /// `historySeq`: only the newest fill may render.
    seq: LoadSequence,
    /// One number per built history host: a rebuild (the overview opens,
    /// the `match-history` event) starts a new one and detaches the old.
    mount: LoadSequence,
    mounted: bool,
    /// `historyState.queueId`.
    pub queue_id: Option<i64>,
    pub run: Option<SyncRun>,
    /// The client window the host was built with (`liveMatches`).
    live: Vec<HistoryRow>,
    pub body: HistoryBody,
    pub note: HistoryNote,
    /// Counts every list that replaced the body: the rows of a new list are
    /// new elements, with their detail panels closed.
    pub generation: u64,
    /// The open detail panels of the current list, by game id.
    pub panels: BTreeMap<i64, PanelLoad>,
    /// `matchDetailCache`: the session's details, fifty at most.
    details: InsertionCache<i64, Rc<MatchDetail>>,
    /// `timelineCache` and `timelineV5Cache`.
    timelines: InsertionCache<i64, Slot<Rc<Timeline>>>,
    timelines_v5: InsertionCache<i64, Slot<Rc<V5Timeline>>>,
    /// Games whose timeline request failed: their panel is gone, and the
    /// next panel asks again.
    failed_timelines: BTreeSet<i64>,
}

impl HistoryState {
    /// `renderHistory`: a new host for the client window `live`. Its body is
    /// empty and its note blank until the first fill.
    pub fn begin_host(&mut self, live: Vec<HistoryRow>) -> u64 {
        let mount = self.mount.begin();
        self.mounted = true;
        self.live = live;
        self.body = HistoryBody::Pending;
        self.note = HistoryNote::Cleared;
        self.panels.clear();
        self.generation += 1;
        mount
    }

    /// The host of `mount` left the page (a sub-tab or another profile took
    /// its place); a newer host stays.
    pub fn end_host(&mut self, mount: u64) {
        if self.mount.is_current(mount) {
            self.mounted = false;
        }
    }

    /// The games whose details the session keeps, oldest first.
    pub fn cached_detail_ids(&self) -> Vec<i64> {
        self.details.keys()
    }

    /// The games whose skill timelines the session keeps, oldest first.
    pub fn cached_timeline_ids(&self) -> Vec<i64> {
        self.timelines.keys()
    }

    /// The games whose Riot timelines the session keeps, oldest first.
    pub fn cached_timeline_v5_ids(&self) -> Vec<i64> {
        self.timelines_v5.keys()
    }

    /// The newest host is on the page.
    pub fn is_mounted(&self) -> bool {
        self.mounted
    }

    fn is_host(&self, mount: u64) -> bool {
        self.mounted && self.mount.is_current(mount)
    }

    /// `setHistoryNote`: the note element of the page, if there is one.
    pub fn set_note(&mut self, note: HistoryNote) {
        if self.mounted {
            self.note = note;
        }
    }

    /// Whether the button of `kind` on the host `mount` shows busy.
    pub fn busy(&self, kind: SyncKind, mount: u64) -> bool {
        self.run == Some(SyncRun { kind, mount })
    }

    /// Takes the run flag; `false` while another run holds it.
    pub fn begin_run(&mut self, kind: SyncKind, mount: u64) -> bool {
        if self.run.is_some() {
            return false;
        }
        self.run = Some(SyncRun { kind, mount });
        true
    }

    pub fn end_run(&mut self) {
        self.run = None;
    }

    /// The answer of a fill: the list the history shows. Dropped when a newer
    /// fill started or the host left the page.
    pub(super) fn apply_fill(&mut self, seq: u64, mount: u64, stored: Option<Vec<HistoryRow>>) {
        if !self.seq.is_current(seq) || !self.is_host(mount) {
            return;
        }
        let (rows, source) = select_history(stored, &self.live, self.queue_id);
        self.note = HistoryNote::after_fill(rows.len(), source);
        self.body = if rows.is_empty() {
            HistoryBody::Empty
        } else {
            HistoryBody::Matches { rows, source }
        };
        self.panels.clear();
        self.generation += 1;
    }

    /// The first open of a row: the cached detail shows at once, else the
    /// panel loads. `true` when a request must start.
    pub fn open_panel(&mut self, game_id: i64) -> bool {
        if let Some(detail) = self.details.get(&game_id) {
            self.panels
                .insert(game_id, PanelLoad::Ready(detail.clone()));
            return false;
        }
        self.panels.insert(game_id, PanelLoad::Loading);
        true
    }

    /// The end of a detail request. The cache takes the detail even when the
    /// panel is gone (the next open hits it); the panel changes only while it
    /// is still part of the list.
    pub(super) fn finish_detail(
        &mut self,
        game_id: i64,
        outcome: Result<Option<MatchDetail>, String>,
    ) {
        let panel = match outcome {
            Ok(Some(detail)) => {
                let detail = Rc::new(detail);
                self.details.insert(game_id, detail.clone());
                PanelLoad::Ready(detail)
            }
            Ok(None) => PanelLoad::Unavailable,
            Err(error) => PanelLoad::Failed(error),
        };
        if let Some(open) = self.panels.get_mut(&game_id) {
            *open = panel;
        }
    }

    /// `loadTimeline`: one request per game for every panel that asks. A new
    /// game makes room in the cache first, so a pending request holds its place.
    pub fn begin_timeline(&mut self, game_id: i64) -> TimelineBegin {
        if self.timelines.contains(&game_id) {
            return TimelineBegin::Wait;
        }
        self.failed_timelines.remove(&game_id);
        self.timelines.insert(game_id, Slot::Loading);
        TimelineBegin::Fetch
    }

    /// A failed request leaves no cache entry, so a later panel asks again;
    /// the panel that asked drops out.
    pub(super) fn finish_timeline(
        &mut self,
        game_id: i64,
        result: Result<Option<Timeline>, String>,
    ) {
        match result {
            Ok(timeline) => {
                self.timelines
                    .update(&game_id, Slot::Ready(timeline.map(Rc::new)));
            }
            Err(_) => {
                self.timelines.remove(&game_id);
                self.failed_timelines.insert(game_id);
            }
        }
    }

    pub fn timeline(&self, game_id: i64) -> TimelineView<Rc<Timeline>> {
        if self.failed_timelines.contains(&game_id) {
            return TimelineView::Failed;
        }
        match self.timelines.get(&game_id) {
            Some(Slot::Ready(timeline)) => TimelineView::Ready(timeline.clone()),
            _ => TimelineView::Loading,
        }
    }

    /// `loadTimelineV5`: like [`Self::begin_timeline`] for the Riot timeline.
    pub fn begin_timeline_v5(&mut self, game_id: i64) -> TimelineBegin {
        if self.timelines_v5.contains(&game_id) {
            return TimelineBegin::Wait;
        }
        self.timelines_v5.insert(game_id, Slot::Loading);
        TimelineBegin::Fetch
    }

    /// A failed request is cached as "not available": the Riot budget is not
    /// spent twice on a game that already failed.
    pub(super) fn finish_timeline_v5(
        &mut self,
        game_id: i64,
        result: Result<Option<V5Timeline>, String>,
    ) {
        let timeline = result.ok().flatten().map(Rc::new);
        self.timelines_v5.update(&game_id, Slot::Ready(timeline));
    }

    pub fn timeline_v5(&self, game_id: i64) -> TimelineView<Rc<V5Timeline>> {
        match self.timelines_v5.get(&game_id) {
            Some(Slot::Ready(timeline)) => TimelineView::Ready(timeline.clone()),
            _ => TimelineView::Loading,
        }
    }
}

/// The `match-history` event: the backend synced on its own (the client
/// connected, a game ended). New matches update the visible list — on the own
/// profile only, because a foreign profile the user is reading must not jump.
/// Returns the host the list was rebuilt for; the caller fills it.
pub fn on_match_history(host: &impl ProfileHost) -> Option<u64> {
    if host.with_state(|state| state.view != ProfileView::Own) {
        return None;
    }
    let live = host.with_state(|state| {
        state
            .own_data
            .as_ref()
            .map(|own| HistoryRow::from_values(own.match_values()))
            .unwrap_or_default()
    });
    host.with_history(|history| history.is_mounted().then(|| history.begin_host(live)))
}

/// `fillHistory`: reads the store, then shows it — or the client window when
/// the store has nothing. The newest fill wins; the host must still be on the
/// page when the answer arrives.
pub async fn fill_history(host: &impl ProfileHost, backend: &impl Backend, mount: u64) {
    let (seq, queue_id) = host.with_history(|history| (history.seq.begin(), history.queue_id));
    let args = serde_json::to_value(GetMatchHistoryArgs {
        limit: HISTORY_LIMIT,
        offset: 0,
        queue_id: queue_id.and_then(|id| u32::try_from(id).ok()),
    })
    .expect("args serialize");
    let stored = match backend.invoke(CommandName::GetMatchHistory, args).await {
        Ok(Value::Array(rows)) => Some(HistoryRow::from_values(&rows)),
        // Not a hard error: a failed or malformed answer is no answer, and
        // the live list carries the view.
        _ => None,
    };
    host.with_history(|history| history.apply_fill(seq, mount, stored));
}

/// A detail answer: `null` means the match is not available.
fn read_detail(value: Value) -> Option<MatchDetail> {
    if value.is_null() {
        return None;
    }
    Some(serde_json::from_value(value).unwrap_or_default())
}

/// `loadMatchDetail`: the client first, then the local mirror — since the
/// schema grew runes, observed runes stay available offline. A failure of the
/// client request is an error; a failure of the mirror reads as nothing.
pub async fn load_detail(host: &impl ProfileHost, backend: &impl Backend, game_id: i64) {
    let args = serde_json::to_value(GameIdArgs { game_id }).expect("args serialize");
    let outcome = match backend
        .invoke(CommandName::GetMatchDetail, args.clone())
        .await
    {
        Err(error) => Err(error),
        Ok(value) => match read_detail(value) {
            Some(detail) => Ok(Some(detail)),
            None => Ok(backend
                .invoke(CommandName::GetMatchDetails, args)
                .await
                .ok()
                .and_then(read_detail)),
        },
    };
    host.with_history(|history| history.finish_detail(game_id, outcome));
}

/// A timeline answer: `null` and an unreadable body both mean there is none.
fn read_timeline(value: Value) -> Option<Timeline> {
    serde_json::from_value(value).ok()
}

fn read_timeline_v5(value: Value) -> Option<V5Timeline> {
    serde_json::from_value(value).ok()
}

/// The skill timeline of a game, asked once for every panel of the session.
pub async fn ensure_timeline(host: &impl ProfileHost, backend: &impl Backend, game_id: i64) {
    if host.with_history(|history| history.begin_timeline(game_id)) == TimelineBegin::Wait {
        return;
    }
    let args = serde_json::to_value(GameIdArgs { game_id }).expect("args serialize");
    let result = backend
        .invoke(CommandName::GetMatchTimeline, args)
        .await
        .map(read_timeline);
    host.with_history(|history| history.finish_timeline(game_id, result));
}

/// The Riot timeline of a game (the gold curve): one request per game, and a
/// missing key or a failure leave the panel out instead of showing a fake.
pub async fn ensure_timeline_v5(host: &impl ProfileHost, backend: &impl Backend, game_id: i64) {
    if host.with_history(|history| history.begin_timeline_v5(game_id)) == TimelineBegin::Wait {
        return;
    }
    let args = serde_json::to_value(GameIdArgs { game_id }).expect("args serialize");
    let result = backend
        .invoke(CommandName::GetMatchV5Timeline, args)
        .await
        .map(read_timeline_v5);
    host.with_history(|history| history.finish_timeline_v5(game_id, result));
}
