//! The draft board of the live tab (`section#live-draft` of ui/index.html)
//! and the champion select behind it. The session (`companion_core::
//! draft_board`) decides everything; this module carries its requests to the
//! backend and its answers back, and the components paint its view.
//!
//! Every command goes out with the counter of its chain and comes back to
//! the session together with that counter (and the scout row it belongs to),
//! so an answer of a replaced request — success or failure — changes nothing.
//! The two catalog waits of the live recommendation (`LolData.loadMeta`,
//! `LolData.load`) wait on the shared catalog state.

use std::cell::{Cell, RefCell};
#[cfg(test)]
use std::future::Future;
#[cfg(test)]
use std::pin::Pin;
use std::rc::Rc;

use companion_core::champs_model::{rec_region, rec_tier};
use companion_core::draft_board::view::BoardView;
use companion_core::draft_board::{BannerEnv, DraftSession, Effect, Env, Outcome, Request};
use companion_core::i18n::Lang;
use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::TabId;
use companion_ipc::backend::Backend;
use companion_ipc::payloads::recommendations::{RecommendationsPayload, SynergiesPayload};
use companion_ipc::{CommandName, DraftIntelPayload, PickSuggestionsPayload};
use dioxus::prelude::*;
use serde_json::Value;

#[cfg(not(test))]
use dioxus::core::spawn_forever;

use companion_core::champs_model::MetaStart;

use crate::data::static_data::CatalogState;
use crate::settings::log::DiagLog;
use crate::state::{AppBackend, AppState};

mod bans;
pub mod bridges;
mod comp;
mod lane;
mod lobby_scout;
mod pick_advisor;
mod plan;
mod teams;

#[cfg(test)]
mod chain_tests;

pub use bans::{Bans, Spells};
pub use comp::Comp;
pub use lane::{Enemies, Lane};
pub use lobby_scout::LobbyScout;
pub use pick_advisor::PickAdvisor;
pub use plan::LanePlanColumn;
pub use teams::{Img, PickCard, SquareView, Team};

/// The command of a request and the typed check of its answer: a shape the
/// contract does not allow fails like a failed command (the old page would
/// read it loosely; the typed payload stops it at the seam).
fn command_of(request: &Request) -> Option<(CommandName, Value)> {
    match request {
        Request::DraftIntel { args, .. } => Some((CommandName::GetDraftIntel, args.clone())),
        Request::Profile { args, .. } => Some((CommandName::GetProfileFor, args.clone())),
        Request::PickSuggestions { args, .. } => {
            Some((CommandName::GetPickSuggestions, args.clone()))
        }
        Request::Recommendations { args, .. } => {
            Some((CommandName::FetchRecommendations, args.clone()))
        }
        Request::Synergies { args, .. } => Some((CommandName::FetchSynergies, args.clone())),
        Request::Meta { .. } | Request::Items { .. } => None,
    }
}

/// The typed check of an answer: `value` must read as the payload `$ty`;
/// the session gets the answer as it came.
macro_rules! checked {
    ($ty:ty, $value:expr) => {{
        let value = $value;
        serde_json::from_value::<$ty>(value.clone())
            .map(|_| value)
            .map_err(|error| error.to_string())
    }};
}

/// Runs the command of `request` and checks its answer.
pub async fn fetch(backend: &impl Backend, request: &Request) -> Result<Value, String> {
    let Some((command, args)) = command_of(request) else {
        return Err("no command".to_owned());
    };
    let answer = backend.invoke(command, args).await?;
    match request {
        Request::DraftIntel { .. } => checked!(DraftIntelPayload, answer),
        Request::PickSuggestions { .. } => checked!(PickSuggestionsPayload, answer),
        Request::Recommendations { .. } => checked!(RecommendationsPayload, answer),
        Request::Synergies { .. } => checked!(SynergiesPayload, answer),
        _ => Ok(answer),
    }
}

