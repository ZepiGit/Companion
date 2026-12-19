//! The live board of the live tab (`div#live-rec` of ui/index.html) and the
//! no-game hint (`#live-empty`). The board state (`companion_core::
//! live_board`) decides everything; this module feeds it the events, the
//! page inputs of the moment and the user's actions, carries out what it
//! asks for — the storage writes through the write queue, the log lines, the
//! toast, the tab switches, the focus moves and the DOM moves of the cards —
//! and the components paint its views.
//!
//! The cards stay where the page put them: like `mountLiveOrder`, a reorder
//! moves the very card nodes into their columns (through the document), so
//! a focused control and a loaded image behave as on the old page. The
//! columns render the order of the moment the board mounted.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use companion_core::champs_model::augment_source;
use companion_core::champs_model::{rec_region, rec_tier};
use companion_core::draft_board::{DraftSession, LiveSignal};
use companion_core::i18n::Lang;
use companion_core::items::ItemDb;
use companion_core::live_board::{
    live_event, Effect, Env, Focus, LiveAugment, LiveBoard, Outcome, PanelView, Rect,
};
use companion_core::prefs::{keys as PrefKeys, PrefStore};
use companion_core::shell::{normalize_mode, TabId};
#[cfg(not(test))]
use companion_ipc::backend::Backend;
use companion_ipc::AugmentPicksPayload;
#[cfg(not(test))]
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::Value;

#[cfg(not(test))]
use dioxus::core::spawn_forever;

use crate::settings::log::DiagLog;
use crate::state::{AppBackend, AppState};

pub(super) mod bridges;
mod cards;
#[cfg(test)]
mod lifecycle_tests;
mod matchups;
mod mayhem;
mod next_buy;
mod power;
mod runes;
mod skills;
mod spells;

pub use cards::{BoardView, CardAction, LiveEmpty};

#[component]
pub fn MayhemSpotlightHost() -> Element {
    let state = use_context::<AppState>();
    let board = state.board.board.read();
    let spotlight = board.mayhem.spotlight;
    let view = board.mayhem.clone();
    let lang = state.lang();
    drop(board);
    let on_action = LiveBoardHandle::act_callback(state.clone());
    rsx! {
        div { id: "live-spotlight", hidden: !spotlight,
            if spotlight {
                mayhem::MayhemCard {
                    hidden: false,
                    view,
                    lang,
                    on_action,
                }
            }
        }
    }
}

/// What the page does to the document after a board call, in order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DomOp {
    /// `mountLiveOrder(order)`: the cards are re-appended to their columns.
    Order(Vec<String>),
    Focus(Focus),
    /// `body.edit-mode`.
    EditMode(bool),
    ShowStatus,
    Spotlight {
        on: bool,
        scroll: bool,
    },
}

/// The page inputs a board call reads, taken at the moment of the call.
struct Inputs {
    assets: Rc<companion_core::assets_url::Assets>,
    db: Option<Rc<ItemDb>>,
    lang: Lang,
    mode: companion_core::shell::Mode,
    rec_pos: String,
    region: String,
    tier: String,
    live_tab_visible: bool,
    live_tab_active: bool,
    browse_rec: Option<Value>,
    browse_champion: Option<i64>,
    browse_syn: Option<Value>,
    builds_champion: Option<i64>,
    now_ms: f64,
}

impl Inputs {
    fn of(state: &AppState, board: &LiveBoardHandle) -> Self {
        // The shared catalogs with the item version the page names.
        let assets = state.data.static_data.page_assets();
        let prefs = state.prefs();
        let prefs = prefs.peek();
        let (browse_rec, browse_champion, browse_syn) = {
            let page = state.data.champs.detail.page.peek();
            (page.last_rec.clone(), page.champion, page.last_syn.clone())
        };
        let active = *state.active_tab.peek() == TabId::Live;
        Self {
            assets,
            db: board.db.borrow().clone(),
            lang: companion_core::i18n::ui_lang(&prefs),
            mode: normalize_mode(prefs.get(PrefKeys::MODE_V1)),
            rec_pos: state.data.champs.rec_pos.peek().clone(),
            region: rec_region(prefs.get(PrefKeys::REC_REGION_V1)),
            tier: rec_tier(prefs.get(PrefKeys::REC_TIER_V1)),
            live_tab_visible: super::draft::live_tab_shown(state),
            live_tab_active: active,
            browse_rec,
            browse_champion,
            browse_syn,
            builds_champion: state
                .data
                .champion
                .current
                .peek()
                .as_ref()
                .map(|pick| pick.id),
            now_ms: board.now_ms(),
        }
    }

    fn env(&self) -> Env<'_> {
        Env {
            assets: &self.assets,
            db: self.db.as_deref(),
            lang: self.lang,
            mode: self.mode,
            rec_pos: &self.rec_pos,
            region: &self.region,
            tier: &self.tier,
            live_tab_visible: self.live_tab_visible,
            live_tab_active: self.live_tab_active,
            browse_rec: self.browse_rec.as_ref(),
            browse_champion: self.browse_champion,
            browse_syn: self.browse_syn.as_ref(),
            builds_champion: self.builds_champion,
            perf_ms: self.now_ms,
            wall_s: self.now_ms / 1000.0,
        }
    }
}

