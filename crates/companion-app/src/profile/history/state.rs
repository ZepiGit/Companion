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

use std::collections::BTreeMap;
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

/// One detail panel of the current list: what it shows and the request that
/// fills it. A response applies only to the panel whose request it answers.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelSlot {
    pub request: u64,
    pub load: PanelLoad,
}

/// What a detail panel shows.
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
enum Slot<T> {
    Loading,
    Ready(Option<T>),
}

/// What a timeline panel that just mounted must do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineBegin {
    /// The game is cached or another panel already fetches it.
    Wait,
    /// Nobody has asked: the request with this number is the panel's to make.
    Fetch(u64),
}

/// What a timeline panel shows. The panel owns this result: the bounded reuse
/// cache of the session may evict the game, the panel on the page keeps what
/// it was given.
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
/// build of the bar whose button shows it busy — a rebuilt bar has fresh
/// buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncRun {
    pub kind: SyncKind,
    pub build: u64,
}

/// The whole state of the history. Its queue choice and its busy flag live as
/// long as the window, like the module state of the old UI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryState {
    /// `historySeq`: only the newest fill may render.
    seq: LoadSequence,
    /// One number per history component on the page: the overview opening
    /// starts one, its leaving ends it.
    host: LoadSequence,
    /// One number per build of the bar and the body (`renderHistory`): the
    /// overview opening and the `match-history` event both rebuild them, and a
    /// chain started for an older build is detached.
    build: LoadSequence,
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
    pub panels: BTreeMap<i64, PanelSlot>,
    /// Numbers the requests of the detail panels.
    panel_requests: u64,
    /// `matchDetailCache`: the session's details, fifty at most.
    details: InsertionCache<i64, Rc<MatchDetail>>,
    /// `timelineCache` and `timelineV5Cache`: what the session reuses, one
    /// request per game, fifty at most. A request in flight holds its place.
    timelines: TimelineBook<Timeline>,
    timelines_v5: TimelineBook<V5Timeline>,
    /// Numbers the timeline requests of both kinds.
    timeline_requests: u64,
}

/// A reuse-cache entry of a timeline: the request that fetches the game and
/// what it holds. Only that request may replace or remove it.
#[derive(Clone, Debug, PartialEq)]
struct Cached<T> {
    request: u64,
    slot: Slot<Rc<T>>,
}

/// What the panel of a game shows and the request it waits on. The panel owns
/// this result: evicting the game from the reuse cache does not empty it, a
/// request whose cache entry was evicted still delivers to it, and an answer of
/// another request never does.
#[derive(Clone, Debug, PartialEq)]
struct Shown<T> {
    request: u64,
    view: TimelineView<Rc<T>>,
}

/// How a timeline request ended.
enum Finished<T> {
    /// The answer; `None` when the game has no timeline.
    Answer(Option<Rc<T>>),
    /// The request failed.
    Failed,
}

/// The reuse cache and the panels of one kind of timeline.
#[derive(Clone, Debug, PartialEq)]
struct TimelineBook<T> {
    cache: InsertionCache<i64, Cached<T>>,
    shown: BTreeMap<i64, Shown<T>>,
}

impl<T> Default for TimelineBook<T> {
    fn default() -> Self {
        Self {
            cache: InsertionCache::default(),
            shown: BTreeMap::new(),
        }
    }
}

impl<T> TimelineBook<T> {
    /// A panel mounted: it shows what the session already has, else waits.
    /// `Fetch` when no request for the game is cached or in flight; a new game
    /// makes room in the cache first, so a pending request holds its place.
    fn begin(&mut self, game_id: i64, requests: &mut u64) -> TimelineBegin {
        let mut fetching = false;
        let (request, view) = match self.cache.get(&game_id) {
            Some(Cached {
                request,
                slot: Slot::Ready(timeline),
            }) => (*request, TimelineView::Ready(timeline.clone())),
            Some(Cached {
                request,
                slot: Slot::Loading,
            }) => (*request, TimelineView::Loading),
            None => {
                *requests += 1;
                let request = *requests;
                self.cache.insert(
                    game_id,
                    Cached {
                        request,
                        slot: Slot::Loading,
                    },
                );
                fetching = true;
                (request, TimelineView::Loading)
            }
        };
        self.shown.insert(game_id, Shown { request, view });
        if fetching {
            TimelineBegin::Fetch(request)
        } else {
            TimelineBegin::Wait
        }
    }

