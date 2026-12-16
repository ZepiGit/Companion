//! The champion overview and shared picker: search with rank and position
//! choice, the quick pick, the tier lists and the Mayhem augment hub, with the
//! detail drawer of the hub. The decisions (filtering, windows, load states)
//! live in `companion_core::champs_model`; the components here render them and
//! the load chains below carry one sequence number each, so only the newest
//! answer renders — a stale `Ok` and a stale `Err` are both dropped.

pub mod detail;
pub mod escape;
pub mod mayhem_hub;
pub mod name_order;
pub mod picker;
pub mod quick_pick;
#[cfg(test)]
pub(crate) mod test_support;
pub mod tier_lists;
pub mod trends;

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::champs_model::{
    deep_dive_key, dive_toggle, rec_region, rec_tier, AugmentEntry, ChampRef, ChampSel, DiveToggle,
    MayhemHub, MetaStart, NameRanks, TierListState, TierQueue, TierRequest, TierRole,
    TierSelection,
};
use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::{Mode, TabId};
use companion_ipc::backend::Backend;
use companion_ipc::{
    CommandName, MayhemChampionAugmentsPayload, MayhemTiersPayload, TierListPayload,
};
use dioxus::prelude::*;
use serde_json::json;

use crate::builds::Shared;
use crate::data::static_data::StaticDataState;
use crate::state::{AppBackend, AppState};
use companion_core::i18n::Lang;
use quick_pick::ProfileState;

/// The state cell a load chain mutates: the signal in production, a `RefCell`
/// in the tests. The borrow lasts only inside `with_state`, never across an
/// await, so overlapping chains cannot clash.
pub trait StateCell<S> {
    fn with_state<R>(&self, apply: impl FnOnce(&mut S) -> R) -> R;
}

impl<S: 'static> StateCell<S> for Signal<S> {
    fn with_state<R>(&self, apply: impl FnOnce(&mut S) -> R) -> R {
        // Signals are Copy handles: the write goes through a `mut` copy.
        let mut signal = *self;
        let mut guard = signal.write();
        apply(&mut guard)
    }
}

impl<S> StateCell<S> for RefCell<S> {
    fn with_state<R>(&self, apply: impl FnOnce(&mut S) -> R) -> R {
        apply(&mut self.borrow_mut())
    }
}

/// The drawer of the augment details. `hidden` and `open` are two phases so
/// the slide transition runs: the drawer is shown first and gets its `open`
/// class one frame later, and it is hidden only after the closing transition.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawerState {
    pub entry: Option<AugmentEntry>,
    /// The key of the card that opened the drawer.
    pub key: Option<String>,
    /// `hidden` attribute of the aside.
    pub hidden: bool,
    /// The `open` class: the drawer has slid in.
    pub open: bool,
    /// Bumped on every open and close; a delayed phase change only applies
    /// while it still carries the current number.
    pub phase: u64,
}

impl DrawerState {
    fn closed() -> Self {
        Self {
            hidden: true,
            ..Self::default()
        }
    }

    /// `deepDiveIsOpen`.
    pub fn is_open(&self) -> bool {
        !self.hidden && self.open
    }

    /// The state half of `closeDeepDive`: slide out and retire every delayed
    /// phase change still on its way. `None` while the drawer is hidden.
    pub(crate) fn begin_close(&mut self) -> Option<CloseStep> {
        if self.hidden {
            return None;
        }
        self.open = false;
        self.phase += 1;
        Some(CloseStep {
            phase: self.phase,
            key: self.key.clone(),
        })
    }

    /// The hide after the closing transition. A close that a newer open or
    /// close overtook (`phase` moved on) leaves the drawer alone.
    pub(crate) fn finish_close(&mut self, phase: u64) -> bool {
        let current = self.phase == phase;
        if current {
            *self = Self::closed();
        }
        current
    }
}

/// What the view side of a close needs from [`DrawerState::begin_close`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CloseStep {
    /// The number the delayed hide must still carry.
    pub phase: u64,
    /// The card that opened the drawer; the focus goes back to it.
    pub key: Option<String>,
}

/// Everything the left column reads and writes besides the storage mirror.
#[derive(Clone)]
pub struct ChampsState {
    backend: Rc<AppBackend>,
    /// `recPos`: the scope tab (AUTO, a lane, ARAM or ARENA; MAYHEM from the
    /// mode chip). The right column reads it when it loads builds.
    pub rec_pos: Signal<String>,
    /// The text of `#rec-champ`.
    pub rec_input: Signal<String>,
    pub tier: Signal<TierListState<TierListPayload>>,
    pub tier_queue: Signal<TierQueue>,
    pub tier_role: Signal<TierRole>,
    pub tier_search: Signal<String>,
    pub hub: Signal<MayhemHub>,
    pub hub_search: Signal<String>,
    /// The text of `#mayhem-champ`.
    pub hub_input: Signal<String>,
    /// Counts the `mayhem-tiers` events; the hub refreshes on every change.
    pub mayhem_events: Signal<u64>,
    pub profile: Signal<ProfileState>,
    /// The name order of the WebView's own collation (see `name_order`).
    pub name_ranks: Signal<NameRanks>,
    pub drawer: Signal<DrawerState>,
    /// The customize switch of the left controls (`champs-edit-mode`).
    pub editing: Signal<bool>,
    pub show_details: Signal<bool>,
    /// The right column: the champion page and its load chain.
    pub detail: detail::DetailHandle,
    /// The trends view of the champion page.
    pub trends: trends::TrendsHandle,
}