/// The live board of the main window and the document work it asks for.
#[derive(Clone)]
pub struct LiveBoardHandle {
    #[cfg_attr(test, allow(dead_code))]
    backend: Rc<AppBackend>,
    pub(crate) board: Signal<LiveBoard>,
    /// The item table of the loaded catalog (`LolData.items`).
    db: Rc<RefCell<Option<Rc<ItemDb>>>>,
    /// The document moves and focus changes waiting for the next render.
    pub(crate) ops: Signal<Vec<DomOp>>,
    log: Rc<Cell<Option<DiagLog>>>,
    /// The order and the edit mode the document has.
    applied: Rc<RefCell<(u64, bool)>>,
    spotlight: Rc<Cell<(bool, u64)>>,
    #[cfg(not(test))]
    buy_timer: Rc<Cell<Option<dioxus::core::Task>>>,
    #[cfg(not(test))]
    selection_timer: Rc<Cell<Option<dioxus::core::Task>>>,
    /// `liveAugmentSeq`: a late champion-tier answer of an older context is
    /// dropped.
    augment_seq: Rc<Cell<u64>>,
    /// The last context key the champion-tier fetch was asked for.
    augment_key: Rc<RefCell<String>>,
    /// `liveAugmentRetryAt`: a failed or expired source may be asked again
    /// once this clock is reached. It starts at `f64::INFINITY`, so nothing
    /// asks again until a first ask or a matching source sets a deadline.
    augment_retry_at: Rc<Cell<f64>>,
    /// The champion-tier fetches the component tests record instead of sending.
    #[cfg(test)]
    pub augment_asks: Rc<RefCell<Vec<Value>>>,
    /// The clock component tests set.
    #[cfg(test)]
    pub now_override: Rc<Cell<Option<f64>>>,
    /// Invalidates requests and timers when the live view is hidden or left.
    view_generation: Rc<Cell<u64>>,
    /// The newest augment-selection event received without a live consumer.
    pending_selection: Rc<RefCell<Option<(Value, f64)>>>,
    /// The newest augment-picks event received without a live consumer.
    pending_picks: Rc<RefCell<Option<Value>>>,
    /// Whether a selection snapshot has already been requested/accepted for
    /// this visible view epoch.
    selection_seen: Rc<Cell<bool>>,
    save_handoff: Rc<Cell<bool>>,
}

/// The key the champion-tier fetch is asked for and checked against.
fn champion_context_key(context: &companion_core::draft_board::context::MatchContext) -> String {
    format!("{}|{}", context.key(), context.game_patch)
}

/// Whether a champion-tier source proves the current context.
fn champion_tier_matches(data: &Value, context: &Value, now: f64) -> bool {
    augment_source::source_matches(data, context, now)
        && data["sourcePopulation"] == "champion-mode"
        && data.get("augments").is_some_and(Value::is_array)
}

/// `renderLiveAugmentList`: the champion-mode rows, or the hidden list when
/// the source does not prove the current context.
fn settle_champion_tiers(panel: &mut PanelView, data: &Value, context: &Value, now: f64) {
    // A response is usable only as a whole. Keeping rows from an expired or
    // mismatched envelope would make the current game look supported while
    // silently showing another patch/champion's tiers.
    if !champion_tier_matches(data, context, now) {
        panel.augments.clear();
        panel.augment_state = None;
        panel.augments_hidden = true;
        return;
    }
    let rows: Vec<LiveAugment> = data
        .get("augments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let name = entry.get("name").and_then(Value::as_str)?.trim();
            if name.is_empty() {
                return None;
            }
            if entry
                .get("id")
                .and_then(Value::as_i64)
                .is_none_or(|id| id <= 0)
            {
                return None;
            }
            let tier = augment_source::tier_label(entry, data, context, now);
            Some(LiveAugment {
                name: name.to_owned(),
                tier,
                scope_key: "overlay.augments.championTierShort",
            })
        })
        .take(9)
        .collect();
    panel.augments = rows;
    panel.augment_state = None;
    panel.augments_hidden = panel.augments.is_empty();
}

/// What a reader of the draft session paints. A tick that only stores the
/// snapshot leaves this equal, so the session stays silent.
fn session_paint(session: &DraftSession, lang: Lang) -> SessionPaint {
    SessionPaint {
        board: session.view(lang),
        banner: session.banner().clone(),
        icon: session.banner_icon(),
    }
}

/// The draft board and the topbar banner one tick paints. The refresh
/// counters stay out: every snapshot refreshes the banner, and a tick that
/// paints the same chips must not wake the draft host.
#[derive(PartialEq)]
struct SessionPaint {
    board: companion_core::draft_board::view::BoardView,
    banner: companion_core::draft_board::banner::BannerView,
    icon: Option<i64>,
}

