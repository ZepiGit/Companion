//! The profile tab: identity header, the current and past season ranks with
//! the LP history, the recurring teammates, the account switcher with its
//! search, and the match history with its performance chart, recap and
//! expandable details ([`history`]) — the overview of ui/profile-view.js —
//! and the two other sub-tabs: the champion pool ([`pool`]) and the collection
//! ([`collection`]) with its splash lightbox ([`lightbox`]).
//!
//! The decisions are `companion_core::profile_overview` and
//! `companion_core::profile_history`; the load chains with
//! their sequence guards are [`state`]; the components in the sibling
//! modules paint the result. Everything that reads the clock or the
//! storage goes through [`LiveHost`], so the chains run headless in the tests.

pub mod accounts;
pub mod collection;
pub mod collection_state;
pub mod history;
pub mod identity;
pub mod lightbox;
pub mod local_time;
pub mod lp_chart;
pub mod pool;
pub mod ranks;
pub mod recap;
pub mod search;
pub mod state;
mod store;
pub mod teammates;
#[cfg(target_arch = "wasm32")]
mod web_hooks;

#[cfg(test)]
mod chain_tests;
#[cfg(test)]
mod collection_ssr_tests;
#[cfg(test)]
mod collection_tests;
#[cfg(test)]
mod late_assets_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod ssr_tests;
#[cfg(test)]
mod test_support;

use std::cell::Cell;
use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::champs_model::NameRanks;
use companion_core::i18n::Lang;
use companion_core::profile::fmt_compact;
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_overview::sidebar::{match_rows, teammate_window_label, window_label};
use companion_core::shell::{roving_next, RovingKey, TabId};
use companion_ipc::SummonerPayload;
use dioxus::dioxus_core::spawn_forever;
use dioxus::prelude::*;

use crate::builds::Shared;
use crate::data::StoreAccess;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::accounts::{BackRow, CacheNotice, Favorites, Welcome};
use crate::profile::collection::CollectionTab;
use crate::profile::collection_state::{CollectionState, WardImages};
use crate::profile::history::state::HistoryState;
use crate::profile::history::{HistorySection, MatchesSection};
use crate::profile::identity::Hero;
use crate::profile::lightbox::OpenLightbox;
use crate::profile::pool::PoolSubtab;
use crate::profile::ranks::RankCard;
use crate::profile::recap::{champion_name, MostPlayedCard};
use crate::profile::state::{
    load_details, load_own, on_language_change, on_lcu_disconnected, on_summoner, open_foreign,
    submit_search, Aggregates, Body, Displayed, ProfileHost, ProfileState, ProfileView,
    SearchOutcome, Shown, Subtab,
};
use crate::profile::teammates::TeammatesCard;
use crate::remount::Remount;
use crate::state::{AppBackend, AppState};
use crate::state_card::StateCard;

/// The asset catalog the tab keeps up to date: the champion names and icons and
/// the Data Dragon patch of the profile icons — the window's shared catalog, so
/// a component takes a clone of its `Rc` instead of copying the catalog.
/// Components do not read it while they render — they take
/// [`use_snapshot_assets`].
pub(crate) type AssetsMemo = Memo<Shared<Assets>>;

/// The catalog as it was when the calling component was built. The old UI
/// builds the source of an image once per render (`profileIconImage`,
/// `imgEl`); a CDN or catalog answer that arrives later only updates
/// `LolData`, and the next normal render picks it up — it never rebuilds what
/// is on the page (the comment at ui/profile-view.js:397-400 and
/// `loadProfileMeta`). A component that read the live memo instead would move
/// the source of every image it renders when the catalog changes: restarting
/// an image that is already retrying or on its fallback, and adding rune and
/// spell blocks to rows built without them. A genuinely new identity (another
/// icon id, another account) starts a new render, which takes a new snapshot.
pub(crate) fn use_snapshot_assets() -> Rc<Assets> {
    let live = use_context::<AssetsMemo>();
    use_hook(move || fresh_assets(live))
}

/// The champion catalog as it is now: the sources of what the next render
/// builds. `peek`: the caller must not subscribe to the catalog.
pub(crate) fn fresh_assets(live: AssetsMemo) -> Rc<Assets> {
    Rc::clone(&live.peek().0)
}

/// The primary and fallback source of a profile icon: the Data Dragon URL
/// of the known patch, then the local CDragon copy. No icon id, no source.
pub(crate) fn profile_icon_pair(
    assets: &Assets,
    icon_id: Option<i64>,
) -> (Option<String>, Option<String>) {
    match icon_id {
        Some(id) => (
            assets.profile_icon_url(id),
            assets.profile_icon_fallback_url(id),
        ),
        None => (None, None),
    }
}