impl ChampsState {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            backend: backend.clone(),
            rec_pos: Signal::new("AUTO".to_owned()),
            rec_input: Signal::new(String::new()),
            tier: Signal::new(TierListState::new()),
            tier_queue: Signal::new(TierQueue::Sr),
            tier_role: Signal::new(TierRole::All),
            tier_search: Signal::new(String::new()),
            hub: Signal::new(MayhemHub::new()),
            hub_search: Signal::new(String::new()),
            hub_input: Signal::new(String::new()),
            mayhem_events: Signal::new(0),
            profile: Signal::new(ProfileState::default()),
            name_ranks: Signal::new(NameRanks::default()),
            drawer: Signal::new(DrawerState::closed()),
            editing: Signal::new(false),
            show_details: Signal::new(false),
            detail: detail::DetailHandle::new(backend.clone()),
            trends: trends::TrendsHandle::new(backend),
        }
    }

    /// `setRecPos(pos)`: the lane scope moves, the shown champion loads for it
    /// and the trends view takes the new lane.
    pub fn set_rec_pos(&self, state: &AppState, pos: &str) {
        let mut rec_pos = self.rec_pos;
        rec_pos.set(pos.to_owned());
        self.detail.reload(state);
        self.trends.sync(state);
    }

    /// The rank dropdown's handler: the rank is stored, the trends view takes
    /// it — with the lane the champion page resolved so far, because the old
    /// handler runs `syncChampionTrends()` before `loadRecommendations` empties
    /// the recommendation — and the champion page loads for it.
    pub fn choose_rank(&self, state: &AppState, tier: &str) {
        state.store_set(PrefKeys::REC_TIER_V1, tier);
        self.trends.sync(state);
        self.detail.reload(state);
    }

    /// Settings stores the region immediately; the champion page applies the
    /// latest selection when it is back on screen.
    pub fn choose_region(&self, state: &AppState, region: &str) {
        state.store_set(PrefKeys::REC_REGION_V1, region);
        if self.browsing(state) {
            self.trends.sync(state);
            self.detail.reload(state);
        } else if self.detail.page.peek().champion.is_some() {
            self.detail
                .waits
                .with_state(|waits| waits.region_changed = true);
        }
    }

    pub(crate) fn browsing(&self, state: &AppState) -> bool {
        match *state.active_tab.read() {
            TabId::Recs => true,
            TabId::Builds => {
                *state.data.builds_view.read() == crate::builds::BuildsView::Recommendations
            }
            _ => false,
        }
    }

    /// `loadTierList`: the selection comes from the queue and role rows and
    /// the stored rank and region; a cached selection renders at once, any
    /// other one fetches.
    pub fn load_tier_list(&self, state: &AppState, force: bool) {
        let selection = {
            let prefs = state.prefs();
            let prefs = prefs.peek();
            TierSelection::new(
                *self.tier_queue.peek(),
                *self.tier_role.peek(),
                prefs.get(PrefKeys::REC_TIER_V1),
                prefs.get(PrefKeys::REC_REGION_V1),
            )
        };
        let key = selection.cache_key();
        let meta = meta_half(&self.tier.peek(), &key, force, || {
            state.data.static_data.open_meta()
        });
        let request = self.tier.with_state(|tier| tier.request(&key, force, meta));
        if let TierRequest::Fetch { seq } = request {
            let this = self.clone();
            spawn(async move {
                run_tier_fetch(&this.tier, this.backend.as_ref(), &selection, seq).await;
            });
        }
    }

    /// Keep the statistics queue in step with the mode chip.
    fn show_overview(&self, state: &AppState, mode: Mode) {
        let Some(queue) = TierQueue::for_mode(mode) else {
            return;
        };
        if *self.tier_queue.peek() != queue {
            let mut tier_queue = self.tier_queue;
            tier_queue.set(queue);
        }
        self.load_tier_list(state, false);
    }

    /// `refreshMayhemData`.
    pub fn refresh_mayhem(&self) {
        let seq = self.hub.with_state(MayhemHub::begin_pool);
        let this = self.clone();
        spawn(async move {
            run_pool_refresh(&this.hub, this.backend.as_ref(), seq).await;
        });
    }

    /// The champion filter of the hub: `loadMayhemChamp`.
    pub fn pick_hub_champion(&self, champion: ChampSel) {
        let (slug, id) = (champion.slug.clone(), champion.id);
        let seq = self.hub.with_state(|hub| hub.select_champion(champion));
        let this = self.clone();
        spawn(async move {
            run_champion_fetch(&this.hub, this.backend.as_ref(), &slug, id, seq).await;
        });
    }

    /// The retry of the hub error card: the champion load again when a
    /// champion is chosen, the pool refresh otherwise.
    pub fn retry_hub(&self) {
        let champion = self.hub.peek().champion().cloned();
        match champion {
            Some(champion) => self.pick_hub_champion(champion),
            None => self.refresh_mayhem(),
        }
    }

    /// `clearMayhemChamp`.
    pub fn clear_hub_champion(&self) {
        self.hub.with_state(MayhemHub::clear_champion);
        let mut input = self.hub_input;
        input.set(String::new());
    }

    /// `refreshProfileForQuickPick`: best effort, a failure leaves the quick
    /// pick on favorites and the last pick.
    pub fn load_profile(&self) {
        let seq = self.profile.with_state(ProfileState::begin);
        let this = self.clone();
        spawn(async move {
            quick_pick::run_profile_load(&this.profile, this.backend.as_ref(), seq).await;
        });
    }

    /// A catalog's names are in: the WebView sorts them with its own collation
    /// and the answer becomes the rank table. The sort of an older catalog
    /// that is still on its way is retired by this request.
    fn sort_names(&self, names: Vec<String>) {
        let seq = self.name_ranks.with_state(|ranks| ranks.request(&names));
        if names.is_empty() {
            return;
        }
        let this = self.clone();
        spawn(async move {
            name_order::run_name_order(
                &this.name_ranks,
                seq,
                name_order::sorted_by_webview(&names),
            )
            .await;
        });
    }

    /// The client disconnected: the profile based tiles fall away and an
    /// answer still on its way can no longer bring them back.
    pub fn reset_profile(&self) {
        self.profile.with_state(ProfileState::reset);
    }

    /// `openDeepDive`: a new key opens the drawer, the same key closes it.
    pub fn toggle_drawer(&self, entry: AugmentEntry, champion_scope: bool) {
        let key = deep_dive_key(champion_scope, &entry);
        let action = {
            let drawer = self.drawer.peek();
            dive_toggle(drawer.is_open(), drawer.key.as_deref(), &key)
        };
        if action == DiveToggle::Close {
            self.close_drawer();
            return;
        }
        let phase = self.drawer.with_state(|drawer| {
            drawer.phase += 1;
            drawer.key = Some(key);
            drawer.entry = Some(entry);
            drawer.hidden = false;
            drawer.open = false;
            drawer.phase
        });
        let this = self.clone();
        spawn(async move {
            // One frame with the drawer shown but not yet open, so the slide
            // transition has a start state.
            let _ = dioxus::document::eval(
                "await new Promise((resolve) => requestAnimationFrame(() => resolve(null))); return null;",
            )
            .await;
            let still_current = this.drawer.with_state(|drawer| {
                let current = drawer.phase == phase;
                if current {
                    drawer.open = true;
                }
                current
            });
            if still_current {
                focus_selector("#close-deep-dive");
            }
        });
    }

    /// `closeDeepDive`: slide out, hide after the transition (360 ms, a hair
    /// above the 350 ms of `--dur-trans`) and give the focus back to the card.
    pub fn close_drawer(&self) {
        let Some(step) = self.drawer.with_state(DrawerState::begin_close) else {
            return;
        };
        if let Some(key) = &step.key {
            focus_card(key);
        }
        let this = self.clone();
        spawn(async move {
            crate::image::sleep_ms(360).await;
            this.drawer
                .with_state(|drawer| drawer.finish_close(step.phase));
        });
    }
}

/// The meta half of the attempt for `key`. A cached list needs no names, so
/// only a fetch asks for the meta (`LolData.loadMeta()` sits after the cache
/// check in `loadTierList`). The ask decides the half right now: it joins the
/// running load, fails at once inside the lock after a failure, or starts the
/// new load itself once the lock is over.
fn meta_half(
    tier: &TierListState<TierListPayload>,
    key: &str,
    force: bool,
    ask: impl FnOnce() -> MetaStart,
) -> MetaStart {
    if tier.is_cached(key, force) {
        MetaStart::Loaded
    } else {
        ask()
    }
}

/// One tier list fetch: invoke, parse, apply under the sequence number the
/// request carried. The state decides whether the answer shows: it waits for
/// the meta half of its own attempt.
pub(crate) async fn run_tier_fetch(
    cell: &impl StateCell<TierListState<TierListPayload>>,
    backend: &impl Backend,
    selection: &TierSelection,
    seq: u64,
) {
    let args = json!({
        "queue": selection.queue.as_str(),
        "role": selection.role,
        "tier": selection.tier,
        "region": selection.region,
    });
    let result = backend
        .invoke(CommandName::FetchTierList, args)
        .await
        .and_then(|value| {
            serde_json::from_value::<TierListPayload>(value).map_err(|error| error.to_string())
        });
    if let Err(error) = &result {
        crate::state::log_info(&format!("tier list: {error}"));
    }
    cell.with_state(|tier| tier.apply(seq, result));
}

/// The meta and the fetch are one attempt (`Promise.all([LolData.loadMeta(),
/// invoke(...)])`) and each attempt waits for the one meta load it joined at
/// its start. What that load did is told to the attempt once the load really
/// completed: a success meets its half, a failure ends it with the fetch still
/// out, and a load that a newer one overtook counts as success when its own
/// answer is in, like its `loadMeta` resolving after its fetches. Until then
/// the attempt waits, whatever newer loads do. The result of any other load
/// never reaches the attempt, and an attempt without a pending meta half has
/// nothing to hear. `false` when nothing changed.
pub(crate) fn settle_meta_half(
    cell: &impl StateCell<TierListState<TierListPayload>>,
    meta: &StaticDataState,
) -> bool {
    let Some(chain) = cell.with_state(|tier| tier.waiting_on_meta()) else {
        return false;
    };
    let Some(outcome) = meta.meta_outcome(chain) else {
        return false;
    };
    if let Err(error) = &outcome {
        crate::state::log_info(&format!("tier list: {error}"));
    }
    cell.with_state(|tier| tier.meta_settled(chain, outcome))
}

