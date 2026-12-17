//! Shared champion browsing for Champs and Builds: the champion head, detail tabs
//! (jump anchors), the empty box and the champion page with its action row,
//! build variants, spells, starting and completed items, the rune board, the
//! skill order, the ProBuilds list and the matchup card.
//!
//! What the page shows and when an answer may show is decided in
//! `companion_core::rec_model` (`DetailPage`): every load carries a sequence
//! number, and an answer of an older load — `Ok` or `Err` — never renders.
//! This module wires the chain to the backend and to the catalog loads and
//! paints the views; the views are built when the old UI builds its DOM, so a
//! catalog that arrives later never moves an image that is already there.
//! A rebuild of a section mounts its content anew, with fresh image attempts
//! (`crate::remount::Remount` over the section's generation).

pub mod actions;
pub mod arena;
pub mod comparison;
pub mod items;
pub mod matchups;
pub mod notes;
pub mod probuilds;
pub mod runes;
pub mod skills;
pub mod spells;
pub mod variants;
#[cfg(any(target_arch = "wasm32", test))]
pub mod web_hooks;

#[cfg(test)]
mod chain_tests;
#[cfg(test)]
mod pro_detail_tests;
#[cfg(test)]
mod remount_tests;

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::champs_model::{rec_region, rec_tier, MetaStart};
use companion_core::i18n::Lang;
use companion_core::items::ItemDb;
use companion_core::notes::{ChampionNotesDocument, NoteError, CHAMPION_NOTES_KEY};
use companion_core::prefs::keys as PrefKeys;
use companion_core::rec_model::{
    browse_context, element_key, element_on, AfterItems, AfterMeta, AfterRec, BodyText,
    BrowseContext, CardView, DetailPage, Diagnostic, EmptyBox, HostView, PageInputs, ProRequest,
    RecRequest, SynRequest,
};
use companion_ipc::backend::Backend;
use companion_ipc::payloads::recommendations::{RecommendationsPayload, SynergiesPayload};
use companion_ipc::payloads::ProBuildsResponse;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::Value;

use super::trends::TrendsContent;
use super::StateCell;
use crate::data::static_data::{CatalogState, StaticDataState};
use crate::i18n_ctx;
use crate::remount::Remount;
use crate::state::{log_info, AppBackend, AppState};

/// The page state with the ProBuilds answer type of the wire.
pub type Page = DetailPage<ProBuildsResponse>;

/// The detail tab that is active (`#champion-detail-tabs`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetailTab {
    #[default]
    Build,
    Runes,
    Matchups,
    Trends,
}

/// What the running load waits for besides its commands: the meta load it
/// joined (`await LolData.loadMeta()`) and the item table (`await
/// LolData.load()`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Waits {
    /// `(seq, chain)`: the load `seq` waits for the meta load `chain`.
    pub(crate) meta: Option<(u64, u64)>,
    /// The load that waits for the item table.
    pub(crate) items: Option<u64>,
    pending_items: Option<u64>,
    pending_meta: Option<u64>,
    pub(super) region_changed: bool,
}

/// The right column's state and its load chain.
#[derive(Clone)]
pub struct DetailHandle {
    backend: Rc<AppBackend>,
    pub page: Signal<Page>,
    pub(crate) waits: Signal<Waits>,
    pub tab: Signal<DetailTab>,
    /// The open ProBuilds row (an accordion: at most one).
    pub pro_open: Signal<Option<usize>>,
}

/// The browse context of `champion` as the page reads it right now
/// (`browseDataContext`).
pub fn context_of(state: &AppState, champion: Option<i64>) -> BrowseContext {
    let prefs = state.prefs();
    let prefs = prefs.peek();
    let rec_pos = state.data.champs.rec_pos.peek().clone();
    let asset_version = asset_version(state);
    browse_context(
        champion,
        companion_core::shell::normalize_mode(prefs.get(PrefKeys::MODE_V1)),
        &rec_pos,
        &rec_region(prefs.get(PrefKeys::REC_REGION_V1)),
        &rec_tier(prefs.get(PrefKeys::REC_TIER_V1)),
        asset_version.as_deref(),
    )
}

/// `LolData.itemVersion || LolData.version` (ui/main.js:1406-1411): the
/// patch of the item table in use, else the newest patch known.
pub(crate) fn asset_version(state: &AppState) -> Option<String> {
    asset_version_of(&state.data.static_data.state.peek())
}

/// [`asset_version`] over the catalogs in use.
pub(crate) fn asset_version_of(loaded: &StaticDataState) -> Option<String> {
    loaded
        .item_version()
        .map(str::to_owned)
        .or_else(|| loaded.latest_patch())
        .filter(|version| !version.is_empty())
}

/// The item table with the shop rules over the loaded rows: the window's
/// shared table, the same the Builds tab reads (the installed table patch,
/// not the patch most retained rows happen to name).
pub fn item_db(state: &AppState) -> Option<Rc<ItemDb>> {
    state.data.static_data.item_db()
}

