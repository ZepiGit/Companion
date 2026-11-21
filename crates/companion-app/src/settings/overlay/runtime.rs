//! The runtime of the overlay cards: the handle that owns the model and
//! tells the components when something visible changed, and the chains that
//! run the commands and storage writes behind the switches.
//!
//! Every chain is a plain async function over [`OverlayHost`] and the
//! `Backend` seam, so the tests run them against a scripted backend without a
//! browser. The decisions are `companion_core::overlay_cards`; the chains
//! only order the awaits: start (guards the click), call, settle (applies the
//! reply only while it is still the newest). A reply that was overtaken is
//! dropped, `Ok` and `Err` alike, by the model's own sequence rules.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use companion_core::i18n::{t, Lang};
use companion_core::overlay_cards::control::ActionKind;
use companion_core::overlay_cards::hold::{hotkey_change, Direction, HoldDoc};
use companion_core::overlay_cards::jungle::{merge_calibration, LiveContext};
use companion_core::overlay_cards::model::{OverlayModel, ViewCtx, AUGMENTS, ITEMS, LOADSCREEN};
use companion_core::overlay_cards::registry::{read_switch, Source, CARDS, PREFIX};
use companion_core::overlay_cards::{is_corrupt_json, native};
use companion_core::prefs::keys as K;
use companion_core::prefs::PrefStore;
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::state::AppState;

/// What the page knows about the running game besides the model: the
/// exclusive-fullscreen hint, the calibration facts of the HUD and a counter
/// the status texts that age with the clock follow.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub fullscreen_hint: bool,
    pub live: Option<LiveContext>,
    /// Bumped by every live snapshot.
    pub ticks: u64,
    /// Speech output exists in this window.
    pub speech: bool,
    /// Counts the live snapshots of a running game: the old page ran
    /// `updateGoldTarget` for each of them, so a preview-only target lasts
    /// until the next one.
    pub live_renders: u64,
    /// The gold of the last in-game snapshot (`lastGold`).
    pub gold: f64,
    /// The rule context of the running match; `None` outside a game.
    pub match_context: Option<companion_core::items::ItemContext>,
    /// The champion of the running game; `None` outside a game.
    pub live_champion: Option<String>,
}

impl Default for Facts {
    fn default() -> Self {
        Self {
            fullscreen_hint: false,
            live: None,
            ticks: 0,
            speech: false,
            live_renders: 0,
            gold: 0.0,
            match_context: None,
            live_champion: None,
        }
    }
}

/// The overlay cards' share of the app state. The model lives in a cell, not
/// a signal: the 4 Hz tracker events change nothing the cards show, and only
/// a visible change bumps `version`.
#[derive(Clone)]
pub struct OverlayHandle {
    model: Rc<RefCell<OverlayModel>>,
    version: Signal<u64>,
    facts: Signal<Facts>,
    /// The cards are bound: the storage snapshot is in and they follow their
    /// owners.
    bound: Signal<bool>,
    /// The state of the live-page switch the loading card last confirmed; the
    /// live tab follows it (`loading-view:enabled-changed`).
    pub live_page: Signal<Option<bool>>,
    /// Writes of the augment switch waiting for the startup hand-over.
    augment_waiters: Rc<RefCell<Vec<Waker>>>,
}

impl Default for OverlayHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayHandle {
    pub fn new() -> Self {
        Self {
            model: Rc::new(RefCell::new(OverlayModel::new())),
            version: Signal::new(0),
            facts: Signal::new(Facts::default()),
            bound: Signal::new(false),
            live_page: Signal::new(None),
            augment_waiters: Rc::default(),
        }
    }