/// The win-rate cell's class: the base class alone for an unknown record,
/// the base and the direction (`wr-up`/`wr-down`) otherwise.
pub(crate) fn wr_class_with(base: &str, direction: &str) -> String {
    if direction.is_empty() {
        base.to_owned()
    } else {
        format!("{base} {direction}")
    }
}

/// The profile tab's handle on the app state: the tab state, the activation
/// counter and the backend the chains talk to.
#[derive(Clone)]
pub(crate) struct ProfileHandle {
    pub state: Signal<ProfileState>,
    /// The match history of the overview: its list, note and caches. A
    /// signal of its own, so a history answer never re-renders the tab.
    pub history: Signal<HistoryState>,
    /// The collection sub-tab: its open page and the session cache of its
    /// answers.
    pub collection: Signal<CollectionState>,
    /// The ward emblems that arrived as data URIs; a signal of its own, so an
    /// emblem arriving re-renders its card and not the page.
    pub wards: Signal<WardImages>,
    /// The open splash lightbox, mounted by the shell above every tab.
    pub lightbox: Signal<Option<OpenLightbox>>,
    /// The name order of the WebView's own collation, for the collection's
    /// sorted names (see `champs::name_order`).
    pub name_ranks: Signal<NameRanks>,
    /// Bumped by every switch to the profile tab; the panel reloads the own
    /// profile on it (unless a foreign one is open).
    pub activation: Signal<u64>,
    deferred: Signal<Option<Shown>>,
    search_query: Signal<String>,
    backend: Rc<AppBackend>,
}

impl ProfileHandle {
    pub(crate) fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            state: Signal::new(ProfileState::default()),
            history: Signal::new(HistoryState::default()),
            collection: Signal::new(CollectionState::default()),
            wards: Signal::new(WardImages::default()),
            lightbox: Signal::new(None),
            name_ranks: Signal::new(NameRanks::default()),
            activation: Signal::new(0),
            deferred: Signal::new(None),
            search_query: Signal::new(String::new()),
            backend,
        }
    }

    /// `switchTab("profile")`: the tab was opened.
    pub(crate) fn note_activation(&self) {
        let mut activation = self.activation;
        let next = *activation.peek() + 1;
        activation.set(next);
    }

    /// The summoner icon and name of the rail profile entry.
    pub(crate) fn chip(&self) -> Option<state::ProfileChip> {
        self.state.read().chip.clone()
    }
}

/// `Date.now()` in epoch milliseconds, on the wall clock the builds tab
/// already reads.
pub(crate) fn now_ms() -> i64 {
    crate::builds::wall_clock_ms() as i64
}

/// The shell's implementation of the chains' host: the tab state lives in a
/// signal, the storage is the window's mirror.
#[derive(Clone)]
pub(crate) struct LiveHost {
    app: AppState,
}

pub(crate) fn host_of(app: &AppState) -> LiveHost {
    LiveHost { app: app.clone() }
}

impl ProfileHost for LiveHost {
    fn profile_visible(&self) -> bool {
        *self.app.active_tab.peek() == TabId::Profile
    }

    fn with_state<R>(&self, apply: impl FnOnce(&mut ProfileState) -> R) -> R {
        let mut signal = self.app.profile.state;
        let mut guard = signal.write();
        apply(&mut guard)
    }

    fn with_history<R>(&self, apply: impl FnOnce(&mut HistoryState) -> R) -> R {
        let mut signal = self.app.profile.history;
        let mut guard = signal.write();
        apply(&mut guard)
    }

    fn with_collection<R>(&self, apply: impl FnOnce(&mut CollectionState) -> R) -> R {
        let mut signal = self.app.profile.collection;
        let mut guard = signal.write();
        apply(&mut guard)
    }

    fn with_wards<R>(&self, apply: impl FnOnce(&mut WardImages) -> R) -> R {
        let mut signal = self.app.profile.wards;
        let mut guard = signal.write();
        apply(&mut guard)
    }

    fn live_assets(&self) -> Rc<Assets> {
        self.app.data.static_data.assets()
    }