/// Runs `apply` with the page inputs of this moment: the catalogs, the
/// language, the mode, the lane scope, the rank, the search text and the
/// element switches. The store stays borrowed while `apply` runs, which
/// changes the page and nothing in the store.
pub fn with_inputs<R>(
    state: &AppState,
    db: &ItemDb,
    assets: &Assets,
    apply: impl FnOnce(&PageInputs<'_>) -> R,
) -> R {
    let rec_pos = state.data.champs.rec_pos.peek().clone();
    let input = state.data.champs.rec_input.peek().clone();
    let prefs = state.prefs();
    let store = prefs.peek();
    let on = |elem: &str| element_on(store.get(&element_key(elem)));
    let tier = rec_tier(store.get(PrefKeys::REC_TIER_V1));
    let inputs = PageInputs {
        assets,
        db,
        lang: companion_core::i18n::ui_lang(&store),
        mode: companion_core::shell::normalize_mode(store.get(PrefKeys::MODE_V1)),
        rec_pos: &rec_pos,
        rec_tier: &tier,
        input: &input,
        on: &on,
    };
    apply(&inputs)
}

/// One provider answer, checked against its wire type; the page then reads
/// the JSON the backend sent, so the checked value travels on unchanged.
pub(crate) async fn fetch_checked(
    backend: &impl Backend,
    command: CommandName,
    args: Value,
    check: fn(Value) -> Result<(), serde_json::Error>,
) -> Result<Value, String> {
    let value = backend.invoke(command, args).await?;
    check(value.clone()).map_err(|error| error.to_string())?;
    Ok(value)
}

/// `fetch_recommendations`: the answer must have the shape of the wire type;
/// the page then reads the JSON the backend sent.
pub(crate) async fn fetch_recommendations(
    backend: &impl Backend,
    args: Value,
) -> Result<Value, String> {
    fetch_checked(backend, CommandName::FetchRecommendations, args, |value| {
        serde_json::from_value::<RecommendationsPayload>(value).map(drop)
    })
    .await
}

/// `fetch_probuilds`.
pub(crate) async fn fetch_probuilds(
    backend: &impl Backend,
    args: Value,
) -> Result<ProBuildsResponse, String> {
    let value = backend.invoke(CommandName::FetchProbuilds, args).await?;
    serde_json::from_value::<ProBuildsResponse>(value).map_err(|error| error.to_string())
}

/// `fetch_synergies`, checked against the wire type like the recommendation.
pub(crate) async fn fetch_synergies(backend: &impl Backend, args: Value) -> Result<Value, String> {
    fetch_checked(backend, CommandName::FetchSynergies, args, |value| {
        serde_json::from_value::<SynergiesPayload>(value).map(drop)
    })
    .await
}

/// One provider answer of load `req.seq`, applied with the context of the
/// moment it arrived.
pub(crate) async fn run_rec(
    cell: &impl StateCell<Page>,
    backend: &impl Backend,
    req: RecRequest,
    now: impl Fn() -> BrowseContext,
    lang: impl Fn() -> Lang,
) -> AfterRec {
    let result = fetch_recommendations(backend, req.args).await;
    let now = now();
    let lang = lang();
    cell.with_state(|page| page.rec_settled(req.seq, result, &now, lang))
}

/// One ProBuilds answer of load `req.seq`; `true` when it rendered.
pub(crate) async fn run_pro(
    cell: &impl StateCell<Page>,
    backend: &impl Backend,
    req: ProRequest,
    now: impl Fn() -> BrowseContext,
    clock_ms: impl Fn() -> u64,
    lang: impl Fn() -> Lang,
) -> (bool, Option<String>) {
    let result = fetch_probuilds(backend, req.args).await.map(|response| {
        let rows = response.matches.len();
        (response, rows)
    });
    let failure = result.as_ref().err().cloned();
    let now = now();
    let (now_ms, lang) = (clock_ms(), lang());
    let shown =
        cell.with_state(|page| page.pro_settled(req.seq, &req.key, result, &now, now_ms, lang));
    (shown, failure)
}

/// The JS text of a thrown error in a log line (`"Empfehlungen: " + error`).
fn failure_text(page: &Page) -> Option<String> {
    match &page.empty {
        EmptyBox::Card { card, .. } => card.diagnostic.as_ref().map(|d| d.text.clone()),
        EmptyBox::Hero(_) => None,
    }
}

impl DetailHandle {
    pub(crate) fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            backend,
            page: Signal::new(Page::default()),
            waits: Signal::new(Waits::default()),
            tab: Signal::new(DetailTab::Build),
            pro_open: Signal::new(None),
        }
    }

    /// `loadRecommendations(championId)`.
    pub(crate) fn load(&self, state: &AppState, champion: i64) {
        let now = context_of(state, Some(champion));
        let seq = self.page.with_state(|page| page.begin(champion, now));
        self.waits.with_state(|waits| *waits = Waits::default());
        self.ask_meta(state, seq);
    }

    /// A control of the page asks for a new load of the shown champion (the
    /// lane tabs, the rank, the region, the mode chip, the retry of the error
    /// and unavailable cards).
    pub(crate) fn reload(&self, state: &AppState) {
        let champion = self.page.peek().champion;
        if let Some(champion) = champion {
            self.load(state, champion);
        }
    }

    /// `selectChampion`: the load, the trends view's new context (after the
    /// load emptied the recommendation, so AUTO is AUTO again), the head
    /// without a recommendation and, on a pick (not the start restore), the
    /// build view.
    pub(crate) fn select(&self, state: &AppState, champion: i64, show_build: bool) {
        self.load(state, champion);
        state.data.champs.trends.sync(state);
        self.with_page_inputs(state, |page, inputs| page.update_head(None, inputs));
        if show_build {
            let mut tab = self.tab;
            tab.set(DetailTab::Build);
            state.data.champs.trends.show_build();
        }
    }

    /// A detail tab was chosen: Trends swaps the panel and loads; the others
    /// bring the build panel back and scroll to their section.
    pub(crate) fn show_tab(&self, state: &AppState, view: DetailTab, target: &'static str) {
        let mut current = self.tab;
        current.set(view);
        if view == DetailTab::Trends {
            state.data.champs.trends.open(state);
        } else {
            state.data.champs.trends.show_build();
            actions::scroll_into_view(target);
        }
    }

    fn with_page_inputs<R>(
        &self,
        state: &AppState,
        apply: impl FnOnce(&mut Page, &PageInputs<'_>) -> R,
    ) -> R {
        let assets = state.data.static_data.assets();
        let db = item_db(state).unwrap_or_default();
        let mut page = self.page;
        with_inputs(state, &db, &assets, |inputs| {
            apply(&mut page.write(), inputs)
        })
    }

    /// The load joins the meta load the catalog serves the language with.
    fn ask_meta(&self, state: &AppState, seq: u64) {
        match state.data.static_data.open_meta() {
            MetaStart::Loaded => self.settle_meta(state, seq, Ok(())),
            MetaStart::Failed(error) => self.settle_meta(state, seq, Err(error)),
            MetaStart::Chain(chain) => {
                let mut waits = self.waits;
                waits.write().meta = Some((seq, chain));
                // The load may have completed already.
                self.check_meta(state);
            }
        }
    }

    /// The meta load the running load waits for completed: its outcome goes
    /// to the load.
    pub(crate) fn check_meta(&self, state: &AppState) {
        let Some((seq, chain)) = self.waits.peek().meta else {
            return;
        };
        let Some(outcome) = state.data.static_data.state.peek().meta_outcome(chain) else {
            return;
        };
        let mut waits = self.waits;
        waits.write().meta = None;
        self.settle_meta(state, seq, outcome);
    }

    fn settle_meta(&self, state: &AppState, seq: u64, result: Result<(), String>) {
        let now = context_of(state, self.page.peek().champion);
        let champion = self.page.peek().champion;
        let champ = champion.and_then(|id| {
            let assets = state.data.static_data.assets();
            assets.champs.as_ref()?.get(&id).cloned()
        });
        let lang = state.lang_peek();
        let outcome = self
            .page
            .with_state(|page| page.meta_settled(seq, result, &now, champ.as_ref(), lang));
        match outcome {
            AfterMeta::Stale => {}
            AfterMeta::Restarted(next) => self.ask_meta(state, next),
            AfterMeta::Failed => self.log_failure(),
            AfterMeta::Proceed { pro, rec } => {
                // The load empties the pro list (`proHost.innerHTML = ""`):
                // no row of the old list stays open, also not for Escape.
                let mut open = self.pro_open;
                open.set(None);
                if let Some(pro) = pro {
                    self.spawn_pro(state, pro);
                }
                self.spawn_rec(state, rec);
            }
        }
    }

    fn log_failure(&self) {
        if let Some(text) = failure_text(&self.page.peek()) {
            log_info(&format!("Empfehlungen: {text}"));
        }
    }

    fn spawn_rec(&self, state: &AppState, req: RecRequest) {
        let this = self.clone();
        let state = state.clone();
        dioxus::core::spawn_forever(async move {
            let backend = this.backend.clone();
            let champion = this.page.peek().champion;
            let seq = req.seq;
            let after = run_rec(
                &this.page,
                backend.as_ref(),
                req,
                || context_of(&state, champion),
                || state.lang_peek(),
            )
            .await;
            let active = state.data.champs.browsing(&state);
            match after {
                AfterRec::WaitItems if !active => {
                    this.waits
                        .with_state(|waits| waits.pending_items = Some(seq));
                }
                AfterRec::Restarted(next) if !active => {
                    this.waits
                        .with_state(|waits| waits.pending_meta = Some(next));
                }
                AfterRec::WaitItems => this.ask_items(&state, seq),
                AfterRec::Restarted(next) => this.ask_meta(&state, next),
                AfterRec::Failed => this.log_failure(),
                AfterRec::Stale | AfterRec::Unavailable => {}
            }
        });
    }

    fn spawn_pro(&self, state: &AppState, req: ProRequest) {
        let this = self.clone();
        let state = state.clone();
        dioxus::core::spawn_forever(async move {
            let backend = this.backend.clone();
            let champion = this.page.peek().champion;
            let (shown, failure) = run_pro(
                &this.page,
                backend.as_ref(),
                req,
                || context_of(&state, champion),
                crate::builds::wall_clock_ms,
                || state.lang_peek(),
            )
            .await;
            if shown {
                // A new list starts collapsed with every row closed.
                let mut open = this.pro_open;
                open.set(None);
                if let Some(error) = failure {
                    log_info(&format!("Pro match data: {error}"));
                }
            }
        });
    }

    /// `await LolData.load()` of `loadRecommendations` (ui/main.js:2357): the
    /// item table is checked again when its time is up (a partial table after
    /// a minute, a fallback after its block, a new patch), a load on its way
    /// is awaited, and only then does the load wait for the table it reads.
    /// A newer load replacing this one meanwhile makes `items_settled` drop
    /// the held answer (`if (seq !== recSeq) return`).
    fn ask_items(&self, state: &AppState, seq: u64) {
        let this = self.clone();
        let state = state.clone();
        dioxus::core::spawn_forever(async move {
            state.data.static_data.load_items().await;
            // A newer load owns the wait now; this answer is dropped.
            if !this.page.peek().is_current(seq) {
                return;
            }
            let mut waits = this.waits;
            waits.write().items = Some(seq);
        });
    }

    /// The item table the running load waits for settled.
    pub(crate) fn check_items(&self, state: &AppState) {
        let Some(seq) = self.waits.peek().items else {
            return;
        };
        let result = match &state.data.static_data.state.peek().items {
            CatalogState::Loading => return,
            CatalogState::Ready(_) => Ok(()),
            CatalogState::Error(error) => Err(error.clone()),
        };
        let mut waits = self.waits;
        waits.write().items = None;
        self.settle_items(state, seq, result);
    }

    fn settle_items(&self, state: &AppState, seq: u64, result: Result<(), String>) {
        let champion = self.page.peek().champion;
        let now = context_of(state, champion);
        // The table the rules read; without the rows the load fails like a
        // failed item load.
        let db = item_db(state);
        let result = match (result, &db) {
            (Ok(()), None) => Err("get_item_db lieferte keine Items".to_owned()),
            (result, _) => result,
        };
        // The default table is only a placeholder: a missing table was
        // turned into an error above, and the error path never reads it.
        let db = db.unwrap_or_default();
        let assets = state.data.static_data.assets();
        let mut page = self.page;
        let outcome = with_inputs(state, &db, &assets, |inputs| {
            page.write().items_settled(seq, result, &now, inputs)
        });
        match outcome {
            AfterItems::Rendered { syn } => {
                // `renderLivePanel(rec, champ)` follows the page's render.
                state.board.browse_rendered(state);
                // `renderRecommendations` hands the trends view the lane the
                // provider resolved.
                state.data.champs.trends.sync(state);
                if let Some(syn) = syn {
                    self.spawn_syn(state, syn);
                }
            }
            AfterItems::Restarted(next) => self.ask_meta(state, next),
            AfterItems::Failed => self.log_failure(),
            AfterItems::Stale => {}
        }
    }

    fn spawn_syn(&self, state: &AppState, req: SynRequest) {
        let this = self.clone();
        let state = state.clone();
        dioxus::core::spawn_forever(async move {
            let (seq, key, args) = (req.seq, req.key, req.args);
            let result = fetch_synergies(this.backend.as_ref(), args).await;
            let champion = this.page.peek().champion;
            let now = context_of(&state, champion);
            let failure = result.as_ref().err().cloned();
            let current = this.page.peek().is_current(seq) && key == now.key(true);
            let assets = state.data.static_data.assets();
            let db = item_db(&state).unwrap_or_default();
            let mut page = this.page;
            let rendered = with_inputs(&state, &db, &assets, |inputs| {
                page.write().syn_settled(seq, &key, result, &now, inputs)
            });
            if let (Some(error), true) = (failure, current) {
                log_info(&format!("Synergien: {error}"));
            }
            // `renderSynergies` draws the live matchups and ends with
            // `refreshBannerMatchup()`.
            if rendered {
                state.board.matchups_input_changed(&state);
                state.live.refresh_banner_matchup(&state);
            }
        });
    }

    /// `applyElementVisibility()`.
    pub(crate) fn apply_visibility(&self, state: &AppState) {
        self.with_page_inputs(state, |page, inputs| {
            page.apply_visibility(inputs.mode, inputs.rec_pos, inputs.on);
        });
        // The live matchups follow the switch at once.
        state.board.matchups_input_changed(state);
    }

    /// `onAppModeChange`: reset alternate Build navigation, update section
    /// visibility, and reload the shown champion in the new mode.
    pub(crate) fn mode_changed(&self, state: &AppState) {
        if *state.active_tab.peek() == companion_core::shell::TabId::Builds {
            let mut tab = self.tab;
            tab.set(DetailTab::Build);
        }
        self.reload(state);
        self.apply_visibility(state);
    }

    /// The statements of `onI18nApply` for the column.
    pub(crate) fn language_changed(&self, state: &AppState) {
        self.with_page_inputs(state, |page, inputs| page.language_changed(inputs));
    }
}