    /// Resolves once no startup hand-over of the augment switch is running
    /// (`if (ctx && augmentSync) await augmentSync`).
    pub fn augment_sync_idle(&self) -> impl Future<Output = ()> + '_ {
        AugmentIdle(self)
    }

    fn augment_sync_ended(&self) {
        for waker in self.augment_waiters.borrow_mut().drain(..) {
            waker.wake();
        }
    }

    /// Reads the model for a render; the reader repaints on every visible
    /// change.
    pub fn read<R>(&self, read: impl FnOnce(&OverlayModel) -> R) -> R {
        let _ = self.version.read();
        read(&self.model.borrow())
    }

    /// Reads the model without following it.
    pub fn peek<R>(&self, read: impl FnOnce(&OverlayModel) -> R) -> R {
        read(&self.model.borrow())
    }

    /// Changes the model and tells the readers.
    pub fn modify<R>(&self, change: impl FnOnce(&mut OverlayModel) -> R) -> R {
        let result = change(&mut self.model.borrow_mut());
        self.notify();
        result
    }

    pub fn notify(&self) {
        let mut version = self.version;
        let next = *version.peek() + 1;
        version.set(next);
    }

    /// The live-page switch the loading card last confirmed.
    pub fn live_page_peek(&self) -> Option<bool> {
        *self.live_page.peek()
    }

    /// Whether the cards are bound, followed by the reader.
    pub fn is_bound(&self) -> bool {
        *self.bound.read()
    }

    pub fn is_bound_peek(&self) -> bool {
        *self.bound.peek()
    }

    /// The facts, followed by the reader.
    pub fn facts(&self) -> Facts {
        self.facts.read().clone()
    }

    pub fn facts_peek(&self) -> Facts {
        self.facts.peek().clone()
    }

    pub fn set_facts(&self, change: impl FnOnce(&mut Facts)) {
        let mut facts = self.facts;
        change(&mut facts.write());
    }

    /// Changes the model and tells the readers only when the part of it the
    /// `signature` names changed: the 4 Hz tracker events change the clock of
    /// a snapshot, not what the cards paint.
    pub fn modify_if_changed<S: PartialEq, R>(
        &self,
        signature: impl Fn(&OverlayModel) -> S,
        change: impl FnOnce(&mut OverlayModel) -> R,
    ) -> R {
        let (before, result, after) = {
            let mut model = self.model.borrow_mut();
            let before = signature(&model);
            let result = change(&mut model);
            (before, result, signature(&model))
        };
        if before != after {
            self.notify();
        }
        result
    }

    /// The page's `AppStorage` `change` event for `key`.
    pub fn storage_changed(&self, key: &str, store: &PrefStore) {
        let touched = {
            let mut model = self.model.borrow_mut();
            let before = model.is_bound();
            model.storage_changed(key, store);
            before
        };
        if touched {
            self.notify();
        }
    }

    /// The page's `persistence-error` event: a failed write of the opacity
    /// marks the global line.
    pub fn persistence_error(&self, key: &str) {
        if key == K::OVERLAY_OPACITY_V1 && self.peek(OverlayModel::is_bound) {
            self.modify(|model| model.control.set_global_error(true));
        }
    }
}

struct AugmentIdle<'a>(&'a OverlayHandle);

impl Future for AugmentIdle<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0.peek(|model| model.augment_sync_running()) {
            self.0.augment_waiters.borrow_mut().push(cx.waker().clone());
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    }
}

/// Everything a chain needs from the page around it.
pub trait OverlayHost {
    type Backend: Backend;

    fn backend(&self) -> &Self::Backend;
    fn overlay(&self) -> &OverlayHandle;
    /// Reads the storage mirror.
    fn with_store<R>(&self, read: impl FnOnce(&PrefStore) -> R) -> R;
    fn store_set(&self, key: &str, value: &str);
    fn store_remove(&self, key: &str);
    /// `AppStorage.flush()`.
    fn flush(&self) -> impl Future<Output = Result<(), String>>;
    fn now_ms(&self) -> f64;
    fn lang(&self) -> Lang;
    fn in_game(&self) -> bool;
    /// A pause, for the retry of the tracker snapshot.
    fn sleep(&self, ms: u64) -> impl Future<Output = ()>;
    /// A line of the diagnostic log.
    fn log(&self, line: &str);
    /// Puts a switch's DOM state to `checked`. A click toggles the box before
    /// any answer is known, and a decision that leaves the state as it was
    /// does not change what the renderer diffs.
    fn sync_checked(&self, id: &str, checked: bool);
}

/// Runs `apply` on the model with the store and the facts of the app state,
/// without telling the readers: the callers of the event pump decide whether
/// anything visible changed.
pub fn with_ctx<R>(
    state: &AppState,
    apply: impl FnOnce(&mut OverlayModel, &PrefStore, &ViewCtx) -> R,
) -> R {
    let overlay = &state.overlay;
    let facts = overlay.facts_peek();
    let ctx = ViewCtx {
        lang: state.lang_peek(),
        now_ms: crate::profile::now_ms() as f64,
        in_game: state.in_game_peek(),
        fullscreen_hint: facts.fullscreen_hint,
        live: facts.live.as_ref(),
        speech: facts.speech,
        config_status: "",
    };
    let prefs = state.prefs();
    let store = prefs.peek();
    let mut model = overlay.model.borrow_mut();
    apply(&mut model, &store, &ctx)
}