    fn with_store<R>(&self, apply: impl FnOnce(&mut StoreAccess<'_>) -> R) -> R {
        self.app.with_store(apply)
    }

    fn now_ms(&self) -> i64 {
        now_ms()
    }

    fn start_details(&self, shown: Shown) {
        if !self.profile_visible() {
            if shown.foreign {
                let mut deferred = self.app.profile.deferred;
                deferred.set(Some(shown));
            }
            return;
        }
        let host = self.clone();
        // The chains outlive the components that start them: a profile
        // render replaces the body, which drops the scope of the click
        // handler and would cancel its tasks mid-flight.
        spawn_forever(async move {
            if host.profile_visible() && host.app.profile.state.peek().is_current(&shown) {
                load_details(&host, host.app.profile.backend.as_ref(), shown).await;
            } else if shown.foreign && host.app.profile.state.peek().is_current(&shown) {
                let mut deferred = host.app.profile.deferred;
                deferred.set(Some(shown));
            }
        });
    }

    fn show_profile_tab(&self) {
        self.app.switch_tab(TabId::Profile);
    }
}

/// Starts the own-profile load (`loadOwnProfile`) as a task.
pub(crate) fn spawn_load_own(app: &AppState) {
    let host = host_of(app);
    spawn_forever(async move {
        if host.profile_visible() {
            load_own(&host, host.app.profile.backend.as_ref()).await;
        }
    });
}

/// Starts opening a foreign profile (`openForeignProfile`) as a task.
pub(crate) fn spawn_open_foreign(app: &AppState, puuid: String) {
    let host = host_of(app);
    spawn_forever(async move {
        open_foreign(&host, host.app.profile.backend.as_ref(), &puuid).await;
    });
}

/// One submitted search as a task of its own (an opened profile replaces the
/// search row, which must not cancel the chain that opens it); `done` gets
/// the outcome and runs only while the caller may still show it.
pub(crate) fn spawn_search(
    app: &AppState,
    query: String,
    done: impl FnOnce(SearchOutcome) + 'static,
) {
    let host = host_of(app);
    spawn_forever(async move {
        let outcome = submit_search(&host, host.app.profile.backend.as_ref(), &query).await;
        done(outcome);
    });
}

/// The `summoner` event.
pub(crate) fn handle_summoner(app: &AppState, payload: &SummonerPayload) {
    if on_summoner(&host_of(app), payload) && *app.active_tab.peek() == TabId::Profile {
        spawn_load_own(app);
    }
}

/// `status` of the client went away.
pub(crate) fn handle_disconnect(app: &AppState) {
    on_lcu_disconnected(&host_of(app));
}

/// `#tab-profile`'s content: `section.profile-panel` around `#profile-body`.
#[component]
pub(crate) fn ProfilePanel() -> Element {
    let state = use_context::<AppState>();
    let visible = crate::data::tab_visible(&state);

    // Every switch to the tab reloads the own profile; a foreign profile
    // (from a search) stays until the back row or the rail entry is used.
    use_effect({
        let state = state.clone();
        move || {
            if *state.profile.activation.read() == 0 || *state.active_tab.peek() != TabId::Profile {
                return;
            }
            // peek: the effect subscribes to the activation counter only.
            let mut deferred = state.profile.deferred;
            let pending = deferred.write().take();
            if state.profile.state.peek().view == ProfileView::Foreign {
                if let Some(shown) =
                    pending.filter(|shown| state.profile.state.peek().is_current(shown))
                {
                    host_of(&state).start_details(shown);
                }
                return;
            }
            spawn_load_own(&state);
        }
    });

    #[cfg(target_arch = "wasm32")]
    web_hooks::use_web_hooks(&state);

    // A language change replaces the whole profile (`onI18nApply` calls
    // `renderProfile`): a new render, the overview sub-tab, the detail chains
    // started again. The language is the validated one (`I18N.getLang()`), so a
    // code the window does not know changes nothing. The first run only records
    // the language the window starts with.
    let shown_language = use_hook(|| Rc::new(Cell::new(None::<Lang>)));
    use_effect({
        let (state, shown_language) = (state.clone(), shown_language.clone());
        move || {
            if !crate::data::tab_visible(&state) {
                return;
            }
            let lang = state.lang();
            let previous = shown_language.replace(Some(lang));
            if previous.is_some_and(|previous| previous != lang) {
                on_language_change(&host_of(&state));
            }
        }
    });

    if !visible {
        return rsx! {};
    }
    rsx! { ProfileBody {} }
}

#[component]
fn ProfileBody() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let assets: AssetsMemo = use_memo({
        let catalogs = state.data.static_data.clone();
        move || Shared(catalogs.read_assets())
    });
    use_context_provider(|| assets);
    local_time::provide_local_zone();