/// The right column: `.champs-right` of ui/index.html.
#[component]
pub fn DetailColumn(#[props(default = false)] builds: bool) -> Element {
    let state = use_context::<AppState>();
    if !crate::data::tab_visible(&state) {
        return rsx! {};
    }
    rsx! { DetailContent { builds } }
}

pub(crate) fn use_detail(state: &AppState) {
    let detail = state.data.champs.detail.clone();
    super::trends::use_route(state);
    use_context_provider(notes::Drafts::new);

    // A champion pick (search, quick pick, tier row) and the start restore
    // load the champion; a pick also shows the build view.
    {
        let state = state.clone();
        let detail = detail.clone();
        let previous = use_hook(|| Rc::new(RefCell::new(0_u64)));
        use_effect(move || {
            if !state.data.champs.browsing(&state) {
                return;
            }
            let (count, show_build) = *state.data.champion.picks.read();
            if count == *previous.borrow() {
                return;
            }
            *previous.borrow_mut() = count;
            let Some(pick) = state.data.champion.current.peek().clone() else {
                return;
            };
            if show_build && *state.active_tab.peek() == companion_core::shell::TabId::Recs {
                let mut details = state.data.champs.show_details;
                details.set(true);
            }
            detail.select(&state, pick.id, show_build);
        });
    }

    // The meta load and the item table the running load waits for.
    {
        let state = state.clone();
        let detail = detail.clone();
        use_effect(move || {
            // A hidden tab may finish its provider request, but it must not
            // start catalog work until its recommendation surface is active.
            if !state.data.champs.browsing(&state) {
                return;
            }
            let waits = *detail.waits.read();
            if waits.region_changed {
                // The reload clears both the resolved AUTO lane and the old waits.
                detail
                    .waits
                    .with_state(|waits| waits.region_changed = false);
                state.data.champs.trends.sync(&state);
                detail.reload(&state);
            } else if let Some(seq) = waits.pending_meta {
                detail.waits.with_state(|waits| waits.pending_meta = None);
                detail.ask_meta(&state, seq);
            } else if let Some(seq) = waits.pending_items {
                detail.waits.with_state(|waits| waits.pending_items = None);
                detail.ask_items(&state, seq);
            } else if waits.meta.is_some() || waits.items.is_some() {
                drop(state.data.static_data.state.read());
                detail.check_meta(&state);
                detail.check_items(&state);
            }
        });
    }

    // A language switch redraws what `onI18nApply` redraws. The first run is
    // the mount.
    {
        let detail = detail.clone();
        super::use_visible_language(state, move |state| detail.language_changed(state));
    }

    #[cfg(any(target_arch = "wasm32", test))]
    web_hooks::use_web_hooks(state);
}