    /// The end of `request`: the reuse cache keeps the answer — unless it was
    /// evicted meanwhile or a newer request owns the entry now — and the panel
    /// that waits on this request gets it either way.
    fn finish(&mut self, game_id: i64, request: u64, outcome: Finished<T>) {
        let owns_entry = self
            .cache
            .get(&game_id)
            .is_some_and(|cached| cached.request == request);
        let view = match outcome {
            Finished::Answer(timeline) => {
                if owns_entry {
                    self.cache.update(
                        &game_id,
                        Cached {
                            request,
                            slot: Slot::Ready(timeline.clone()),
                        },
                    );
                }
                TimelineView::Ready(timeline)
            }
            Finished::Failed => {
                if owns_entry {
                    self.cache.remove(&game_id);
                }
                TimelineView::Failed
            }
        };
        if let Some(waiting) = self.shown.get_mut(&game_id) {
            if waiting.request == request {
                waiting.view = view;
            }
        }
    }

    fn view(&self, game_id: i64) -> TimelineView<Rc<T>> {
        self.shown
            .get(&game_id)
            .map_or(TimelineView::Loading, |shown| shown.view.clone())
    }
}

impl HistoryState {
    /// The overview opened: a new history component for the client window
    /// `live`. Returns its host number, which its leaving hands back to
    /// [`Self::end_host`].
    pub fn begin_host(&mut self, live: Vec<HistoryRow>) -> u64 {
        let host = self.host.begin();
        self.mounted = true;
        self.rebuild(live);
        host
    }

    /// `renderHistory`: builds the bar and the body anew over the client
    /// window `live` — empty body, blank note, closed panels — and returns the
    /// build every chain started from them carries.
    pub fn rebuild(&mut self, live: Vec<HistoryRow>) -> u64 {
        let build = self.build.begin();
        self.live = live;
        self.body = HistoryBody::Pending;
        self.note = HistoryNote::Cleared;
        self.close_panels();
        self.generation += 1;
        build
    }

    /// The panels of the list are gone, and so is what they showed.
    fn close_panels(&mut self) {
        self.panels.clear();
        self.timelines.shown.clear();
        self.timelines_v5.shown.clear();
    }

    /// The component of `host` left the page (a sub-tab or another profile
    /// took its place); a newer component stays.
    pub fn end_host(&mut self, host: u64) {
        if self.host.is_current(host) {
            self.mounted = false;
        }
    }

    /// The build of the bar and the body on the page: what a click on a button
    /// of the bar belongs to.
    pub fn current_build(&self) -> u64 {
        self.build.current()
    }

    /// The queue choice of the filter: the build the new list is read for.
    pub fn change_queue(&mut self, queue_id: Option<i64>) -> u64 {
        self.queue_id = queue_id;
        self.build.current()
    }

    /// The games whose details the session keeps, oldest first.
    #[cfg(test)]
    pub fn cached_detail_ids(&self) -> Vec<i64> {
        self.details.keys()
    }

    /// The games whose skill timelines the session keeps, oldest first.
    #[cfg(test)]
    pub fn cached_timeline_ids(&self) -> Vec<i64> {
        self.timelines.cache.keys()
    }

    /// The games whose Riot timelines the session keeps, oldest first.
    #[cfg(test)]
    pub fn cached_timeline_v5_ids(&self) -> Vec<i64> {
        self.timelines_v5.cache.keys()
    }

    /// The newest host is on the page.
    pub(crate) fn is_mounted(&self) -> bool {
        self.mounted
    }

    fn is_build(&self, build: u64) -> bool {
        self.mounted && self.build.is_current(build)
    }