/// Runs `apply` on the model with the store and the facts of the page, then
/// tells the readers.
pub fn with_model<H: OverlayHost, R>(
    host: &H,
    apply: impl FnOnce(&mut OverlayModel, &PrefStore, &ViewCtx) -> R,
) -> R {
    let facts = host.overlay().facts_peek();
    let (lang, in_game, now_ms) = (host.lang(), host.in_game(), host.now_ms());
    let result = host.with_store(|store| {
        let ctx = ViewCtx {
            lang,
            now_ms,
            in_game,
            fullscreen_hint: facts.fullscreen_hint,
            live: facts.live.as_ref(),
            speech: facts.speech,
            config_status: "",
        };
        apply(&mut host.overlay().model.borrow_mut(), store, &ctx)
    });
    host.overlay().notify();
    result
}

/// A diagram button of the hotkey selects: the preview-only target moves one
/// step; without an open target the buttons switch off.
pub fn cycle_preview<H: OverlayHost>(host: &H, direction: i64) {
    with_model(host, |model, store, _| {
        model.cycle_preview(direction, store)
    });
}

/// `window.jungleUi.refresh()`, the control-state callback of the cards: the
/// settings binder expires a calibration proposal whose context is gone.
pub fn refresh_settings<H: OverlayHost>(host: &H) {
    with_model(host, |model, _, ctx| {
        model.render_settings(ctx);
    });
}

/// Refresh both binders published as `window.jungleUi.refresh`.
pub fn refresh_ui<H: OverlayHost>(host: &H, mut live: Signal<Option<Value>>) {
    refresh_settings(host);
    let snapshot = live.peek().clone();
    live.set(snapshot);
}

/// `report(error)`: the failure goes to the diagnostic log.
pub fn report<H: OverlayHost>(host: &H, error: &str) {
    let key = format!("{PREFIX}failed");
    let failed = t(&key, host.lang());
    host.log(&format!("{failed} {error}"));
}

fn json_args() -> Value {
    json!({})
}

// ---- the binding ------------------------------------------------------------------------

/// `bind()`: the cards read their owners and the page starts following the
/// master state. The hydration of the answers follows in [`hydrate`].
pub fn bind<H: OverlayHost>(host: &H) {
    with_model(host, |model, store, ctx| model.bind(store, ctx));
    let mut bound = host.overlay().bound;
    bound.set(true);
}

/// The answers the cards wait for at the binding: the master state, the heal
/// relic snapshot, the tracker snapshot, the loading-screen switches and the
/// hand-over of the augment switch. All start together; each applies its
/// reply by its own rule.
pub async fn hydrate<H: OverlayHost>(host: &H) {
    futures_util::join!(
        hydrate_control(host),
        hydrate_relic(host),
        hydrate_jungle(host),
        hydrate_live_switches(host),
        hydrate_window_switch(host),
        sync_augments(host),
    );
}

async fn hydrate_control<H: OverlayHost>(host: &H) {
    let reply = host
        .backend()
        .invoke(CommandName::GetOverlayControl, json_args())
        .await;
    with_model(host, |model, _, _| match &reply {
        Ok(value) => model.control.hydrate(Ok(value)),
        Err(error) => model.control.hydrate(Err(error)),
    });
}

async fn hydrate_relic<H: OverlayHost>(host: &H) {
    match host
        .backend()
        .invoke(CommandName::GetRelicTimersSnapshot, json_args())
        .await
    {
        Ok(snapshot) => {
            with_model(host, |model, store, _| {
                model.relic_snapshot(&snapshot, store)
            });
        }
        Err(error) => report(host, &error),
    }
}

/// How long the tracker waits before it asks again while nothing loaded.
const JUNGLE_RETRY_MS: u64 = 5000;