    // Only the fields the panel draws: cloning the whole tab state would
    // copy the own profile and the chip along, although the body below
    // never reads them.
    let (body, displayed, subtab, aggregates, render_seq, subview_epoch) = {
        let profile = state.profile.state.read();
        (
            profile.body.clone(),
            profile.displayed.clone(),
            profile.subtab,
            profile.aggregates.clone(),
            profile.render_seq.current(),
            profile.subview_epoch,
        )
    };
    rsx! {
        section { class: "card profile-panel",
            div { id: "profile-body",
                match body {
                    Body::Empty => rsx! {},
                    Body::Skeleton => rsx! {
                        div { class: "profile-state",
                            StateCard {
                                kind: "loading".to_owned(),
                                title_key: "profile.state.loading".to_owned(),
                                body_key: Some("profile.state.loadingBody".to_owned()),
                                lang,
                            }
                        }
                    },
                    Body::Welcome => rsx! { Welcome { lang } },
                    Body::Note(key) => rsx! { div { class: "profile-note", {i18n_ctx::tr(lang, key).as_ref()} } },
                    Body::Profile => match displayed {
                        // A new render of the profile starts a fresh component
                        // (`renderProfile` clears the body).
                        Some(displayed) => rsx! {
                            Remount { epoch: render_seq,
                                ProfileContent {
                                    displayed,
                                    subtab,
                                    aggregates,
                                    subview_epoch,
                                    lang,
                                }
                            }
                        },
                        None => rsx! {},
                    },
                }
            }
        }
    }
}

/// One rendered profile: the notice and back row, the hero, then the foreign
/// column or the own sub-tabs. A new render starts a fresh component
/// ([`Remount`]), like `renderProfile` rebuilds its DOM.
#[component]
fn ProfileContent(
    displayed: Displayed,
    subtab: Subtab,
    aggregates: Aggregates,
    subview_epoch: u64,
    lang: Lang,
) -> Element {
    rsx! {
        if displayed.cached {
            CacheNotice { cached_at: displayed.data.cached_at, lang }
        }
        if displayed.foreign {
            BackRow { lang }
        }
        Hero { data: displayed.data.clone(), lang }
        if displayed.foreign {
            ForeignColumn { displayed: displayed.clone(), lang }
        } else {
            SubTabs { active: subtab, lang }
            Favorites { lang }
            div { class: "profile-subview",
                match subtab {
                    // Each render of the sub-view builds the active one anew
                    // (`renderSubview()`).
                    Subtab::Overview => rsx! {
                        Remount { epoch: subview_epoch,
                            Overview { displayed: displayed.clone(), aggregates: aggregates.clone(), lang }
                        }
                    },
                    Subtab::Pool => rsx! {
                        Remount { epoch: subview_epoch,
                            PoolSubtab { displayed: displayed.clone(), aggregates: aggregates.clone(), lang }
                        }
                    },
                    Subtab::Collection => rsx! {
                        Remount { epoch: subview_epoch,
                            CollectionTab { puuid: displayed.data.puuid.clone(), lang }
                        }
                    },
                }
            }
        }
    }
}

/// `.profile-subtabs`: overview, champion pool and collection as a tablist
/// with roving focus.
#[component]
fn SubTabs(active: Subtab, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let count = Subtab::ALL.len();
    rsx! {
        div {
            class: "profile-subtabs",
            role: "tablist",
            aria_label: t("profile.tabs.label"),
            for (index, tab) in Subtab::ALL.into_iter().enumerate() {
                button {
                    key: "{tab.id()}",
                    id: "profile-subtab-btn-{tab.id()}",
                    class: if tab == active { "profile-subtab active" } else { "profile-subtab" },
                    "type": "button",
                    "data-i18n": "{tab.key()}",
                    role: "tab",
                    aria_selected: if tab == active { "true" } else { "false" },
                    tabindex: if tab == active { "0" } else { "-1" },
                    onclick: {
                        let state = state.clone();
                        move |_| set_subtab(&state, tab)
                    },
                    onkeydown: {
                        let state = state.clone();
                        move |event| {
                            let key = match event.key() {
                                dioxus::html::Key::ArrowRight => RovingKey::ArrowRight,
                                dioxus::html::Key::ArrowLeft => RovingKey::ArrowLeft,
                                dioxus::html::Key::Home => RovingKey::Home,
                                dioxus::html::Key::End => RovingKey::End,
                                _ => return,
                            };
                            event.prevent_default();
                            let Some(next) = roving_next(key, index, count) else {
                                return;
                            };
                            let target = Subtab::ALL[next];
                            set_subtab(&state, target);
                            spawn(async move {
                                let _ = dioxus::document::eval(&format!(
                                    "document.getElementById('profile-subtab-btn-{}')?.focus();",
                                    target.id()
                                ))
                                .await;
                            });
                        }
                    },
                    {t(tab.key())}
                }
            }
        }
    }
}