#[component]
pub(crate) fn DetailContent(builds: bool) -> Element {
    let state = use_context::<AppState>();
    let detail = state.data.champs.detail.clone();
    let lang = state.lang();
    let page = detail.page.read();
    let head = page.head.clone();
    let applied = page.applied.clone();
    let content_hidden = page.content_hidden;
    let empty_hidden = page.empty_hidden;
    let empty = page.empty.clone();
    let arena_build = arena::build(builds, &page).is_some();
    let view = page.view.as_ref();
    // The shortcut must point at a rendered section, including after
    // customization, and its label names the section it scrolls to.
    let shortcut = if content_hidden || arena_build {
        None
    } else if applied.runes_view_controls == "sec-runes" {
        (!applied.is_hidden("runes")).then_some(("sec-runes", applied.runes_view_key))
    } else if !applied.is_hidden("variants")
        && matches!(view.map(|v| &v.variants), Some(HostView::Content(_)))
    {
        Some(("rec-variants-sec", applied.runes_view_key))
    } else if !applied.is_hidden("completed")
        && matches!(view.map(|v| &v.completed), Some(HostView::Content(items)) if items.tiers.is_some())
    {
        Some(("rec-completed", "items.completed"))
    } else {
        None
    };
    let save_hidden = content_hidden || arena_build || view.is_none_or(|view| view.save_hidden);
    let meta = page.meta.clone();
    let head_gen = page.head_gen;
    let notes_champion = page.champion;
    drop(page);
    let tab = match (builds, *detail.tab.read()) {
        (true, DetailTab::Runes) if shortcut.is_some() => DetailTab::Runes,
        (true, _) => DetailTab::Build,
        (false, DetailTab::Trends) => DetailTab::Trends,
        (false, _) => DetailTab::Matchups,
    };
    let trends = tab == DetailTab::Trends;
    let busy = if state.data.champs.trends.page.read().busy {
        "true"
    } else {
        "false"
    };

    let live_state = state.clone();
    let save_state = state.clone();
    rsx! {
        div { class: "champs-right",
            div { id: "rec-champion-head", class: "rec-champion-head", hidden: head.hidden,
                // The icon is built at each head update, like `setImgSrc` in
                // `updateRecChampionHead`.
                Remount { epoch: head_gen,
                    crate::image::FallbackImg {
                        id: Some("rec-champion-icon".to_owned()),
                        class: "rec-champion-icon".to_owned(),
                        title: String::new(),
                        primary: head.icon.clone(),
                    }
                }
                div { class: "rec-champion-copy",
                    strong { id: "rec-champion-name", "{head.name}" }
                    span { id: "rec-champion-context", "{head.context}" }
                }
                div { class: "rec-champion-actions",
                    if builds {
                    button {
                        id: "rec-act-save",
                        class: "adopt-primary",
                        hidden: save_hidden,
                        "data-i18n": "rec.adopt",
                        title: i18n_ctx::tr(lang, "rec.adopt").into_owned(),
                        onclick: move |_| actions::save_as_build(&save_state),
                        {i18n_ctx::tr(lang, "rec.adopt").as_ref()}
                    }
                    }
                    button {
                        id: "rec-act-live",
                        class: "mini",
                        "data-i18n": "rec.actions.useLive",
                        onclick: move |_| live_state.switch_tab(companion_core::shell::TabId::Live),
                        {i18n_ctx::tr(lang, "rec.actions.useLive").as_ref()}
                    }
                }
            }
            if !builds { NotesSection { champion_id: notes_champion, lang } }
            DetailTabs { builds, shortcut, matchups_hidden: applied.matchups_view_hidden, tab, lang }
            EmptyBoxView { empty, hidden: empty_hidden, lang }
            div { id: "rec-content", hidden: content_hidden,
                div { class: "rec-action-row", id: "rec-action-row",
                    div { class: "rec-action-meta", id: "rec-action-meta",
                        "{meta.text}"
                        if let Some(provenance) = meta.provenance.clone() {
                            details { class: "data-provenance",
                                summary { "{provenance.summary}" }
                                dl { class: "data-provenance-list",
                                    for (dt , dd) in provenance.rows {
                                        dt { "{dt}" }
                                        dd { "{dd}" }
                                    }
                                }
                            }
                        }
                    }
                    if builds { actions::ActionButtons { lang } }
                }
                if builds {
                    comparison::SourceComparison { lang }
                    div { id: "champion-build-panel",
                        div { class: "loadout-split champion-loadout",
                            if arena_build {
                                arena::ArenaBuild { lang }
                            } else {
                            div { class: "champion-loadout-right",
                                variants::VariantsSection { lang }
                                spells::SpellsSection { lang }
                                items::StarterSection { lang }
                                items::CompletedSection { lang }
                            }
                            div { class: "champion-loadout-left",
                                runes::RunesSection { lang }
                                skills::SkillsSection { lang }
                            }
                            }
                        }
                        probuilds::ProBuildsSection { lang }
                    }
                } else {
                    div { id: "champion-matchups-panel", hidden: trends,
                        if !trends { matchups::MatchupsSection { lang } }
                    }
                    section {
                        id: "champion-trends-panel",
                        class: "champion-trends",
                        role: "region",
                        "aria-labelledby": "champion-view-trends",
                        "aria-busy": "{busy}",
                        hidden: !trends,
                        if trends && !content_hidden { TrendsContent {} }
                    }
                }
            }
        }
    }
}