/// The tracker snapshot. The controller never gives up while no state is
/// known: it asks again every five seconds.
async fn hydrate_jungle<H: OverlayHost>(host: &H) {
    loop {
        let reply = host
            .backend()
            .invoke(CommandName::GetJungleTrackerSnapshot, json_args())
            .await;
        let now = host.now_ms();
        let known = with_model(host, |model, store, ctx| {
            match &reply {
                Ok(value) => model.jungle.hydrate(Ok(value), now),
                Err(error) => model.jungle.hydrate(Err(error), now),
            }
            model.jungle_emitted(store, ctx);
            model.jungle.get().is_some()
        });
        if known {
            return;
        }
        host.sleep(JUNGLE_RETRY_MS).await;
    }
}

async fn hydrate_live_switches<H: OverlayHost>(host: &H) {
    if !with_model(host, |model, _, _| model.loadscreen.begin_live_hydration()) {
        return;
    }
    let backend = host.backend();
    let (live, only) = futures_util::join!(
        backend.invoke(CommandName::GetLoadscreenLiveEnabled, json_args()),
        backend.invoke(CommandName::GetLoadscreenLiveOnlyEnabled, json_args()),
    );
    let reply = match (&live, &only) {
        (Ok(live), Ok(only)) => Ok((live, only)),
        (Err(error), _) | (_, Err(error)) => Err(error.as_str()),
    };
    let logged = with_model(host, |model, _, _| {
        let OverlayModel {
            loadscreen,
            records,
            ..
        } = model;
        loadscreen.finish_live_hydration(&mut records[LOADSCREEN], reply)
    });
    if let Some(error) = logged {
        report(host, &error);
    }
}

async fn hydrate_window_switch<H: OverlayHost>(host: &H) {
    let Some(number) = with_model(host, |model, _, _| {
        model.loadscreen.begin_enabled_hydration()
    }) else {
        return;
    };
    let reply = host
        .backend()
        .invoke(CommandName::GetLoadscreenEnabled, json_args())
        .await;
    let logged = with_model(host, |model, _, _| {
        let OverlayModel {
            loadscreen,
            records,
            ..
        } = model;
        loadscreen.finish_enabled_hydration(
            &mut records[LOADSCREEN],
            number,
            reply.as_ref().map_err(String::as_str),
        )
    });
    if let Some(error) = logged {
        report(host, &error);
    }
}

/// Hands the stored augment switch to the capture backend once per page.
pub async fn sync_augments<H: OverlayHost>(host: &H) {
    if !with_model(host, |model, _, _| model.begin_augment_sync()) {
        return;
    }
    let enabled = host.with_store(|store| read_switch(store.get(K::MAYHEM_TIER_V1), false));
    let reply = host
        .backend()
        .invoke(
            CommandName::SetAugmentOverlayEnabled,
            json!({ "enabled": enabled }),
        )
        .await;
    with_model(host, |model, _, _| model.finish_augment_sync(reply.is_ok()));
    host.overlay().augment_sync_ended();
    if let Err(error) = reply {
        report(host, &error);
    }
}

/// `pushMonitoredKeys`: the polled keys go to the backend when they changed.
/// A failure forgets the list again and shows on the hotkey line.
pub async fn push_polled_keys<H: OverlayHost>(host: &H) {
    let keys = with_model(host, |model, store, _| {
        if !model.is_bound() {
            return None;
        }
        model.push_polled_keys(store)
    });
    let Some(keys) = keys else {
        return;
    };
    let reply = host
        .backend()
        .invoke(CommandName::SetMonitoredKeys, json!({ "keys": keys }))
        .await;
    if let Err(error) = reply {
        with_model(host, |model, _, _| {
            model.monitor.failed(&keys);
            model.hotkey_status = Some("settings.overlay.cards.failed");
        });
        report(host, &error);
    }
}

// ---- the master switch and the move and preview buttons ------------------------------------------

/// The master switch changed to `desired`.
pub async fn change_master<H: OverlayHost>(host: &H, desired: bool) {
    let ticket = with_model(host, |model, _, _| model.control.begin_master());
    let Some(ticket) = ticket else {
        sync_master(host);
        return;
    };
    // The box shows the confirmed state while the save runs.
    sync_master(host);
    refresh_settings(host);
    let reply = host
        .backend()
        .invoke(
            CommandName::SetOverlayControl,
            json!({ "enabled": desired }),
        )
        .await;
    let outcome = with_model(host, |model, _, _| {
        model.control.finish_master(ticket, reply)
    });
    sync_master(host);
    refresh_settings(host);
    if let Err(error) = outcome {
        report(host, &error);
    }
}