    /// `setHistoryNote`: the note element of the page, if there is one.
    pub fn set_note(&mut self, note: HistoryNote) {
        if self.mounted {
            self.note = note;
        }
    }

    /// Whether the button of `kind` on the bar of `build` shows busy.
    pub fn busy(&self, kind: SyncKind, build: u64) -> bool {
        self.run == Some(SyncRun { kind, build })
    }

    /// Takes the run flag; `false` while another run holds it.
    pub fn begin_run(&mut self, kind: SyncKind, build: u64) -> bool {
        if self.run.is_some() {
            return false;
        }
        self.run = Some(SyncRun { kind, build });
        true
    }

    pub fn end_run(&mut self) {
        self.run = None;
    }

    /// The answer of a fill: the list the history shows. Dropped when a newer
    /// fill started, the bar was rebuilt or the history left the page.
    pub(super) fn apply_fill(&mut self, seq: u64, build: u64, stored: Option<Vec<HistoryRow>>) {
        if !self.seq.is_current(seq) || !self.is_build(build) {
            return;
        }
        let (rows, source) = select_history(stored, &self.live, self.queue_id);
        self.note = HistoryNote::after_fill(rows.len(), source);
        self.body = if rows.is_empty() {
            HistoryBody::Empty
        } else {
            HistoryBody::Matches { rows, source }
        };
        self.close_panels();
        self.generation += 1;
    }

    /// The first open of a row: the cached detail shows at once, else the
    /// panel loads. Returns the request number when one must start.
    pub fn open_panel(&mut self, game_id: i64) -> Option<u64> {
        if let Some(detail) = self.details.get(&game_id) {
            let load = PanelLoad::Ready(detail.clone());
            self.panels.insert(game_id, PanelSlot { request: 0, load });
            return None;
        }
        self.panel_requests += 1;
        let request = self.panel_requests;
        self.panels.insert(
            game_id,
            PanelSlot {
                request,
                load: PanelLoad::Loading,
            },
        );
        Some(request)
    }

    /// The end of a detail request. The cache takes a detail even when its
    /// panel is gone (the next open hits it); the panel changes only if it is
    /// the one that asked and is still part of the list — a panel built later
    /// for the same game has a request of its own.
    pub(super) fn finish_detail(
        &mut self,
        game_id: i64,
        request: u64,
        outcome: Result<Option<MatchDetail>, String>,
    ) {
        let load = match outcome {
            Ok(Some(detail)) => {
                let detail = Rc::new(detail);
                self.details.insert(game_id, detail.clone());
                PanelLoad::Ready(detail)
            }
            Ok(None) => PanelLoad::Unavailable,
            Err(error) => PanelLoad::Failed(error),
        };
        if let Some(open) = self.panels.get_mut(&game_id) {
            if open.request == request {
                open.load = load;
            }
        }
    }

    /// A skill panel mounted (`loadTimeline`).
    pub fn begin_timeline(&mut self, game_id: i64) -> TimelineBegin {
        self.timelines.begin(game_id, &mut self.timeline_requests)
    }

    /// The end of a timeline request. A failed request leaves no cache entry,
    /// so a later panel asks again.
    pub(super) fn finish_timeline(
        &mut self,
        game_id: i64,
        request: u64,
        result: Result<Option<Timeline>, String>,
    ) {
        let outcome = match result {
            Ok(timeline) => Finished::Answer(timeline.map(Rc::new)),
            Err(_) => Finished::Failed,
        };
        self.timelines.finish(game_id, request, outcome);
    }

    pub fn timeline(&self, game_id: i64) -> TimelineView<Rc<Timeline>> {
        self.timelines.view(game_id)
    }

    /// `loadTimelineV5`: like [`Self::begin_timeline`] for the Riot timeline.
    pub fn begin_timeline_v5(&mut self, game_id: i64) -> TimelineBegin {
        self.timelines_v5
            .begin(game_id, &mut self.timeline_requests)
    }