/// Applies one notebook edit to the stored document text: the value is
/// re-read and parsed fail-closed by the caller, applied through
/// `companion_core::notes` here, and only the validated result is written
/// back. A malformed stored value rejects every edit, so a foreign value
/// is never overwritten blind; a validation failure changes nothing.
pub(crate) fn apply_notes_edit(
    raw: Option<&str>,
    edit: &notes::NotesEdit,
) -> Result<String, NoteError> {
    let document = match raw {
        None => ChampionNotesDocument::empty(),
        Some(text) => ChampionNotesDocument::parse_str(text)?,
    };
    let next = match edit {
        notes::NotesEdit::General {
            champion_id,
            build,
            strategy,
        } => document
            .set_build(*champion_id, build.as_deref())?
            .set_strategy(*champion_id, strategy.as_deref())?,
        notes::NotesEdit::Matchup {
            champion_id,
            enemy_id,
            text,
        } => document.set_matchup(*champion_id, *enemy_id, text.as_deref())?,
        notes::NotesEdit::RemoveChampion { champion_id } => document.remove_champion(*champion_id),
    };
    next.to_json_string()
}

/// Independent of the recommendation load: offline notes stay editable.
#[component]
fn NotesSection(champion_id: Option<i64>, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let prefs = state.prefs();
    let writer = state.clone();
    let on_apply = use_callback(move |edit: notes::NotesEdit| -> notes::SaveResult {
        // Merge at click time and drop the mirror borrow before the optimistic write.
        let result = apply_notes_edit(prefs.peek().get(CHAMPION_NOTES_KEY), &edit);
        let text = match result {
            Ok(text) => text,
            Err(error) => return Box::pin(std::future::ready(Err(error))),
        };
        let ticket = writer.store_set_tracked(CHAMPION_NOTES_KEY, &text);
        Box::pin(async move { ticket.await.map_err(|_| NoteError::WriteFailed) })
    });
    let Some(champion_id) = champion_id.filter(|id| *id > 0) else {
        return rsx! {};
    };
    let (stored, malformed) = match prefs.read().get(CHAMPION_NOTES_KEY) {
        None => (None, false),
        Some(text) => match ChampionNotesDocument::parse_str(text) {
            Ok(document) => (document.get(champion_id), false),
            Err(_) => (None, true),
        },
    };
    let assets = state.data.static_data.assets();
    let enemies: Vec<(i64, String)> = assets
        .champs
        .as_ref()
        .map(|champs| {
            champs
                .iter()
                .filter(|(id, _)| **id > 0)
                .map(|(id, champ)| (*id, champ.name.clone()))
                .collect()
        })
        .unwrap_or_default();
    rsx! {
        notes::ChampionNotesEditor { champion_id, stored, malformed, enemies, lang, on_apply }
    }
}