fn sync_master<H: OverlayHost>(host: &H) {
    let checked = host
        .overlay()
        .peek(|model| model.control.control.is_enabled());
    host.sync_checked("overlay-master-toggle", checked);
}

fn action_command(kind: ActionKind) -> CommandName {
    match kind {
        ActionKind::Move => CommandName::SetOverlayMoveMode,
        ActionKind::Preview => CommandName::PreviewOverlay,
    }
}

/// The move or preview button: asks for the opposite of the shown state.
pub async fn change_action<H: OverlayHost>(host: &H, kind: ActionKind) {
    let in_game = host.in_game();
    let ticket = with_model(host, |model, _, _| {
        model.control.begin_action(kind, in_game)
    });
    let Some(ticket) = ticket else {
        return;
    };
    refresh_settings(host);
    let reply = host
        .backend()
        .invoke(action_command(kind), kind.args(ticket.desired))
        .await
        .map(|_| ());
    let logged = with_model(host, |model, _, _| {
        model.control.finish_action(ticket, reply)
    });
    refresh_settings(host);
    if let Some(error) = logged {
        report(host, &error);
    }
}

/// The calibration buttons of the heal card: they leave an open move mode as
/// it is.
pub async fn open_calibration<H: OverlayHost>(host: &H) {
    if !host.overlay().peek(|model| model.control.move_on()) {
        change_action(host, ActionKind::Move).await;
    }
}

// ---- the card switches ------------------------------------------------------------------------------

/// A card's switch changed to `desired`. The switch locks, the owner is asked
/// and the card shows what it confirmed; nothing is shown optimistically.
pub async fn change_card<H: OverlayHost>(host: &H, index: usize, desired: bool) {
    if !with_model(host, |model, _, _| model.records[index].begin_change()) {
        sync_card(host, index);
        return;
    }
    sync_card(host, index);
    let outcome = write_switch(host, index, desired).await;
    if let Err(error) = &outcome {
        report(host, error);
    }
    with_model(host, |model, store, _| {
        let read = model.read(index, store);
        model.records[index].finish_change(outcome.map_err(|_| ()), || read);
    });
    refresh_settings(host);
    sync_card(host, index);
}

fn sync_card<H: OverlayHost>(host: &H, index: usize) {
    let checked = host.overlay().peek(|model| model.card_view(index).checked);
    host.sync_checked(CARDS[index].toggle_id, checked);
}

/// The owner's setter of a card: the value it confirmed, or why not.
async fn write_switch<H: OverlayHost>(
    host: &H,
    index: usize,
    desired: bool,
) -> Result<bool, String> {
    match CARDS[index].source {
        Source::Storage { key, default_on } => {
            let value = if desired { "1" } else { "0" };
            if index == AUGMENTS {
                return write_augments(host, key, value, default_on).await;
            }
            host.store_set(key, value);
            host.flush().await?;
            Ok(host.with_store(|store| read_switch(store.get(key), default_on)))
        }
        Source::Loadscreen => {
            with_model(host, |model, _, _| model.loadscreen.begin_enabled_write());
            host.backend()
                .invoke(
                    CommandName::SetLoadscreenEnabled,
                    json!({ "enable": desired }),
                )
                .await?;
            with_model(host, |model, _, _| {
                model.loadscreen.enabled_confirmed(desired)
            });
            Ok(desired)
        }
        Source::Relic => {
            let snapshot = host
                .backend()
                .invoke(
                    CommandName::SetRelicTrackerEnabled,
                    json!({ "enabled": desired }),
                )
                .await?;
            with_model(host, |model, _, _| {
                model
                    .relic
                    .write_result(Some(&snapshot))
                    .ok_or_else(|| "Invalid relic tracker snapshot".to_owned())
            })
        }
        // The tracker settings binder owns this switch.
        Source::Jungler => Err("The jungle switch belongs to the tracker settings".to_owned()),
    }
}