/// Hands the answer of `request` to the session, with the counter (and the
/// scout row) the request was made with.
pub fn settle(
    session: &mut DraftSession,
    request: &Request,
    result: Result<Value, String>,
    env: &Env,
) -> Outcome {
    match request {
        Request::DraftIntel {
            seq,
            champion,
            position,
            ..
        } => session.settle_intel(*seq, champion, position, result, env),
        Request::Profile { seq, row, .. } => session.settle_profile(*seq, *row, result, env),
        Request::PickSuggestions { seq, .. } => session.settle_suggestions(*seq, result, env),
        Request::Recommendations { seq, key, .. } => {
            session.settle_recommendation(*seq, key, result)
        }
        Request::Synergies { seq, key, .. } => session.settle_synergies(*seq, key, result, env),
        Request::Meta { .. } | Request::Items { .. } => Outcome::default(),
    }
}

/// The catalog waits of the live recommendation chain.
#[derive(Debug, Clone, Default, PartialEq)]
struct Waits {
    /// The chain counter and the meta load it joined.
    meta: Vec<(u64, u64)>,
    /// The chain counter, its key and the recommendation it keeps.
    items: Vec<(u64, String, Value)>,
}

/// The page inputs a session call reads, taken at the moment of the call.
pub(crate) struct Inputs {
    assets: companion_core::assets_url::Assets,
    lang: Lang,
    region: String,
    tier: String,
    now_ms: f64,
    live_tab_visible: bool,
    mode: companion_core::shell::Mode,
    rec_pos: String,
    browse_synergies: Option<Value>,
    browse_position: Option<String>,
    last: Option<(i64, String)>,
    recent: Option<i64>,
}

