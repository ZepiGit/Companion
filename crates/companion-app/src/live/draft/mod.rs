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

use super::alternate::ProLoad;
use companion_core::champs_model::{rec_region, rec_tier};
use companion_core::draft_board::view::BoardView;
use companion_core::draft_board::{BannerEnv, DraftSession, Effect, Env, Outcome, Request};
use companion_core::i18n::Lang;
use companion_core::notes::{
    visible_enemy_ids, ChampionNotesDocument, NoteContext, VisibleNotes, CHAMPION_NOTES_KEY,
};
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
mod choices;
mod comp;
mod lane;
mod lobby_scout;
pub mod note_summary;
mod pick_advisor;
mod plan;
mod teams;

#[cfg(test)]
mod chain_tests;

use bans::{Bans, Spells};
use choices::{Choices, ChoicesState};
use comp::Comp;
use lane::{Enemies, Lane};
use lobby_scout::LobbyScout;
use pick_advisor::PickAdvisor;
use plan::LanePlanColumn;
pub use teams::Img;
use teams::{PickCard, Team};

/// The Live view unmounts between tabs; its choices belong to the match.
#[derive(Default)]
pub(super) struct LiveChoices {
    pub context: Option<String>,
    pub variant_ids: Option<Value>,
    pub pro_match: Option<String>,
    pub pro: ProLoad,
}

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
pub(crate) async fn fetch(backend: &impl Backend, request: &Request) -> Result<Value, String> {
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
pub(crate) fn settle(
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
    assets: Rc<companion_core::assets_url::Assets>,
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
        // `LolData.itemVersion`: the snapshot version of the loaded rows,
        // shared with the other surfaces unless it differs from theirs.
        let assets = state.data.static_data.page_assets();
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
            live_tab_visible: live_tab_shown(state),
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

/// `liveTabVisible()`: the document shows and the live tab is active.
pub(crate) fn live_tab_shown(state: &AppState) -> bool {
    !state.live.document_hidden() && *state.active_tab.peek() == TabId::Live
}

/// The rendering counterpart of `live_tab_shown`, subscribed only to the gates.
pub(super) fn live_tab_visible(state: &AppState) -> bool {
    *state.active_tab.read() == TabId::Live && !*state.live.document_hidden.read()
}

fn skill_panel_needs_order(state: &AppState) -> bool {
    use companion_core::overlay::profiles::{resolve_stored, LiveContextRef, PROFILES_KEY};
    use companion_core::overlay_cards::registry::read_switch;

    let session = state.live.session.peek();
    let Some(live) = session
        .live()
        .filter(|live| session.in_game() && companion_core::truthy(&live["abilities"]))
    else {
        return false;
    };
    if !state
        .overlay
        .peek(|model| model.control.control.is_enabled())
    {
        return false;
    }
    let prefs = state.prefs();
    let prefs = prefs.peek();
    read_switch(prefs.get(PrefKeys::SKILLS_V1), true)
        && !prefs.get(PROFILES_KEY).is_some_and(|raw| {
            resolve_stored(Some(raw), &LiveContextRef::from_live(live))
                .effective
                .is_hidden("skills")
        })
}

fn recommendation_needed(state: &AppState) -> bool {
    live_tab_shown(state) || skill_panel_needs_order(state)
}

fn request_needed(state: &AppState, request: &Request) -> bool {
    live_tab_shown(state)
        || (matches!(
            request,
            Request::Meta { .. } | Request::Recommendations { .. } | Request::Items { .. }
        ) && skill_panel_needs_order(state))
}

// The native skill panel can be the only consumer, even before Live first paints.
pub(super) fn use_recommendation_waits(state: &AppState) {
    let state = state.clone();
    let overlay = state.overlay.clone();
    let master = use_memo(move || overlay.read(|model| model.control.control.is_enabled()));
    use_effect(move || {
        if !live_tab_visible(&state) {
            if !state.live.session.read().in_game() || !master() {
                return;
            }
            drop(state.prefs().read());
        }
        state.live.resume_requests(&state);
        let waits = state.live.waits.read();
        if waits.meta.is_empty() && waits.items.is_empty() {
            return;
        }
        drop(waits);
        if !recommendation_needed(&state) {
            return;
        }
        drop(state.data.static_data.state.read());
        state.live.check_waits(&state);
    });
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
    pub(super) choices: Signal<ChoicesState>,
    waits: Signal<Waits>,
    log: Rc<Cell<Option<DiagLog>>>,
    /// Whether the one-second clock runs.
    #[cfg(not(test))]
    clock: Rc<Cell<Option<dioxus::core::Task>>>,
    /// `document.hidden`, as the visibility bridge reports it.
    pub(super) document_hidden: Signal<bool>,
    /// A clock the component tests set (`Date.now()`).
    #[cfg(test)]
    now_override: Rc<Cell<Option<f64>>>,
    /// The requests issued while no runtime runs them (the component tests).
    #[cfg(test)]
    issued: Rc<RefCell<Vec<Request>>>,
    /// The item-wait future for the component tests (so the chain can be polled
    /// by hand after `load_items` is ready).
    #[cfg(test)]
    item_wait: Rc<RefCell<Option<ItemWait>>>,
    /// Requests produced by shared events while the live view has no consumer.
    /// They are issued when the view re-enters instead of doing hidden work.
    deferred: Rc<RefCell<Vec<Request>>>,
    pub(super) live_choices: Signal<LiveChoices>,
}

impl DraftHandle {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            backend,
            session: Signal::new(DraftSession::new()),
            choices: Signal::new(ChoicesState::default()),
            waits: Signal::new(Waits::default()),
            log: Rc::new(Cell::new(None)),
            #[cfg(not(test))]
            clock: Rc::default(),
            document_hidden: Signal::new(false),
            #[cfg(test)]
            now_override: Rc::new(Cell::new(None)),
            #[cfg(test)]
            issued: Rc::new(RefCell::new(Vec::new())),
            #[cfg(test)]
            item_wait: Rc::new(RefCell::new(None)),
            deferred: Rc::new(RefCell::new(Vec::new())),
            live_choices: Signal::new(LiveChoices::default()),
        }
    }

    /// Takes the parked item-wait future so a test can poll it to completion.
    #[cfg(test)]
    fn take_item_wait(&self) -> Option<ItemWait> {
        self.item_wait.borrow_mut().take()
    }

    /// The diagnostic log the board writes its `log(...)` lines to.
    pub(crate) fn set_log(&self, log: DiagLog) {
        self.log.set(Some(log));
    }

    /// `document.hidden`, as the visibility bridge reported it last.
    pub(crate) fn document_hidden(&self) -> bool {
        *self.document_hidden.peek()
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

    /// A session call that asks for nothing beyond its own run.
    fn call_unit(&self, state: &AppState, apply: impl FnOnce(&mut DraftSession, &Env)) {
        self.call(state, |session, env| {
            apply(session, env);
            Outcome::default()
        });
    }

    /// The `gameflow` event.
    pub fn gameflow(&self, state: &AppState, phase: &str) {
        self.call(state, |session, env| session.gameflow(phase, env));
    }

    /// `refreshBannerChampion()` of a page event outside the champ select:
    /// the boot, a mode switch.
    pub(crate) fn refresh_banner(&self, state: &AppState) {
        self.call_unit(state, |session, env| session.refresh_banner(env));
    }

    /// `refreshBannerMatchup()` after the Champs page drew its synergies.
    pub(crate) fn refresh_banner_matchup(&self, state: &AppState) {
        self.call_unit(state, |session, env| session.refresh_banner_matchup(env));
    }

    /// `updateBanner(id, name)` of a champion selection.
    pub(crate) fn select_banner(&self, state: &AppState, id: i64, name: &str) {
        self.call_unit(state, |session, env| session.select_banner(id, name, env));
    }

    /// The document became hidden or visible. Back to visible with the live
    /// tab active, the clock catches up at once (the `visibilitychange`
    /// listener of ui/tab-router.js).
    pub(crate) fn set_document_hidden(&self, state: &AppState, hidden: bool) {
        if self.document_hidden() == hidden {
            return;
        }
        let mut document_hidden = self.document_hidden;
        document_hidden.set(hidden);
        if hidden {
            state.board.pause_view();
            self.ensure_clock(state);
        } else if live_tab_shown(state) {
            // The live board's skipped ticks catch up first, then the clock.
            state.board.document_shown(state);
            self.tick(state);
        }
    }

    /// The `champ-select` event, already checked against the typed snapshot.
    pub fn champ_select(&self, state: &AppState, payload: &Value) {
        let mut choices = self.choices;
        choices.write().update(payload);
        self.call(state, |session, env| session.champ_select(payload, env));
    }

    /// A language switch (`onI18nApply`).
    fn language_changed(&self, state: &AppState) {
        self.call_unit(state, |session, env| session.apply_lang(env));
    }

    /// The champion catalog arrived or changed.
    fn catalog_changed(&self, state: &AppState) {
        self.call_unit(state, |session, env| session.catalog_arrived(env));
    }

    /// The pick advisor's row `row` was activated: the champion is selected
    /// and the Champions tab opens.
    pub(crate) fn pick_suggestion(&self, state: &AppState, row: usize) {
        if !live_tab_shown(state) {
            return;
        }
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

    pub(crate) fn carry_out(&self, state: &AppState, outcome: Outcome) {
        // The live board's renderers of the same calls, then the draft
        // board's visibility hides the no-game hint.
        state.board.after_draft(state, &outcome.live);
        for effect in outcome.effects {
            match effect {
                Effect::Log(line) => self.log_line(&line),
                Effect::SwitchToLive => state.switch_tab(TabId::Live),
                Effect::Pick { id, name } => {
                    // `updateBanner` and `LolData.setCurrentChamp({ id, name })`.
                    let record = crate::data::champion::current_champ_json(&id, name.as_ref());
                    state.with_store(|store| store.write_json(PrefKeys::CURRENT_CHAMP, &record));
                }
                Effect::SkillOrder { champion_id, data } => {
                    state.with_store(|store| {
                        crate::data::builds::set_skill_order(store, champion_id, &data)
                    });
                }
                Effect::MatchContext => self.publish_context(state),
            }
        }
        if !outcome.requests.is_empty() {
            self.deferred.borrow_mut().extend(outcome.requests);
        }
        self.resume_requests(state);
        self.ensure_clock(state);
    }

    /// The running match is the context the rest of the window reads: the
    /// banner, the selection rule of `selectChampion` and the overlay
    /// preview's item rules (`activeMatchContext || buildsDataContext()`).
    fn publish_context(&self, state: &AppState) {
        let session = self.session.peek();
        let key = session.context().map(|context| context.key());
        let mut choices = self.live_choices;
        if choices.peek().context != key {
            choices.set(LiveChoices {
                context: key,
                ..Default::default()
            });
        }
        let context = session
            .effective_context()
            .map(|context| context.item_context());
        state
            .overlay
            .set_facts(|facts| facts.match_context = context);
    }

    fn resume_requests(&self, state: &AppState) {
        let mut pending = self.deferred.borrow_mut();
        if pending.is_empty() {
            return;
        }
        pending.retain(|request| self.session.peek().request_current(request));
        if !pending.iter().any(|request| request_needed(state, request)) {
            return;
        }
        let requests = std::mem::take(&mut *pending);
        drop(pending);
        for request in requests {
            if request_needed(state, &request) {
                self.issue(state, request);
            } else {
                self.deferred.borrow_mut().push(request);
            }
        }
    }

    fn issue(&self, state: &AppState, request: Request) {
        match request {
            Request::Meta { seq } => self.ask_meta(state, seq),
            Request::Items { seq, key, rec } => {
                let this = self.clone();
                let state = state.clone();
                let task = async move {
                    if this.session.peek().recommendation_seq() != seq {
                        return;
                    }
                    if !recommendation_needed(&state) {
                        this.deferred
                            .borrow_mut()
                            .push(Request::Items { seq, key, rec });
                        return;
                    }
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
                spawn_forever(task);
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
            if !this.session.peek().request_current(&request) {
                return;
            }
            if !request_needed(&state, &request) {
                this.deferred.borrow_mut().push(request);
                return;
            }
            let result = fetch(this.backend.as_ref(), &request).await;
            this.answer(&state, &request, result);
        });
    }

    /// The answer of one request reaches the session.
    fn answer(&self, state: &AppState, request: &Request, result: Result<Value, String>) {
        if self.session.peek().request_current(request) {
            self.call(state, |session, env| settle(session, request, result, env));
        }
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
    fn check_waits(&self, state: &AppState) {
        if !recommendation_needed(state) {
            return;
        }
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
    pub(crate) fn ensure_clock(&self, state: &AppState) {
        #[cfg(not(test))]
        {
            if !live_tab_shown(state) || !self.session.peek().timer_running() {
                if let Some(task) = self.clock.take() {
                    task.cancel();
                }
                return;
            }
            if self.clock.get().is_some() {
                return;
            }
            let this = self.clone();
            let state = state.clone();
            self.clock.set(Some(spawn_forever(async move {
                while crate::image::sleep_ms(1000).await
                    && live_tab_shown(&state)
                    && this.session.peek().timer_running()
                {
                    let inputs = Inputs::of(&state);
                    let mut session = this.session;
                    session.write().tick(&inputs.env());
                }
                this.clock.set(None);
            })));
        }
        #[cfg(test)]
        let _ = state;
    }

    /// Advances the clock once (`draftTimerTick`): a switch to the live tab,
    /// the document showing again.
    pub(crate) fn tick(&self, state: &AppState) {
        self.resume_requests(state);
        self.check_waits(state);
        self.ensure_clock(state);
        if !live_tab_shown(state) || !self.session.peek().timer_running() {
            return;
        }
        self.call_unit(state, |session, env| session.tick(env));
    }
}

/// The notebook context of the accepted draft state: the own champion of
/// the session's match context and the visible enemies the sequence-checked
/// champ-select snapshots left behind, canonicalised by
/// `companion_core::notes`. The browse selection and a provider answer
/// never contribute. Outside the champ select — before the pick, in a
/// running game, after the draft ended — there is no context and the
/// summary shows nothing.
fn note_context(session: &DraftSession) -> Option<NoteContext> {
    if session.phase() != "ChampSelect" || session.in_game() {
        return None;
    }
    let own = session.context()?.champion_id()?;
    NoteContext::new(own, visible_enemy_ids(session.enemies()))
}

/// The notes a context may show, read fail-closed: no stored document or a
/// malformed one shows nothing and is never rewritten here.
fn visible_notes(raw: Option<&str>, context: &NoteContext) -> VisibleNotes {
    let Some(raw) = raw else {
        return VisibleNotes::default();
    };
    ChampionNotesDocument::parse_str(raw)
        .map(|document| document.visible_for(context))
        .unwrap_or_default()
}

/// The edit button's jump: select the draft's champion like a pick would
/// and open the Champions tab on it, where the notebook editor waits. No
/// other state changes — the draft session keeps running untouched.
fn open_note_editor(state: &AppState, champion_id: i64) {
    let assets = state.data.static_data.assets();
    let name = assets
        .champs
        .as_ref()
        .and_then(|champs| champs.get(&champion_id))
        .map(|champ| champ.name.clone())
        .unwrap_or_default();
    state.data.champion.select(
        state,
        champion_id,
        &name,
        crate::data::champion::SelectOptions::default(),
    );
    state.switch_tab(TabId::Recs);
}

/// Keep the draft clock face mounted while its tab is inactive.
#[component]
pub fn DraftBoardHost() -> Element {
    let state = use_context::<AppState>();
    let shown = live_tab_visible(&state);
    super::use_language_changed(&state, |state| state.live.language_changed(state));
    {
        let state = state.clone();
        let last = use_hook(|| Rc::new(RefCell::new(None::<Option<String>>)));
        use_effect(move || {
            if !live_tab_visible(&state) {
                return;
            }
            let version = match &state.data.static_data.state.read().meta {
                CatalogState::Ready(meta) => Some(meta.version.clone()),
                _ => None,
            };
            if last.borrow().as_ref() != Some(&version) {
                let ready = version.is_some();
                last.replace(Some(version));
                if ready {
                    state.live.catalog_changed(&state);
                }
            }
        });
    }
    super::use_live_paint(shown, || render_draft(&state, &state.live))
}

fn render_draft(state: &AppState, draft: &DraftHandle) -> Element {
    let lang = state.lang();
    let view = draft.session.read().view(lang);
    let pick = {
        let state = state.clone();
        let draft = draft.clone();
        Callback::new(move |row: usize| draft.pick_suggestion(&state, row))
    };
    // The notebook summary of the accepted draft state: the stored notes
    // read reactively, matched only against the session's own champion and
    // visible enemies. Without a context nothing renders.
    let summary = {
        let session = draft.session.read();
        note_context(&session).map(|context| {
            let raw: Option<String> = {
                let prefs = state.prefs();
                let guard = prefs.read();
                guard.get(CHAMPION_NOTES_KEY).map(str::to_owned)
            };
            let visible = visible_notes(raw.as_deref(), &context);
            let assets = state.data.static_data.assets();
            let enemy_labels: Vec<(i64, String)> = context
                .visible_enemy_ids()
                .iter()
                .filter_map(|enemy_id| {
                    assets
                        .champs
                        .as_ref()
                        .and_then(|champs| champs.get(enemy_id))
                        .map(|champ| (*enemy_id, champ.name.clone()))
                })
                .collect();
            (context.own_champion_id(), visible, enemy_labels)
        })
    };
    let edit_state = state.clone();
    rsx! {
        if let Some((own_id, visible, enemy_labels)) = summary {
            note_summary::NoteSummary {
                visible,
                enemy_labels,
                lang,
                on_edit: Callback::new(move |_: ()| open_note_editor(&edit_state, own_id)),
            }
        }
        DraftBoard { view, lang, on_pick: pick }
        Choices { lang }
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

#[cfg(test)]
mod note_host_tests {
    use super::{note_context, open_note_editor, visible_notes};
    use crate::builds::in_runtime;
    use crate::state::AppState;
    use dioxus::prelude::*;
    use serde_json::json;

    fn payload(seq: i64, champion_id: i64, enemies: serde_json::Value) -> serde_json::Value {
        json!({
            "seq": seq, "active": true, "championId": champion_id, "name": "Jinx", "mode": "RIFT",
            "gameMode": "CLASSIC", "queueId": 420, "mapId": 11, "role": "ADC", "position": "ADC",
            "enemies": enemies,
            "enemyPositions": [],
            "allies": [],
        })
    }

    #[test]
    fn the_context_comes_from_the_accepted_champ_select_only() {
        in_runtime(|| {
            let state = AppState::new();
            let draft = state.live.clone();
            // No draft yet: no context, whatever the browse selection says.
            assert!(note_context(&draft.session.peek()).is_none());
            draft.gameflow(&state, "ChampSelect");
            assert!(
                note_context(&draft.session.peek()).is_none(),
                "before the own pick there is nothing to match"
            );
            draft.champ_select(
                &state,
                &payload(
                    1,
                    222,
                    json!([
                        { "championId": 51, "name": "Caitlyn" },
                        { "championId": 0, "name": "" },
                        { "championId": 51, "name": "Caitlyn" },
                    ]),
                ),
            );
            let context = note_context(&draft.session.peek()).expect("the accepted pick");
            assert_eq!(context.own_champion_id(), 222);
            assert_eq!(context.visible_enemy_ids(), &[51]);

            // An older sequence never overwrites the accepted state.
            draft.champ_select(
                &state,
                &payload(0, 103, json!([{ "championId": 86, "name": "Garen" }])),
            );
            let context = note_context(&draft.session.peek()).expect("still the accepted pick");
            assert_eq!(context.own_champion_id(), 222);
            assert_eq!(context.visible_enemy_ids(), &[51]);

            // A newer pick replaces champion and enemies together.
            draft.champ_select(
                &state,
                &payload(2, 103, json!([{ "championId": 157, "name": "Yasuo" }])),
            );
            let context = note_context(&draft.session.peek()).expect("the new pick");
            assert_eq!(context.own_champion_id(), 103);
            assert_eq!(context.visible_enemy_ids(), &[157]);

            // The ended draft clears the context. The backend's ended snapshot
            // always carries championId 0 and no enemies (`clear_champ_select`).
            let mut ended = payload(3, 0, json!([]));
            ended["active"] = json!(false);
            draft.champ_select(&state, &ended);
            assert!(note_context(&draft.session.peek()).is_none());
        });
    }

    #[test]
    fn visible_notes_match_the_context_and_fail_closed_on_garbage() {
        in_runtime(|| {
            let state = AppState::new();
            let draft = state.live.clone();
            draft.gameflow(&state, "ChampSelect");
            draft.champ_select(
                &state,
                &payload(1, 222, json!([{ "championId": 51, "name": "Caitlyn" }])),
            );
            let context = note_context(&draft.session.peek()).expect("the accepted pick");
            let raw = r#"{"222":{"build":"IE first","matchups":{"51":"vs Caitlyn: farm","86":"vs Garen: gone"}}}"#;
            let visible = visible_notes(Some(raw), &context);
            assert_eq!(visible.build.as_deref(), Some("IE first"));
            assert_eq!(visible.matchups.len(), 1);
            assert_eq!(visible.matchups[0].enemy_id, 51);
            assert!(visible_notes(Some("garbage"), &context).is_empty());
            assert!(visible_notes(None, &context).is_empty());
        });
    }

    #[test]
    fn opening_the_editor_selects_the_champion_and_shows_the_champs_tab() {
        in_runtime(|| {
            let state = AppState::new();
            open_note_editor(&state, 222);
            assert_eq!(
                state
                    .data
                    .champion
                    .current
                    .peek()
                    .as_ref()
                    .map(|pick| pick.id),
                Some(222)
            );
            assert_eq!(*state.active_tab.peek(), companion_core::shell::TabId::Recs);
        });
    }
}