/// The augment switch: the stored value first, then the capture backend. A
/// refused hand-over takes the stored value back, unless somebody else
/// confirmed the key meanwhile.
async fn write_augments<H: OverlayHost>(
    host: &H,
    key: &str,
    value: &str,
    default_on: bool,
) -> Result<bool, String> {
    // The hand-over of the startup value ends first: its late answer must
    // neither overtake this write nor mark the card after it.
    host.overlay().augment_sync_idle().await;
    let previous = host.with_store(|store| read_switch(store.get(key), default_on));
    host.store_set(key, value);
    host.flush().await?;
    with_model(host, |model, _, _| model.watch_augment());
    let enabled = host.with_store(|store| read_switch(store.get(key), default_on));
    let reply = host
        .backend()
        .invoke(
            CommandName::SetAugmentOverlayEnabled,
            json!({ "enabled": enabled }),
        )
        .await;
    let superseded = with_model(host, |model, _, _| model.unwatch_augment());
    if let Err(error) = reply {
        if !superseded {
            host.store_set(key, if previous { "1" } else { "0" });
            host.flush().await?;
        }
        return Err(error);
    }
    Ok(host.with_store(|store| read_switch(store.get(key), default_on)))
}

// ---- the loading card's live switches ------------------------------------------------------------------

/// One of the two live-page switches changed.
pub async fn change_live_switch<H: OverlayHost>(host: &H, parent: bool, desired: bool) {
    let Some(write) = with_model(host, |model, _, _| {
        model.loadscreen.begin_live_change(parent, desired)
    }) else {
        sync_live_switches(host);
        return;
    };
    sync_live_switches(host);
    let command = if parent {
        CommandName::SetLoadscreenLiveEnabled
    } else {
        CommandName::SetLoadscreenLiveOnlyEnabled
    };
    let reply = host
        .backend()
        .invoke(command, json!({ "enable": desired }))
        .await
        .map(|_| ());
    let (logged, events) = with_model(host, |model, _, _| {
        let OverlayModel {
            loadscreen,
            records,
            ..
        } = model;
        let logged = loadscreen.finish_live_change(&mut records[LOADSCREEN], write, reply);
        (logged, loadscreen.take_events())
    });
    sync_live_switches(host);
    if let Some(&last) = events.last() {
        let mut live_page = host.overlay().live_page;
        live_page.set(Some(last));
    }
    if let Some(error) = logged {
        report(host, &error);
    }
}

fn sync_live_switches<H: OverlayHost>(host: &H) {
    let view = host.overlay().peek(|model| model.loadscreen.live_view());
    host.sync_checked("ls-live-toggle", view.live_checked);
    host.sync_checked("ls-live-only-toggle", view.only_checked);
}

// ---- the details ------------------------------------------------------------------------------------------

/// A detail write: the value goes into the store, the flush decides. The card
/// the detail belongs to shows a failure; the opacity has no card and marks
/// the global line.
async fn persist<H: OverlayHost>(host: &H, card: Option<usize>, write: impl FnOnce(&H)) {
    write(host);
    let result = host.flush().await;
    with_model(host, |model, store, _| {
        model.details_persisted(card, result.is_ok(), store)
    });
    if let Err(error) = result {
        report(host, &error);
    }
}

pub async fn change_opacity<H: OverlayHost>(host: &H, value: &str) {
    persist(host, None, |host| {
        host.store_set(K::OVERLAY_OPACITY_V1, value)
    })
    .await;
}

pub async fn change_item_mode<H: OverlayHost>(host: &H, mode: &str) {
    persist(host, Some(ITEMS), |host| {
        host.store_set(K::OVERLAY_ITEM_MODE_V1, mode)
    })
    .await;
}

pub async fn change_loading_field<H: OverlayHost>(host: &H, field: &str, on: bool) {
    persist(host, Some(LOADSCREEN), |host| {
        host.store_set(&K::ls_field(field), if on { "1" } else { "0" });
    })
    .await;
}

/// A hold row's mode or key changed. `card` is the card the row sits in.
pub async fn change_hold<H: OverlayHost>(
    host: &H,
    card: usize,
    panel: &str,
    mode: &str,
    key: &str,
) {
    // The page reads the document first; a corrupt value is removed on that read.
    let text = host.with_store(|store| store.get(K::OVERLAY_HOLD_V1).map(str::to_owned));
    let (doc, corrupt) = HoldDoc::read(text.as_deref());
    if corrupt {
        host.store_remove(K::OVERLAY_HOLD_V1);
    }
    // A primitive document cannot take a row: the handler throws and nothing
    // is written.
    let Some(next) = doc.with_row(panel, mode, key) else {
        return;
    };
    persist(host, Some(card), |host| {
        host.store_set(K::OVERLAY_HOLD_V1, &next)
    })
    .await;
}