/// The detail tabs: Build, Runes (Variants in the alternate modes) and
/// Matchups scroll to their section; Trends swaps the panel.
#[component]
fn DetailTabs(
    builds: bool,
    shortcut: Option<(&'static str, &'static str)>,
    matchups_hidden: bool,
    tab: DetailTab,
    lang: Lang,
) -> Element {
    let state = use_context::<AppState>();
    let detail = state.data.champs.detail.clone();
    let label = i18n_ctx::tr(lang, "champions.detailNav").into_owned();
    let button = |view: DetailTab,
                  id: &'static str,
                  controls: &'static str,
                  key: &'static str,
                  hidden: bool| {
        let active = tab == view;
        let state = state.clone();
        let detail = detail.clone();
        rsx! {
            button {
                class: if active { "inner-tab active" } else { "inner-tab" },
                "type": "button",
                id: "{id}",
                "aria-current": if active { Some("page") } else { None },
                "aria-controls": if !builds && view == DetailTab::Build { Some("tab-builds") } else if tab == DetailTab::Trends && view != DetailTab::Trends { None } else { Some(controls) },
                "aria-expanded": if view == DetailTab::Trends { Some(if active { "true" } else { "false" }) } else { None },
                "data-champion-view": match view { DetailTab::Build => "build", DetailTab::Runes => "runes", DetailTab::Matchups => "matchups", DetailTab::Trends => "trends" },
                "data-i18n": "{key}",
                hidden,
                onclick: move |_| {
                    if !builds && view == DetailTab::Build {
                        let mut surface = state.data.builds_view;
                        surface.set(crate::builds::BuildsView::Recommendations);
                        let mut selected = detail.tab;
                        selected.set(DetailTab::Build);
                        state.data.champs.trends.show_build();
                        state.switch_tab(companion_core::shell::TabId::Builds);
                    } else {
                        detail.show_tab(&state, view, controls);
                    }
                },
                {i18n_ctx::tr(lang, key).as_ref()}
            }
        }
    };
    rsx! {
        nav {
            class: "champion-inner-tabs",
            id: "champion-detail-tabs",
            "aria-label": "{label}",
            "data-i18n-aria": "champions.detailNav",
            {button(DetailTab::Build, "champion-view-build", "champion-build-panel", "champions.view.build", false)}
            if builds {
                {button(
                    DetailTab::Runes,
                    "champion-view-runes",
                    shortcut.map_or("champion-build-panel", |(target, _)| target),
                    shortcut.map_or("champions.view.runes", |(_, key)| key),
                    shortcut.is_none(),
                )}
            } else {
            {button(DetailTab::Matchups, "champion-view-matchups", "sec-matchups", "champions.view.matchups", matchups_hidden)}
                {button(DetailTab::Trends, "champion-view-trends", "champion-trends-panel", "champions.view.trends", false)}
            }
        }
    }
}