impl LiveBoardHandle {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            backend,
            board: Signal::new(LiveBoard::new()),
            db: Rc::new(RefCell::new(None)),
            ops: Signal::new(Vec::new()),
            log: Rc::new(Cell::new(None)),
            applied: Rc::new(RefCell::new((0, false))),
            spotlight: Rc::default(),
            #[cfg(not(test))]
            buy_timer: Rc::default(),
            #[cfg(not(test))]
            selection_timer: Rc::default(),
            augment_seq: Rc::new(Cell::new(0)),
            augment_key: Rc::new(RefCell::new(String::new())),
            augment_retry_at: Rc::new(Cell::new(f64::INFINITY)),
            #[cfg(test)]
            augment_asks: Rc::new(RefCell::new(Vec::new())),
            #[cfg(test)]
            now_override: Rc::new(Cell::new(None)),
            view_generation: Rc::new(Cell::new(0)),
            pending_selection: Rc::new(RefCell::new(None)),
            pending_picks: Rc::new(RefCell::new(None)),
            selection_seen: Rc::new(Cell::new(false)),
            save_handoff: Rc::default(),
        }
    }

    /// The callback a card control calls with its action.
    pub(crate) fn act_callback(state: AppState) -> Callback<CardAction> {
        Callback::new(move |action: CardAction| state.board.act(&state, action))
    }

    /// The diagnostic log the board writes its `log(...)` lines to.
    pub(crate) fn set_log(&self, log: DiagLog) {
        self.log.set(Some(log));
    }

    /// The item table the board reads from now on.
    pub(crate) fn set_item_db(&self, db: Option<Rc<ItemDb>>) {
        *self.db.borrow_mut() = db;
    }

    pub(crate) fn item_db(&self) -> Option<Rc<ItemDb>> {
        self.db.borrow().clone()
    }

    fn now_ms(&self) -> f64 {
        #[cfg(test)]
        if let Some(now) = self.now_override.get() {
            return now;
        }
        crate::profile::now_ms() as f64
    }

    /// Runs one board call with the inputs of this moment and carries out
    /// what it asked for. A call writes the store only through the mutations
    /// it hands back, and many hand back none (every champion-tier answer,
    /// most augment selection and pick events): the readers of the whole store
    /// hear about a call only when it moved a value, as in [`Self::live`].
    fn call(
        &self,
        state: &AppState,
        apply: impl FnOnce(&mut LiveBoard, &mut PrefStore, &DraftSession, &Env) -> Outcome,
    ) {
        let inputs = Inputs::of(state, self);
        let env = inputs.env();
        let outcome = crate::state::change_store(
            state.prefs(),
            |prefs| {
                let session = state.live.session.peek();
                let mut board = self.board;
                let mut board = board.write();
                apply(&mut board, prefs, &session, &env)
            },
            |outcome| !outcome.mutations.is_empty(),
        );
        self.carry_out(state, outcome);
    }

    /// The writes, the effects and the document work of a board call.
    fn carry_out(&self, state: &AppState, outcome: Outcome) {
        state.apply_mutations(outcome.mutations);
        let mut ops = Vec::new();
        for effect in outcome.effects {
            match effect {
                Effect::Log(line) => {
                    crate::state::log_info(&line);
                    if let Some(log) = self.log.get() {
                        log.push(&line);
                    }
                }
                Effect::Focus(focus) => ops.push(DomOp::Focus(focus)),
                Effect::Toast => {
                    let (key, undo, generation) = {
                        let board = self.board.peek();
                        let toast = &board.dashboard.toast;
                        (toast.key, toast.undo, toast.generation)
                    };
                    if let Some(key) = key {
                        let board = self.board;
                        crate::toast::show(
                            state,
                            key,
                            undo,
                            Some(Box::new(move || {
                                let mut board = board;
                                board.write().toast_expired(generation);
                            })),
                        );
                    }
                }
                Effect::OpenTab(tab) => {
                    let tab = match tab {
                        "recs" => TabId::Recs,
                        "builds" => TabId::Builds,
                        _ => TabId::Live,
                    };
                    state.switch_tab(tab);
                }
            }
        }
        self.queue_document(ops);
    }

    /// Queues the order and the edit mode when they moved, then `ops`.
    fn queue_document(&self, focus: Vec<DomOp>) {
        let board = self.board.peek();
        let epoch = board.dashboard.order_epoch;
        let editing = board.dashboard.editing;
        let mut queued = Vec::new();
        {
            let mut applied = self.applied.borrow_mut();
            if applied.0 != epoch {
                applied.0 = epoch;
                queued.push(DomOp::Order(board.dashboard.ordered()));
            }
            if applied.1 != editing {
                applied.1 = editing;
                queued.push(DomOp::EditMode(editing));
            }
        }
        let on = board.mayhem.spotlight;
        let epoch = board.mayhem.spotlight_epoch;
        let (was_on, seen) = self.spotlight.get();
        let scroll = on && epoch != seen;
        if on != was_on || scroll {
            self.spotlight.set((on, if on { epoch } else { seen }));
            queued.push(DomOp::Spotlight { on, scroll });
        }
        queued.extend(focus);
        if !queued.is_empty() {
            let mut ops = self.ops;
            ops.write().extend(queued);
        }
    }

    /// The board as the column components mounted it: no move is pending.
    pub(crate) fn mounted_order(&self) {
        let epoch = self.board.peek().dashboard.order_epoch;
        self.applied.borrow_mut().0 = epoch;
    }

    // ---- the page's start and events -----------------------------------------------------

    /// The start of the page once the storage snapshot is in: the Mayhem card
    /// subscribes, the stored layout applies.
    pub(crate) fn setup(&self, state: &AppState) {
        self.call(state, |board, store, _, env| board.setup(store, env));
    }

    /// `updateGoldTarget(lastGold)` after a build was stored.
    pub(crate) fn refresh_gold(&self, state: &AppState) {
        self.call(state, |board, store, session, env| {
            board.refresh_gold(store, session, env);
            Outcome::default()
        });
        state.performance.rederive(state);
    }

    /// The `live` event: the whole listener over the session and the board.
    /// An identical snapshot writes the board and the store without waking
    /// their readers; a snapshot that moves what the board paints, or a
    /// storage write, publishes after those silent guards are gone. Public
    /// for the match-context integration test.
    pub fn live(&self, state: &AppState, payload: &Value) {
        let inputs = Inputs::of(state, self);
        let env = inputs.env();
        // `write_silent` is the only guard that mutates without subscribing
        // the readers. `peek` cannot write, and a second signal would split
        // the board the overlay and the cards share. The session stores every
        // snapshot, so it stays silent unless the banner or the draft board
        // the readers paint actually moved.
        #[allow(deprecated)]
        let (event, session_changed) = {
            let inputs = crate::live::draft::Inputs::of(state);
            let draft_env = inputs.env();
            let before = session_paint(&state.live.session.peek(), draft_env.lang);
            let session = state.live.session;
            let mut session = session.write_silent();
            let board = self.board;
            let mut board = board.write_silent();
            let prefs = state.prefs();
            let mut prefs = prefs.write_silent();
            let event = live_event(
                &mut session,
                &mut board,
                &mut prefs,
                payload,
                &draft_env,
                &env,
            );
            let session_changed = session_paint(&session, draft_env.lang) != before;
            (event, session_changed)
        };
        if event.board_changed {
            let mut board = self.board;
            let _ = board.write();
        }
        if !event.board.mutations.is_empty() {
            // The overlay reads the store after this returns. A notifying
            // write lands before that read, and before the write queue.
            let mut prefs = state.prefs();
            let _ = prefs.write();
        }
        if session_changed {
            let mut session = state.live.session;
            let _ = session.write();
        }
        self.carry_out(state, event.board);
        if event.switched {
            let mut choices = state.live.choices;
            choices.write().clear();
            // The board caught the tab up already; the tab and the draft
            // clock follow.
            // Activation without the switchTab catch-up: the board caught
            // the tab up above, so only the signal moves here.
            let mut active_tab = state.active_tab;
            active_tab.set(TabId::Live);
            state.live.tick(state);
        }
        state.live.carry_out(state, event.draft);
        if super::draft::live_tab_shown(state) {
            self.arm_buy_timer(state);
            if event.switched {
                self.resume_augments(state);
            } else if session_changed || self.now_ms() >= self.augment_retry_at.get() {
                self.ask_champion_tiers(state);
                self.load_selection(state);
            }
        }
    }

    /// What the session asked the board for inside one of its calls, and the
    /// draft board's visibility after it.
    pub(crate) fn after_draft(&self, state: &AppState, signals: &[LiveSignal]) {
        if !signals.is_empty() {
            self.call(state, |board, store, session, env| {
                let mut out = Outcome::default();
                board.apply_signals(signals, store, session, env, &mut out);
                out
            });
            if signals.contains(&LiveSignal::Clear) {
                self.augment_key.borrow_mut().clear();
                // In the draft a new pick is not necessarily followed by a live tick.
                if super::draft::live_tab_shown(state)
                    && state.live.session.peek().context().is_some_and(|context| {
                        context.game.augments_applicable && context.champion_id().is_some()
                    })
                {
                    self.ask_champion_tiers(state);
                }
            }
            state.performance.rederive(state);
        }
        let visible = state.live.session.peek().visible();
        if visible && !self.board.peek().empty_hidden {
            let mut board = self.board;
            board.write().sync_draft(true);
        }
    }

    /// `augment-selection`: a snapshot of the backend's selection state.
    pub(crate) fn selection(&self, state: &AppState, payload: &Value, transport_age_ms: f64) {
        if !super::draft::live_tab_shown(state) {
            *self.pending_selection.borrow_mut() =
                Some((payload.clone(), self.now_ms() - transport_age_ms));
            return;
        }
        self.selection_seen.set(true);
        self.call(state, |board, store, session, env| {
            board.selection_snapshot(store, session, env, payload, transport_age_ms)
        });
        self.arm_selection_timer(state);
    }

    // A subsequent tick moves the deadline. Keep one task rather than cancelling
    // and recreating a sleep for every snapshot.
    fn arm_buy_timer(&self, state: &AppState) {
        #[cfg(not(test))]
        {
            if self.buy_timer.get().is_some() || self.board.peek().buy_due().is_none() {
                return;
            }
            let this = self.clone();
            let state = state.clone();
            self.buy_timer.set(Some(spawn_forever(async move {
                loop {
                    let Some(due) = this.board.peek().buy_due() else {
                        break;
                    };
                    let now = this.now_ms();
                    if now >= due {
                        let mut board = this.board;
                        board.write().buy_evidence_tick(now);
                        break;
                    }
                    if !crate::image::sleep_ms((due - now).ceil() as u64).await
                        || !super::draft::live_tab_shown(&state)
                    {
                        break;
                    }
                }
                this.buy_timer.set(None);
            })));
        }
        #[cfg(test)]
        let _ = state;
    }

    /// The selection's own timer: the evidence of the cards on screen runs
    /// out at its deadline.
    fn arm_selection_timer(&self, state: &AppState) {
        #[cfg(not(test))]
        {
            if let Some(task) = self.selection_timer.take() {
                task.cancel();
            }
            let Some(due) = self.board.peek().selection_due() else {
                return;
            };
            let delay = (due - self.now_ms()).ceil().max(0.0) as u64;
            let this = self.clone();
            let state = state.clone();
            self.selection_timer.set(Some(spawn_forever(async move {
                let elapsed = crate::image::sleep_ms(delay).await;
                this.selection_timer.set(None);
                if elapsed && super::draft::live_tab_shown(&state) {
                    this.call(&state, |board, store, session, env| {
                        board.selection_expired(store, session, env)
                    });
                    this.arm_selection_timer(&state);
                }
            })));
        }
        #[cfg(test)]
        let _ = state;
    }

    /// The answer of one `fetch_champion_augment_tiers`. A newer context has
    /// already moved `liveAugmentSeq`, so the late answer is dropped.
    pub(crate) fn champion_tiers_arrived(&self, state: &AppState, seq: u64, data: &Value) {
        if seq != self.augment_seq.get() {
            return;
        }
        let context = match state.live.session.peek().effective_context() {
            Some(context) => context,
            None => return,
        };
        let key = champion_context_key(&context);
        if key != *self.augment_key.borrow() {
            return;
        }
        let now = self.now_ms() / 1000.0;
        let context_json = context.to_json();
        let matches = champion_tier_matches(data, &context_json, now);
        // A matching source refreshes at the earlier of its retrieval TTL
        // and its source age. A miss keeps the 60 s set when the ask went out.
        if matches {
            let retrieved = data["retrievedAtUnixSeconds"].as_f64().unwrap_or(0.0);
            let ttl = data["ttlSeconds"].as_f64().unwrap_or(0.0);
            let generated = data["sourceGeneratedAtUnixSeconds"].as_f64().unwrap_or(0.0);
            let max_age = data["sourceMaxAgeSeconds"].as_f64().unwrap_or(0.0);
            self.augment_retry_at
                .set((retrieved + ttl).min(generated + max_age) * 1000.0);
        }
        self.call(state, |board, store, session, _| {
            let mut out = Outcome::default();
            settle_champion_tiers(&mut board.panel, data, &context_json, now);
            board.sync_cards(store, session, &mut out);
            out
        });
    }

    /// A failed source has no rows to show. Keep the retry deadline, but do
    /// not render an error or stale list as if it were current data.
    pub(crate) fn champion_tiers_failed(&self, state: &AppState, seq: u64) {
        if seq != self.augment_seq.get() {
            return;
        }
        self.clear_champion_tiers(state);
    }

    fn clear_champion_tiers(&self, state: &AppState) {
        self.call(state, |board, store, session, _| {
            let mut out = Outcome::default();
            board.panel.augments.clear();
            board.panel.augment_state = None;
            board.panel.augments_hidden = true;
            board.sync_cards(store, session, &mut out);
            out
        });
    }

    /// `renderLiveAugments`: an Arena or Mayhem match with a champion asks
    /// for the champion-mode population even when the live variant is unknown.
    /// Anything else hides the list and invalidates the answer in flight.
    fn ask_champion_tiers(&self, state: &AppState) {
        let Some(context) = state.live.session.peek().effective_context() else {
            return;
        };
        let champion = context.champion_id();
        let mode = context.mode();
        if !matches!(mode, "ARENA" | "MAYHEM") || champion.is_none_or(|id| id <= 0) {
            self.augment_seq.set(self.augment_seq.get() + 1);
            self.augment_key.borrow_mut().clear();
            self.clear_champion_tiers(state);
            return;
        }
        let key = champion_context_key(&context);
        // A failed refresh also waits out its deadline.
        if key == *self.augment_key.borrow() && self.now_ms() < self.augment_retry_at.get() {
            return;
        }
        *self.augment_key.borrow_mut() = key;
        self.augment_retry_at.set(self.now_ms() + 60_000.0);
        let seq = self.augment_seq.get() + 1;
        self.augment_seq.set(seq);
        self.clear_champion_tiers(state);
        let args = serde_json::json!({
            "championId": champion,
            "mode": mode.to_lowercase(),
            "modeVariant": context.game.mode_variant,
        });
        #[cfg(test)]
        {
            self.augment_asks.borrow_mut().push(args);
        }
        #[cfg(not(test))]
        {
            let this = self.clone();
            let state = state.clone();
            spawn_forever(async move {
                if !super::draft::live_tab_shown(&state) || this.augment_seq.get() != seq {
                    if this.augment_seq.get() == seq {
                        this.augment_key.borrow_mut().clear();
                    }
                    return;
                }
                let answer = this
                    .backend
                    .invoke(CommandName::FetchChampionAugmentTiers, args)
                    .await;
                match answer {
                    Ok(data) => this.champion_tiers_arrived(&state, seq, &data),
                    Err(_) => this.champion_tiers_failed(&state, seq),
                }
            });
        }
    }

    /// The snapshot the selection asks for when it subscribes.
    pub(crate) fn load_selection(&self, state: &AppState) {
        if !super::draft::live_tab_shown(state)
            || self.selection_seen.get()
            || !state
                .live
                .session
                .peek()
                .context()
                .is_some_and(|context| matches!(context.mode(), "ARENA" | "MAYHEM"))
            || state.prefs().peek().get(PrefKeys::MAYHEM_TIER_V1) != Some("1")
        {
            return;
        }
        self.selection_seen.set(true);
        #[cfg(not(test))]
        {
            let this = self.clone();
            let generation = this.view_generation.get();
            let state = state.clone();
            spawn_forever(async move {
                if generation != this.view_generation.get() || !super::draft::live_tab_shown(&state)
                {
                    return;
                }
                let started = this.now_ms();
                let answer = this
                    .backend
                    .invoke(
                        CommandName::GetAugmentSelectionSnapshot,
                        serde_json::json!({}),
                    )
                    .await;
                if generation == this.view_generation.get() && super::draft::live_tab_shown(&state)
                {
                    if let Ok(snapshot) = answer {
                        this.selection(&state, &snapshot, this.now_ms() - started);
                    }
                }
            });
        }
        #[cfg(test)]
        {
            let _ = state;
        }
    }

    /// `augment-picks`, checked against the typed payload.
    pub(crate) fn picks(&self, state: &AppState, payload: &str) {
        let Ok(value) = serde_json::from_str::<Value>(payload) else {
            return;
        };
        if let Err(error) = serde_json::from_value::<AugmentPicksPayload>(value.clone()) {
            crate::state::log_info(&format!("augment-picks: {error}"));
            return;
        }
        if !super::draft::live_tab_shown(state) {
            *self.pending_picks.borrow_mut() = Some(value);
            return;
        }
        self.call(state, move |board, store, session, env| {
            board.augment_picks(store, session, env, &value)
        });
    }

    // ---- the page around the board ------------------------------------------------------

    /// The Champions tab finished a recommendation (`renderRecommendations`,
    /// `renderLivePanel(rec, champ)`).
    pub(crate) fn browse_rendered(&self, state: &AppState) {
        self.call(state, |board, store, session, env| {
            board.browse_rendered(store, session, env)
        });
    }

    /// The Champions tab drew its synergies, or one of its element switches
    /// or the mode changed (`applyElementVisibility`).
    pub(crate) fn matchups_input_changed(&self, state: &AppState) {
        self.call(state, |board, store, session, env| {
            board.matchups_input_changed(store, session, env)
        });
    }

    /// The game's language changed (`locale`).
    pub(crate) fn locale_changed(&self) {
        let mut board = self.board;
        board.write().locale_changed();
    }

    pub(crate) fn pause_view(&self) {
        #[cfg(not(test))]
        if let Some(task) = self.buy_timer.take() {
            task.cancel();
        }
        #[cfg(not(test))]
        if let Some(task) = self.selection_timer.take() {
            task.cancel();
        }
        self.view_generation
            .set(self.view_generation.get().wrapping_add(1));
        self.selection_seen.set(false);
    }

    /// A tab switch (`switchTab`): the live tab catches up, another tab ends
    /// the edit mode.
    pub(crate) fn tab_switched(&self, state: &AppState, tab: TabId) {
        if tab == TabId::Live {
            self.document_shown(state);
        } else {
            self.pause_view();
            self.call(state, |board, store, _, _| board.live_tab_left(store));
        }
    }

    /// The document shows again with the live tab active.
    pub(crate) fn document_shown(&self, state: &AppState) {
        if !super::draft::live_tab_shown(state) {
            return;
        }
        self.call(state, |board, store, session, env| {
            board.live_tab_shown(store, session, env)
        });
        self.arm_buy_timer(state);
        self.resume_augments(state);
    }

    fn resume_augments(&self, state: &AppState) {
        let pending = self.pending_selection.borrow_mut().take();
        if let Some((payload, sent)) = pending {
            self.selection(state, &payload, self.now_ms() - sent);
        } else {
            self.arm_selection_timer(state);
        }
        self.ask_champion_tiers(state);
        self.load_selection(state);
        let pending = self.pending_picks.borrow_mut().take();
        if let Some(payload) = pending {
            self.call(state, move |board, store, session, env| {
                board.augment_picks(store, session, env, &payload)
            });
        }
    }

    /// `onI18nApply`.
    pub(crate) fn language_changed(&self, state: &AppState) {
        self.call(state, |board, store, session, env| {
            board.language_changed(store, session, env)
        });
        state.performance.rederive(state);
    }

    // ---- the user's actions -------------------------------------------------------------

    /// A control of a card or of the board.
    pub(crate) fn act(&self, state: &AppState, action: CardAction) {
        match action {
            CardAction::Hide(id) => self.call(state, move |board, store, _, env| {
                board.hide_card(store, env, id)
            }),
            CardAction::Move(id, dir) => self.call(state, move |board, store, _, _| {
                board.move_card(store, id, dir)
            }),
            CardAction::Restore(id) => self.call(state, move |board, store, _, env| {
                board.restore_card(store, env, &id)
            }),
            CardAction::Source(id) => self.call(state, move |board, store, session, env| {
                board.choose_source(store, session, env, &id)
            }),
            CardAction::RunePage(index) => self.call(state, move |board, _, _, env| {
                board.show_rune_page(env, index);
                Outcome::default()
            }),
            CardAction::Skip => {
                self.call(state, |board, store, session, env| {
                    board.next_skip(store, session, env)
                });
                state.performance.rederive(state);
            }
            CardAction::ShowStatus => self.queue_document(vec![DomOp::ShowStatus]),
            CardAction::MarkPick {
                key,
                slot,
                offer_revision,
            } => {
                self.call(state, move |board, store, session, env| {
                    if board
                        .mayhem
                        .offer
                        .as_ref()
                        .is_some_and(|offer| offer.key == key)
                    {
                        board.mark_pick(store, session, env, slot, offer_revision);
                    }
                    Outcome::default()
                });
            }
            CardAction::UnmarkPick { key } => {
                self.call(state, move |board, store, session, env| {
                    board.unmark_pick(store, session, env, &key);
                    Outcome::default()
                });
            }
            CardAction::Save => {
                crate::champs::detail::actions::save_live_as_build(state);
                self.save_handoff
                    .set(*state.active_tab.peek() == TabId::Builds);
            }
            CardAction::Overlay => {
                state.store_set(PrefKeys::SETTINGS_SUBTAB_V3, "overlay");
                state.switch_tab(TabId::Settings);
            }
            CardAction::BrowseChampions => state.switch_tab(TabId::Recs),
            CardAction::OpenBuilds => state.switch_tab(TabId::Builds),
        }
    }

    /// The customize button of the topbar.
    pub(crate) fn toggle_customize(&self, state: &AppState) {
        self.call(state, |board, store, _, env| {
            board.toggle_customize(store, env)
        });
    }

    /// The drawer's close button.
    pub(crate) fn close_drawer(&self, state: &AppState) {
        self.call(state, |board, store, _, _| board.close_drawer(store));
    }

    /// Escape inside the drawer or anywhere else in the document.
    pub(crate) fn escape(&self, state: &AppState, inside_drawer: bool) {
        self.call(state, move |board, store, _, _| {
            board.escape(store, inside_drawer)
        });
    }

    /// The toast's undo button.
    pub(crate) fn undo(&self, state: &AppState) {
        self.call(state, |board, store, _, env| board.undo(store, env));
    }

    /// The reset button of the settings (`resetLayout`).
    pub(crate) fn reset_layout(&self, state: &AppState) {
        self.call(state, |board, store, _, env| board.reset_layout(store, env));
    }

    /// The drag of a card's handle.
    pub(crate) fn drag_start(&self, id: &str, x: f64, y: f64) {
        let mut board = self.board;
        board.write().drag_start(id, x, y);
    }

    pub(crate) fn drag_move(
        &self,
        x: f64,
        y: f64,
        rects: &std::collections::BTreeMap<String, Rect>,
    ) {
        {
            let mut board = self.board;
            board.write().drag_move(x, y, rects);
        }
        self.queue_document(Vec::new());
    }

    pub(crate) fn drag_end(&self, state: &AppState) {
        self.call(state, |board, store, _, _| board.drag_end(store));
    }
}