impl Inputs {
    pub(crate) fn of(state: &AppState) -> Self {
        let mut assets = state.data.static_data.state.peek().assets();
        // `LolData.itemVersion`: the snapshot version of the loaded rows.
        assets.item_version = crate::champs::detail::asset_version(state);
        let prefs = state.prefs();
        let prefs = prefs.peek();
        let (browse_synergies, browse_position) = {
            let page = state.data.champs.detail.page.peek();
            (
                page.last_syn.clone(),
                page.last_rec
                    .as_ref()
                    .and_then(|rec| rec.get("position"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            )
        };
        let recent = state
            .profile
            .state
            .peek()
            .displayed
            .as_ref()
            .and_then(|shown| {
                shown
                    .data
                    .matches
                    .as_ref()?
                    .first()?
                    .get("championId")?
                    .as_i64()
            });
        #[cfg(test)]
        let now_ms = state
            .live
            .now_override
            .get()
            .unwrap_or_else(|| crate::profile::now_ms() as f64);
        #[cfg(not(test))]
        let now_ms = crate::profile::now_ms() as f64;
        Self {
            assets,
            lang: state.lang_peek(),
            region: rec_region(prefs.get(PrefKeys::REC_REGION_V1)),
            tier: rec_tier(prefs.get(PrefKeys::REC_TIER_V1)),
            now_ms,
            // `liveTabVisible()`: the document shows and the live tab is active.
            live_tab_visible: !state.live.document_hidden.get()
                && *state.active_tab.peek() == TabId::Live,
            mode: companion_core::shell::normalize_mode(prefs.get(PrefKeys::MODE_V1)),
            rec_pos: state.data.champs.rec_pos.peek().clone(),
            browse_synergies,
            browse_position,
            last: crate::data::champion::last_champ(&mut crate::data::Peek(&prefs))
                .map(|pick| (pick.id, pick.name)),
            recent,
        }
    }

    pub(crate) fn env(&self) -> Env<'_> {
        Env {
            assets: &self.assets,
            lang: self.lang,
            region: &self.region,
            tier: &self.tier,
            now_ms: self.now_ms,
            live_tab_visible: self.live_tab_visible,
            banner: BannerEnv {
                mode: self.mode,
                rec_pos: &self.rec_pos,
                browse_synergies: self.browse_synergies.as_ref(),
                browse_position: self.browse_position.as_deref(),
                last: self.last.as_ref().map(|(id, name)| (*id, name.as_str())),
                recent: self.recent,
            },
        }
    }
}

/// The parked item-wait future the component tests poll by hand.
#[cfg(test)]
type ItemWait = Pin<Box<dyn Future<Output = ()> + 'static>>;

/// The champion select of the main window: the session, its catalog waits and
/// the backend the requests go to.
#[derive(Clone)]
pub struct DraftHandle {
    // The component tests record the requests instead of sending them.
    #[cfg_attr(test, allow(dead_code))]
    backend: Rc<AppBackend>,
    pub session: Signal<DraftSession>,
    waits: Signal<Waits>,
    log: Rc<Cell<Option<DiagLog>>>,
    /// Whether the one-second clock runs.
    ticking: Rc<Cell<bool>>,
    /// `document.hidden`, as the visibility bridge reports it.
    document_hidden: Rc<Cell<bool>>,
    /// A clock the component tests set (`Date.now()`).
    #[cfg(test)]
    pub now_override: Rc<Cell<Option<f64>>>,
    /// The requests issued while no runtime runs them (the component tests).
    #[cfg(test)]
    pub issued: Rc<RefCell<Vec<Request>>>,
    /// The item-wait future for the component tests (so the chain can be polled
    /// by hand after `load_items` is ready).
    #[cfg(test)]
    pub item_wait: Rc<RefCell<Option<ItemWait>>>,
}

impl DraftHandle {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            backend,
            session: Signal::new(DraftSession::new()),
            waits: Signal::new(Waits::default()),
            log: Rc::new(Cell::new(None)),
            ticking: Rc::new(Cell::new(false)),
            document_hidden: Rc::new(Cell::new(false)),
            #[cfg(test)]
            now_override: Rc::new(Cell::new(None)),
            #[cfg(test)]
            issued: Rc::new(RefCell::new(Vec::new())),
            #[cfg(test)]
            item_wait: Rc::new(RefCell::new(None)),
        }
    }

    /// Takes the parked item-wait future so a test can poll it to completion.
    #[cfg(test)]
    pub fn take_item_wait(&self) -> Option<ItemWait> {
        self.item_wait.borrow_mut().take()
    }

    /// The diagnostic log the board writes its `log(...)` lines to.
    pub fn set_log(&self, log: DiagLog) {
        self.log.set(Some(log));
    }

    /// `document.hidden`, as the visibility bridge reported it last.
    pub fn document_hidden(&self) -> bool {
        self.document_hidden.get()
    }

    /// Carries out a session outcome the caller produced.
    pub(crate) fn carry_out_outcome(&self, state: &AppState, outcome: Outcome) {
        self.carry_out(state, outcome);
    }

    /// Runs one session call with the inputs of this moment and carries out
    /// what it asked for.
    fn call(&self, state: &AppState, apply: impl FnOnce(&mut DraftSession, &Env) -> Outcome) {
        let inputs = Inputs::of(state);
        let env = inputs.env();
        let mut session = self.session;
        let outcome = apply(&mut session.write(), &env);
        self.carry_out(state, outcome);
    }

    /// The `gameflow` event.
    pub fn gameflow(&self, state: &AppState, phase: &str) {
        self.call(state, |session, env| session.gameflow(phase, env));
    }

    /// `refreshBannerChampion()` of a page event outside the champ select:
    /// the boot, a mode switch.
    pub fn refresh_banner(&self, state: &AppState) {
        self.call(state, |session, env| {
            session.refresh_banner(env);
            Outcome::default()
        });
    }

    /// `refreshBannerMatchup()` after the Champs page drew its synergies.
    pub fn refresh_banner_matchup(&self, state: &AppState) {
        self.call(state, |session, env| {
            session.refresh_banner_matchup(env);
            Outcome::default()
        });
    }

    /// `updateBanner(id, name)` of a champion selection.
    pub fn select_banner(&self, state: &AppState, id: i64, name: &str) {
        self.call(state, |session, env| {
            session.select_banner(id, name, env);
            Outcome::default()
        });
    }

    /// The document became hidden or visible. Back to visible with the live
    /// tab active, the clock catches up at once (the `visibilitychange`
    /// listener of ui/tab-router.js).
    pub fn set_document_hidden(&self, state: &AppState, hidden: bool) {
        self.document_hidden.set(hidden);
        if !hidden && *state.active_tab.peek() == TabId::Live {
            // The live board's skipped ticks catch up first, then the clock.
            state.board.document_shown(state);
            self.tick(state);
        }
    }

    /// The `champ-select` event, already checked against the typed snapshot.
    pub fn champ_select(&self, state: &AppState, payload: &Value) {
        self.call(state, |session, env| session.champ_select(payload, env));
    }

    /// The `live` event: the banner's snapshot and the match lifecycle.
    pub fn live(&self, state: &AppState, payload: &Value) {
        // The whole listener runs over the session and the live board.
        state.board.live(state, payload);
    }

    /// A language switch (`onI18nApply`).
    pub fn language_changed(&self, state: &AppState) {
        self.call(state, |session, env| {
            session.apply_lang(env);
            Outcome::default()
        });
    }

    /// The champion catalog arrived or changed.
    pub fn catalog_changed(&self, state: &AppState) {
        self.call(state, |session, env| {
            session.catalog_arrived(env);
            Outcome::default()
        });
    }

    /// The pick advisor's row `row` was activated: the champion is selected
    /// and the Champions tab opens.
    pub fn pick_suggestion(&self, state: &AppState, row: usize) {
        let pick = self.session.peek().advisor_pick(row);
        if let Some((id, name)) = pick {
            state.data.champion.select(
                state,
                id,
                &name,
                crate::data::champion::SelectOptions::default(),
            );
            state.switch_tab(TabId::Recs);
        }
    }

    fn log_line(&self, line: &str) {
        crate::state::log_info(line);
        if let Some(log) = self.log.get() {
            log.push(line);
        }
    }

    fn carry_out(&self, state: &AppState, outcome: Outcome) {
        // The live board's renderers of the same calls, then the draft
        // board's visibility hides the no-game hint.
        state.board.after_draft(state, &outcome.live);
        for effect in outcome.effects {
            match effect {
                Effect::Log(line) => self.log_line(&line),
                Effect::SwitchToLive => state.switch_tab(TabId::Live),
                Effect::Pick { id, name } => {
                    // `updateBanner` and `LolData.setCurrentChamp({ id, name })`.
                    let mut stored = serde_json::Map::new();
                    stored.insert("id".to_owned(), id.clone());
                    if let Some(name) = &name {
                        stored.insert("name".to_owned(), name.clone());
                    }
                    state.with_store(|store| {
                        store.write_json(PrefKeys::CURRENT_CHAMP, &Value::Object(stored))
                    });
                    if let Some(id) = id.as_i64().filter(|id| *id != 0) {
                        let name = name.as_ref().and_then(Value::as_str).unwrap_or_default();
                        let mut banner = state.data.champion.banner;
                        banner.set(Some(crate::data::champion::ChampionPick {
                            id,
                            name: name.to_owned(),
                        }));
                    }
                }
                Effect::SkillOrder { champion_id, data } => {
                    state.with_store(|store| {
                        crate::data::builds::set_skill_order(store, Some(champion_id), Some(&data))
                    });
                }
                Effect::MatchContext => self.publish_context(state),
            }
        }
        self.sync_selection(state);
        for request in outcome.requests {
            self.issue(state, request);
        }
        self.ensure_clock(state);
    }

    /// The running match is the context the rest of the window reads: the
    /// banner, the selection rule of `selectChampion` and the overlay
    /// preview's item rules (`activeMatchContext || buildsDataContext()`).
    fn publish_context(&self, state: &AppState) {
        let context = self
            .session
            .peek()
            .effective_context()
            .map(|context| context.item_context());
        state
            .overlay
            .set_facts(|facts| facts.match_context = context);
    }

    /// The champion selection's view of the champ select (`match_context`,
    /// the draft name), moved only when it changed.
    fn sync_selection(&self, state: &AppState) {
        let (context, name) = {
            let session = self.session.peek();
            (
                session.context().map(|context| context.champion_id()),
                session.draft_name().map(str::to_owned),
            )
        };
        let selection = &state.data.champion;
        if *selection.match_context.peek() != context {
            let mut signal = selection.match_context;
            signal.set(context);
        }
        if *selection.draft_name.peek() != name {
            let mut signal = selection.draft_name;
            signal.set(name);
        }
    }

    fn issue(&self, state: &AppState, request: Request) {
        match request {
            Request::Meta { seq } => self.ask_meta(state, seq),
            Request::Items { seq, key, rec } => {
                let this = self.clone();
                let state = state.clone();
                let rec = rec.clone();
                let task = async move {
                    state.data.static_data.load_items().await;
                    // A newer champ select has already moved `liveRecSeq`.
                    if this.session.peek().recommendation_seq() != seq {
                        return;
                    }
                    let mut waits = this.waits;
                    waits.write().items.push((seq, key, rec));
                    this.check_waits(&state);
                };
                #[cfg(not(test))]
                spawn(task);
                #[cfg(test)]
                {
                    self.item_wait.borrow_mut().replace(Box::pin(task));
                }
            }
            request => self.spawn_request(state, request),
        }
    }

    #[cfg(test)]
    fn spawn_request(&self, _state: &AppState, request: Request) {
        self.issued.borrow_mut().push(request);
    }

    #[cfg(not(test))]
    fn spawn_request(&self, state: &AppState, request: Request) {
        let this = self.clone();
        let state = state.clone();
        spawn_forever(async move {
            let result = fetch(this.backend.as_ref(), &request).await;
            this.answer(&state, &request, result);
        });
    }

    /// The answer of one request reaches the session.
    pub fn answer(&self, state: &AppState, request: &Request, result: Result<Value, String>) {
        self.call(state, |session, env| settle(session, request, result, env));
    }

    /// `LolData.loadMeta()`: the chain joins the meta load the catalog serves
    /// the language with.
    fn ask_meta(&self, state: &AppState, seq: u64) {
        match state.data.static_data.open_meta() {
            MetaStart::Loaded => {
                self.call(state, |session, env| session.settle_meta(seq, Ok(()), env))
            }
            MetaStart::Failed(error) => self.call(state, |session, env| {
                session.settle_meta(seq, Err(format!("Error: {error}")), env)
            }),
            MetaStart::Chain(chain) => {
                let mut waits = self.waits;
                waits.write().meta.push((seq, chain));
                self.check_waits(state);
            }
        }
    }

    /// A catalog load the chain waits for completed: the waits that are
    /// served go to the session.
    pub fn check_waits(&self, state: &AppState) {
        let metas: Vec<(u64, Result<(), String>)> = {
            let catalog = state.data.static_data.state.peek();
            self.waits
                .peek()
                .meta
                .iter()
                .filter_map(|(seq, chain)| Some((*seq, catalog.meta_outcome(*chain)?)))
                .collect()
        };
        if !metas.is_empty() {
            let served: Vec<u64> = metas.iter().map(|(seq, _)| *seq).collect();
            let mut waits = self.waits;
            waits.write().meta.retain(|(seq, _)| !served.contains(seq));
            for (seq, outcome) in metas {
                let outcome = outcome.map_err(|error| format!("Error: {error}"));
                self.call(state, |session, env| session.settle_meta(seq, outcome, env));
            }
        }
        let items = match &state.data.static_data.state.peek().items {
            CatalogState::Loading => return,
            CatalogState::Ready(_) => Ok(()),
            CatalogState::Error(error) => Err(format!("Error: {error}")),
        };
        if self.waits.peek().items.is_empty() {
            return;
        }
        let mut waits = self.waits;
        let pending = std::mem::take(&mut waits.write().items);
        for (seq, key, rec) in pending {
            let db = crate::champs::detail::item_db(state);
            let result = match (&items, &db) {
                (Ok(()), None) => Err("Error: get_item_db lieferte keine Items".to_owned()),
                (result, _) => result.clone(),
            };
            let db = db.unwrap_or_default();
            self.call(state, |session, env| {
                session.settle_items(seq, &key, &rec, result, &db, env)
            });
        }
    }

    /// The one-second clock of the phase timer (`setInterval(draftTimerTick,
    /// 1000)`): it runs while the session shows a timer.
    fn ensure_clock(&self, state: &AppState) {
        if self.ticking.get() || !self.session.peek().timer_running() {
            return;
        }
        self.ticking.set(true);
        #[cfg(not(test))]
        {
            let this = self.clone();
            let state = state.clone();
            spawn_forever(async move {
                loop {
                    crate::image::sleep_ms(1000).await;
                    if !this.session.peek().timer_running() {
                        break;
                    }
                    this.call(&state, |session, env| {
                        session.tick(env);
                        Outcome::default()
                    });
                }
                this.ticking.set(false);
            });
        }
        #[cfg(test)]
        {
            let _ = state;
            self.ticking.set(false);
        }
    }

    /// Advances the clock once (`draftTimerTick`): a switch to the live tab,
    /// the document showing again.
    pub fn tick(&self, state: &AppState) {
        if !self.session.peek().timer_running() {
            return;
        }
        self.call(state, |session, env| {
            session.tick(env);
            Outcome::default()
        });
    }
}