/// A hotkey select changed; `previous` and `next` are the select values with
/// the change already in.
pub async fn change_hotkey<H: OverlayHost>(
    host: &H,
    previous: &str,
    next: &str,
    changed: Direction,
) {
    let change = hotkey_change(previous, next, changed);
    host.store_set(K::BUILD_HOTKEYS_V1, &change.text);
    match host.flush().await {
        Ok(()) => with_model(host, |model, _, _| {
            model.hotkey_status = Some(change.status_key())
        }),
        Err(error) => {
            with_model(host, |model, _, _| {
                model.hotkey_status = Some("settings.overlay.cards.failed")
            });
            report(host, &error);
        }
    }
}

// ---- the native overlay switch ---------------------------------------------------------------------------------

/// The native overlay switch changed. The renderer is read at start, so the
/// page only writes the key.
pub async fn change_native<H: OverlayHost>(host: &H, native_on: bool) {
    if !with_model(host, |model, _, _| model.native.begin()) {
        return;
    }
    host.store_set(native::KEY, native::value(native_on));
    let result = host.flush().await;
    with_model(host, |model, _, _| model.native.finish(result.is_ok()));
    if let Err(error) = result {
        report(host, &error);
    }
}

// ---- the jungle tracker ----------------------------------------------------------------------------------------

/// Saves a patch of the tracker config. The click handlers drop a failure: the
/// controller keeps it and the status line shows it.
pub async fn change_jungle<H: OverlayHost>(host: &H, patch: Value) {
    let ticket = with_model(host, |model, store, ctx| {
        let started = model.jungle.begin_set(&patch);
        if started.is_ok() {
            model.jungle_emitted(store, ctx);
        }
        started
    });
    let Ok(ticket) = ticket else {
        sync_jungle_switches(host);
        return;
    };
    sync_jungle_switches(host);
    let reply = host
        .backend()
        .invoke(
            CommandName::SetJungleTrackerConfig,
            json!({ "config": ticket.config.to_value() }),
        )
        .await;
    let now = host.now_ms();
    with_model(host, |model, store, ctx| {
        let _ = model
            .jungle
            .finish_set(&ticket, reply.as_ref().map_err(Clone::clone), now);
        model.jungle_emitted(store, ctx);
    });
    sync_jungle_switches(host);
}

fn sync_jungle_switches<H: OverlayHost>(host: &H) {
    let view = with_model(host, |model, _, ctx| model.settings_view(ctx));
    host.sync_checked("jungle-enabled", view.enabled_checked);
    host.sync_checked("jungle-heatmap", view.heatmap_checked);
    host.sync_checked("jungle-callouts", view.callouts_checked);
}

/// The detect button: runs the read-only detection of the minimap frame. The
/// proposal is only shown; nothing is applied by itself.
pub async fn detect_calibration<H: OverlayHost>(host: &H) {
    let Some(context) = with_model(host, |model, _, ctx| model.begin_detect(ctx)) else {
        return;
    };
    let reply = host
        .backend()
        .invoke(CommandName::DetectJungleTrackerCalibration, json_args())
        .await;
    with_model(host, |model, _, ctx| {
        model.finish_detect(ctx, &context, reply.as_ref().map_err(Clone::clone));
    });
}

/// The confirm button: writes the proposed frame into the stored minimap
/// calibration and waits for the flush.
pub async fn confirm_calibration<H: OverlayHost>(host: &H) {
    let Some(chosen) = with_model(host, |model, _, ctx| model.begin_confirm(ctx)) else {
        return;
    };
    let stored = host.with_store(|store| store.get(K::MINIMAP_CALIBRATION_V1).map(str::to_owned));
    if is_corrupt_json(stored.as_deref()) {
        host.store_remove(K::MINIMAP_CALIBRATION_V1);
    }
    let all: Value = stored
        .as_deref()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_else(|| json!({}));
    host.store_set(
        K::MINIMAP_CALIBRATION_V1,
        &merge_calibration(&all, &chosen).to_string(),
    );
    let result = host.flush().await;
    let lang = host.lang();
    with_model(host, |model, _, _| {
        model.settings.finish_confirm(lang, &chosen, result)
    });
}

/// Opens the minimap tool: the same move action as the minimap button.
pub async fn open_minimap<H: OverlayHost>(host: &H) {
    change_action(host, ActionKind::Move).await;
}