/// `#rec-empty`: the hero, or a state card with its diagnostics.
#[component]
fn EmptyBoxView(empty: EmptyBox, hidden: bool, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    match empty {
        EmptyBox::Hero(drawn) => rsx! {
            div { id: "rec-empty", class: "rec-empty rec-empty-hero", hidden,
                svg {
                    view_box: "0 0 24 24",
                    width: "44",
                    height: "44",
                    class: "rec-empty-icon",
                    "aria-hidden": "true",
                    circle { cx: "11", cy: "11", r: "7" }
                    path { d: "M21 21l-4.3-4.3" }
                }
                div { class: "rec-empty-title", {i18n_ctx::tr(drawn, "rec.emptyTitle").as_ref()} }
                div { class: "rec-empty-text", {i18n_ctx::tr(drawn, "rec.empty").as_ref()} }
            }
        },
        EmptyBox::Card { card, diagnostics } => {
            let retry_state = state.clone();
            rsx! {
                div { id: "rec-empty", class: "rec-empty", hidden,
                    CardPaint {
                        card,
                        lang,
                        on_action: move |_| retry_state.data.champs.detail.reload(&retry_state),
                    }
                    for diagnostic in diagnostics {
                        DiagnosticDetails { diagnostic }
                    }
                }
            }
        }
    }
}