/// The board inside the live tab, with the catalog waits and the language
/// switch wired to the session.
#[component]
pub fn DraftBoardHost() -> Element {
    let state = use_context::<AppState>();
    let draft = state.live.clone();
    // The catalog loads the live recommendation waits for.
    {
        let state = state.clone();
        let draft = draft.clone();
        use_effect(move || {
            let catalog = state.data.static_data.state.read();
            let waits = draft.waits.read();
            drop(catalog);
            drop(waits);
            draft.check_waits(&state);
        });
    }
    // A language switch redraws what `onI18nApply` redraws; the first run is
    // the mount.
    {
        let state = state.clone();
        let draft = draft.clone();
        let lang = use_memo({
            let state = state.clone();
            move || state.lang()
        });
        let last = use_hook(|| Rc::new(Cell::new(None::<Lang>)));
        use_effect(move || {
            let lang = lang();
            let previous = last.replace(Some(lang));
            if previous.is_some_and(|previous| previous != lang) {
                draft.language_changed(&state);
            }
        });
    }
    // A catalog that arrives after rows were drawn names them now.
    {
        let state = state.clone();
        let draft = draft.clone();
        let version = use_memo({
            let state = state.clone();
            move || match &state.data.static_data.state.read().meta {
                CatalogState::Ready(meta) => Some(meta.version.clone()),
                _ => None,
            }
        });
        let last = use_hook(|| Rc::new(RefCell::new(None::<Option<String>>)));
        use_effect(move || {
            let version = version();
            let previous = last.replace(Some(version.clone()));
            if previous.is_some_and(|previous| previous != version) && version.is_some() {
                draft.catalog_changed(&state);
            }
        });
    }
    // `LolData.load()` can finish after the recommendation already joined it.
    // The board paints the gold row only once that table is the one in use.
    {
        let state = state.clone();
        let draft = draft.clone();
        let items = use_memo({
            let state = state.clone();
            move || match &state.data.static_data.state.read().items {
                CatalogState::Ready(_) => 1u8,
                CatalogState::Error(_) => 2,
                CatalogState::Loading => 0,
            }
        });
        let last = use_hook(|| Rc::new(Cell::new(0u8)));
        use_effect(move || {
            let items = items();
            if last.replace(items) != items && items != 0 {
                draft.check_waits(&state);
            }
        });
    }
    // A mode switch redraws the banner (`onAppModeChange`); the first run
    // is the mount.
    {
        let state = state.clone();
        let draft = draft.clone();
        let mode = use_memo({
            let state = state.clone();
            move || state.mode()
        });
        let last = use_hook(|| Rc::new(Cell::new(None)));
        use_effect(move || {
            let mode = mode();
            if last
                .replace(Some(mode))
                .is_some_and(|previous| previous != mode)
            {
                draft.refresh_banner(&state);
            }
        });
    }
    // The advisor's keys and the document's visibility.
    bridges::use_advisor_keys(&state);
    bridges::use_document_visibility(&state);
    let lang = state.lang();
    let view = draft.session.read().view(lang);
    let pick = {
        let state = state.clone();
        let draft = draft.clone();
        Callback::new(move |row: usize| draft.pick_suggestion(&state, row))
    };
    rsx! {
        DraftBoard { view, lang, on_pick: pick }
    }
}

