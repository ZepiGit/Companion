//! The state and the load chains of the profile tab: which body the tab
//! shows (loading, welcome, note, profile), whose profile it is, and the
//! asynchronous chains that fill it — the own profile, a foreign profile, the
//! summoner search, the season ranks and the sidebar aggregates. The port of
//! the module state and `loadOwnProfile`/`openForeignProfile`/
//! `submitProfileSearch`/`renderProfile` of ui/profile-view.js and ui/main.js.
//!
//! Dioxus-free: the chains run over a [`ProfileHost`] (state, storage, clock)
//! and the [`Backend`] seam, so a scripted backend drives them in the tests.
//! Every chain carries a sequence number; an answer whose chain was overtaken
//! — `Ok` and `Err` alike — is dropped without touching the state.

use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::profile::{seed_rank_history_from_ranked, LpHistory, LpPoint};
use companion_core::profile_overview::accounts::{self, OwnAccount};
use companion_core::profile_overview::ranks::SeasonRank;
use companion_core::profile_overview::{
    js_trim, profile_display_name, valid_puuid, AccountIdentity,
};
use companion_core::sequence::LoadSequence;
use companion_ipc::backend::Backend;
use companion_ipc::{
    CommandName, GetProfileForArgs, GetProfileStatsArgs, GetRankHistoryArgs, GetSeasonRanksArgs,
    ProfilePayload, ProfileStatsPayload, SearchHit, SearchSummonerArgs, SummonerPayload,
};
use futures_util::future::{join, join3};
use serde_json::{json, Value};

use crate::data::StoreAccess;
use crate::profile::collection_state::{CollectionState, WardImages};
use crate::profile::history::state::HistoryState;

/// What the tab shows (`profileView` of ui/profile-view.js): nothing yet or
/// the welcome card, the own profile, or a searched foreign profile. Switching
/// to the tab reloads only `None` and `Own`; a foreign profile stays until
/// the back row or the rail entry is used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileView {
    #[default]
    None,
    Own,
    Foreign,
}

/// The profile sub-tabs (`PROFILE_SUBTABS`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Subtab {
    #[default]
    Overview,
    Pool,
    Collection,
}

impl Subtab {
    pub(crate) const ALL: [Subtab; 3] = [Subtab::Overview, Subtab::Pool, Subtab::Collection];

    /// The id suffix of `#profile-subtab-btn-<id>`.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Pool => "pool",
            Self::Collection => "collection",
        }
    }

    /// The translation key of the tab label.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Overview => "profile.tabs.overview",
            Self::Pool => "profile.tabs.pool",
            Self::Collection => "profile.tabs.collection",
        }
    }
}

/// The content of `#profile-body`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// Before the tab was ever opened.
    #[default]
    Empty,
    /// The loading card (`renderProfileSkeleton`).
    Skeleton,
    /// Favorites, the welcome card and the search (`renderProfileWelcome`).
    Welcome,
    /// A plain note (`renderProfileNote`); the translation key of the text.
    Note(&'static str),
    /// A rendered profile: [`ProfileState::displayed`] says which.
    Profile,
}

/// The profile on display (`displayedProfileData` and its two flags).
#[derive(Clone, Debug, PartialEq)]
pub struct Displayed {
    pub data: ProfilePayload,
    /// A searched profile: no search trigger on the name, a back row, no
    /// local aggregates.
    pub foreign: bool,
    /// A stored snapshot, never recorded as a fresh rank point: its timestamp
    /// describes the cache, not the client.
    pub cached: bool,
}

/// The sidebar aggregates of the own profile (`get_profile_stats` and the
/// rank history), loaded after the profile rendered.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Aggregates {
    #[default]
    Loading,
    Loaded {
        /// `None` when the stats were unavailable: the sidebar shows its
        /// empty state.
        stats: Option<Box<ProfileStatsPayload>>,
        history: LpHistory,
    },
}

/// The summoner icon on the rail profile entry and the tooltip name
/// (`updateProfileChip`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileChip {
    pub icon_id: Option<i64>,
    pub title: String,
}

/// One render of a profile and the numbers its detail chains carry: the
/// session of the load and the render sequence. A detail answer applies only
/// while both are still the newest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub session: u64,
    pub render_seq: u64,
    pub puuid: Option<String>,
    pub foreign: bool,
    pub cached: bool,
}