/// One pool refresh of the Mayhem hub.
pub(crate) async fn run_pool_refresh(
    cell: &impl StateCell<MayhemHub>,
    backend: &impl Backend,
    seq: u64,
) {
    let result = backend
        .invoke(CommandName::GetMayhemTiers, json!({}))
        .await
        .and_then(|value| {
            serde_json::from_value::<MayhemTiersPayload>(value).map_err(|error| error.to_string())
        })
        .map(|payload| payload.to_pools());
    if let Err(error) = &result {
        crate::state::log_info(&format!("mayhem tiers: {error}"));
    }
    cell.with_state(|hub| hub.apply_pool(seq, result));
}

/// One champion augment fetch of the Mayhem hub.
pub(crate) async fn run_champion_fetch(
    cell: &impl StateCell<MayhemHub>,
    backend: &impl Backend,
    slug: &str,
    champion_id: i64,
    seq: u64,
) {
    let args = json!({ "slug": slug, "championId": champion_id });
    let result = backend
        .invoke(CommandName::FetchMayhemAugments, args)
        .await
        .and_then(|value| {
            serde_json::from_value::<MayhemChampionAugmentsPayload>(value)
                .map_err(|error| error.to_string())
        })
        .map(|payload| payload.to_entries());
    if let Err(error) = &result {
        crate::state::log_info(&format!("mayhem champion augments: {error}"));
    }
    cell.with_state(|hub| hub.apply_champion(seq, result));
}

/// Moves the DOM focus to the first element matching `selector`.
pub(crate) fn focus_selector(selector: &str) {
    let script = format!(
        "document.querySelector({})?.focus?.();",
        serde_json::to_string(selector).expect("a selector serializes")
    );
    spawn(async move {
        let _ = dioxus::document::eval(&script).await;
    });
}