/// `section#live-draft`: the board as the view says.
#[component]
pub fn DraftBoard(view: BoardView, lang: Lang, on_pick: Callback<usize>) -> Element {
    let labels = &view.labels;
    rsx! {
        section {
            class: "card full-width draft-board",
            id: "live-draft",
            hidden: !view.visible,
            div { class: "live-card-title-row",
                h2 {
                    span { "data-i18n": "draft.board", "{labels.board}" }
                    " "
                    span { id: "draft-board-tag", class: "tag", "{view.tag}" }
                }
                if let Some(timer) = &view.timer {
                    span { id: "draft-timer", class: "draft-timer",
                        span { class: "draft-timer-phase", "{timer.phase}" }
                        span { class: if timer.low { "draft-timer-clock low" } else { "draft-timer-clock" }, "{timer.clock}" }
                    }
                } else {
                    span { id: "draft-timer", class: "draft-timer", hidden: true }
                }
                span {
                    id: "draft-unknown",
                    class: "draft-unknown",
                    hidden: view.unknown.is_none(),
                    if let Some(unknown) = &view.unknown {
                        "{unknown}"
                    }
                }
            }
            div {
                id: "draft-waiting",
                hidden: view.waiting.is_none(),
                if let Some(waiting) = &view.waiting {
                    "{waiting}"
                }
            }
            PickCard { pick: view.pick.clone(), labels: labels.clone(), epoch: view.epochs.pick }
            Team {
                id: "draft-their-team",
                grid_id: "draft-their-team-grid",
                title_key: "draft.enemy",
                title: labels.enemy.clone(),
                cells: view.their_team.clone(),
                epoch: view.epochs.teams,
            }
            Team {
                id: "draft-my-team",
                grid_id: "draft-my-team-grid",
                title_key: "draft.ally",
                title: labels.ally.clone(),
                cells: view.my_team.clone(),
                epoch: view.epochs.teams,
            }
            Bans { bans: view.bans.clone(), labels: labels.clone(), epoch: view.epochs.bans }
            Spells { spells: view.spells.clone(), epoch: view.epochs.spells }
            PickAdvisor { advisor: view.advisor.clone(), labels: labels.clone(), lang, epoch: view.epochs.advisor, on_pick }
            Lane { lane: view.lane.clone(), epoch: view.epochs.lane }
            Enemies { chips: view.enemies.clone(), label: labels.enemies.clone(), epoch: view.epochs.lane }
            div { class: "draft-columns",
                Comp { comp: view.comp.clone(), labels: labels.clone() }
                LanePlanColumn {
                    shown: view.lane_plan_column,
                    trinket: view.trinket.clone(),
                    plan: view.plan.clone(),
                    labels: labels.clone(),
                }
            }
            LobbyScout { rows: view.scout.clone(), labels: labels.clone(), epoch: view.epochs.scout }
        }
    }
}