/// The whole state of the tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileState {
    /// `profileSession`: bumped on every (re)load, invalidates in-flight work.
    pub session: LoadSequence,
    /// `profileRenderSeq`: bumped on every render, invalidates old detail
    /// chains of an earlier render of the same session.
    pub render_seq: LoadSequence,
    pub view: ProfileView,
    /// The last reported own account (`summonerInfo`).
    pub summoner: Option<AccountIdentity>,
    /// The cached own profile the back row restores without refetching.
    pub own_data: Option<ProfilePayload>,
    /// Whether `own_data` is a stored snapshot (restored offline) rather than
    /// a live answer; the back row keeps the label.
    pub own_cached: bool,
    pub displayed: Option<Displayed>,
    pub body: Body,
    /// A summoner search runs; a second submit is ignored.
    pub search_busy: bool,
    pub subtab: Subtab,
    pub aggregates: Aggregates,
    /// Counts the renders of the sub-view (`renderSubview`).
    pub subview_epoch: u64,
    pub chip: Option<ProfileChip>,
}

impl ProfileState {
    /// `renderProfile`: shows a profile and opens a new render. Returns the
    /// numbers the detail chains of this render must carry.
    pub(crate) fn show_profile(
        &mut self,
        data: ProfilePayload,
        foreign: bool,
        cached: bool,
    ) -> Shown {
        self.update_chip(&data.identity());
        let puuid = data.puuid.as_deref().and_then(valid_puuid);
        self.displayed = Some(Displayed {
            data,
            foreign,
            cached,
        });
        self.body = Body::Profile;
        self.aggregates = Aggregates::Loading;
        self.subtab = Subtab::Overview;
        Shown {
            session: self.session.current(),
            render_seq: self.render_seq.begin(),
            puuid,
            foreign,
            cached,
        }
    }

    /// `renderSubview()`: the sub-view on the page is cleared and the active
    /// one is built anew, so its controls, its snapshots of the catalog and its
    /// image attempts start over. The old UI does it for a click on a sub-tab
    /// (also on the one that is active) and when the aggregates arrive.
    fn render_subview(&mut self) {
        self.subview_epoch += 1;
    }

    /// A click on a sub-tab button (`switchTo`).
    pub(crate) fn select_subtab(&mut self, tab: Subtab) {
        self.subtab = tab;
        self.render_subview();
    }

    /// The sidebar aggregates arrived, or failed (`statsLoaded = true;
    /// renderSubview()` after the `try` and the `catch` alike).
    pub(crate) fn set_aggregates(&mut self, aggregates: Aggregates) {
        self.aggregates = aggregates;
        self.render_subview();
    }

    pub(crate) fn show_skeleton(&mut self) {
        self.body = Body::Skeleton;
    }

    /// `renderProfileWelcome`: no profile, favorites and the search.
    pub(crate) fn show_welcome(&mut self) {
        self.view = ProfileView::None;
        self.displayed = None;
        self.body = Body::Welcome;
    }

    pub(crate) fn show_note(&mut self, key: &'static str) {
        self.body = Body::Note(key);
    }

    /// `updateProfileChip`.
    pub(crate) fn update_chip(&mut self, identity: &AccountIdentity) {
        self.chip = Some(ProfileChip {
            icon_id: identity.profile_icon_id,
            title: profile_display_name(
                identity.game_name.as_deref(),
                identity.tag_line.as_deref(),
            ),
        });
    }

    /// Whether the detail chains of `shown` still belong to the newest render.
    pub(super) fn is_current(&self, shown: &Shown) -> bool {
        self.session.is_current(shown.session) && self.render_seq.is_current(shown.render_seq)
    }
}