/// The client's match window both columns draw from: at most the last 100
/// matches of the profile payload.
const MATCH_WINDOW: usize = 100;

fn set_subtab(app: &AppState, tab: Subtab) {
    let mut signal = app.profile.state;
    signal.write().select_subtab(tab);
}

/// The own overview: ranks with their LP history, most played and teammates
/// in the sidebar; the history column on the right.
#[component]
fn Overview(displayed: Displayed, aggregates: Aggregates, lang: Lang) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let data = displayed.data;
    let ranked = data.ranked.clone().unwrap_or_default();
    let (solo_history, flex_history) = match &aggregates {
        Aggregates::Loaded { history, .. } => {
            (Some(history.solo.clone()), Some(history.flex.clone()))
        }
        Aggregates::Loading => (None, None),
    };
    let window = window_label(displayed.cached, data.match_values().len(), &t);
    // Parsed once per render: a click on a queue tab of the card filters the
    // typed rows instead of reading the window again.
    let values = data.match_values();
    let live_matches = match_rows(&values[..values.len().min(MATCH_WINDOW)]);
    rsx! {
        div { class: "profile-overview-grid profile-layout",
            div { class: "profile-sidebar",
                div { class: "profile-ranks",
                    RankCard { label_key: "profile.solo", entry: ranked.solo.clone(), history: solo_history, lang }
                    RankCard { label_key: "profile.flex", entry: ranked.flex.clone(), history: flex_history, lang }
                }
                MostPlayedCard { rows: live_matches, window_label: window, lang }
                match aggregates {
                    Aggregates::Loading => rsx! {
                        StateCard {
                            kind: "loading".to_owned(),
                            title_key: "profile.side.playedWith".to_owned(),
                            body_key: Some("profile.side.statsLoading".to_owned()),
                            lang,
                        }
                    },
                    Aggregates::Loaded { stats, .. } => {
                        let rows = stats.as_ref().map(|stats| stats.recently_played_with.clone()).unwrap_or_default();
                        let games = stats.as_ref().and_then(|stats| stats.teammate_window).and_then(|window| window.games);
                        rsx! { TeammatesCard { rows, window_label: teammate_window_label(games, &t), lang } }
                    }
                }
            }
            div { class: "profile-main",
                HistorySection { live: HistoryRow::from_values(data.match_values()), lang }
            }
        }
    }
}

/// The one-column foreign profile: favorites, the two ranks, the mastery
/// row and the recap of the client's match window. Sidebar aggregates are
/// left out on purpose — the local SQLite only holds the own history.
#[component]
fn ForeignColumn(displayed: Displayed, lang: Lang) -> Element {
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let data = displayed.data;
    let ranked = data.ranked.clone().unwrap_or_default();
    let mastery: Vec<_> = data
        .mastery
        .as_deref()
        .unwrap_or_default()
        .iter()
        .take(5)
        .collect();
    let matches = HistoryRow::from_values(
        &data.match_values()[..data.match_values().len().min(MATCH_WINDOW)],
    );
    rsx! {
        Favorites { lang }
        div { class: "profile-ranks",
            RankCard { label_key: "profile.solo", entry: ranked.solo.clone(), lang }
            RankCard { label_key: "profile.flex", entry: ranked.flex.clone(), lang }
        }
        if !mastery.is_empty() {
            div { class: "profile-section",
                h3 { class: "profile-section-title", {t("profile.mastery")} }
                div { class: "profile-mastery",
                    for entry in mastery {
                        {
                            let champion = champion_name(&assets, entry.champion_id);
                            let icon = assets.champ_icon_url(entry.champion_id);
                            rsx! {
                                div { key: "{entry.champion_id}", class: "mastery-cell",
                                    FallbackImg { class: "mastery-icon".to_owned(), title: champion.unwrap_or_default(), primary: icon }
                                    span { class: "mastery-level", {format!("M{}", entry.level.unwrap_or(0))} }
                                    span { class: "mastery-points", {fmt_compact(entry.points.unwrap_or(0) as f64, lang.code())} }
                                }
                            }
                        }
                    }
                }
            }
        }
        // The client's window of that player: no local store, no filter bar.
        if !matches.is_empty() {
            MatchesSection { rows: matches, lang }
        }
    }
}