/// The document script of a batch of document work.
fn ops_script(ops: &[DomOp]) -> String {
    let mut script = String::new();
    for op in ops {
        match op {
            DomOp::Order(order) => {
                let order = Value::from(order.clone());
                script.push_str(&format!(
                    r#"(() => {{
  const board = document.getElementById("live-rec");
  const left = board?.querySelector('[data-live-column="left"]');
  const right = board?.querySelector('[data-live-column="right"]');
  if (!left || !right) return;
  {order}.forEach((id, index) => {{
    const card = document.getElementById(id);
    if (card) (index < {left_count} ? left : right).appendChild(card);
  }});
}})();
"#,
                    left_count = companion_core::layout::LIVE_LEFT_COUNT,
                ));
            }
            DomOp::EditMode(on) => {
                script.push_str(&format!(
                    "document.body.classList.toggle(\"edit-mode\", {on});\n"
                ));
            }
            DomOp::ShowStatus => script.push_str(
                r#"(() => {
  const status = document.getElementById("live-data-status");
  if (!status || status.hidden) return;
  status.open = true;
  status.querySelector("summary")?.focus({ preventScroll: true });
  status.scrollIntoView({ block: "nearest" });
})();
"#,
            ),
            DomOp::Spotlight { on, scroll } => {
                script.push_str(&format!(
                    r##"(() => {{
  const host = document.getElementById("live-spotlight");
  const card = document.getElementById("live-mayhem");
  const main = document.getElementById("main");
  if (!host || !main) return;
  if ({on}) {{
    if ({scroll} && card && host.contains(card) && card.getClientRects().length) {{
      const area = main.getBoundingClientRect();
      const box = card.getBoundingClientRect();
      if (box.top < area.top || box.bottom > area.bottom) {{
        if (main.scrollTop !== Number(host.dataset.applied)) host.dataset.before = main.scrollTop;
        main.scrollTop += box.top - area.top;
        host.dataset.applied = main.scrollTop;
      }}
    }}
  }} else {{
    const restore = main.scrollTop === Number(host.dataset.applied);
    if (restore) main.scrollTop = Number(host.dataset.before);
    delete host.dataset.before;
    delete host.dataset.applied;
  }}
}})();
"##,
                ));
            }
            DomOp::Focus(Focus::Remember) => {
                script.push_str("window.__companionCustomizeFocus = document.activeElement;\n");
            }
            DomOp::Focus(Focus::CloseButton) => {
                script.push_str("document.getElementById(\"close-drawer-btn\")?.focus();\n");
            }
            DomOp::Focus(Focus::Restore) => {
                script.push_str(
                    r#"(() => {
  const last = window.__companionCustomizeFocus;
  window.__companionCustomizeFocus = null;
  const target = last && last !== document.body ? last : document.getElementById("customize-btn");
  target?.focus();
})();
"#,
                );
            }
            DomOp::Focus(Focus::Button) => {
                script.push_str("document.getElementById(\"customize-btn\")?.focus();\n");
            }
        }
    }
    script
}