/// Focuses the card that opened the drawer, found by its key.
fn focus_card(key: &str) {
    let script = format!(
        "document.querySelector('[data-deep-dive-key=\"' + CSS.escape({}) + '\"]')?.focus?.();",
        serde_json::to_string(key).expect("a key serializes")
    );
    spawn(async move {
        let _ = dioxus::document::eval(&script).await;
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImgPhase {
    Primary,
    /// The first attempt failed; the retry starts after a short pause.
    Waiting,
    Retry,
    Missing,
}

/// The retry URL of a failed https image: the same URL with a cache-busting
/// query.
fn retry_url(url: &str) -> String {
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}_lolc_retry=1")
}

/// A remote game image (`imgEl`): one cache-busting retry after a failed
/// load, then the image hides instead of showing a broken glyph. A missing URL
/// renders a hidden image — never an empty `src`, which would reload the page.
/// `loading: "lazy"` is for the long grids: an image in a hidden tab or far
/// below the fold is fetched and decoded only when it comes near the viewport.
#[component]
pub(crate) fn GameImg(
    url: Option<String>,
    class: String,
    title: Option<String>,
    loading: Option<&'static str>,
) -> Element {
    let mut phase = use_signal(|| (String::new(), ImgPhase::Primary));
    let alt = title.clone().unwrap_or_default();
    let Some(url) = url.filter(|url| !url.trim().is_empty()) else {
        return rsx! {
            img { class: "{class}", alt: "{alt}", title: title.clone(), decoding: "async", hidden: true }
        };
    };
    let current = {
        let stored = phase.read();
        if stored.0 == url {
            stored.1
        } else {
            ImgPhase::Primary
        }
    };
    let failed_url = url.clone();
    let on_error = move |_| {
        let next = match current {
            ImgPhase::Primary if failed_url.starts_with("https://") => ImgPhase::Waiting,
            ImgPhase::Primary | ImgPhase::Retry => ImgPhase::Missing,
            other => other,
        };
        phase.set((failed_url.clone(), next));
        if next == ImgPhase::Waiting {
            let failed_url = failed_url.clone();
            spawn(async move {
                crate::image::sleep_ms(700).await;
                // A newer source replaced the image meanwhile: nothing to do.
                let still_waiting = {
                    let stored = phase.peek();
                    stored.0 == failed_url && stored.1 == ImgPhase::Waiting
                };
                if still_waiting {
                    phase.set((failed_url, ImgPhase::Retry));
                }
            });
        }
    };
    let (src, hidden, class) = match current {
        ImgPhase::Primary => (Some(url.clone()), false, class),
        ImgPhase::Waiting => (None, false, class),
        ImgPhase::Retry => (Some(retry_url(&url)), false, class),
        ImgPhase::Missing => (None, true, format!("{class} img-missing")),
    };
    rsx! {
        img {
            class: "{class}",
            alt: "{alt}",
            title: title.clone(),
            decoding: "async",
            loading,
            src,
            hidden,
            onerror: on_error,
        }
    }
}

/// Catalogs the left column reads: the URL builders and the champion list.
#[derive(Clone, Copy)]
pub struct ChampsCtx {
    /// The window's shared catalogs: the memo changes only with them.
    pub assets: Memo<Shared<Assets>>,
    /// Ascending by id, the iteration order of `LolData.champs`.
    pub champs: Memo<Vec<ChampRef>>,
    /// The WebView's name order for the sorted lists.
    pub ranks: Signal<NameRanks>,
}

/// The name of a champion in the meta in use; `None` for an id the meta does
/// not know. A plain lookup in the catalog map the champion list is built
/// from (not `champ_by_id`, which adds the Arena id rule).
pub(crate) fn catalog_name(assets: &Assets, id: i64) -> Option<&str> {
    assets
        .champs
        .as_ref()?
        .get(&id)
        .map(|asset| asset.name.as_str())
}

impl ChampsCtx {
    /// The champion of the meta in use with this id, for an event handler
    /// (`peek`: a handler subscribes to nothing).
    pub(crate) fn champ_ref(&self, id: i64) -> Option<ChampRef> {
        let assets = self.assets.peek();
        let name = catalog_name(&assets.0, id)?.to_owned();
        Some(ChampRef { id, name })
    }

    /// The icon URL of a champion, `None` until the meta is loaded.
    pub(crate) fn icon_of(&self, id: i64) -> Option<String> {
        self.assets.read().0.champ_icon_url(id)
    }

    /// The Data Dragon slug of a champion, falling back to the name.
    pub(crate) fn slug_of(&self, champion: &ChampRef) -> String {
        self.assets
            .read()
            .0
            .champ_by_id(champion.id)
            .map(|asset| asset.slug.clone())
            .filter(|slug| !slug.is_empty())
            .unwrap_or_else(|| champion.name.clone())
    }
}

/// The left column of `#tab-recs` plus the (right column's) grid hull. Mounts
/// the effects that drive the loads: the champion text follows the selection,
/// the mode moves the position scope, the tier list loads when the tab opens,
/// the mode or the region changes, the Mayhem pools load with the first
/// alternate mode and on every `mayhem-tiers` event after it, and the quick
/// pick profile loads once at start.
#[component]
pub fn ChampsTab() -> Element {
    let state = use_context::<AppState>();
    let champs = state.data.champs.clone();

    let visible = crate::data::tab_visible(&state);
    use_picker_catalog(&state);
    use_browse_effects(&state);
    use_overview(&state);
    if !visible {
        return rsx! {};
    }
    let mut details = champs.show_details;
    let expanded = *details.read() || *champs.detail.tab.read() == detail::DetailTab::Trends;
    let lang = state.lang();
    let overview_label = crate::i18n_ctx::tr(lang, "champions.view.overview").into_owned();
    let details_label = crate::i18n_ctx::tr(lang, "champions.view.details").into_owned();
    let mut tab = champs.detail.tab;
    rsx! {
        nav { class: "browse-nav", aria_label: crate::i18n_ctx::tr(lang, "tab.champs").into_owned(),
            button { id: "champs-view-overview", class: if expanded { "subtab" } else { "subtab active" },
                aria_pressed: (!expanded).to_string(), aria_controls: "champion-overview-panel",
                onclick: move |_| {
                    details.set(false);
                    if *tab.peek() == detail::DetailTab::Trends {
                        tab.set(detail::DetailTab::Matchups);
                        champs.trends.show_build();
                    }
                }, "{overview_label}"
            }
            button { id: "champs-view-details", class: if expanded { "subtab active" } else { "subtab" },
                aria_pressed: expanded.to_string(), aria_controls: "champion-details-panel",
                onclick: move |_| details.set(true), "{details_label}"
            }
        }
        div { class: if expanded { "champs-picker" } else { "champs-picker overview-filter" },
            PickerControls {}
        }
        section { id: "champion-overview-panel", class: "card", role: "region", hidden: expanded,
            aria_label: "{overview_label}", "data-i18n-aria": "champions.view.overview",
            tier_lists::TierLists {}
            mayhem_hub::MayhemHubHost {}
        }
        section { id: "champion-details-panel", class: "champs-split", hidden: !expanded,
            aria_label: "{details_label}",
            div { class: "champs-left card", quick_pick::QuickPick {} }
            detail::DetailContent { builds: false }
        }
    }
}

#[component]
pub(crate) fn PickerControls() -> Element {
    let state = use_context::<AppState>();
    let label = crate::i18n_ctx::tr(state.lang(), "champions.search").into_owned();
    rsx! {
        label { class: "browse-search-label", r#for: "rec-champ", "{label}" }
        picker::RecControls {}
    }
}

pub(crate) fn use_picker_catalog(state: &AppState) {
    let champs = state.data.champs.clone();
    let catalogs = state.data.static_data.clone();
    let reader = state.clone();
    let assets = use_memo(move || {
        if crate::data::tab_visible(&reader) {
            Shared(catalogs.read_assets())
        } else {
            Shared(Rc::default())
        }
    });
    // The champions of the meta in use, rebuilt only when the catalogs move.
    let champ_list = use_memo(move || {
        assets
            .read()
            .0
            .champs
            .iter()
            .flatten()
            .map(|(id, asset)| ChampRef {
                id: *id,
                name: asset.name.clone(),
            })
            .collect::<Vec<_>>()
    });
    let ranks = champs.name_ranks;
    use_context_provider(|| ChampsCtx {
        assets,
        champs: champ_list,
        ranks,
    });

    // The names of each catalog go to the WebView once, so the sorted lists
    // follow its collation instead of the root order. A locale switch loads a
    // new catalog and asks again.
    {
        let champs = champs.clone();
        let state = state.clone();
        use_effect(move || {
            if !crate::data::tab_visible(&state) {
                return;
            }
            let names: Vec<String> = champ_list
                .read()
                .iter()
                .map(|champ| champ.name.clone())
                .collect();
            champs.sort_names(names);
        });
    }
}

fn use_browse_effects(state: &AppState) {
    let champs = state.data.champs.clone();
    // The text of the search box shows the selected champion, also after the
    // start restore (`selectChampion` sets the value).
    {
        let mut input = champs.rec_input;
        let state = state.clone();
        use_effect(move || {
            if let Some(pick) = state.data.champion.current.read().as_ref() {
                input.set(pick.name.clone());
            }
        });
    }

    // The mode chip drives the position scope; a switch also closes the
    // drawer that still shows the previous mode's augment list.
    {
        let champs = champs.clone();
        let state = state.clone();
        let previous = use_hook(|| Rc::new(RefCell::new(Mode::Rift)));
        use_effect(move || {
            if !champs.browsing(&state) {
                return;
            }
            let mode = state.mode();
            if *previous.borrow() == mode {
                return;
            }
            *previous.borrow_mut() = mode;
            let next = companion_core::champs_model::pos_after_mode_change(
                mode,
                champs.rec_pos.peek().as_str(),
            );
            if let Some(next) = next {
                let mut rec_pos = champs.rec_pos;
                rec_pos.set(next.to_owned());
            }
            champs.close_drawer();
            // `onAppModeChange`: the champion page follows the mode; a moved
            // lane scope reaches the trends view like `setRecPos` hands it on.
            champs.detail.mode_changed(&state);
            if next.is_some() {
                champs.trends.sync(&state);
            }
        });
    }

    let started = use_hook(|| Rc::new(RefCell::new(false)));
    let state = state.clone();
    use_effect(move || {
        if state.boot_ready() && champs.browsing(&state) && !*started.borrow() {
            *started.borrow_mut() = true;
            champs.load_profile();
        }
    });
}

fn use_overview(state: &AppState) {
    let champs = state.data.champs.clone();
    {
        let champs = champs.clone();
        let state = state.clone();
        let previous = use_hook(|| Rc::new(RefCell::new(None::<(Mode, String, String)>)));
        use_effect(move || {
            if !state.boot_ready() || *state.active_tab.read() != TabId::Recs {
                previous.borrow_mut().take();
                return;
            }
            let mode = state.mode();
            let region = {
                let prefs = state.prefs();
                let prefs = prefs.read();
                rec_region(prefs.get(PrefKeys::REC_REGION_V1))
            };
            let tier = current_rank(&state);
            let old = previous
                .borrow_mut()
                .replace((mode, region.clone(), tier.clone()));
            match old {
                Some((old_mode, old_region, old_tier)) if old_mode == mode => {
                    if old_region != region || old_tier != tier {
                        champs.load_tier_list(&state, false);
                    }
                }
                _ => champs.show_overview(&state, mode),
            }
        });
    }

    // The meta half of the running tier list attempt follows the one meta load
    // the attempt joined (`settle_meta_half`). A new attempt needs no run of its
    // own: it joined a load that had not settled, and that settling runs this.
    {
        let champs = champs.clone();
        let state = state.clone();
        use_effect(move || {
            if crate::data::tab_visible(&state) {
                let meta = state.data.static_data.state.read();
                settle_meta_half(&champs.tier, &meta);
            }
        });
    }

    // A language switch repaints the tier list from the data it holds, like
    // the tier list statement of `onI18nApply`. The first run is the mount.
    {
        let champs = champs.clone();
        use_visible_language(state, move |_| {
            champs
                .tier
                .with_state(TierListState::redraw_after_language_switch);
        });
    }

    // Mayhem pools: only the hub shows them, and Rift never does. They load
    // with the first alternate mode: the Mayhem button sits in the ARAM &
    // Arena group, whose click selects ARAM, so the pools arrive while the
    // user picks Mayhem; a stored alternate mode loads them at start. From
    // then on, on every `mayhem-tiers` event. A Rift user fetches nothing.
    {
        let champs = champs.clone();
        let state = state.clone();
        let mode_state = state.clone();
        let alternate = use_memo(move || mode_state.mode() != Mode::Rift);
        // The event count of the last refresh; `None` until the first one.
        let mut refreshed_at = use_signal(|| None::<u64>);
        use_effect(move || {
            if !state.boot_ready() || *state.active_tab.read() != TabId::Recs {
                return;
            }
            if !alternate() {
                return;
            }
            let events = *champs.mayhem_events.read();
            if *refreshed_at.peek() == Some(events) {
                return;
            }
            refreshed_at.set(Some(events));
            champs.refresh_mayhem();
        });
    }
}

fn use_visible_language(state: &AppState, redraw: impl Fn(&AppState) + 'static) {
    let state = state.clone();
    let last = use_hook(|| Rc::new(std::cell::Cell::new(None::<Lang>)));
    use_effect(move || {
        if !state.data.champs.browsing(&state) && !crate::data::tab_visible(&state) {
            return;
        }
        let lang = state.lang();
        if last.replace(Some(lang)).is_some_and(|old| old != lang) {
            redraw(&state);
        }
    });
}

/// The selection `ChampionSelection::select` makes for a champion picked from
/// the search, a quick pick tile or a tier row.
pub(crate) fn select_champion(state: &AppState, champion: &ChampRef) {
    use crate::data::champion::SelectOptions;
    state
        .data
        .champion
        .select(state, champion.id, &champion.name, SelectOptions::default());
}

/// The stored rank filter as the dropdown shows it.
pub(crate) fn current_rank(state: &AppState) -> String {
    let prefs = state.prefs();
    let prefs = prefs.read();
    rec_tier(prefs.get(PrefKeys::REC_TIER_V1))
}

#[cfg(test)]
mod tests {
    use super::test_support::Scripted;
    use super::*;
    use crate::data::static_data::{run_meta_chain, CatalogState, Clock, StaticDataState};
    use crate::dom_tests::wait_immediate;
    use companion_core::assets_url::StaticMeta;
    use companion_core::champs_model::{ChampLoad, HubView, PoolLoad, TierShown};
    use companion_ipc::AppEvent;
    use futures_util::stream::Stream;
    use serde_json::Value;
    use std::cell::{Cell, RefCell};
    use std::future::Future;
    use std::task::{Context, Poll, Waker};

    fn tier_json(queue: &str, champion_id: i64) -> Value {
        json!({
            "queue": queue,
            "position": null,
            "patch": "16.18",
            "champions": [{ "championId": champion_id, "tier": "S", "winRate": 0.5, "pickRate": 0.1 }],
        })
    }

    fn shown_champion(state: &TierListState<TierListPayload>) -> Option<i64> {
        match state.shown() {
            TierShown::Ready(payload) => payload.champions.first().map(|row| row.champion_id),
            _ => None,
        }
    }

    fn selection(queue: TierQueue) -> TierSelection {
        TierSelection::new(queue, TierRole::Top, None, None)
    }

    #[test]
    fn the_tier_fetch_sends_the_four_wire_fields() {
        let backend = Scripted::new(false, |_, _| Ok(tier_json("SR", 103)));
        let cell = RefCell::new(TierListState::new());
        let selection =
            TierSelection::new(TierQueue::Sr, TierRole::Top, Some("diamond"), Some("EUW"));
        let key = selection.cache_key();
        let TierRequest::Fetch { seq } =
            cell.with_state(|state| state.request(&key, false, MetaStart::Loaded))
        else {
            panic!("a fresh state fetches");
        };
        wait_immediate(run_tier_fetch(&cell, &backend, &selection, seq));
        let calls = backend.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "fetch_tier_list");
        assert_eq!(
            calls[0].1,
            json!({ "queue": "SR", "role": "TOP", "tier": "diamond", "region": "EUW" })
        );
        assert_eq!(shown_champion(&cell.borrow()), Some(103));
    }

    #[test]
    fn only_summoners_rift_sends_a_role() {
        let backend = Scripted::new(false, |_, _| Ok(tier_json("ARAM", 103)));
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Aram);
        let key = selection.cache_key();
        let TierRequest::Fetch { seq } =
            cell.with_state(|state| state.request(&key, false, MetaStart::Loaded))
        else {
            panic!("fetch");
        };
        wait_immediate(run_tier_fetch(&cell, &backend, &selection, seq));
        assert_eq!(backend.calls.borrow()[0].1["role"], "ALL");
    }

    #[test]
    fn a_late_tier_answer_is_dropped_ok_and_err() {
        for late in [Ok(tier_json("SR", 103)), Err("late failure".to_owned())] {
            let late_answer = late.clone();
            let backend = Scripted::new(true, move |_, args| {
                // The parked first call (SR) carries the late answer; the
                // second call (ARAM) the newest one.
                if args["queue"] == "SR" {
                    late_answer.clone()
                } else {
                    Ok(tier_json("ARAM", 157))
                }
            });
            let cell = RefCell::new(TierListState::new());

            let sr = selection(TierQueue::Sr);
            let sr_key = sr.cache_key();
            let TierRequest::Fetch { seq: old } =
                cell.with_state(|state| state.request(&sr_key, false, MetaStart::Loaded))
            else {
                panic!("fetch");
            };
            let mut parked = std::pin::pin!(run_tier_fetch(&cell, &backend, &sr, old));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(
                parked.as_mut().poll(&mut cx).is_pending(),
                "the first fetch parks"
            );

            let aram = selection(TierQueue::Aram);
            let aram_key = aram.cache_key();
            let TierRequest::Fetch { seq: new } =
                cell.with_state(|state| state.request(&aram_key, false, MetaStart::Loaded))
            else {
                panic!("fetch");
            };
            wait_immediate(run_tier_fetch(&cell, &backend, &aram, new));
            wait_immediate(parked);

            assert_eq!(
                shown_champion(&cell.borrow()),
                Some(157),
                "the stale {late:?} answer must not replace the newest list"
            );
        }
    }

    /// The moment every attempt of these tests starts and every meta load ends.
    const NOW: u64 = 1_000_000;

    /// Starts a full load for `locale` and returns the number of its meta load.
    fn start_meta(meta: &mut StaticDataState, locale: &str) -> u64 {
        meta.start(locale, NOW)
            .meta
            .began()
            .expect("the load began a meta load of its own")
    }

    fn meta_result(ok: bool) -> Result<StaticMeta, String> {
        if ok {
            Ok(StaticMeta::default())
        } else {
            Err("CDN down".to_owned())
        }
    }

    /// Starts a tier fetch whose answer is held back until the returned
    /// future is polled again.
    fn held_fetch<'a>(
        cell: &'a RefCell<TierListState<TierListPayload>>,
        backend: &'a Scripted,
        selection: &'a TierSelection,
        meta: MetaStart,
    ) -> std::pin::Pin<Box<impl Future<Output = ()> + 'a>> {
        let key = selection.cache_key();
        let TierRequest::Fetch { seq } = cell.with_state(|state| state.request(&key, false, meta))
        else {
            panic!("fetch");
        };
        let mut held = Box::pin(run_tier_fetch(cell, backend, selection, seq));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            held.as_mut().poll(&mut cx).is_pending(),
            "the answer is held"
        );
        held
    }

    fn is_cached(
        cell: &RefCell<TierListState<TierListPayload>>,
        selection: &TierSelection,
    ) -> bool {
        cell.borrow().is_cached(&selection.cache_key(), false)
    }

    #[test]
    fn an_attempt_needs_both_halves_in_every_order() {
        for meta_first in [true, false] {
            for meta_ok in [true, false] {
                for answer_ok in [true, false] {
                    let case =
                        format!("meta_first={meta_first} meta_ok={meta_ok} answer_ok={answer_ok}");
                    let answer = if answer_ok {
                        Ok(tier_json("SR", 103))
                    } else {
                        Err("offline".to_owned())
                    };
                    let backend = Scripted::new(true, move |_, _| answer.clone());
                    let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
                    let chain = start_meta(&mut meta, "de_DE");
                    let cell = RefCell::new(TierListState::new());
                    let selection = selection(TierQueue::Sr);
                    let held = held_fetch(
                        &cell,
                        &backend,
                        &selection,
                        meta.open_meta("de_DE", NOW).start(),
                    );
                    assert!(
                        matches!(cell.borrow().shown(), TierShown::Loading),
                        "{case}"
                    );

                    let settle_meta = |meta: &mut StaticDataState| {
                        meta.apply_meta(chain, meta_result(meta_ok), NOW);
                        settle_meta_half(&cell, meta);
                    };
                    if meta_first {
                        settle_meta(&mut meta);
                    }
                    wait_immediate(held);
                    if !meta_first {
                        settle_meta(&mut meta);
                    }

                    // The half that fails first decides, whatever the other does.
                    let first_error = if meta_first {
                        if !meta_ok {
                            Some("CDN down")
                        } else if !answer_ok {
                            Some("offline")
                        } else {
                            None
                        }
                    } else if !answer_ok {
                        Some("offline")
                    } else if !meta_ok {
                        Some("CDN down")
                    } else {
                        None
                    };
                    match first_error {
                        None => assert_eq!(shown_champion(&cell.borrow()), Some(103), "{case}"),
                        Some(error) => assert!(
                            matches!(cell.borrow().shown(), TierShown::Failed(text) if text == error),
                            "{case}: want the error {error:?}"
                        ),
                    }
                    assert_eq!(
                        is_cached(&cell, &selection),
                        first_error.is_none(),
                        "{case}: the list is cached only when both halves are met"
                    );
                }
            }
        }
    }

    #[test]
    fn a_foreign_meta_failure_after_the_half_was_met_leaves_the_attempt_alone() {
        // The catalog is loaded and the ARAM fetch is out; a locale reload then
        // fails; the answer arrives afterwards.
        let backend = Scripted::new(true, |_, _| Ok(tier_json("ARAM", 157)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let first = start_meta(&mut meta, "de_DE");
        meta.apply_meta(first, meta_result(true), NOW);
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Aram);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("de_DE", NOW).start(),
        );

        let reload = start_meta(&mut meta, "es_ES");
        meta.apply_meta(reload, meta_result(false), NOW);
        assert!(!settle_meta_half(&cell, &meta), "the half was met already");
        assert!(matches!(cell.borrow().shown(), TierShown::Loading));

        wait_immediate(held);
        assert_eq!(shown_champion(&cell.borrow()), Some(157));
        assert!(is_cached(&cell, &selection), "the list reached the cache");
    }

    #[test]
    fn a_later_meta_recovery_does_not_revive_a_failed_attempt() {
        let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let chain = start_meta(&mut meta, "de_DE");
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("de_DE", NOW).start(),
        );

        meta.apply_meta(chain, meta_result(false), NOW);
        assert!(settle_meta_half(&cell, &meta));
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));

        // The meta recovers on a chain of its own, and the answer comes in.
        let recovery = start_meta(&mut meta, "es_ES");
        meta.apply_meta(recovery, meta_result(true), NOW);
        assert!(
            !settle_meta_half(&cell, &meta),
            "nothing waits for the meta"
        );
        wait_immediate(held);
        assert!(
            matches!(cell.borrow().shown(), TierShown::Failed("CDN down")),
            "the error card stays until a retry"
        );
        assert!(!is_cached(&cell, &selection));
    }

    #[test]
    fn an_overtaken_meta_chain_meets_the_half_only_when_it_really_completes() {
        for old_answer in [true, false] {
            let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
            let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
            let old = start_meta(&mut meta, "de_DE");
            let cell = RefCell::new(TierListState::new());
            let selection = selection(TierQueue::Sr);
            let held = held_fetch(
                &cell,
                &backend,
                &selection,
                meta.open_meta("de_DE", NOW).start(),
            );

            // A language switch starts the next load before the first one
            // settles: that is no completion of the first one.
            let new = start_meta(&mut meta, "es_ES");
            assert!(
                !settle_meta_half(&cell, &meta),
                "the overtaken load still runs"
            );
            assert!(matches!(cell.borrow().shown(), TierShown::Loading));
            // The newer load completing is none of this attempt's business.
            meta.apply_meta(new, meta_result(true), NOW);
            assert!(
                !settle_meta_half(&cell, &meta),
                "the older load is still out"
            );
            // The answer arrives: provisional, still waiting for the meta.
            wait_immediate(held);
            assert!(matches!(cell.borrow().shown(), TierShown::Loading));
            assert!(!is_cached(&cell, &selection));

            // The overtaken load completes: it resolves, even with a failure.
            assert!(!meta.apply_meta(old, meta_result(old_answer), NOW));
            assert!(settle_meta_half(&cell, &meta), "old_answer={old_answer}");
            assert_eq!(
                shown_champion(&cell.borrow()),
                Some(103),
                "old_answer={old_answer}: the half is met at the completion"
            );
            assert!(is_cached(&cell, &selection));
        }
    }

    #[test]
    fn the_failure_of_a_newer_load_is_not_the_failure_of_the_overtaken_one() {
        let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let old = start_meta(&mut meta, "de_DE");
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("de_DE", NOW).start(),
        );

        // The next load takes over and fails; the attempt waited for the first.
        let newer = start_meta(&mut meta, "es_ES");
        meta.apply_meta(newer, meta_result(false), NOW);
        assert!(
            !settle_meta_half(&cell, &meta),
            "the first load has not completed yet"
        );
        wait_immediate(held);
        assert!(matches!(cell.borrow().shown(), TierShown::Loading));

        meta.apply_meta(old, meta_result(true), NOW);
        assert!(settle_meta_half(&cell, &meta));
        assert_eq!(shown_champion(&cell.borrow()), Some(103));
        assert!(is_cached(&cell, &selection));
    }

    #[test]
    fn a_failure_that_newer_loads_follow_and_finish_before_the_attempt_looks_still_fails_it() {
        let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let chain = start_meta(&mut meta, "de_DE");
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("de_DE", NOW).start(),
        );

        meta.apply_meta(chain, meta_result(false), NOW);
        let newer = start_meta(&mut meta, "es_ES");
        meta.apply_meta(newer, meta_result(true), NOW);
        assert!(settle_meta_half(&cell, &meta));
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
        wait_immediate(held);
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
    }

    #[test]
    fn a_failure_that_a_newer_load_follows_at_once_still_fails_the_attempt() {
        let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let chain = start_meta(&mut meta, "de_DE");
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("de_DE", NOW).start(),
        );

        // The failure and the next load land before the attempt looks.
        meta.apply_meta(chain, meta_result(false), NOW);
        start_meta(&mut meta, "es_ES");
        assert!(settle_meta_half(&cell, &meta));
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
        wait_immediate(held);
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
    }

    #[test]
    fn the_original_load_of_a_repeated_language_fails_its_attempt_and_the_answer_is_not_cached() {
        // A starts and the attempt joins it, B starts, and the language goes
        // back to A while both loads are still out.
        let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let first = start_meta(&mut meta, "de_DE");
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("de_DE", NOW).start(),
        );
        assert_eq!(cell.borrow().waiting_on_meta(), Some(first));
        let second = start_meta(&mut meta, "es_ES");
        let third = start_meta(&mut meta, "de_DE");
        assert_eq!((first, second, third), (1, 2, 3));

        // The early answer is provisional.
        wait_immediate(held);
        assert!(matches!(cell.borrow().shown(), TierShown::Loading));

        // The original A load fails: the language is requested again, so the
        // load counts and its attempt fails, nothing is cached. The older
        // load does not touch the state of the newest one, which still runs.
        assert!(!meta.apply_meta(first, meta_result(false), NOW));
        assert!(settle_meta_half(&cell, &meta));
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
        assert!(!is_cached(&cell, &selection));
        assert_eq!(meta.meta, CatalogState::Loading);

        // The newest A load completes later and changes nothing for the
        // attempt that already failed.
        assert!(meta.apply_meta(third, meta_result(true), NOW));
        assert!(!settle_meta_half(&cell, &meta), "nothing waits any more");
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
    }

    #[test]
    fn the_load_of_the_other_language_meets_no_attempt_of_the_requested_one() {
        // An attempt that joined the B load while A was requested again: the
        // B load is overtaken, so it resolves, whatever it got.
        let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        start_meta(&mut meta, "de_DE");
        let second = start_meta(&mut meta, "es_ES");
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("es_ES", NOW).start(),
        );
        assert_eq!(cell.borrow().waiting_on_meta(), Some(second));
        start_meta(&mut meta, "de_DE");
        wait_immediate(held);

        assert!(!meta.apply_meta(second, meta_result(false), NOW));
        assert!(settle_meta_half(&cell, &meta));
        assert_eq!(
            shown_champion(&cell.borrow()),
            Some(103),
            "the overtaken load resolved as success"
        );
        assert!(is_cached(&cell, &selection));
    }

    #[test]
    fn an_attempt_before_the_first_meta_load_joins_that_load() {
        let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("de_DE", NOW).start(),
        );
        assert!(!settle_meta_half(&cell, &meta), "no load has settled");

        let chain = start_meta(&mut meta, "de_DE");
        assert!(!settle_meta_half(&cell, &meta), "the first load runs");
        meta.apply_meta(chain, meta_result(true), NOW);
        assert!(settle_meta_half(&cell, &meta));
        wait_immediate(held);
        assert_eq!(shown_champion(&cell.borrow()), Some(103));
    }

    #[test]
    fn a_start_on_a_failed_meta_fails_the_attempt_at_once() {
        let backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let chain = start_meta(&mut meta, "de_DE");
        meta.apply_meta(chain, meta_result(false), NOW);
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let held = held_fetch(
            &cell,
            &backend,
            &selection,
            meta.open_meta("de_DE", NOW).start(),
        );
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
        wait_immediate(held);
        assert!(matches!(
            cell.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
        assert!(!is_cached(&cell, &selection));
    }

    /// A clock the test moves by hand.
    #[derive(Default)]
    struct Moved(Cell<u64>);

    impl Clock for Moved {
        fn now_ms(&self) -> u64 {
            self.0.get()
        }
    }

    /// Answers the static meta from a queue; an answer marked held parks until
    /// the test polls the request again (the answer arrives late).
    struct HeldMeta {
        answers: RefCell<std::collections::VecDeque<(bool, Result<Value, String>)>>,
        calls: Cell<usize>,
    }

    impl Backend for HeldMeta {
        async fn invoke(&self, cmd: CommandName, _args: Value) -> Result<Value, String> {
            assert_eq!(cmd, CommandName::GetStaticMeta);
            self.calls.set(self.calls.get() + 1);
            let (held, answer) = self
                .answers
                .borrow_mut()
                .pop_front()
                .expect("a prepared answer");
            if held {
                let mut first = true;
                std::future::poll_fn::<(), _>(move |_| {
                    if first {
                        first = false;
                        Poll::Pending
                    } else {
                        Poll::Ready(())
                    }
                })
                .await;
            }
            answer
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }

    fn meta_json() -> Value {
        json!({
            "version": "16.18.1",
            "champions": { "103": { "slug": "Ahri", "name": "Ahri", "title": "", "abilities": {} } },
            "runes": {},
            "spells": {},
        })
    }

    #[test]
    fn an_attempt_inside_the_lock_fails_at_once_and_the_first_one_after_it_starts_the_load() {
        use companion_core::meta_chain::FAILURE_LOCK_MS;

        let meta_backend = HeldMeta {
            answers: RefCell::new(
                [(false, Err("CDN down".to_owned())), (true, Ok(meta_json()))].into(),
            ),
            calls: Cell::new(0),
        };
        let tier_backend = Scripted::new(true, |_, _| Ok(tier_json("SR", 103)));
        let clock = Moved::default();
        let meta = RefCell::new(StaticDataState::knowing_manifest("16.18.1", 0));
        let tier = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);

        // The meta load fails at NOW.
        let first = start_meta(&mut meta.borrow_mut(), "de_DE");
        clock.0.set(NOW);
        wait_immediate(run_meta_chain(&meta, &meta_backend, &clock, "de_DE", first));

        // Inside the lock the attempt fails at once; no meta request goes out.
        let open = meta
            .borrow_mut()
            .open_meta("de_DE", NOW + FAILURE_LOCK_MS - 1);
        assert_eq!(open.began(), None);
        let held = held_fetch(&tier, &tier_backend, &selection, open.start());
        assert!(matches!(
            tier.borrow().shown(),
            TierShown::Failed("CDN down")
        ));
        assert_eq!(meta_backend.calls.get(), 1);
        wait_immediate(held);
        assert!(matches!(
            tier.borrow().shown(),
            TierShown::Failed("CDN down")
        ));

        // Once the lock is over the next attempt starts the load on the spot
        // and joins it; the held meta answer decides it.
        let open = meta.borrow_mut().open_meta("de_DE", NOW + FAILURE_LOCK_MS);
        let restarted = open.began().expect("the ask began a new meta load");
        assert_eq!(open.start(), MetaStart::Chain(restarted));
        tier_backend.park_first.set(true);
        let held = held_fetch(&tier, &tier_backend, &selection, open.start());
        let mut meta_run = std::pin::pin!(run_meta_chain(
            &meta,
            &meta_backend,
            &clock,
            "de_DE",
            restarted
        ));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            meta_run.as_mut().poll(&mut cx).is_pending(),
            "the answer is held"
        );
        assert!(matches!(tier.borrow().shown(), TierShown::Loading));
        wait_immediate(held);
        assert!(
            matches!(tier.borrow().shown(), TierShown::Loading),
            "the answer is in but the meta half is not"
        );
        assert!(!settle_meta_half(&tier, &meta.borrow()));

        clock.0.set(NOW + FAILURE_LOCK_MS + 30);
        wait_immediate(meta_run);
        assert!(settle_meta_half(&tier, &meta.borrow()));
        assert_eq!(shown_champion(&tier.borrow()), Some(103));
        assert_eq!(meta_backend.calls.get(), 2);
    }

    #[test]
    fn only_a_fetch_asks_for_the_meta() {
        let asked = Cell::new(0);
        let ask = || {
            asked.set(asked.get() + 1);
            MetaStart::Chain(7)
        };
        let mut tier: TierListState<TierListPayload> = TierListState::new();
        assert_eq!(meta_half(&tier, "k", false, ask), MetaStart::Chain(7));
        assert_eq!(asked.get(), 1, "an uncached key asks");

        let TierRequest::Fetch { seq } = tier.request("k", false, MetaStart::Loaded) else {
            panic!("fetch");
        };
        tier.apply(
            seq,
            Ok(serde_json::from_value(tier_json("SR", 103)).expect("a tier list")),
        );
        assert_eq!(meta_half(&tier, "k", false, ask), MetaStart::Loaded);
        assert_eq!(
            asked.get(),
            1,
            "a cached key serves the cache and asks nothing"
        );
        assert_eq!(meta_half(&tier, "k", true, ask), MetaStart::Chain(7));
        assert_eq!(asked.get(), 2, "a forced load fetches and asks");
    }

    #[test]
    fn a_retry_inside_the_lock_fails_again_at_once_with_the_same_error() {
        let mut meta = StaticDataState::knowing_manifest("16.18.1", 0);
        let chain = start_meta(&mut meta, "de_DE");
        meta.apply_meta(chain, meta_result(false), NOW);
        let backend = Scripted::new(false, |_, _| Ok(tier_json("SR", 103)));
        let tier = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        for retry in 0..3 {
            let key = selection.cache_key();
            let open = meta.open_meta("de_DE", NOW + 1_000 * retry);
            assert_eq!(open.began(), None, "retry {retry}");
            let TierRequest::Fetch { seq } =
                tier.with_state(|state| state.request(&key, true, open.start()))
            else {
                panic!("a forced load fetches");
            };
            assert!(
                matches!(tier.borrow().shown(), TierShown::Failed("CDN down")),
                "retry {retry}"
            );
            wait_immediate(run_tier_fetch(&tier, &backend, &selection, seq));
            assert!(
                matches!(tier.borrow().shown(), TierShown::Failed("CDN down")),
                "retry {retry}: the fetch answer cannot revive the attempt"
            );
        }
    }

    #[test]
    fn a_malformed_tier_payload_fails_the_list_instead_of_guessing() {
        let backend = Scripted::new(false, |_, _| Ok(json!({ "queue": 5 })));
        let cell = RefCell::new(TierListState::new());
        let selection = selection(TierQueue::Sr);
        let key = selection.cache_key();
        let TierRequest::Fetch { seq } =
            cell.with_state(|state| state.request(&key, false, MetaStart::Loaded))
        else {
            panic!("fetch");
        };
        wait_immediate(run_tier_fetch(&cell, &backend, &selection, seq));
        assert!(matches!(cell.borrow().shown(), TierShown::Failed(_)));
    }

    fn pool_json(name: &str) -> Value {
        json!({
            "aram": [{ "id": 1, "name": name, "tier": "S", "icon": null, "description": null, "topChampions": [] }],
            "arena": [],
            "status": {
                "aram": { "ready": true, "cached": false, "stale": false, "error": null },
                "arena": { "ready": true, "cached": false, "stale": false, "error": null },
            },
        })
    }

    #[test]
    fn a_late_pool_answer_is_dropped_ok_and_err() {
        for late in [Ok(pool_json("Old")), Err("late failure".to_owned())] {
            let late_answer = late.clone();
            let call = Cell::new(0);
            let backend = Scripted::new(true, move |_, _| {
                call.set(call.get() + 1);
                if call.get() == 1 {
                    late_answer.clone()
                } else {
                    Ok(pool_json("New"))
                }
            });
            let cell = RefCell::new(MayhemHub::new());
            let old = cell.with_state(MayhemHub::begin_pool);
            let mut parked = std::pin::pin!(run_pool_refresh(&cell, &backend, old));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(parked.as_mut().poll(&mut cx).is_pending());
            let new = cell.with_state(MayhemHub::begin_pool);
            wait_immediate(run_pool_refresh(&cell, &backend, new));
            wait_immediate(parked);
            let hub = cell.borrow();
            assert_eq!(hub.pool_load(), PoolLoad::Ready, "{late:?}");
            let HubView::Cards { cards, .. } = hub.view("", "Augment") else {
                panic!("the newest pool is on screen");
            };
            assert_eq!(cards[0].name, "New");
        }
    }

    #[test]
    fn the_pool_refresh_takes_no_arguments_and_reads_the_pool_status() {
        let backend = Scripted::new(false, |_, _| {
            let mut pools = pool_json("Partial");
            pools["status"]["arena"]["error"] = json!("blitz.gg: HTTP 503");
            Ok(pools)
        });
        let cell = RefCell::new(MayhemHub::new());
        let seq = cell.with_state(MayhemHub::begin_pool);
        wait_immediate(run_pool_refresh(&cell, &backend, seq));
        assert_eq!(
            backend.calls.borrow()[0],
            ("get_mayhem_tiers".to_owned(), json!({}))
        );
        assert_eq!(cell.borrow().pool_load(), PoolLoad::Partial);
    }

    fn champion_json(name: &str) -> Value {
        json!({
            "source": "blitz.gg", "mode": "aram-mayhem", "championId": 103, "slug": "ahri",
            "augments": [{ "id": 5, "name": name, "tier": "S", "icon": null, "description": null, "topChampions": [] }],
        })
    }

    fn ahri() -> ChampSel {
        ChampSel {
            id: 103,
            name: "Ahri".to_owned(),
            slug: "Ahri".to_owned(),
        }
    }

    #[test]
    fn the_champion_fetch_sends_slug_and_id() {
        let backend = Scripted::new(false, |_, _| Ok(champion_json("Champ Aug")));
        let cell = RefCell::new(MayhemHub::new());
        let seq = cell.with_state(|hub| hub.select_champion(ahri()));
        wait_immediate(run_champion_fetch(&cell, &backend, "Ahri", 103, seq));
        assert_eq!(
            backend.calls.borrow()[0],
            (
                "fetch_mayhem_augments".to_owned(),
                json!({ "slug": "Ahri", "championId": 103 })
            )
        );
        assert_eq!(cell.borrow().champ_load(), ChampLoad::Ready);
    }

    #[test]
    fn a_champion_answer_after_another_pick_is_dropped_ok_and_err() {
        for late in [Ok(champion_json("Ghost")), Err("late failure".to_owned())] {
            let late_answer = late.clone();
            let backend = Scripted::new(true, move |_, args| {
                if args["slug"] == "Ahri" {
                    late_answer.clone()
                } else {
                    Ok(champion_json("Jinx Aug"))
                }
            });
            let cell = RefCell::new(MayhemHub::new());
            let old = cell.with_state(|hub| hub.select_champion(ahri()));
            let mut parked = std::pin::pin!(run_champion_fetch(&cell, &backend, "Ahri", 103, old));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(parked.as_mut().poll(&mut cx).is_pending());

            // Another pick overtakes: only its list may show.
            let jinx = ChampSel {
                id: 222,
                name: "Jinx".to_owned(),
                slug: "Jinx".to_owned(),
            };
            let new = cell.with_state(|hub| hub.select_champion(jinx));
            wait_immediate(run_champion_fetch(&cell, &backend, "Jinx", 222, new));
            wait_immediate(parked);
            let HubView::Cards { cards, .. } = cell.borrow().view("", "Augment") else {
                panic!("the second champion's list is on screen: {late:?}");
            };
            assert_eq!(cards[0].name, "Jinx Aug");
        }
    }

    #[test]
    fn a_champion_answer_after_clear_is_dropped_ok_and_err() {
        for late in [Ok(champion_json("Ghost")), Err("late failure".to_owned())] {
            let backend = Scripted::new(true, move |_, _| late.clone());
            let cell = RefCell::new(MayhemHub::new());
            let seq = cell.with_state(|hub| hub.select_champion(ahri()));
            let mut parked = std::pin::pin!(run_champion_fetch(&cell, &backend, "Ahri", 103, seq));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(parked.as_mut().poll(&mut cx).is_pending());
            cell.with_state(MayhemHub::clear_champion);
            wait_immediate(parked);
            assert_eq!(cell.borrow().champ_load(), ChampLoad::Idle);
            assert!(cell.borrow().champion().is_none());
        }
    }

    fn shown_drawer() -> DrawerState {
        DrawerState {
            entry: Some(AugmentEntry::default()),
            key: Some("mode:7:S".to_owned()),
            hidden: false,
            open: true,
            phase: 4,
        }
    }

    #[test]
    fn closing_slides_the_drawer_out_and_names_the_card_to_focus() {
        let mut drawer = shown_drawer();
        let step = drawer.begin_close().expect("a shown drawer closes");
        assert_eq!(
            step,
            CloseStep {
                phase: 5,
                key: Some("mode:7:S".to_owned())
            }
        );
        assert!(!drawer.open, "the slide-out starts");
        assert!(!drawer.hidden, "the aside hides only after the transition");
        assert!(drawer.entry.is_some(), "the content stays during the slide");
    }

    #[test]
    fn a_hidden_drawer_has_nothing_to_close() {
        let mut drawer = DrawerState::closed();
        assert_eq!(drawer.begin_close(), None);
        assert_eq!(
            drawer.phase, 0,
            "an Escape on a hidden drawer changes nothing"
        );
        assert!(drawer.hidden);
    }

    #[test]
    fn the_delayed_hide_applies_only_to_the_close_that_started_it() {
        let mut drawer = shown_drawer();
        let first = drawer.begin_close().expect("closes").phase;
        // A second press (or a reopen) before the 360 ms are over takes over.
        let second = drawer.begin_close().expect("still shown").phase;
        assert!(!drawer.finish_close(first), "the older hide is retired");
        assert!(!drawer.hidden);
        assert!(drawer.finish_close(second));
        assert_eq!(drawer, DrawerState::closed());
    }
}