    /// A failed request is cached as "not available": the Riot budget is not
    /// spent twice on a game that already failed.
    pub(super) fn finish_timeline_v5(
        &mut self,
        game_id: i64,
        request: u64,
        result: Result<Option<V5Timeline>, String>,
    ) {
        let timeline = result.ok().flatten().map(Rc::new);
        self.timelines_v5
            .finish(game_id, request, Finished::Answer(timeline));
    }

    pub fn timeline_v5(&self, game_id: i64) -> TimelineView<Rc<V5Timeline>> {
        self.timelines_v5.view(game_id)
    }
}

/// The `match-history` event: the backend synced on its own (the client
/// connected, a game ended). New matches update the visible list — on the own
/// profile only, because a foreign profile the user is reading must not jump.
/// Returns the build the list was rebuilt for; the caller fills it.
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
    host.with_history(|history| history.is_mounted().then(|| history.rebuild(live)))
}

/// `fillHistory`: reads the store, then shows it — or the client window when
/// the store has nothing. The newest fill wins; the host must still be on the
/// page when the answer arrives.
pub async fn fill_history(host: &impl ProfileHost, backend: &impl Backend, build: u64) {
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
    host.with_history(|history| history.apply_fill(seq, build, stored));
}

/// A detail answer: `null` means the match is not available, and an answer
/// that does not parse is no detail either — the mirror gets its turn and
/// no empty default is cached as if it were the match.
fn read_detail(value: Value) -> Option<MatchDetail> {
    if value.is_null() {
        return None;
    }
    serde_json::from_value(value).ok()
}

/// `loadMatchDetail`: the client first, then the local mirror — since the
/// schema grew runes, observed runes stay available offline. A failure of the
/// client request is an error; a failure of the mirror reads as nothing.
pub async fn load_detail(
    host: &impl ProfileHost,
    backend: &impl Backend,
    game_id: i64,
    request: u64,
) {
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
    host.with_history(|history| history.finish_detail(game_id, request, outcome));
}

/// A timeline answer: `null` and an unreadable body both mean there is none.
fn read_timeline(value: Value) -> Option<Timeline> {
    serde_json::from_value(value).ok()
}

/// The same for the Riot timeline.
fn read_timeline_v5(value: Value) -> Option<V5Timeline> {
    serde_json::from_value(value).ok()
}

/// The skill timeline of a game, asked once for every panel of the session.
pub async fn ensure_timeline(host: &impl ProfileHost, backend: &impl Backend, game_id: i64) {
    let TimelineBegin::Fetch(request) =
        host.with_history(|history| history.begin_timeline(game_id))
    else {
        return;
    };
    let args = serde_json::to_value(GameIdArgs { game_id }).expect("args serialize");
    let result = backend
        .invoke(CommandName::GetMatchTimeline, args)
        .await
        .map(read_timeline);
    host.with_history(|history| history.finish_timeline(game_id, request, result));
}

/// The Riot timeline of a game (the gold curve): one request per game, and a
/// missing key or a failure leave the panel out instead of showing a fake.
pub async fn ensure_timeline_v5(host: &impl ProfileHost, backend: &impl Backend, game_id: i64) {
    let TimelineBegin::Fetch(request) =
        host.with_history(|history| history.begin_timeline_v5(game_id))
    else {
        return;
    };
    let args = serde_json::to_value(GameIdArgs { game_id }).expect("args serialize");
    let result = backend
        .invoke(CommandName::GetMatchV5Timeline, args)
        .await
        .map(read_timeline_v5);
    host.with_history(|history| history.finish_timeline_v5(game_id, request, result));
}

#[cfg(test)]
mod tests {
    use super::read_detail;

    #[test]
    fn an_unparsable_detail_answer_is_no_detail_not_an_empty_one() {
        // A non-object answer cannot be a detail: `load_detail` must fall
        // through to the mirror instead of caching an empty default.
        assert_eq!(read_detail(serde_json::json!(42)), None);
        assert_eq!(read_detail(serde_json::json!("x")), None);
        assert_eq!(read_detail(serde_json::Value::Null), None);
        assert!(read_detail(serde_json::json!({})).is_some());
    }
}