/// The diagnostics disclosure of a state card or the empty box.
#[component]
fn DiagnosticDetails(diagnostic: Diagnostic) -> Element {
    rsx! {
        details { class: "data-provenance",
            summary { "{diagnostic.summary}" }
            pre { class: "provider-diagnostic", "{diagnostic.text}" }
        }
    }
}

/// A state card of the page (`stateCard`), with a body written once, the
/// action button and the diagnostics disclosure where the old UI adds them.
#[component]
pub(crate) fn CardPaint(
    card: CardView,
    lang: Lang,
    on_action: Option<EventHandler<()>>,
) -> Element {
    let title = i18n_ctx::tr(lang, card.title_key).into_owned();
    rsx! {
        div { class: "state-card state-card--{card.kind}", role: card.role(),
            span { class: "state-card-label", "data-i18n": card.title_key, "{title}" }
            match card.body.clone() {
                Some(BodyText::Key(key)) => rsx! {
                    p { class: "state-card-body", "data-i18n": key, {i18n_ctx::tr(lang, key).as_ref()} }
                },
                Some(BodyText::Frozen { tag: "div", text }) => rsx! { div { class: "state-card-body", "{text}" } },
                Some(BodyText::Frozen { text, .. }) => rsx! { p { class: "state-card-body", "{text}" } },
                None => rsx! {},
            }
            if let Some(key) = card.action_key {
                button {
                    class: "mini",
                    "data-i18n": key,
                    onclick: move |_| {
                        if let Some(handler) = on_action {
                            handler.call(());
                        }
                    },
                    {i18n_ctx::tr(lang, key).as_ref()}
                }
            }
            if let Some(diagnostic) = card.diagnostic.clone() {
                DiagnosticDetails { diagnostic }
            }
        }
    }
}

/// The hide button of a section in the edit mode (`card-hide-btn`).
#[component]
pub(crate) fn HideButton(elem: &'static str, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let label = i18n_ctx::tr(lang, "customize.hideWidget").into_owned();
    rsx! {
        button {
            class: "card-hide-btn",
            "type": "button",
            title: "{label}",
            "data-i18n-title": "customize.hideWidget",
            "aria-label": "{label}",
            "data-i18n-aria": "customize.hideWidget",
            onclick: move |_| {
                if !*state.data.champs.editing.peek() {
                    return;
                }
                state.store_set(&element_key(elem), "0");
                state.data.champs.detail.apply_visibility(&state);
                log_info(&format!("Anzeige {elem}: aus"));
            },
            "\u{2715}"
        }
    }
}

#[cfg(test)]
mod notes_host_tests {
    use super::apply_notes_edit;
    use crate::champs::detail::notes::NotesEdit;
    use companion_core::notes::{ChampionNotesDocument, NoteError};

    #[test]
    fn an_edit_applies_to_a_freshly_read_document_and_merges() {
        let raw = r#"{"103":{"build":"old build","matchups":{"86":"vs Garen"}}}"#;
        let text = apply_notes_edit(
            Some(raw),
            &NotesEdit::General {
                champion_id: 103,
                build: Some("new build".to_owned()),
                strategy: Some("track the jungler".to_owned()),
            },
        )
        .expect("the edit applies");
        let document = ChampionNotesDocument::parse_str(&text).expect("the result parses");
        let note = document.get(103).expect("the champion's note");
        assert_eq!(note.build.as_deref(), Some("new build"));
        assert_eq!(note.strategy.as_deref(), Some("track the jungler"));
        // The matchup the edit did not touch survives the merge.
        assert_eq!(note.matchups.get(&86).map(String::as_str), Some("vs Garen"));
    }

    #[test]
    fn a_malformed_stored_document_rejects_every_edit_fail_closed() {
        for edit in [
            NotesEdit::General {
                champion_id: 103,
                build: Some("x".to_owned()),
                strategy: None,
            },
            NotesEdit::Matchup {
                champion_id: 103,
                enemy_id: 86,
                text: Some("x".to_owned()),
            },
            NotesEdit::RemoveChampion { champion_id: 103 },
        ] {
            assert_eq!(
                apply_notes_edit(Some("not json"), &edit),
                Err(NoteError::MalformedDocument),
                "{edit:?}"
            );
            assert_eq!(
                apply_notes_edit(Some(r#"{"103":{"build":42}}"#), &edit),
                Err(NoteError::MalformedDocument),
                "{edit:?}"
            );
        }
    }

    #[test]
    fn an_absent_document_starts_empty_and_a_removal_clears_it() {
        let text = apply_notes_edit(
            None,
            &NotesEdit::Matchup {
                champion_id: 103,
                enemy_id: 86,
                text: Some("poke early".to_owned()),
            },
        )
        .expect("the first note applies");
        let cleared =
            apply_notes_edit(Some(&text), &NotesEdit::RemoveChampion { champion_id: 103 })
                .expect("the removal applies");
        assert_eq!(cleared, "{}");
    }
}