/// The board inside the live tab: the catalog it reads, the document work,
/// the bridges of the drag and the keys, and the view.
#[component]
pub fn LiveBoardHost() -> Element {
    let state = use_context::<AppState>();
    let handle = state.board.clone();
    let shown = super::draft::live_tab_visible(&state);
    {
        let state = state.clone();
        let db = use_memo({
            let state = state.clone();
            move || {
                super::draft::live_tab_visible(&state).then(|| {
                    state
                        .data
                        .static_data
                        .read_item_db()
                        .map(crate::builds::Shared)
                })
            }
        });
        use_effect(move || {
            if let Some(db) = db() {
                state.board.set_item_db(db.map(|shared| shared.0));
                state.board.refresh_gold(&state);
                state.board.load_selection(&state);
            }
        });
    }
    // The document work after the render that shows its state.
    {
        let handle = handle.clone();
        use_effect(move || {
            let ops = handle.ops.read().clone();
            if ops.is_empty() {
                return;
            }
            let mut queued = handle.ops;
            queued.write().clear();
            let script = ops_script(&ops);
            spawn(async move {
                let _ = dioxus::document::eval(&script).await;
            });
        });
    }
    crate::live::use_language_changed(&state, |state| state.board.language_changed(state));
    // The columns keep the order of the moment they mounted; later orders
    // move the card nodes themselves.
    let mounted = use_hook({
        let handle = handle.clone();
        move || {
            handle.mounted_order();
            let board = handle.board.peek();
            (
                board.dashboard.left.clone(),
                board.dashboard.right.clone(),
                board.dashboard.mayhem_first,
            )
        }
    });
    // Saving a build also updates the next target before switching tabs.
    let handoff = handle.save_handoff.replace(false);
    super::use_live_paint(shown || handoff, || {
        let lang = if shown {
            state.lang()
        } else {
            state.lang_peek()
        };
        let (dashboard, panel, matchups, next, mayhem, hosts) = {
            let board = if shown {
                handle.board.read()
            } else {
                handle.board.peek()
            };
            (
                board.dashboard.clone(),
                board.panel.clone(),
                board.matchups.clone(),
                board.next.clone(),
                board.mayhem.clone(),
                board.hosts.clone(),
            )
        };
        let act = LiveBoardHandle::act_callback(state.clone());
        rsx! {
            BoardView {
                dashboard,
                panel,
                matchups,
                next,
                mayhem,
                hosts,
                lang,
                left: mounted.0.clone(),
                right: mounted.1.clone(),
                mayhem_first: mounted.2,
                on_action: act,
            }
        }
    })
}