/// What the chains need from the window: the tab state, the storage mirror,
/// the clock and two effects. The shell implements it over its signals; the
/// tests over plain cells.
pub trait ProfileHost {
    fn profile_visible(&self) -> bool;
    fn with_state<R>(&self, apply: impl FnOnce(&mut ProfileState) -> R) -> R;
    /// The match history of the overview: its list, note and caches live
    /// next to the tab state, so a history answer never rebuilds the tab.
    fn with_history<R>(&self, apply: impl FnOnce(&mut HistoryState) -> R) -> R;
    /// The collection sub-tab: its open page and the session cache of its
    /// answers.
    fn with_collection<R>(&self, apply: impl FnOnce(&mut CollectionState) -> R) -> R;
    /// The ward emblems that arrived as data URIs.
    fn with_wards<R>(&self, apply: impl FnOnce(&mut WardImages) -> R) -> R;
    /// The champion catalog as it is now: what a render that starts at this
    /// moment builds its image sources from.
    fn live_assets(&self) -> Rc<Assets>;
    /// The storage mirror; writes are flushed by the host after the closure.
    fn with_store<R>(&self, apply: impl FnOnce(&mut StoreAccess<'_>) -> R) -> R;
    /// `Date.now()`.
    fn now_ms(&self) -> i64;
    /// Starts the detail chain of a fresh render (season ranks, aggregates).
    fn start_details(&self, shown: Shown);
    /// `switchTab("profile")` of `openForeignProfile`.
    fn show_profile_tab(&self);
}

fn own_identity(account: &OwnAccount) -> AccountIdentity {
    AccountIdentity {
        puuid: Some(account.puuid.clone()),
        game_name: account.game_name.clone(),
        tag_line: account.tag_line.clone(),
        profile_icon_id: account.profile_icon_id,
        level: account.level,
    }
}

/// The stored snapshot of a profile, read back; an unreadable copy reads as
/// absent.
fn cached_payload(host: &impl ProfileHost, puuid: &str) -> Option<ProfilePayload> {
    host.with_store(|store| accounts::cached_profile(&*store, puuid))
        .and_then(|value| serde_json::from_value::<ProfilePayload>(value).ok())
}

/// The season rows the account last had: the own profile in memory, else its
/// stored snapshot.
fn previous_season_ranks(host: &impl ProfileHost, puuid: Option<&str>) -> Option<Vec<Value>> {
    let puuid = puuid?;
    host.with_state(|state| {
        state
            .own_data
            .as_ref()
            .filter(|own| own.puuid.as_deref() == Some(puuid))
            .and_then(|own| own.season_ranks.clone())
    })
    .or_else(|| cached_payload(host, puuid).and_then(|cached| cached.season_ranks))
}

/// Stores a profile as the snapshot its account falls back to, stamped with
/// the host's clock.
fn cache_snapshot(host: &impl ProfileHost, data: &ProfilePayload) {
    let snapshot = serde_json::to_value(data).expect("a profile serializes");
    let now = host.now_ms();
    host.with_store(|store| {
        accounts::cache_profile(store, &snapshot, now);
    });
}

/// A profile command's answer: `null` is "client disconnected"
/// (DECISIONS D-27), an unreadable payload is a failed load.
async fn fetch_profile(
    backend: &impl Backend,
    command: CommandName,
    args: Value,
) -> Result<Option<ProfilePayload>, String> {
    let value = backend.invoke(command, args).await?;
    if value.is_null() {
        return Ok(None);
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(|error| error.to_string())
}

/// `restoreOwnProfile`: shows the own profile from memory or from its stored
/// snapshot, marked as a cached copy. `false` when the account or its
/// snapshot is unknown.
fn restore_own_profile(host: &impl ProfileHost) -> bool {
    let (summoner_puuid, memory) = host.with_state(|state| {
        (
            state
                .summoner
                .as_ref()
                .and_then(|summoner| summoner.puuid.as_deref())
                .and_then(valid_puuid),
            state.own_data.clone(),
        )
    });
    let identity = host.with_store(|store| accounts::own_account(&*store));
    let puuid = summoner_puuid.or_else(|| {
        identity
            .as_ref()
            .and_then(|account| valid_puuid(&account.puuid))
    });
    let Some(puuid) = puuid else {
        return false;
    };
    let data = match memory {
        Some(own) if own.puuid.as_deref() == Some(puuid.as_str()) => Some(own),
        _ => cached_payload(host, &puuid),
    };
    let Some(data) = data else {
        return false;
    };
    let shown = host.with_state(|state| {
        if state.summoner.is_none() {
            state.summoner = identity.as_ref().map(own_identity);
        }
        state.own_data = Some(data.clone());
        state.own_cached = true;
        state.view = ProfileView::Own;
        state.show_profile(data, false, true)
    });
    host.start_details(shown);
    true
}

/// `loadOwnProfile`: shows the stored copy at once, then replaces it with the
/// live answer. `null` (client disconnected) and a failure both fall back to
/// the copy, then to the welcome card.
pub async fn load_own(host: &impl ProfileHost, backend: &impl Backend) {
    let session = host.with_state(|state| state.session.begin());
    if !restore_own_profile(host) {
        host.with_state(ProfileState::show_skeleton);
    }
    let answer = fetch_profile(backend, CommandName::GetProfile, json!({})).await;
    if !host.with_state(|state| state.session.is_current(session)) {
        return;
    }
    let Ok(Some(mut data)) = answer else {
        if !restore_own_profile(host) {
            host.with_state(ProfileState::show_welcome);
        }
        return;
    };
    let identity = data.identity();
    host.with_store(|store| {
        accounts::remember_own_profile(store, &identity);
    });
    // A fresh answer never carries the season rows (they arrive by their own
    // request): the snapshot keeps the previous rows until an answer that
    // names a season replaces them. What is shown stays the answer as it came.
    let carried = data.season_ranks.is_none() && {
        data.season_ranks = previous_season_ranks(host, data.puuid.as_deref());
        data.season_ranks.is_some()
    };
    cache_snapshot(host, &data);
    if carried {
        data.season_ranks = None;
    }
    let shown = host.with_state(|state| {
        state.summoner = Some(identity);
        state.own_data = Some(data.clone());
        state.own_cached = false;
        state.view = ProfileView::Own;
        state.show_profile(data, false, false)
    });
    host.start_details(shown);
}

/// `openForeignProfile`: loads another player's profile into the tab. An
/// unavailable profile falls back to its stored snapshot, then to a note.
pub async fn open_foreign(host: &impl ProfileHost, backend: &impl Backend, puuid: &str) {
    let Some(puuid) = valid_puuid(puuid) else {
        return;
    };
    // The view is set first, so showing the tab does not reload the own profile.
    host.with_state(|state| state.view = ProfileView::Foreign);
    host.show_profile_tab();
    let session = host.with_state(|state| {
        state.show_skeleton();
        state.session.begin()
    });
    let args = serde_json::to_value(GetProfileForArgs {
        puuid: puuid.clone(),
    })
    .expect("args serialize");
    let answer = fetch_profile(backend, CommandName::GetProfileFor, args).await;
    if !host.with_state(|state| state.session.is_current(session)) {
        return;
    }
    if let Ok(Some(profile)) = answer {
        cache_snapshot(host, &profile);
        let shown = host.with_state(|state| state.show_profile(profile, true, false));
        host.start_details(shown);
        return;
    }
    let cached = cached_payload(host, &puuid);
    match cached {
        Some(profile) => {
            let shown = host.with_state(|state| state.show_profile(profile, true, true));
            host.start_details(shown);
        }
        None => host.with_state(|state| state.show_note("profile.search.notAvailable")),
    }
}

/// What a submitted search came to; the search row turns it into its note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchOutcome {
    /// A search already runs.
    Ignored,
    /// Nothing to search for; the input takes the focus back.
    EmptyQuery,
    /// The tab reloaded meanwhile; the late answer is dropped.
    Superseded,
    NotFound,
    /// The raw backend text, kept for the diagnostic disclosure.
    Failed(String),
    /// The hit's profile was opened.
    Opened,
}

/// `submitProfileSearch`: `search_summoner`, then `openForeignProfile`.
pub async fn submit_search(
    host: &impl ProfileHost,
    backend: &impl Backend,
    query: &str,
) -> SearchOutcome {
    if host.with_state(|state| state.search_busy) {
        return SearchOutcome::Ignored;
    }
    let query = js_trim(query);
    if query.is_empty() {
        return SearchOutcome::EmptyQuery;
    }
    let session = host.with_state(|state| {
        state.search_busy = true;
        state.session.current()
    });
    let args = serde_json::to_value(SearchSummonerArgs {
        query: query.to_owned(),
    })
    .expect("args serialize");
    let answer = backend.invoke(CommandName::SearchSummoner, args).await;
    // The search does not start a session, it only watches the running one
    // (`session !== profileSession`), so a tab that never loaded (session 0)
    // is still the same session afterwards.
    let outcome =
        if !host.profile_visible() || host.with_state(|state| state.session.current()) != session {
            SearchOutcome::Superseded
        } else {
            match answer {
                Err(error) => SearchOutcome::Failed(error),
                Ok(value) => match serde_json::from_value::<Option<SearchHit>>(value) {
                    Ok(Some(hit)) if !hit.puuid.is_empty() => {
                        open_foreign(host, backend, &hit.puuid).await;
                        SearchOutcome::Opened
                    }
                    _ => SearchOutcome::NotFound,
                },
            }
        };
    host.with_state(|state| state.search_busy = false);
    outcome
}

/// The back row: the own profile again, from memory. An offline snapshot
/// stays marked as one (the old UI dropped the mark and so renewed the
/// snapshot's timestamp on the next season response).
pub fn go_back_to_own(host: &impl ProfileHost) {
    let shown = host.with_state(|state| {
        let own = state.own_data.clone()?;
        state.view = ProfileView::Own;
        let cached = state.own_cached;
        Some(state.show_profile(own, false, cached))
    });
    if let Some(shown) = shown {
        host.start_details(shown);
    }
}

/// The `summoner` event: the client reported an account. Returns whether the
/// own profile must reload (another account while the own view is open).
pub fn on_summoner(host: &impl ProfileHost, payload: &SummonerPayload) -> bool {
    // The client reports its account once per connection: the collection
    // answers of before came from a closed or an earlier client.
    host.with_collection(CollectionState::client_connected);
    if valid_puuid(&payload.puuid).is_none() {
        return false;
    }
    let identity = payload.identity();
    let reload = host.with_state(|state| {
        let changed = state
            .summoner
            .as_ref()
            .and_then(|known| known.puuid.as_deref())
            != Some(payload.puuid.as_str());
        if changed {
            state.session.begin();
            state.own_data = None;
        }
        state.summoner = Some(identity.clone());
        changed && state.view == ProfileView::Own
    });
    // The connect is a local account detection the user triggers: the account
    // shows in the recents list even if the profile fetch fails later.
    let now = host.now_ms();
    host.with_store(|store| {
        accounts::remember_own_profile(store, &identity);
        accounts::remember_profile_account(store, &identity, None, now);
    });
    // A later own-account tick must not overwrite a foreign profile.
    host.with_state(|state| {
        if state.view != ProfileView::Foreign {
            state.update_chip(&identity);
        }
    });
    reload
}

/// A language change: `onI18nApply` calls `renderProfile(displayedProfileData,
/// displayedProfileForeign)`, which replaces the whole profile — new render, the
/// overview sub-tab, the detail chains started again. Nothing on display, nothing
/// to render. (The old call passes no cache flag, so a stored copy would lose its
/// notice; the port keeps the mark, as the back row does.)
pub fn on_language_change(host: &impl ProfileHost) {
    let shown = host.with_state(|state| {
        if state.view == ProfileView::None || state.body != Body::Profile {
            return None;
        }
        let displayed = state.displayed.clone()?;
        Some(state.show_profile(displayed.data, displayed.foreign, displayed.cached))
    });
    if let Some(shown) = shown {
        host.start_details(shown);
    }
}

/// `resetProfileTab`: the client disconnected. Pending requests are
/// invalidated, never the confirmed local identity.
pub fn on_lcu_disconnected(host: &impl ProfileHost) {
    let foreign = host.with_state(|state| {
        state.session.begin();
        match (state.view, &state.displayed) {
            (ProfileView::Foreign, Some(displayed)) => Some(displayed.data.clone()),
            _ => None,
        }
    });
    if let Some(data) = foreign {
        let shown = host.with_state(|state| state.show_profile(data, true, true));
        host.start_details(shown);
        return;
    }
    if restore_own_profile(host) {
        return;
    }
    let identity = host.with_store(|store| accounts::own_account(&*store));
    host.with_state(|state| {
        if let Some(account) = &identity {
            state.summoner = Some(own_identity(account));
        }
        state.show_welcome();
    });
}

/// The click on the rail profile entry while a foreign profile is open: back
/// to the own profile. The reload itself follows from the tab activation, so
/// the click causes exactly one `get_profile`.
pub fn on_rail_click(host: &impl ProfileHost) {
    host.with_state(|state| {
        if state.view != ProfileView::Foreign {
            return;
        }
        state.view = ProfileView::None;
        let identity = state
            .summoner
            .clone()
            .or_else(|| state.own_data.as_ref().map(ProfilePayload::identity));
        if let Some(identity) = identity {
            state.update_chip(&identity);
        }
    });
}

/// The detail chains of one render: the season ranks of every profile and,
/// for the own profile, the sidebar aggregates. Both run at the same time.
pub async fn load_details(host: &impl ProfileHost, backend: &impl Backend, shown: Shown) {
    let seasons = load_season_ranks(host, backend, &shown);
    if shown.foreign {
        // Sidebar aggregates are left out on purpose: the local SQLite only
        // holds the own history.
        seasons.await;
        return;
    }
    join(seasons, load_aggregates(host, backend, &shown)).await;
}

/// All season results (LCU current and previous year, local history,
/// archive). A response replaces the shown ones only when it has real season
/// rows; the snapshot is renewed with them unless the render itself is a
/// snapshot.
async fn load_season_ranks(host: &impl ProfileHost, backend: &impl Backend, shown: &Shown) {
    let args = serde_json::to_value(GetSeasonRanksArgs {
        puuid: shown.puuid.clone(),
    })
    .expect("args serialize");
    let answer = backend.invoke(CommandName::GetSeasonRanks, args).await;
    if !host.with_state(|state| state.is_current(shown)) {
        return;
    }
    let Ok(answer) = answer else {
        return;
    };
    // Parse the answer as it is: cloning the rows first only to read them
    // back a second time below would copy every season value for nothing.
    if !SeasonRank::parse_rows(&answer)
        .iter()
        .any(SeasonRank::names_a_season)
    {
        return;
    }
    let Value::Array(rows) = answer else {
        return;
    };
    let snapshot = host.with_state(|state| {
        let own_puuid = state.own_data.as_ref().and_then(|own| own.puuid.clone());
        let displayed = state.displayed.as_mut()?;
        displayed.data.season_ranks = Some(rows.clone());
        let is_own = !displayed.foreign && own_puuid == displayed.data.puuid;
        let snapshot = (!displayed.cached)
            .then(|| serde_json::to_value(&displayed.data).expect("a profile serializes"));
        if is_own {
            if let Some(own_data) = state.own_data.as_mut() {
                own_data.season_ranks = Some(rows);
            }
        }
        snapshot
    });
    if let Some(snapshot) = snapshot {
        let now = host.now_ms();
        host.with_store(|store| accounts::cache_profile(store, &snapshot, now));
    }
}

fn points(value: Value) -> Vec<LpPoint> {
    match value {
        Value::Array(rows) => rows
            .into_iter()
            .filter_map(|row| serde_json::from_value(row).ok())
            .collect(),
        _ => Vec::new(),
    }
}

/// `get_profile_stats` and the two rank histories in parallel, up to 100
/// games. Aggregates are a convenience: the profile stays fully usable
/// without them, and the history is seeded from the current rank either way.
async fn load_aggregates(host: &impl ProfileHost, backend: &impl Backend, shown: &Shown) {
    let puuid = shown.puuid.clone();
    let stats_args = serde_json::to_value(GetProfileStatsArgs {
        puuid: puuid.clone(),
        limit: 100,
    })
    .expect("args serialize");
    let history_args = |queue: &str| {
        puuid.as_ref().map(|puuid| {
            serde_json::to_value(GetRankHistoryArgs {
                puuid: puuid.clone(),
                queue: queue.to_owned(),
                limit: 200,
            })
            .expect("args serialize")
        })
    };
    let (solo_args, flex_args) = (history_args("solo"), history_args("flex"));
    let invoke_history = |args: Option<Value>| async {
        match args {
            Some(args) => backend.invoke(CommandName::GetRankHistory, args).await,
            None => Ok(json!([])),
        }
    };
    let (stats, solo, flex) = join3(
        backend.invoke(CommandName::GetProfileStats, stats_args),
        invoke_history(solo_args),
        invoke_history(flex_args),
    )
    .await;
    let now = host.now_ms();
    host.with_state(|state| {
        if !state.is_current(shown) {
            return;
        }
        let ranked = state
            .displayed
            .as_ref()
            .and_then(|displayed| displayed.data.ranked.as_ref())
            .map_or(Value::Null, |ranked| {
                serde_json::to_value(ranked).expect("ranks serialize")
            });
        let aggregates = match (stats, solo, flex) {
            (Ok(stats), Ok(solo), Ok(flex)) => {
                let series = LpHistory {
                    solo: points(solo),
                    flex: points(flex),
                };
                Aggregates::Loaded {
                    stats: serde_json::from_value(stats).ok().map(Box::new),
                    history: seed_rank_history_from_ranked(Some(&series), &ranked, now / 1000),
                }
            }
            _ => Aggregates::Loaded {
                stats: None,
                history: seed_rank_history_from_ranked(None, &ranked, now / 1000),
            },
        };
        state.set_aggregates(aggregates);
    });
}
